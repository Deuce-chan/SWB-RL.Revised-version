//! Read-only preflight against the saved rotation and generation-zero evidence.
//! Run at the repo root. Exit 0 = input checks passed, 1 = blockers, 2 = invalid invocation.
//! This command never loads a checkpoint, executes Python, or updates reference hashes.
use clap::Parser;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufReader},
    path::{Component, Path, PathBuf},
    process::ExitCode,
};
use swb::{Repository, catalog::Catalog};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
struct Args {
    /// Root of this working tree or a restored snapshot.
    #[arg(long, default_value = ".")]
    root: PathBuf,
}

fn digest(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    let n = io::copy(&mut File::open(path)?, &mut hash)?;
    if n == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty file"));
    }
    Ok(format!("{:x}", hash.finalize()))
}

// Legacy hash_rule_directory uses 4 bytes for path lengths; _directory_sha256 uses 8.
// Sort by path components, not by the slash-joined strings. Stream the content verbatim.
fn tree_digest(root: &Path, ext: &str) -> Result<String> {
    fn visit(root: &Path, ext: &str, files: &mut Vec<PathBuf>) -> io::Result<()> {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                visit(&path, ext, files)?;
            } else if kind.is_file() && path.extension().is_some_and(|e| e == ext) {
                files.push(path);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    visit(root, ext, &mut files)?;
    if files.is_empty() {
        return Err(format!("no .{ext} files").into());
    }
    files.sort_by_cached_key(|p| {
        p.components()
            .map(|c| {
                let s = c.as_os_str().to_string_lossy();
                if cfg!(windows) {
                    s.to_lowercase()
                } else {
                    s.into_owned()
                }
            })
            .collect::<Vec<_>>()
    });
    let mut hash = Sha256::new();
    for path in files {
        let name = path
            .strip_prefix(root)?
            .to_str()
            .ok_or("invalid UTF-8 path")?
            .replace('\\', "/");
        if ext == "json" {
            hash.update(u32::try_from(name.len())?.to_be_bytes());
        } else {
            hash.update((name.len() as u64).to_be_bytes());
        }
        hash.update(name);
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        hash.update(length.to_be_bytes());
        if io::copy(&mut file, &mut hash)? != length {
            return Err("source changed during hashing".into());
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn relative(path: &str) -> Result<&str> {
    if !path.starts_with("data/")
        || path.contains(['\\', ':'])
        || !Path::new(path)
            .components()
            .all(|p| matches!(p, Component::Normal(_)))
    {
        return Err(format!("invalid data path: {path}").into());
    }
    Ok(path)
}
fn text<'a>(row: &'a Value, key: &str) -> Result<&'a str> {
    row[key]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("missing string {key}").into())
}
fn rows<'a>(doc: &'a Value, key: &str) -> Result<&'a [Value]> {
    doc[key]
        .as_array()
        .filter(|values| !values.is_empty())
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing or empty {key}").into())
}
fn sha<'a>(doc: &'a Value, key: &str) -> Result<&'a str> {
    let s = text(doc, key)?;
    if s.len() != 64 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid SHA-256 in {key}").into());
    }
    Ok(s)
}

#[derive(Serialize)]
struct Check {
    group: &'static str,
    path: String,
    status: &'static str,
    detail: Value,
}

struct Audit {
    root: PathBuf,
    checks: Vec<Check>,
}

impl Audit {
    fn record(&mut self, group: &'static str, path: &str, status: &'static str, detail: Value) {
        self.checks.push(Check {
            group,
            path: path.into(),
            status,
            detail,
        });
    }
    fn manifest(&self, name: &str) -> Result<Value> {
        let file = File::open(self.root.join(name)).map_err(|e| format!("{name}: {e}"))?;
        serde_json::from_reader(BufReader::new(file)).map_err(|e| format!("{name}: {e}").into())
    }
    fn compare(&mut self, group: &'static str, path: &str, expected: &str, actual: &str) {
        let status = if actual == expected {
            "ok"
        } else if group.starts_with("rotation") {
            "drift"
        } else {
            "hash_mismatch"
        };
        self.record(
            group,
            path,
            status,
            json!({"expected":expected, "actual":actual}),
        );
    }
    fn check_file(
        &mut self,
        group: &'static str,
        path: &str,
        expected: Option<&str>,
    ) -> Result<()> {
        let p = self.root.join(relative(path)?);
        if !p.is_file() {
            self.record(group, path, "missing", json!({"expected":expected}));
            return Ok(());
        }
        if !p.canonicalize()?.starts_with(&self.root) {
            return Err(format!("outside repository: {path}").into());
        }
        match digest(&p) {
            Ok(hash) => match expected {
                Some(want) => self.compare(group, path, want, &hash),
                None => self.record(group, path, "present", json!({"sha256":hash})),
            },
            Err(e) => self.record(group, path, "unreadable", json!(e.to_string())),
        }
        Ok(())
    }
    fn reference(&mut self, group: &'static str, row: &Value) -> Result<()> {
        self.check_file(group, text(row, "path")?, Some(sha(row, "sha256")?))
    }
    fn generation(&mut self) -> Result<()> {
        let manifest =
            self.manifest("data/reports/league_training/generation_000_manifest.json")?;
        let mut histories: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
        for row in rows(&manifest, "entries")? {
            let path = relative(text(row, "checkpoint_path")?)?;
            let group = match text(row, "role")? {
                "self_history" => {
                    let file = Path::new(path);
                    histories
                        .entry(file.parent().ok_or("no history directory")?.into())
                        .or_default()
                        .push(
                            file.file_name()
                                .ok_or("unnamed history")?
                                .to_string_lossy()
                                .into_owned(),
                        );
                    "league_history"
                }
                "candidate_final" => {
                    histories
                        .entry(
                            Path::new(path)
                                .parent()
                                .ok_or("no seed directory")?
                                .join("final_history"),
                        )
                        .or_default();
                    "league_candidate"
                }
                "anchor_only" => "league_anchor",
                role => return Err(format!("unknown generation-zero role {role}").into()),
            };
            self.check_file(group, path, Some(sha(row, "checkpoint_sha256")?))?;
        }
        if histories.is_empty() {
            return Err("no representative histories declared".into());
        }
        for (dir, mut expected) in histories {
            let mut found = Vec::new();
            let full = self.root.join(&dir);
            if full.is_dir() {
                for item in fs::read_dir(&full)? {
                    let item = item?;
                    let name = item.file_name().to_string_lossy().into_owned();
                    if item.file_type()?.is_file()
                        && name.starts_with("step_")
                        && name.ends_with(".pt")
                    {
                        found.push(name);
                    }
                }
            }
            expected.sort();
            found.sort();
            let ok = found == expected && expected.len() == 3;
            self.record(
                "history_set",
                &dir.to_string_lossy().replace('\\', "/"),
                if ok { "ok" } else { "history_mismatch" },
                json!({"expected":expected,"actual":found,"required":3}),
            );
        }
        Ok(())
    }
    fn payoffs(&mut self) -> Result<()> {
        let peers =
            self.manifest("data/reports/league_training/generation_000_active_payoff_matrix.json")?;
        for pair in rows(&peers, "pairs")? {
            self.reference("league_payoff", &pair["report"])?;
        }
        Ok(())
    }
    fn smoke(&mut self) -> Result<()> {
        let smoke = self.manifest("data/reports/league_training/uniform_pool_smoke.json")?;
        self.reference(
            "league_smoke",
            &smoke["paired_own_history_baseline"]["checkpoint"],
        )?;
        for run in smoke["smoke_runs"]
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or("missing smoke tests")?
            .values()
        {
            self.reference("league_smoke", &run["checkpoint"])?;
        }
        Ok(())
    }
    fn sampler(&mut self) -> Result<()> {
        let sampler = self.manifest(
            "data/reports/league_training/sampler_screen_20260804/sampler_screen_result.json",
        )?;
        let sources = &sampler["sources"];
        for key in [
            "candidate_evaluation_reports",
            "training_reports",
            "sampler_manifests",
        ] {
            for report in rows(sources, key)? {
                self.reference(key, report)?;
            }
        }
        self.reference("sampler_plan", &sources["night_queue_plan"])?;
        let plan = self.manifest(
            "data/reports/league_training/sampler_screen_20260804/night_queue_plan.json",
        )?;
        for job in rows(&plan["training"], "jobs")? {
            self.check_file("sampler_checkpoint", text(job, "checkpoint")?, None)?;
        }
        Ok(())
    }
    fn rotation(&mut self) -> Result<()> {
        let run = self.manifest("data/reports/rotation_1218/run_manifest.json")?;
        let gate = self.manifest("data/reports/rotation_1218/final_gate.json")?;
        let frozen = &gate["frozen"];
        for (name, key, ext) in [
            ("data/rules", "rules_sha256", "json"),
            ("swb", "swb_sha256", "py"),
            ("tests", "tests_sha256", "py"),
            ("scripts", "scripts_sha256", "py"),
        ] {
            let reference = if run[key].is_null() { frozen } else { &run };
            let want = sha(reference, key)?;
            match tree_digest(&self.root.join(name), ext) {
                Ok(actual) => self.compare("rotation_source", name, want, &actual),
                Err(e) => self.record("rotation_source", name, "unreadable", json!(e.to_string())),
            }
        }
        for (name, key) in [
            ("scripts/card_audit_sampling.py", "sampler_sha256"),
            ("scripts/train_ppo.py", "trainer_sha256"),
            ("data/cards.sqlite3", "database_sha256"),
            (
                "data/reports/rotation_1218/train.json",
                "training_metrics_sha256",
            ),
            (
                "data/reports/rotation_1218/full_pool_sampling_10000.json",
                "sampling_sha256",
            ),
            (
                "data/checkpoints/rotation_1218/new516.pt",
                "checkpoint_sha256",
            ),
        ] {
            match digest(&self.root.join(name)) {
                Ok(actual) => self.compare("rotation_run", name, sha(&run, key)?, &actual),
                Err(e) => self.record("rotation_run", name, "unreadable", json!(e.to_string())),
            }
        }
        let repo = Repository::open(self.root.join("data/cards.sqlite3"))?;
        let coverage = fs::read(self.root.join("data/reports/rule_coverage.json"))?;
        let exclusions = fs::read(
            self.root
                .join("data/audits/training_catalog_exclusions.json"),
        )?;
        let catalog = serde_json::to_value(Catalog::new(&repo, &coverage, Some(&exclusions))?)?;
        for key in ["catalog_sha256", "training_pool_sha256"] {
            self.compare(
                "rotation_catalog",
                key,
                sha(&run, key)?,
                sha(&catalog, key)?,
            );
        }
        Ok(())
    }
    fn resources(&mut self) -> Result<()> {
        // Presence is only a prerequisite. It cannot certify a skipped test.
        for (group, path) in [
            (
                "preserved_sampling",
                "data/reports/card_bug_audit/full_pool_sampling_10000_failed_20260730.json",
            ),
            ("simulator", "data/checkpoints/ppo_evolve_haven_100k.pt"),
            (
                "tactical_history",
                "data/match_history/20260802T081708672593Z-0ca7034d.json",
            ),
        ] {
            self.check_file(group, path, None)?;
        }
        let qr = "tests/fixtures/official_deck_qr_international_forest.png";
        let images = "data/card_images";
        for (group, path, ready) in [
            (
                "simulator",
                images,
                self.root
                    .join(images)
                    .read_dir()
                    .is_ok_and(|mut it| it.next().is_some_and(|item| item.is_ok())),
            ),
            ("qr", qr, self.root.join(qr).is_file()),
        ] {
            self.record(
                group,
                path,
                if ready { "present" } else { "missing" },
                Value::Null,
            );
        }
        Ok(())
    }
    fn report(&self) -> Value {
        let mut totals = BTreeMap::new();
        let mut groups = BTreeMap::new();
        let mut blockers = 0;
        for c in &self.checks {
            *totals.entry(c.status).or_insert(0_u32) += 1;
            if !matches!(c.status, "ok" | "present") {
                blockers += 1;
                *groups.entry(c.group).or_insert(0_u32) += 1;
            }
        }
        json!({
            "schema": 1, "scope":"legacy_migration_inputs", "ready": blockers == 0,
            "blockers": blockers, "by_status":totals, "blocked_by_group": groups,
            "remediation": {
                "missing":"Restore the exact registered assets to their original paths. Verify hashes before use.",
                "hash_mismatch":"Keep the unexpected file separate and locate the registered version.",
                "history_mismatch":"Restore exactly the three representative step files from the generation manifest.",
                "drift":"Compare the archived source with rotation_1218 and audit current sources separately. Preserve old hashes.",
                "unreadable":"Check file access, length and path.",
                "invalid_input":"Review the manifest or input error before rerunning."
            },
            "not_verified":["checkpoint contents or resume", "CUDA runtime and training", "QR decoder", "simulator execution", "full audit gates"],
            "checks": self.checks,
        })
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let mut audit = Audit {
        root: match args.root.canonicalize() {
            Ok(root) if root.is_dir() => root,
            _ => {
                eprintln!("Invalid project directory: {}", args.root.display());
                return ExitCode::from(2);
            }
        },
        checks: Vec::new(),
    };
    for (group, result) in [
        ("generation", audit.generation()),
        ("payoffs", audit.payoffs()),
        ("uniform", audit.smoke()),
        ("sampler", audit.sampler()),
        ("rotation_1.15.9", audit.rotation()),
        ("resources", audit.resources()),
    ] {
        if let Err(e) = result {
            audit.record(group, "", "invalid_input", json!(e.to_string()));
        }
    }
    let report = audit.report();
    println!("{report}");
    if report["ready"] == true {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_hash_preserves_raw_bytes_and_both_path_widths() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("a")).unwrap();
        fs::write(root.path().join("a.json"), b"1").unwrap();
        fs::write(root.path().join("a/x.json"), b"2\r\n").unwrap();
        fs::write(root.path().join("x.py"), b"a").unwrap();
        let rules = b"\0\0\0\x08a/x.json\0\0\0\0\0\0\0\x032\r\n\0\0\0\x06a.json\0\0\0\0\0\0\0\x011";
        let py = b"\0\0\0\0\0\0\0\x04x.py\0\0\0\0\0\0\0\x01a";
        assert_eq!(
            tree_digest(root.path(), "json").unwrap(),
            format!("{:x}", Sha256::digest(rules))
        );
        assert_eq!(
            tree_digest(root.path(), "py").unwrap(),
            format!("{:x}", Sha256::digest(py))
        );
    }
    #[test]
    fn failures_are_independent_and_never_rewrite_assets() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("data")).unwrap();
        let path = "data/model.pt";
        let mut audit = Audit {
            root: root.path().canonicalize().unwrap(),
            checks: Vec::new(),
        };
        let expected = format!("{:x}", Sha256::digest(b"abc"));
        audit.check_file("test", path, Some(&expected)).unwrap();
        fs::write(root.path().join(path), b"abc").unwrap();
        audit.check_file("test", path, Some(&expected)).unwrap();
        audit
            .check_file("test", path, Some(&"0".repeat(64)))
            .unwrap();
        let report = audit.report();
        assert_eq!(report["ready"], false);
        assert_eq!(report["blockers"], 2);
        for key in ["missing", "ok", "hash_mismatch"] {
            assert_eq!(report["by_status"][key], 1);
        }
        assert_eq!(fs::read(root.path().join(path)).unwrap(), b"abc");
    }
    #[test]
    fn invalid_reference_data_is_rejected() {
        for path in [
            "../outside",
            "data/../../x",
            "data/C:/foo",
            "data/..\\foo",
            "/data/model",
        ] {
            assert!(relative(path).is_err());
        }
        assert!(sha(&json!({"sha256":"x"}), "sha256").is_err());
        assert!(rows(&json!({"entries":[]}), "entries").is_err());
    }
}
