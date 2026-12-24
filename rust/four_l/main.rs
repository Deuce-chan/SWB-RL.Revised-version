mod checkpoint;
use rayon::prelude::*;
use serde_json::json;
use std::{
    collections::HashMap,
    env,
    ffi::{CString, c_void},
    fs,
    path::PathBuf,
    sync::Arc,
    time::Instant,
};
use swb::{
    Repository,
    opening::battle::{Battle, OpeningOptions, SearchInput},
    rulebook::RuleBook,
};
#[link(name = "gpu41")]
unsafe extern "C" {
    fn create41(path: *const i8, w: i32, n: i32, train: i32) -> *mut c_void;
    fn reset41(r: *mut c_void, batch: i32, train: i32);
    fn identity41() -> *const u8;
    fn prepare41(r: *mut c_void);
    fn submit41(
        r: *mut c_void,
        slot: i32,
        n: i32,
        x: *const f32,
        m: *const u8,
        k: *const i64,
        u: *const f32,
        hints: *const f32,
        sample: i32,
    );
    fn receive41(r: *mut c_void, slot: i32, a: *mut i64);
    fn replays41(r: *mut c_void) -> i64;
    fn save_checked41(r: *mut c_void, path: *const i8, next: i64, contract: *const u8);
    fn restore_checked41(r: *mut c_void, path: *const i8, contract: *const u8, legacy: i32) -> i64;
    fn update41(r: *mut c_void, n: i32, w: *const i32, d: *mut f64) -> i32;
    fn sync41();
    fn python41() -> i32;
    fn drop41(r: *mut c_void);
}
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/four_l/native/tables.rs"
));
struct Model(*mut c_void);
impl Drop for Model {
    fn drop(&mut self) {
        unsafe { drop41(self.0) }
    }
}
fn draw(seed: u64, step: usize) -> f32 {
    let mut x = seed.wrapping_add((step as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15));
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    (((x ^ (x >> 31)) >> 41) as f32 + 0.5) / 8388608.
}
struct ActiveLane {
    index: usize,
    turn: Option<u32>,
    tail: Vec<(u64, usize)>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start_up = Instant::now();
    let args = env::args().collect::<Vec<_>>();
    let reply_limit = env::var("SWB_FOUR_L_REPLY_LIMIT")
        .unwrap_or_else(|_| "30".into())
        .parse::<usize>()?;
    if !matches!(reply_limit, 10 | 30) {
        return Err("SWB_FOUR_L_REPLY_LIMIT must be 10 or 30".into());
    }
    let dir = PathBuf::from(&args[1]);
    let n = args[2].parse::<usize>()?;
    let threads = match env::var("SWB_FOUR_L_THREADS") {
        Ok(value) => value.parse::<usize>()?,
        Err(env::VarError::NotPresent) => std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8),
        Err(e) => return Err(e.into()),
    };
    if !(1..=128).contains(&threads) {
        return Err("SWB_FOUR_L_THREADS must be 1..=128".into());
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.min(n.max(1)))
        .stack_size(8 * 1024 * 1024)
        .build()?;
    println!("cpu_workers={}", pool.current_num_threads());
    let extended = matches!(
        args[3].as_str(),
        "extended" | "extended-learn" | "extended-sample"
    );
    if !extended {
        return Err("Choose extended, extended-sample or extended-learn".into());
    }
    let width: usize = if extended { 17047 } else { 292 };
    let fast = extended || matches!(args[3].as_str(), "sample" | "graph" | "learn");
    assert!(n > 0 && n <= if fast { 1024 } else { 81 });
    let audit = args[3] == "audit";
    let vocab: HashMap<i64, u32> = VOCAB.iter().copied().collect();
    let dll_hash = unsafe { std::slice::from_raw_parts(identity41(), 32) };
    let text: String = dll_hash.iter().map(|x| format!("{x:02x}")).collect();
    if text != IMAGE_HASH {
        return Err("Wrong GPU library for compiled Four L".into());
    }
    let legacy = args.get(5).is_some_and(|v| v == "--import-legacy");
    if args.len() > 6 || (args.len() == 6 && !legacy) || (legacy && args[3] != "extended-learn") {
        return Err("Usage: output games mode [checkpoint [--import-legacy]]".into());
    }
    fs::create_dir_all(&dir)?;
    if legacy
        && (dir.canonicalize()?
            == std::path::Path::new(&args[4])
                .canonicalize()?
                .parent()
                .ok_or("Invalid resume path")?
            || fs::read_dir(&dir)?
                .any(|file| !file.is_ok_and(|entry| entry.file_name() == "run.log")))
    {
        return Err("Legacy import requires a new output directory".into());
    }
    let contract = if args[3] == "extended-learn" {
        checkpoint::identity(std::path::Path::new("."), width, reply_limit)?
    } else {
        [0; 32]
    };
    let repo = Repository::open("data/cards.sqlite3")?;
    let rules = RuleBook::load(std::path::Path::new("data/rules"))?;
    let progs = Arc::new(rules.compile(&repo));
    let model_path = env::current_exe()?.with_file_name("four_l.bin");
    let model = CString::new(model_path.to_str().ok_or("model path encoding")?)?;
    let data_ms = start_up.elapsed().as_secs_f64() * 1000.;
    let load = Instant::now();
    // Each warm-up game needs two recurrent states, even for a one-game run.
    let warmup_games = 9;
    let runner = Model(unsafe { create41(model.as_ptr(), width as i32, warmup_games as i32, 0) });
    let r = runner.0;
    println!(
        "Four L native FP32 data_ms={:.3} load_ms={:.3} model_loads=1",
        data_ms,
        load.elapsed().as_secs_f64() * 1000.
    );
    let runs = if fast {
        unsafe { prepare41(r) };
        vec![
            (false, 0, warmup_games),
            (args[3] == "learn" || args[3] == "extended-learn", 0, n),
        ]
    } else {
        vec![
            (false, 0, n.min(9)),
            (false, 0, n),
            (false, 81, n),
            (true, 0, n),
            (true, 81, n),
        ]
    };
    for (run, (train, start, batch)) in runs.into_iter().enumerate() {
        let warm = run == 0;
        let mut start = start;
        if !warm {
            let reset = Instant::now();
            unsafe { reset41(r, batch as i32, i32::from(train)) };
            if let Some(path) = args.get(4) {
                let path = CString::new(path.as_str())?;
                let next = unsafe {
                    restore_checked41(r, path.as_ptr(), contract.as_ptr(), i32::from(legacy))
                };
                if train {
                    start = usize::try_from(next)?;
                }
                println!("checkpoint_loaded next={next}");
            }
            println!("reset_ms={:.3}", reset.elapsed().as_secs_f64() * 1000.);
        }
        assert_eq!(unsafe { python41() }, 0);
        let mut wins = vec![-1_i32; batch];
        let mut moves = vec![vec![]; batch];
        let mut blocked = vec![[false; 2]; batch];
        let mut first = vec![];
        let mut history = vec![vec![]; batch];
        let mut seats = Vec::with_capacity(batch);
        let mut rows: Vec<f32> = Vec::with_capacity(batch * width);
        let mut public = vec![swb::opening::battle::PublicLog::default(); batch];
        let mut searched = 0;
        let (mut candidates, mut replies, mut changed) = (0, 0, 0);
        let mut active: Vec<_> = (0..batch)
            .map(|index| ActiveLane {
                index,
                turn: None,
                tail: Vec::new(),
            })
            .collect();
        let mut pending = vec![None; batch];
        let mut masks = Vec::with_capacity(batch);
        let mut actions = vec![0_i64; batch];
        let begin = Instant::now();
        let mut games = Vec::new();
        for i in start..start + batch {
            let a = &DECKS[i % 9];
            let b = &DECKS[i / 9 % 9];
            games.push(Battle::with_seat(
                &repo,
                410000000 + i as u64,
                [a.0, b.0],
                [a.1.to_vec(), b.1.to_vec()],
                OpeningOptions {
                    mulligan: true,
                    first: Some(i / 81 % 2),
                },
                &rules,
                progs.clone(),
            )?);
        }
        let mut step = 0;
        loop {
            seats.clear();
            rows.clear();
            masks.clear();
            // Keep each game's plan and RNG private. Pack only live observations
            // into disjoint rows, then submit them to CUDA in original lane order.
            active.retain(|lane| wins[lane.index] == -1);
            rows.resize(width * active.len(), 0.);
            let features: Vec<Result<_, String>> = pool.install(|| {
                active
                    .par_iter_mut()
                    .zip(rows.par_chunks_exact_mut(width))
                    .map(|(lane, row)| {
                        let k = lane.index;
                        let g = &games[k];
                        let side = g.active();
                        if extended {
                            let z = start + k;
                            g.extended(
                                &vocab,
                                &DECKS[if side == 0 { z % 9 } else { z / 9 % 9 }].1,
                                row,
                            );
                        } else {
                            g.solo_row(&vocab, row.try_into().unwrap());
                        }
                        public[k].encode(g, &vocab, row);
                        let mut mask = g.solo_mask(blocked[k][side])?;
                        g.commit_l(pending[k], &mut mask);
                        let (mut searched, mut candidates, mut replies, mut changed) =
                            (0usize, 0usize, 0usize, 0usize);
                        let mut hint = [0f32; 1034];
                        let z = start + k;
                        let prior = g.guide_l(
                            &public[k],
                            &DECKS,
                            if side == 0 { z % 9 } else { z / 9 % 9 },
                            &mask,
                            &mut hint,
                        )?;
                        let menu = g.menus_l(&mask, &mut hint);
                        if let Some(turn) = g.decision_turn() {
                            let finish = g.face_finish();
                            if finish.is_some() {
                                searched += 1;
                            } else if lane.turn != Some(turn) {
                                lane.turn = Some(turn);
                                lane.tail.clear();
                                let input = SearchInput {
                                    log: &public[k],
                                    own: if side == 0 { z % 9 } else { z / 9 % 9 },
                                    pool: &DECKS,
                                    mask: &mask,
                                    prior,
                                };
                                let (pick, c, r) =
                                    g.plan_l(input, reply_limit, &hint, &mut lane.tail);
                                candidates += c;
                                replies += r;
                                changed += usize::from(pick != prior);
                                if c >= 2 {
                                    hint[26 + pick * 9] += 2.4;
                                }
                            } else if !lane.tail.is_empty() {
                                let key = g.line_key();
                                if let Some(&(_, pick)) = lane
                                    .tail
                                    .iter()
                                    .find(|&&(sig, a)| key == sig && mask[a] != 0)
                                {
                                    hint[26 + pick * 9] += 2.4;
                                }
                            }
                            let top = (0..112)
                                .filter(|&a| mask[a] != 0)
                                .map(|a| hint[26 + 9 * a])
                                .fold(f32::NEG_INFINITY, f32::max);
                            for (a, &legal) in mask.iter().enumerate() {
                                let o = 26 + 9 * a;
                                if legal != 0 {
                                    hint[o] = (hint[o] - top).clamp(-5., 0.);
                                }
                            }
                            if let Some(hit) = finish {
                                hint[26 + 9 * hit] += 20.;
                            }
                        }

                        Ok((mask, hint, menu, (searched, candidates, replies, changed)))
                    })
                    .collect()
            });
            let mut menus = Vec::with_capacity(active.len());
            let mut hints = Vec::with_capacity(active.len());
            for (lane, item) in active.iter().zip(features) {
                let k = lane.index;
                let side = games[k].active();
                let (mask, hint, menu, (f, c, r, changed_head)) = item?;
                searched += f;
                candidates += c;
                replies += r;
                changed += changed_head;
                if step == 0 || (audit && !train) {
                    let offset = seats.len() * width;
                    let row = &rows[offset..offset + width];
                    if step == 0 {
                        first.push(row.to_vec());
                    }
                    if audit && !train {
                        history[k].push(json!([side, row, &mask[..]]));
                    }
                }
                seats.push((2 * k + side) as i64);
                menus.push(menu);
                hints.push(hint);
                masks.push(mask);
            }
            if seats.is_empty() {
                break;
            }
            if step >= 1200 {
                return Err(format!("truncated {:?}", wins).into());
            }
            let chunk = if fast { 64 } else { batch };
            let chunks = seats.len().div_ceil(chunk);
            let launch = |t: usize| {
                let lo = t * chunk;
                let hi = (lo + chunk).min(seats.len());
                let us: Vec<_> = seats[lo..hi]
                    .iter()
                    .map(|&seat| draw(410000000 + start as u64 + seat as u64 / 2, step))
                    .collect();
                unsafe {
                    submit41(
                        r,
                        (t % 2) as i32,
                        (hi - lo) as i32,
                        rows[lo * width..].as_ptr().cast(),
                        masks[lo..].as_ptr().cast(),
                        seats[lo..].as_ptr(),
                        us.as_ptr(),
                        hints[lo..].as_ptr().cast(),
                        i32::from(train || args[3] == "sample" || args[3] == "extended-sample"),
                    )
                };
            };
            launch(0);
            for t in 0..chunks {
                let lo = t * chunk;
                let hi = (lo + chunk).min(seats.len());
                if fast {
                    if t + 1 < chunks {
                        launch(t + 1);
                    }
                    unsafe { receive41(r, (t % 2) as i32, actions[lo..].as_mut_ptr()) };
                }
                for j in lo..hi {
                    let seat = seats[j];
                    let k = seat as usize / 2;
                    let a = actions[j] as usize;
                    pending[k] = menus[j][a];
                    assert_eq!(masks[j][a], 1);
                    let g = &mut games[k];
                    blocked[k][g.active()] = g.solo_cancel(a);
                    moves[k].push(a);
                    public[k].advance(g, a).map_err(|e| {
                        format!("seed {}, action {}: {}", 410000000 + start + k, a, e)
                    })?;
                    if let Some(w) = g.winner() {
                        wins[k] = w as i32;
                    }
                }
            }
            if warm && step == 0 {
                println!(
                    "main_to_first_ms={:.3}",
                    start_up.elapsed().as_secs_f64() * 1000.
                );
            }
            step += 1;
        }
        unsafe { sync41() };
        let roll = begin.elapsed().as_secs_f64();
        let mut delta = 0.;
        let steps = if train {
            unsafe { update41(r, batch as i32, wins.as_ptr(), &mut delta) }
        } else {
            0
        };
        if fast {
            println!("cuda_graph_replays={}", unsafe { replays41(r) });
        }
        if extended {
            println!(
                "extended attack_hints={searched} candidates={candidates} replies={replies} changes={changed}"
            );
        }
        let total = begin.elapsed().as_secs_f64();
        assert_eq!(unsafe { python41() }, 0);
        let count: usize = moves.iter().map(Vec::len).sum();
        println!(
            "Rust python_loaded=0 train={train} offset={start} n={batch} actions={count} rollout={roll:.3} total={total:.3} steps={steps} delta={delta:.6}"
        );
        if !warm {
            if train {
                let dest = dir.join(format!("checkpoint_{}.pt", start + batch));
                if dest.exists() {
                    return Err("Checkpoint already exists".into());
                }
                let tmp = dest.with_extension(format!("{}.partial", std::process::id()));
                if tmp.exists() {
                    return Err("Checkpoint partial already exists".into());
                }
                let file = CString::new(tmp.to_str().ok_or("path")?)?;
                unsafe {
                    save_checked41(r, file.as_ptr(), (start + batch) as i64, contract.as_ptr())
                };
                // Do not replace a concurrently published result.
                fs::hard_link(&tmp, dest)?;
                fs::remove_file(tmp)?;
            }
            let mode = if train { "train" } else { "eval" };
            let data = json!({"start":start,"train":train,"wins":wins,"moves":moves,"steps":steps,"roll":roll,"total":total,"delta":delta,"first":first,"history":history,
                "deterministic_version":1,"imported_legacy":legacy,"cpu_workers":pool.current_num_threads(),"reply_limit":reply_limit});
            fs::write(
                dir.join(format!("rust_{mode}_{start}.json")),
                serde_json::to_vec(&data)?,
            )?;
        }
        if audit && start == 81 {
            break;
        }
    }
    Ok(())
}
