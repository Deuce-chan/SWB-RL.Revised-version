//! Opportunity costs use the acting player's own cards and public projections.
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
#[derive(Deserialize)]
struct Card {
    entity_id: u64,
    card_id: i64,
    cost: i64,
    current_cost: i64,
}
#[derive(Deserialize)]
struct Query {
    hand: Vec<Card>,
    hp: f64,
    enemy_hp: f64,
    cap: f64,
    finisher: f64,
    attack: f64,
    expected: f64,
    utility: f64,
    risk: f64,
    #[serde(default)]
    selected: Vec<u64>,
    #[serde(default)]
    options: Vec<String>,
}
fn bit(b: bool) -> f64 {
    u8::from(b) as f64
}
pub fn evaluate(path: &Path, input: &Value) -> Result<Value, String> {
    let q: Query = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let tags = crate::plans::load_traits(path).map_err(|e| e.to_string())?;
    let size = q.hand.len();
    let space = ((9. - size as f64) / 2.).clamp(0., 1.);
    let safe = (1. - q.expected / q.hp.max(1.)).max(0.) * (1. - q.risk);
    let weight = if q.utility >= 90. || size == 0 {
        0.
    } else {
        space * safe * (q.enemy_hp / 7.).min(1.)
    };
    let mut values = vec![];
    let mut costs = vec![];
    for (index, c) in q.hand.iter().enumerate() {
        let [reach, sustain, draw, evo, setup] = tags.get(&c.card_id).copied().unwrap_or_default();
        let partners = q
            .hand
            .iter()
            .enumerate()
            .filter(|(i, h)| *i != index && h.current_cost <= 2)
            .count()
            .min(3);
        let discount = c.cost.saturating_sub(c.current_cost).clamp(0, 5) as f64;
        let v = 0.12
            + 0.13 * discount
            + bit(c.current_cost <= 1) * (0.12 + 0.06 * partners as f64)
            + 0.13 * bit(reach)
            + 0.10 * bit(setup)
            + 0.10 * bit(evo)
            + 0.12 * bit(sustain)
            + 0.08 * bit(draw);
        let now = (reach && q.enemy_hp <= q.finisher + q.attack + 3.)
            || (sustain && q.hp <= q.cap - 4.)
            || (draw && size <= 3);
        values.push(v);
        costs.push(weight * v * if now { 0.2 } else { 1. });
    }
    let by_id = |id: u64| {
        q.hand
            .iter()
            .position(|c| c.entity_id == id)
            .map(|j| values[j])
            .ok_or_else(|| "unknown hand entity".to_string())
    };
    let mut scores = vec![];
    for key in &q.options {
        let amount = if key == "fusion:confirm" {
            -0.25
                * q.selected
                    .iter()
                    .map(|id| by_id(*id))
                    .collect::<Result<Vec<_>, _>>()?
                    .iter()
                    .sum::<f64>()
        } else if let Some(id) = key.strip_prefix("hand:") {
            -by_id(id.parse().map_err(|_| "invalid hand entity")?)? - 0.14 * q.selected.len() as f64
        } else {
            0.
        };
        scores.push(space * amount);
    }
    Ok(
        json!({"values":values,"costs":costs,"fusion":weight*(0.16+0.12*5usize.saturating_sub(size) as f64),"scores":scores}),
    )
}
