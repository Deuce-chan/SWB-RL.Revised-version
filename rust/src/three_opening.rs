//! Mulligan policy using only the acting player's cards and public matchup.
use crate::{Card, Repository};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub type Features = BTreeMap<String, f64>;
#[derive(Debug, Clone)]
pub struct OpeningPolicy {
    pub weights: Features,
}

pub fn opening_prior(samples: &[(usize, Vec<i64>)], replaced: usize) -> (f64, BTreeMap<i64, f64>) {
    let mut matching = 0;
    let mut hits = BTreeMap::new();
    for (count, kept) in samples {
        if *count != replaced {
            continue;
        }
        matching += 1;
        for id in kept.iter().copied().collect::<BTreeSet<_>>() {
            *hits.entry(id).or_insert(0.0) += 1.0;
        }
    }
    for n in hits.values_mut() {
        *n /= matching as f64;
    }
    ((matching + 1) as f64 / (samples.len() + 5) as f64, hits)
}

// Keep Python insertion order during scoring, including the first occurrence of each pair.
fn ordered_features(
    hand: &[(i64, i64)],
    mask: usize,
    second: bool,
    opponent: i64,
    name: &str,
) -> Vec<(String, f64)> {
    let mut kept: Vec<_> = hand
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, c)| (mask & (1 << i) == 0).then_some(c))
        .collect();
    kept.sort_unstable();
    let ids: Vec<_> = kept.iter().map(|c| c.0).collect();
    let unique: BTreeSet<_> = ids.iter().copied().collect();
    let mut costs: Vec<_> = kept.iter().map(|c| c.1).collect();
    costs.sort_unstable();
    let mut row = Vec::new();
    let seat = u8::from(second);
    for id in &unique {
        row.push((format!("keep:{id}"), 1.0));
        row.push((format!("match:{opponent}:{seat}:{id}"), 1.0));
    }
    let mut pairs = BTreeSet::new();
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            if pairs.insert((a, b)) {
                row.push((format!("pair:{a}:{b}"), 1.0));
            }
        }
    }
    let counts = [1, 2, 3].map(|n| costs.iter().filter(|&&x| x == n).count());
    let curve = counts.iter().filter(|&&x| x > 0).count();
    row.push(("duplicates".into(), (ids.len() - unique.len()) as f64));
    row.push(("curve".into(), curve as f64));
    row.push(("sequence".into(), f64::from(u8::from(curve == 3))));
    let epp = if !second {
        0
    } else if counts[0] >= 2 {
        1
    } else if counts[1] >= 2 {
        counts[2]
    } else {
        0
    };
    row.push(("epp".into(), epp as f64));
    row.push((
        "expensive".into(),
        costs.iter().filter(|&&c| c > 3).count() as f64,
    ));
    let tuple = match costs.as_slice() {
        [c] => format!("({c},)"),
        _ => format!(
            "({})",
            costs
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    row.push((format!("plan:{name}:{opponent}:{seat}:{tuple}"), 1.0));
    if second
        && opponent == 3
        && unique.contains(&11002110)
        && (unique.contains(&10042310) || unique.contains(&10844120))
    {
        row.push(("dragon_ramp_with_dunames".into(), 1.0));
    }
    row
}

fn identity(c: &&Card) -> (i64, i64) {
    (c.card_id, c.cost)
}
pub fn opening_features(
    hand: &[&Card],
    mask: usize,
    second: bool,
    opposing_class: i64,
    own_name: &str,
) -> Features {
    ordered_features(
        &hand.iter().map(identity).collect::<Vec<_>>(),
        mask,
        second,
        opposing_class,
        own_name,
    )
    .into_iter()
    .collect()
}
impl OpeningPolicy {
    pub fn options(
        &self,
        hand: &[&Card],
        second: bool,
        opposing_class: i64,
        own_name: &str,
    ) -> Result<(Vec<Features>, Vec<f64>), String> {
        self.score(
            &hand.iter().map(identity).collect::<Vec<_>>(),
            second,
            opposing_class,
            own_name,
        )
    }
    fn score(
        &self,
        hand: &[(i64, i64)],
        second: bool,
        opponent: i64,
        name: &str,
    ) -> Result<(Vec<Features>, Vec<f64>), String> {
        if hand.len() != 4 {
            return Err("Expected an official four-card opening".into());
        }
        let mut rows = Vec::with_capacity(16);
        let mut scores = Vec::with_capacity(16);
        for mask in 0..16 {
            let row = ordered_features(hand, mask, second, opponent, name);
            let score: f64 = row
                .iter()
                .map(|(k, v)| self.weights.get(k).copied().unwrap_or_default() * v)
                .sum();
            if !score.is_finite() {
                return Err("non-finite opening score".into());
            }
            rows.push(row.into_iter().collect());
            scores.push(score);
        }
        let peak = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for score in &mut scores {
            *score = (*score - peak).exp()
        }
        let total: f64 = scores.iter().sum();
        for score in &mut scores {
            *score /= total;
        }
        Ok((rows, scores))
    }
    pub fn update(
        &mut self,
        features: &[Features],
        probs: &[f64],
        chosen: usize,
        reward: f64,
        rate: f64,
    ) -> Result<(), String> {
        if features.len() != 16
            || probs.len() != 16
            || chosen >= 16
            || !(reward * rate).is_finite()
            || probs.iter().any(|p| !(0.0..=1.0).contains(p))
        {
            return Err("invalid policy update".into());
        }
        for (i, row) in features.iter().enumerate() {
            let factor = rate * reward * (f64::from(u8::from(i == chosen)) - probs[i]);
            for (key, value) in row {
                if *value != 0.0 {
                    *self.weights.entry(key.clone()).or_default() += factor * value;
                }
            }
        }
        Ok(())
    }
}
const DEFAULT: &str = include_str!("../../data/three/opening.json");
pub fn evaluate(repo: &Repository, input: &Value) -> Result<Value, String> {
    let hand = input["hand"]
        .as_array()
        .ok_or("missing hand")?
        .iter()
        .map(|id| {
            repo.get(id.as_i64().ok_or("invalid card ID")?)
                .ok_or("unknown card")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let weights = match input.get("weights") {
        Some(w) => serde_json::from_value(w.clone()),
        None => serde_json::from_str(DEFAULT),
    }
    .map_err(|e| e.to_string())?;
    let mut policy = OpeningPolicy { weights };
    let (features, probs) = policy.options(
        &hand,
        input["second"].as_bool().ok_or("missing second")?,
        input["opposing_class"]
            .as_i64()
            .ok_or("missing opposing_class")?,
        input["own_name"].as_str().ok_or("missing own_name")?,
    )?;
    if let Some(u) = input.get("update") {
        let chosen = u["chosen"].as_u64().ok_or("invalid chosen")?;
        let reward = u["reward"].as_f64().ok_or("invalid reward")?;
        let rate = match u.get("rate") {
            None => 0.01,
            Some(v) => v.as_f64().ok_or("invalid rate")?,
        };
        policy.update(
            &features,
            &probs,
            usize::try_from(chosen).map_err(|e| e.to_string())?,
            reward,
            rate,
        )?;
    }
    Ok(json!({"features":features,"probs":probs,"weights":policy.weights}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> OpeningPolicy {
        OpeningPolicy {
            weights: serde_json::from_str(DEFAULT).unwrap(),
        }
    }
    #[test]
    fn samples_count_each_kept_id_once() {
        let samples = [(3, vec![1]), (3, vec![1]), (2, vec![2, 2])];
        assert_eq!(
            opening_prior(&samples, 3),
            (3. / 8., BTreeMap::from([(1, 1.)]))
        );
        assert_eq!(opening_prior(&samples, 4), (1. / 8., BTreeMap::new()));
        assert_eq!(opening_prior(&samples, 2).1[&2], 1.);
    }
    #[test]
    fn matchup_keep() {
        let p = policy();
        for cards in [
            [(10934110, 7), (10931310, 1), (3, 6), (4, 9)],
            [(10042310, 3), (11002110, 3), (3, 9), (4, 9)],
            [(10844120, 3), (11002110, 3), (3, 9), (4, 9)],
        ] {
            let (_, probs) = p.score(&cards, true, 3, "test").unwrap();
            assert!((probs.iter().sum::<f64>() - 1.).abs() < 1e-12);
            assert!(probs.iter().all(|v| *v <= probs[12]));
            for (seat, opp) in [(false, 3), (true, 1)] {
                assert!(
                    !p.score(&cards, seat, opp, "test").unwrap().0[12]
                        .contains_key("dragon_ramp_with_dunames")
                );
            }
        }
    }
    #[test]
    fn learning_curve() {
        let mut p = policy();
        let hand = [(1, 2), (2, 2), (3, 3), (4, 8)];
        let (f, probs) = p.score(&hand, true, 3, "test").unwrap();
        assert_eq!(f[8]["epp"], 1.);
        assert_eq!(f[14]["plan:test:3:1:(2,)"], 1.);
        assert_eq!(f[15]["plan:test:3:1:()"], 1.);
        assert_eq!(p.score(&hand, false, 3, "test").unwrap().0[8]["epp"], 0.);
        p.update(&f, &probs, 8, 1., 0.01).unwrap();
        assert!(p.score(&hand, true, 3, "test").unwrap().1[8] > probs[8]);
        assert!(p.score(&hand[..3], true, 3, "test").is_err());
    }
}
