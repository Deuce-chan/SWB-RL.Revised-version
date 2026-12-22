//! Release microbenchmarks using the public API shared by the two engine versions.
//! Run from SWB-RL. This example does not create a model, training data or decks.
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};
use swb::{
    Repository,
    opening::battle::{Action, rl::Policy},
    ppo::Pool,
    rng::Random,
};

fn median_ns(count: usize, rounds: usize, mut run: impl FnMut()) -> u128 {
    run();
    let mut values = [0; 7];
    for value in &mut values {
        let start = Instant::now();
        for _ in 0..rounds {
            run();
        }
        *value = start.elapsed().as_nanos() / (count * rounds) as u128;
    }
    values.sort_unstable();
    values[3]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let repo = Repository::open("data/cards.sqlite3")?;
    let pool = Pool::structured(&repo, [1, 2], None, 1200)?;
    let mut frames = Vec::new();
    let mut attacks = Vec::new();
    let mut digest = Sha256::new();
    let mut rng = Random::new(33);
    for seed in 33..289 {
        let mut env = pool.environment(seed)?;
        let mut captured = false;
        while env.game().winner().is_none() {
            let game = env.game();
            let mask = game.checked_mask()?;
            let obs = game.observation(game.active())?;
            let legal = game.legal();
            digest.update(mask);
            for value in obs {
                digest.update(value.to_le_bytes());
            }
            digest.update(serde_json::to_vec(&legal)?);
            if !captured
                && legal
                    .iter()
                    .any(|a| matches!(a, Action::Attack(_, Some(_))))
            {
                attacks.push(env.clone());
                captured = true;
            }
            if env.steps() == 30 {
                frames.push(env.clone());
            }
            let id = game.baseline(&mut rng, Policy::Random, 3)?;
            digest.update((id as u64).to_le_bytes());
            env.step(id)?;
        }
        digest.update([env.game().winner().unwrap() as u8]);
    }
    println!(
        "frames={} attack_boards={} sha256={:x}",
        frames.len(),
        attacks.len(),
        digest.finalize()
    );
    assert!(!frames.is_empty() && !attacks.is_empty());
    let n = frames.len();
    let mask = median_ns(n, 160, || {
        for e in &frames {
            black_box(e.game().checked_mask().unwrap());
        }
    });
    let legal = median_ns(attacks.len(), 160, || {
        for e in &attacks {
            black_box(e.game().legal());
        }
    });
    let obs = median_ns(n, 160, || {
        for e in &frames {
            black_box(e.game().observation(e.game().active()).unwrap());
        }
    });
    let snapshot = median_ns(n, 40, || {
        for e in &frames {
            black_box(e.snapshot());
        }
    });
    let play = median_ns(128, 1, || {
        let mut rng = Random::new(33);
        for seed in 33..161 {
            let mut env = pool.environment(seed).unwrap();
            while env.game().winner().is_none() {
                let id = env.game().baseline(&mut rng, Policy::Random, 3).unwrap();
                env.step(id).unwrap();
            }
            black_box(env.game().winner());
        }
    });
    println!(
        "ns mask={mask} legal_on_attack_board={legal} observation={obs} snapshot={snapshot} game={play}"
    );
    Ok(())
}
