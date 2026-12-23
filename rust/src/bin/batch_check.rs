//! Check the SWB2 wire format, lane resets and determinism across worker counts.
use clap::Parser;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::Instant,
};
use swb::opening::battle::rl::{ACTION_SIZE, OBS_SIZE};

#[derive(Parser)]
struct Args {
    #[arg(long, default_value_t = 64)]
    games: usize,
    #[arg(long, default_value_t = 4)]
    rounds: usize,
    #[arg(long,num_args=1..,default_values_t=[1usize,4,8])]
    workers: Vec<usize>,
    #[arg(long)]
    worker: Option<PathBuf>,
}

// State of NumPy default_rng(132) immediately before the first draw.
// Advance once per lane, even for completed games, to preserve the old traces.
struct FixtureRng(u128);
impl FixtureRng {
    fn new() -> Self {
        Self(199853822809337067790806901736474759172)
    }
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(47026247687942121848144207491837523525)
            .wrapping_add(289165547973826019367099196127965288625);
        ((self.0 >> 64) as u64 ^ self.0 as u64).rotate_right((self.0 >> 122) as u32)
    }
}

const ROW: usize = 4 + ACTION_SIZE + 4 * (OBS_SIZE + 99);
fn check(row: &[u8]) -> Result<(), String> {
    if row[1] == 3 {
        return Err("truncated".into());
    }
    if row[1] > 2 || row[0] > 1 || row[2..4] != [0, 0] {
        return Err("invalid header".into());
    }
    let legal = &row[4..4 + ACTION_SIZE];
    if legal.iter().any(|&x| x > 1) || legal.contains(&1) != (row[1] == 0) {
        return Err("invalid mask".into());
    }
    if row[1] != 0 && row[4 + ACTION_SIZE..].iter().any(|&x| x != 0) {
        return Err("nonzero terminal observation".into());
    }
    Ok(())
}

type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;
fn run(args: &Args, workers: usize) -> ResultBox<String> {
    let path = match &args.worker {
        Some(p) => p.clone(),
        None => std::env::current_exe()?
            .with_file_name(format!("v1_batch{}", std::env::consts::EXE_SUFFIX)),
    };
    let mut child = Command::new(path)
        .arg("--games")
        .arg(args.games.to_string())
        .arg("--workers")
        .arg(workers.to_string())
        .args(["--seed", "33", "--classes", "1", "2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| -> ResultBox<_> {
        let mut input = child.stdin.take().unwrap();
        let mut output = child.stdout.take().unwrap();
        let mut magic = [0; 4];
        output.read_exact(&mut magic)?;
        // -Legacy also verifies archived workers with their original 304 features.
        let width = match &magic {
            b"SWB1" => 4 + ACTION_SIZE + 4 * OBS_SIZE,
            b"SWB2" => ROW,
            _ => return Err("bad worker protocol".into()),
        };
        let mut data = vec![0; args.games * width];
        let mut actions = vec![0; args.games];
        let mut rng = FixtureRng::new();
        let mut hash = Sha256::new();
        let mut steps = 0u64;
        output.read_exact(&mut data)?;
        let start = Instant::now();
        for round in 0..args.rounds {
            if round > 0 {
                actions.fill(255);
                input.write_all(&actions)?;
                output.read_exact(&mut data)?;
            }
            loop {
                hash.update(&data);
                let rows = data.chunks_exact(width);
                for (i, row) in rows.clone().enumerate() {
                    check(row).map_err(|e| format!("round {round}, lane {i}: {e}"))?;
                }
                if rows.clone().all(|r| r[1] != 0) {
                    break;
                }
                for (id, row) in actions.iter_mut().zip(rows) {
                    let u = (rng.next() >> 11) as f64 / 9007199254740992.0;
                    *id = if row[1] != 0 {
                        254
                    } else {
                        steps += 1;
                        let mask = &row[4..4 + ACTION_SIZE];
                        let n = mask.iter().map(|&x| x as usize).sum::<usize>();
                        let rank = (u * n as f64) as usize;
                        mask.iter()
                            .enumerate()
                            .filter(|(_, x)| **x == 1)
                            .nth(rank)
                            .ok_or("missing legal action")?
                            .0 as u8
                    };
                }
                input.write_all(&actions)?;
                output.read_exact(&mut data)?;
            }
        }
        Ok((
            steps,
            format!("{:x}", hash.finalize()),
            start.elapsed().as_secs_f64(),
        ))
    })();
    let status = child.wait()?;
    let (steps, digest, seconds) = result?;
    if !status.success() {
        return Err(format!("worker exited with {status}").into());
    }
    let games = args.games * args.rounds;
    println!(
        "{}",
        serde_json::json!({"workers":workers,"games":games,"steps":steps,"sha256":digest,"seconds":seconds,"games_s":games as f64/seconds})
    );
    Ok(digest)
}
fn main() -> ResultBox<()> {
    let args = Args::parse();
    if !(1..=4096).contains(&args.games)
        || args.rounds == 0
        || args.games.checked_mul(args.rounds).is_none()
        || args.workers.iter().any(|w| !(1..=128).contains(w))
    {
        return Err("invalid batch size, rounds or workers".into());
    }
    let mut expected = None;
    for &workers in &args.workers {
        let digest = run(&args, workers)?;
        if expected
            .replace(digest.clone())
            .is_some_and(|d| d != digest)
        {
            return Err("worker count changed observations, mask, seat or winner".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numpy_sequence() {
        let mut rng = FixtureRng::new();
        assert_eq!(
            [rng.next(), rng.next(), rng.next()],
            [
                2630530136600429752,
                14843464820283064329,
                13746219337496006556
            ]
        );
    }
    #[test]
    fn reject_invalid_frames() {
        let mut row = [0; ROW];
        assert!(check(&row).is_err());
        row[4] = 1;
        assert!(check(&row).is_ok());
        row[1] = 1;
        assert!(check(&row).is_err());
        row[4] = 0;
        assert!(check(&row).is_ok());
        row[ROW - 1] = 1;
        assert!(check(&row).is_err());
        row[ROW - 1] = 0;
        row[1] = 3;
        assert!(check(&row).is_err());
    }
}
