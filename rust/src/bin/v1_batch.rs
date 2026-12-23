//! Persistent V1 self-play workers. No hidden engine state crosses the pipe.
use clap::Parser;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use swb::{
    Repository,
    opening::battle::rl::{ACTION_SIZE, Environment, OBS_SIZE},
    ppo::Pool,
};

#[derive(Parser)]
struct Args {
    #[arg(long, default_value_t = 32)]
    games: usize,
    #[arg(long, default_value_t = 4)]
    workers: usize,
    #[arg(long, default_value_t = 0)]
    seed: u64,
    /// Distance to the next seed for this lane across a complete update.
    #[arg(long)]
    seed_stride: Option<u64>,
    #[arg(long,num_args=2,default_values_t=[1i64,2])]
    classes: Vec<i64>,
    /// Optional JSON pair of fixed decks; normal structured eligibility checks apply.
    #[arg(long)]
    decks: Option<PathBuf>,
    #[arg(long, default_value_t = 1200)]
    limit: usize,
}
const IDLE: u8 = 254;
const RESET: u8 = 255;
const BYTES: usize = 4 + ACTION_SIZE + 4 * (OBS_SIZE + 99);
struct Lane<'a> {
    env: Environment<'a>,
    seed: u64,
}
impl Lane<'_> {
    fn status(&self) -> u8 {
        if let Some(w) = self.env.game().winner() {
            1 + w as u8
        } else if self.env.truncated() {
            3
        } else {
            0
        }
    }
}
impl<'a> Lane<'a> {
    fn advance(&mut self, cmd: u8, pool: &Pool<'a>, stride: u64) -> Result<(), String> {
        match (self.status(), cmd) {
            (0, action) if usize::from(action) < ACTION_SIZE => {
                self.env.step_v1(cmd as usize)?;
            }
            (1..=3, IDLE) => {}
            (1..=3, RESET) => {
                self.seed = self.seed.checked_add(stride).ok_or("seed overflow")?;
                self.env = pool.environment(self.seed)?;
            }
            _ => return Err(format!("invalid action {cmd} for seed {}", self.seed)),
        }
        Ok(())
    }
    fn emit(
        &self,
        buf: &mut Vec<u8>,
        obs: &[f64],
        vocab: &std::collections::BTreeMap<i64, u16>,
    ) -> Result<(), String> {
        let game = self.env.game();
        let status = self.status();
        let start = buf.len();
        if status != 0 {
            buf.resize(start + BYTES, 0);
            buf[start + 1] = status;
            return Ok(());
        }
        let seat = game.active();
        if obs.len() != OBS_SIZE {
            return Err("V1 shape mismatch".into());
        }
        buf.extend([seat as u8, 0, 0, 0]);
        let mask = game.v1_mask()?;
        buf.extend(mask);
        // Fixed bounds and independent casts allow LLVM to vectorize the conversion.
        let mut values = [[0u8; 4]; OBS_SIZE];
        for (out, x) in values.iter_mut().zip(obs) {
            *out = (*x as f32).to_le_bytes();
        }
        buf.extend_from_slice(values.as_flattened());
        for token in game.v1_identity(vocab) {
            buf.extend_from_slice(&token.to_le_bytes());
        }
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if !(1..=4096).contains(&args.games) || !(1..=128).contains(&args.workers) {
        return Err("invalid batch or worker count".into());
    }
    args.seed
        .checked_add(args.games as u64 - 1)
        .ok_or("seed overflow")?;
    let repo = Repository::open("data/cards.sqlite3")?;
    let mut vocab = std::collections::BTreeMap::new();
    for id in repo.card_ids() {
        vocab.insert(id, 0u16);
    }
    for (index, token) in vocab.values_mut().enumerate() {
        *token = u16::try_from(index + 1)?;
    }
    let vocab = &vocab;
    let decks = args
        .decks
        .map(std::fs::read)
        .transpose()?
        .map(|v| serde_json::from_slice(&v))
        .transpose()?;
    let pool = Pool::structured(&repo, [args.classes[0], args.classes[1]], decks, args.limit)?;
    let pool = &pool;
    let games = args.games;
    let stride = args.seed_stride.unwrap_or(games as u64);
    if stride < games as u64 {
        return Err("seed stride would reuse games".into());
    }
    let workers = args.workers.min(games);
    let seed = args.seed;
    std::thread::scope(|scope| -> Result<(), Box<dyn std::error::Error>> {
        let mut shards = Vec::new();
        for w in 0..workers {
            let start = w * games / workers;
            let end = (w + 1) * games / workers;
            let (send, input) = mpsc::channel::<(Vec<u8>, Vec<u8>)>();
            let (output, recv) = mpsc::channel::<Result<(Vec<u8>, Vec<u8>), String>>();
            shards.push((start..end, send, recv));
            scope.spawn(move || {
                let worker = || -> Result<(), String> {
                    let mut lanes = Vec::new();
                    for i in start..end {
                        let seed = seed + i as u64;
                        lanes.push(Lane {
                            env: pool.environment(seed)?,
                            seed,
                        });
                    }
                    let mut bytes = Vec::with_capacity(BYTES * lanes.len());
                    let mut actions = Vec::with_capacity(lanes.len());
                    let mut tile = swb::opening::battle::rl::ObservationTile::default();
                    loop {
                        bytes.clear();
                        for group in lanes.chunks(4) {
                            let games = std::array::from_fn(|i| {
                                group
                                    .get(i)
                                    .filter(|l| l.status() == 0)
                                    .map(|l| l.env.game())
                            });
                            for (lane, obs) in group.iter().zip(tile.active_rows(games)) {
                                lane.emit(&mut bytes, obs, vocab)?;
                            }
                        }
                        if output.send(Ok((bytes, actions))).is_err() {
                            return Ok(());
                        }
                        let Ok(pair) = input.recv() else {
                            return Ok(());
                        };
                        (bytes, actions) = pair;
                        for (lane, &cmd) in lanes.iter_mut().zip(&actions) {
                            lane.advance(cmd, pool, stride)?;
                        }
                    }
                };
                if let Err(e) = worker() {
                    let _ = output.send(Err(e));
                }
            });
        }
        let mut input = std::io::stdin().lock();
        let mut output = std::io::stdout().lock();
        let mut commands = vec![0; games];
        let mut frame = Vec::with_capacity(games * BYTES);
        let mut buffers = Vec::with_capacity(workers);
        output.write_all(b"SWB2")?;
        loop {
            frame.clear();
            for (_, _, recv) in &shards {
                let (data, actions) = recv.recv()??;
                frame.extend_from_slice(&data);
                buffers.push((data, actions));
            }
            output.write_all(&frame)?;
            output.flush()?;
            if input.read(&mut commands[..1])? == 0 {
                return Ok(());
            }
            input.read_exact(&mut commands[1..])?;
            for ((range, send, _), (bytes, mut actions)) in shards.iter().zip(buffers.drain(..)) {
                actions.clear();
                actions.extend_from_slice(&commands[range.clone()]);
                send.send((bytes, actions))?;
            }
        }
    })
}
