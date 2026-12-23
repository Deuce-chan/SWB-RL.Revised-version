use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
};
use swb::{Repository, opening::battle::Battle, rulebook::RuleBook};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let repo = Repository::open("data/cards.sqlite3")?;
    let rules = RuleBook::load(std::path::Path::new("data/rules"))?;
    let audit = std::env::var_os("SWB_AUDIT_STATE").is_some();
    let mut lanes = HashMap::new();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let batch: Vec<(usize, Value)> = serde_json::from_str(&line?)?;
        let mut frames = vec![];
        for (key, v) in batch {
            if v.is_array() {
                let (seed, classes, decks, first): (u64, [i64; 2], [Vec<i64>; 2], usize) =
                    serde_json::from_value(v)?;
                if first > 1 {
                    return Err("seat".into());
                }
                let game = Battle::with_first(&repo, seed, classes, decks, true, &rules, first)?;
                lanes.insert(key, game);
            } else {
                let id: usize = serde_json::from_value(v)?;
                lanes.get_mut(&key).ok_or("missing lane")?.step(id)?;
            }
            let g = &lanes[&key];
            if audit {
                frames.push(json!([key, g, g.audit_rng_index(),g.mask(),g.observation(g.active())?]));
                continue;
            }
            if let Some(w) = g.winner() {
                frames.push(json!([key, w, null, g.audit_v41()]));
                lanes.remove(&key);
            } else {
                frames.push(json!([
                    key,
                    g.active(),
                    g.checked_mask()?
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &x)| (x != 0).then_some(i))
                        .collect::<Vec<_>>(),
                    g.audit_v41()
                ]))
            }
        }
        writeln!(out, "{}", serde_json::to_string(&frames)?)?;
        out.flush()?;
    }
    Ok(())
}
