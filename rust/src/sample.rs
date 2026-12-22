use crate::{Repository, rng::Random, three_opening::OpeningPolicy};
use serde_json::{Value, json};
pub fn sample(repo: &Repository, input: &Value) -> Result<Value, String> {
    let mut deck =
        serde_json::from_value::<Vec<i64>>(input["cards"].clone()).map_err(|e| e.to_string())?;
    if deck.len() != 40 {
        return Err("expected 40 cards".into());
    }
    deck.sort_unstable();
    let mut rng = Random::new(9337);
    let name = input["name"].as_str().ok_or("missing name")?;
    let second = input["second"].as_bool().ok_or("missing second")?;
    let opponent = input["opposing_class"]
        .as_i64()
        .ok_or("missing opposing_class")?;
    let policy = OpeningPolicy {
        weights: serde_json::from_value(input["weights"].clone()).map_err(|e| e.to_string())?,
    };
    let count = input["count"].as_u64().unwrap_or(256);
    let mut samples = vec![];
    for _ in 0..count {
        let draw = rng.sample(&deck, 8);
        let hand = draw[..4]
            .iter()
            .map(|id| repo.get(*id).ok_or("missing card"))
            .collect::<Result<Vec<_>, _>>()?;
        let (_, probs) = policy.options(&hand, second, opponent, name)?;
        let goal = rng.random() * probs.iter().sum::<f64>();
        let mut cumulative = 0.;
        let mask = probs
            .iter()
            .position(|v| {
                cumulative += v;
                cumulative > goal
            })
            .unwrap_or(15);
        let kept = draw[..4]
            .iter()
            .enumerate()
            .filter_map(|(i, id)| (mask & (1 << i) == 0).then_some(*id))
            .collect::<Vec<_>>();
        samples.push((mask.count_ones(), kept))
    }
    Ok(json!(samples))
}
