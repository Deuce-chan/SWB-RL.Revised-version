//! Public observations only. The engine event projection deliberately drops
//! hand identities, entity IDs, hidden exits, and fusion material identities.
use crate::{catalog::Catalog, three_opening::opening_prior};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub const BULLET: i64 = 90031310;
pub const TICO: i64 = 10833110;
type Counts = BTreeMap<i64, usize>;
pub type Fact = (String, Option<i64>, usize);
pub type Samples = BTreeMap<String, Vec<(usize, Vec<i64>)>>;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Recipe {
    pub name: String,
    #[serde(alias = "class_id")]
    pub leader: i64,
    #[serde(alias = "card_ids")]
    pub cards: Vec<i64>,
}
fn counts(ids: &[i64]) -> Counts {
    let mut out = Counts::new();
    for &id in ids {
        *out.entry(id).or_default() += 1
    }
    out
}

pub fn load_pool(folder: &Path, catalog: &Catalog<'_>) -> Result<Vec<Recipe>, String> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let file = entry.map_err(|e| e.to_string())?;
        let name = file.file_name();
        if name
            .to_string_lossy()
            .strip_prefix("rotation1219_")
            .and_then(|s| s.strip_suffix(".json"))
            .is_some_and(|n| n.chars().count() == 2)
        {
            paths.push(file.path());
        }
    }
    paths.sort();
    let mut pool = vec![];
    let mut names = BTreeSet::new();
    for path in paths {
        let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let d: Recipe =
            serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        if d.cards.len() != 40
            || counts(&d.cards)
                .iter()
                .any(|(id, n)| *n > 3 || !catalog.exact_ids().contains(id))
        {
            return Err(path.display().to_string());
        }
        if !names.insert(d.name.clone()) {
            return Err("Expected distinct deck recipes".into());
        }
        pool.push(d);
    }
    if pool.is_empty() {
        return Err("Expected distinct deck recipes".into());
    }
    Ok(pool)
}

pub fn public_events(events: &[Value], opponent: i64) -> Vec<Fact> {
    let mut out = Vec::new();
    for e in events {
        if e["player_index"].as_i64() != Some(opponent) {
            continue;
        }
        let k = e["type"].as_str().unwrap_or_default();
        let m = &e["metadata"];
        let amount = e["amount"].as_u64().unwrap_or_default() as usize;
        let id = m["card_id"].as_i64();
        let (kind, card, count) = match k {
            "card_played" => (k, id, 1),
            "card_fused" => (k, m["fusion_card_id"].as_i64(), amount),
            "faith_placed" | "emblem_gained" => (k, m["source_card_id"].as_i64(), amount),
            "card_added_to_hand"
                if m["revealed"] == true
                    || (id == Some(BULLET)
                        && m["token"] == true
                        && m.get("revealed").is_none()) =>
            {
                ("known", id, 1)
            }
            "graveyard_card_returned" if m["to_zone"] == "hand" => ("card_returned_to_hand", id, 1),
            "card_returned_to_deck" | "card_banished" if m["from_zone"] == "hand" => {
                ("hidden_exit", None, 1)
            }
            "card_returned_to_hand"
            | "follower_evolved"
            | "follower_destroyed"
            | "amulet_destroyed" => {
                let source = &m["source"];
                (
                    k,
                    source.get("definition").unwrap_or(source)["card_id"].as_i64(),
                    1,
                )
            }
            "card_discarded" | "hand_card_transformed" | "hand_card_summoned" => {
                ("hidden_exit", None, 1)
            }
            "extra_pp_used" | "extra_pp_refreshed" | "turn_started" | "card_drawn"
            | "emblem_removed" => (k, None, 1),
            _ => continue,
        };
        out.push((kind.to_owned(), card, count));
    }
    out
}

#[derive(Debug, PartialEq)]
pub struct Memory {
    pub leader: i64,
    pub hand_size: usize,
    pub replaced: Option<usize>,
    pub history: Vec<Fact>,
    pub seen: Counts,
    pub known: Counts,
    pub fused: BTreeSet<i64>,
    pub discounts: usize,
}
fn choose(n: usize, r: usize) -> f64 {
    if r > n {
        return 0.0;
    }
    let r = r.min(n - r);
    (1..=r).fold(1.0, |v, i| v * ((n + 1 - i) as f64) / (i as f64))
}
impl Memory {
    pub fn new(leader: i64) -> Self {
        Self {
            leader,
            hand_size: 4,
            replaced: None,
            history: vec![],
            seen: Counts::new(),
            known: Counts::new(),
            fused: BTreeSet::new(),
            discounts: 0,
        }
    }
    pub fn forget(&mut self, n: usize) {
        self.known.retain(|_, v| {
            *v = v.saturating_sub(n);
            *v > 0
        });
        self.discounts = self.discounts.saturating_sub(n);
    }
    pub fn update(&mut self, facts: Vec<Fact>, hand_size: usize) {
        for (kind, card, n) in facts {
            match (kind.as_str(), card) {
                ("card_played", Some(c)) => {
                    if let Some(v) = self.known.get_mut(&c) {
                        *v = v.saturating_sub(1);
                        if *v == 0 {
                            self.known.remove(&c);
                        }
                        if c == BULLET {
                            self.discounts = self.discounts.saturating_sub(1)
                        }
                    }
                    if !self.fused.remove(&c) {
                        *self.seen.entry(c).or_default() += 1;
                    }
                }
                ("card_fused", Some(c)) => {
                    self.forget(n);
                    if self.fused.insert(c) {
                        *self.seen.entry(c).or_default() += 1;
                    }
                    self.known.entry(c).or_insert(1);
                }
                ("hidden_exit", _) => {
                    self.forget(n);
                    self.fused.clear()
                }
                ("known" | "card_returned_to_hand", Some(c)) if c != 0 && n > 0 => {
                    let v = self.known.entry(c).or_default();
                    *v = v.saturating_add(n)
                }
                ("follower_evolved", Some(TICO)) => {
                    self.discounts = self.known.get(&BULLET).copied().unwrap_or(0)
                }
                ("faith_placed", Some(c)) if c != 0 => {
                    self.seen.entry(c).or_insert(1);
                }
                _ => {}
            }
            self.history.push((kind, card, n));
        }
        let total = self
            .known
            .values()
            .copied()
            .fold(0usize, usize::saturating_add);
        if total > hand_size {
            self.forget(total - hand_size)
        }
        self.hand_size = hand_size;
    }
    pub fn estimate(
        &self,
        pool: &[Recipe],
        next_draw: bool,
        samples: Option<&Samples>,
    ) -> Result<Value, String> {
        let recipes: Vec<_> = pool.iter().filter(|d| d.leader == self.leader).collect();
        let universe: BTreeSet<_> = recipes
            .iter()
            .flat_map(|r| r.cards.iter().copied())
            .collect();
        let mut odds = BTreeMap::new();
        let mut remains = vec![];
        let mut biases = BTreeMap::new();
        for d in &recipes {
            let mut cards = counts(&d.cards);
            let mut score = 0.0;
            for (id, n) in &self.seen {
                if !universe.contains(id) {
                    continue;
                }
                let copies = cards.get(id).copied().unwrap_or_default();
                score += ((copies as f64 + 0.25) / 1.5).ln();
                if copies > *n {
                    cards.insert(*id, copies - *n);
                } else {
                    cards.remove(id);
                }
            }
            if let (Some(rows), Some(replaced)) = (samples.filter(|x| !x.is_empty()), self.replaced)
            {
                let (freq, bias) = opening_prior(
                    rows.get(&d.name)
                        .ok_or_else(|| format!("Missing samples for {}", d.name))?,
                    replaced,
                );
                score += 0.5 * (5.0 * freq).ln();
                biases.insert(&d.name, bias);
            }
            if d.name == "other" || odds.insert(&d.name, score).is_some() {
                return Err("Invalid or duplicate recipe name".into());
            }
            remains.push((&d.name, cards));
        }
        let other = "other".to_string();
        odds.insert(&other, (recipes.len().max(1) as f64 / 9.0).ln());
        let peak = odds.values().copied().fold(f64::NEG_INFINITY, f64::max);
        for v in odds.values_mut() {
            *v = (*v - peak).exp()
        }
        let total = odds.values().sum::<f64>();
        for v in odds.values_mut() {
            *v /= total
        }
        let unknown = self
            .hand_size
            .saturating_sub(self.known.values().sum())
            .saturating_add(usize::from(next_draw));
        let mut chances = BTreeMap::new();
        for (name, cards) in remains {
            let n = cards.values().sum::<usize>();
            let draws = n.min(unknown);
            for (id, copies) in cards {
                let mut p = 1.0 - choose(n - copies, draws) / choose(n, draws);
                if let Some(bias) = biases.get(name)
                    && unknown > 0
                    && !self.seen.contains_key(&id)
                {
                    let fresh = draws
                        - 4usize
                            .saturating_sub(self.replaced.unwrap_or_default())
                            .min(draws);
                    let keep = bias.get(&id).copied().unwrap_or_default();
                    let conditional =
                        1.0 - (1.0 - keep) * choose(n - copies, fresh) / choose(n, fresh);
                    p += 0.5 * (conditional - p) / (1 + self.seen.values().sum::<usize>()) as f64;
                }
                *chances.entry(id).or_insert(0.0) += odds[name] * p;
            }
        }
        for id in self.known.keys() {
            chances.insert(*id, 1.0);
        }
        Ok(
            json!({"decks":odds,"hand":chances,"unknown":unknown,"known":self.known,"discounted_bullets":self.discounts,"replaced":self.replaced}),
        )
    }
}

#[derive(Deserialize)]
struct Request {
    leader: i64,
    hand_size: Option<usize>,
    replaced: Option<usize>,
    recipes: Vec<Recipe>,
    facts: Option<Vec<Fact>>,
    events: Option<Vec<Value>>,
    opponent: Option<i64>,
    next_draw: Option<bool>,
    samples: Option<Samples>,
}
/// Supply either sanitized facts or unprojected events, never both.
pub fn predict(input: &Value) -> Result<Value, String> {
    let q: Request = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    if q.replaced.is_some_and(|n| n > 4) || q.hand_size.is_some_and(|n| n > 9) {
        return Err("Invalid hand or replacement size".into());
    }
    let facts = match (q.facts, q.events) {
        (Some(_), Some(_)) => return Err("Supply facts or events".into()),
        (_, Some(events)) => public_events(&events, q.opponent.unwrap_or(1)),
        (facts, _) => facts.unwrap_or_default(),
    };
    let mut m = Memory::new(q.leader);
    m.replaced = q.replaced;
    m.update(facts, q.hand_size.unwrap_or(4));
    m.estimate(&q.recipes, q.next_draw.unwrap_or(false), q.samples.as_ref())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revealed_returns_and_unidentified_exits() {
        let events = [
            json!({"type":"card_added_to_hand","player_index":1,"metadata":{"card_id":BULLET,"token":true,"revealed":false}}),
            json!({"type":"card_added_to_hand","player_index":1,"metadata":{"card_id":42,"revealed":true}}),
            json!({"type":"graveyard_card_returned","player_index":1,"metadata":{"card_id":42,"to_zone":"hand"}}),
            json!({"type":"card_banished","player_index":1,"metadata":{"card_id":55,"from_zone":"board"}}),
            json!({"type":"card_returned_to_deck","player_index":1,"metadata":{"card_id":99,"from_zone":"hand"}}),
        ];
        let facts = public_events(&events, 1);
        assert_eq!(
            facts,
            vec![
                ("known".into(), Some(42), 1),
                ("card_returned_to_hand".into(), Some(42), 1),
                ("hidden_exit".into(), None, 1)
            ]
        );
        let mut memory = Memory::new(3);
        memory.update(facts, 3);
        assert_eq!(memory.known, Counts::from([(42, 1)]));
    }
    #[test]
    fn hidden_variants() {
        let view = |secret: i64| {
            let events = [
                json!({"type":"card_drawn","player_index":1,"metadata":{"card_id":secret}}),
                json!({"type":"card_discarded","player_index":1,"metadata":{"card_id":secret}}),
                json!({"type":"card_fused","player_index":1,"amount":2,"metadata":{"fusion_card_id":10934110,"material_card_ids":[secret,secret]}}),
                json!({"type":"card_added_to_hand","player_index":1,"metadata":{"card_id":secret,"revealed":false,"token":true}}),
                json!({"type":"card_played","player_index":0,"metadata":{"card_id":secret}}),
            ];
            let mut m = Memory::new(3);
            m.update(public_events(&events, 1), 2);
            assert_eq!(m.known, Counts::from([(10934110, 1)]));
            m
        };
        assert_eq!(view(BULLET), view(10931310));
    }
    #[test]
    fn discounts_and_exits() {
        let mut m = Memory::new(3);
        m.update(
            vec![
                ("known".into(), Some(BULLET), 2),
                ("follower_evolved".into(), Some(TICO), 1),
            ],
            3,
        );
        assert_eq!(m.discounts, 2);
        m.update(vec![("hidden_exit".into(), None, 1)], 2);
        let v = m.estimate(&[], true, None).unwrap();
        assert_eq!(v["unknown"], 2);
        assert_eq!(v["discounted_bullets"], 1);
        assert_eq!(v["decks"], json!({"other":1.0}));
    }
    #[test]
    fn hypergeometric() {
        let mut cards = vec![2; 30];
        cards[..3].fill(1);
        let p = predict(
            &json!({"leader":3,"hand_size":2,"recipes":[{"name":"a","leader":3,"cards":cards}]}),
        )
        .unwrap();
        assert!(
            (p["hand"]["1"].as_f64().unwrap() - 0.9 * (1.0 - 27.0 * 26.0 / (30.0 * 29.0))).abs()
                < 1e-12
        );
    }
}
