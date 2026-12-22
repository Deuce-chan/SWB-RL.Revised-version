use clap::Parser;
use serde_json::json;
use std::path::PathBuf;
use swb::{Repository, opening::battle::Battle, rng::Random};

#[derive(Parser)]
/// Exercise the basic follower pool only. Decks are simulator fixtures, not constructed decks.
struct Args {
    #[arg(long, default_value = "data/cards.sqlite3")]
    database: PathBuf,
    #[arg(long, default_value_t = 100)]
    games: u32,
    #[arg(long, default_value_t = 0)]
    seed: u64,
    #[arg(long, value_enum, default_value = "random")]
    mulligan_policy: swb::opening::battle::rl::Policy,
    #[arg(long, default_value_t = 3)]
    curve_keep_cost: u32,
    /// Both sides use public tactical scores after mulligan, with no opponent prior.
    #[arg(long)]
    tactics: bool,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.games == 0 {
        return Err("games must be positive".into());
    }
    let repo = Repository::open(args.database)?;
    let mut wins = [0; 2];
    let mut first = [0; 2];
    let mut decisions = 0u64;
    let mut policy = Random::new(args.seed);
    for n in 0..args.games {
        let classes = [
            1 + policy.randbelow(7) as i64,
            1 + policy.randbelow(7) as i64,
        ];
        let decks = classes.map(|class| {
            let pool = repo.training_pool(Some(class), None);
            pool.iter().cycle().take(40).map(|c| c.card_id).collect()
        });
        let mut game = Battle::new(
            &repo,
            args.seed.wrapping_add(n.into()),
            classes,
            decks,
            true,
        )?;
        first[game.active()] += 1;
        while game.winner().is_none() {
            let id = if args.tactics && !game.mulligan_pending() {
                game.recommend(&json!({"hand":{}}), &json!({}))?["action"]
                    .as_u64()
                    .ok_or("missing recommendation")? as usize
            } else {
                game.baseline(&mut policy, args.mulligan_policy, args.curve_keep_cost)?
            };
            game.step(id)?;
            decisions += 1;
        }
        wins[game.winner().unwrap()] += 1;
    }
    println!(
        "{}",
        json!({"pool":"basic_followers","tactics":args.tactics,"seed":args.seed,"games":args.games,"wins":wins,"first_players":first,"decisions":decisions})
    );
    Ok(())
}
