//! Replay captured requests against an actual swb executable, including historical sets.
use clap::Parser;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type ResultBox<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "tests/fixtures/rust_replay")]
    fixtures: PathBuf,
    #[arg(long)]
    engine: Option<PathBuf>,
    #[arg(long, default_value = "local")]
    name: String,
    #[arg(long, default_value_t = 7)]
    workers: usize,
    /// Compare with the original release, before copy and spellboost corrections.
    #[arg(long)]
    legacy: bool,
}
#[derive(Deserialize)]
struct Case {
    request: Value,
    frames: usize,
    historical: bool,
    digest: String,
}
const SUITES: [(&str, usize); 6] = [
    ("seeds", 468),
    ("interactions", 104),
    ("10001", 136),
    ("10002", 74),
    ("10003", 71),
    ("10004", 67),
];
fn load(root: &Path) -> ResultBox<Vec<(&'static str, usize, Case)>> {
    let mut cases = Vec::new();
    for (name, count) in SUITES {
        let rows: Vec<Case> =
            serde_json::from_slice(&fs::read(root.join(format!("{name}.json")))?)?;
        if rows.len() != count {
            return Err(format!("{name}: expected {count} cases").into());
        }
        for (i, row) in rows.into_iter().enumerate() {
            if row.historical != (name != "seeds")
                || row.digest.len() != 64
                || !row.digest.bytes().all(|c| c.is_ascii_hexdigit())
                || row.frames == 0
                || (name == "seeds" && i >= 76 && row.request["seed"] != i - 76)
            {
                return Err(format!("invalid reference {name}[{i}]").into());
            }
            cases.push((name, i, row));
        }
    }
    if cases.iter().map(|(_, _, r)| r.frames).sum::<usize>() != 92836 {
        return Err("incomplete reference frames".into());
    }
    Ok(cases)
}

fn check(exe: &Path, db: &Path, case: &Case) -> ResultBox<Option<Value>> {
    let request = serde_json::to_vec(&case.request)?;
    let mut child = Command::new(exe)
        .arg(db)
        .arg("battle")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (status, digest, errors) = thread::scope(|s| -> ResultBox<_> {
        let send = s.spawn(move || stdin.write_all(&request));
        let response = s.spawn(move || -> std::io::Result<_> {
            let mut sha = Sha256::new();
            std::io::copy(&mut stdout, &mut sha)?;
            Ok(format!("{:x}", sha.finalize()))
        });
        let diagnostics = s.spawn(move || -> std::io::Result<_> {
            let mut buf = Vec::new();
            stderr.read_to_end(&mut buf)?;
            Ok(buf)
        });
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() > Duration::from_secs(90) {
                child.kill()?;
                child.wait()?;
                return Err("battle timed out".into());
            }
            thread::sleep(Duration::from_millis(3));
        };
        let sent = send.join().unwrap();
        if status.success() {
            sent?;
        }
        Ok((
            status,
            response.join().unwrap()?,
            diagnostics.join().unwrap()?,
        ))
    })?;
    if status.success() && digest == case.digest {
        return Ok(None);
    }
    Ok(Some(
        json!({"seed":case.request["seed"],"status":status.code(),"digest":digest,
        "stderr":String::from_utf8_lossy(&errors[..errors.len().min(200)])}),
    ))
}

fn main() -> ResultBox<()> {
    let args = Args::parse();
    if !(1..=32).contains(&args.workers) {
        return Err("workers must be in 1..=32".into());
    }
    let exe = args.engine.unwrap_or(
        std::env::current_exe()?.with_file_name(format!("swb{}", std::env::consts::EXE_SUFFIX)),
    );
    let hash = || -> ResultBox<_> { Ok(format!("{:x}", Sha256::digest(fs::read(&exe)?))) };
    let before = hash()?;
    let mut cases = load(&args.fixtures)?;
    if !args.legacy {
        // Keep the original requests and digests intact. Bind each revised result
        // to its original digest so a reordered suite cannot silently pass.
        let revised: Vec<(String, usize, String, usize, String)> =
            serde_json::from_slice(&fs::read(args.fixtures.join("spellboost-v2/deltas.json"))?)?;
        let mut changes = std::collections::BTreeMap::new();
        for (suite, i, old, frames, digest) in revised {
            if frames == 0
                || digest.len() != 64
                || !digest.bytes().all(|b| b.is_ascii_hexdigit())
                || changes.insert((suite, i), (old, frames, digest)).is_some()
            {
                return Err("invalid revised reference".into());
            }
        }
        for (suite, i, case) in &mut cases {
            if let Some((old, frames, digest)) = changes.remove(&(suite.to_string(), *i)) {
                if case.digest != old {
                    return Err(format!("unexpected original digest {suite}[{i}]").into());
                }
                case.frames = frames;
                case.digest = digest;
            }
        }
        if !changes.is_empty() {
            return Err("unknown revised case".into());
        }
    }
    let frames = cases.iter().map(|(_, _, r)| r.frames).sum::<usize>();
    let mut reference = Sha256::new();
    for (_, _, case) in &cases {
        reference.update(case.digest.as_bytes());
    }
    let live = Path::new("data/cards.sqlite3");
    let dir = tempfile::tempdir()?;
    let historical = dir.path().join("historical.sqlite3");
    Connection::open_with_flags(live, OpenFlags::SQLITE_OPEN_READ_ONLY)?.execute(
        "VACUUM INTO ?1",
        [historical.to_str().ok_or("invalid temp path")?],
    )?;
    Connection::open(&historical)?.execute(
        "UPDATE card_sets SET is_collectible=1 WHERE id BETWEEN 10001 AND 10004",
        [],
    )?;
    let mut errors = Vec::new();
    let run = |worker: usize| {
        let mut found = Vec::new();
        for k in (worker..cases.len()).step_by(args.workers) {
            let (suite, i, case) = &cases[k];
            let db = if case.historical {
                historical.as_path()
            } else {
                live
            };
            let mut error = match check(&exe, db, case) {
                Ok(None) => continue,
                Ok(Some(v)) => v,
                Err(e) => json!({"seed":case.request["seed"],"error":e.to_string()}),
            };
            error["suite"] = json!(suite);
            error["case"] = json!(i);
            found.push((k, error));
        }
        found
    };
    thread::scope(|s| {
        let handles: Vec<_> = (0..args.workers).map(|w| s.spawn(move || run(w))).collect();
        for h in handles {
            errors.extend(h.join().unwrap())
        }
    });
    if hash()? != before {
        return Err("engine changed during replay".into());
    }
    errors.sort_by_key(|x| x.0);
    let errors: Vec<_> = errors.into_iter().map(|x| x.1).collect();
    println!(
        "{}",
        json!({"name":args.name,"cases":cases.len(),"frames":frames,"legacy":args.legacy,"reference":format!("{:x}",reference.finalize()),"errors":errors,"exe":before})
    );
    if !errors.is_empty() {
        return Err(format!("{} replay mismatches", errors.len()).into());
    }
    Ok(())
}
