//! Eligibility comes from the original audit. It does not imply native effect support.
use crate::{Card, Repository, rng::Random};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
fn digest(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
#[derive(serde::Serialize)]
pub struct Catalog<'a> {
    #[serde(skip)]
    repo: &'a Repository,
    audited_exact_collectible_ids: BTreeSet<i64>,
    exact_collectible_ids: BTreeSet<i64>,
    excluded_collectible_ids: BTreeSet<i64>,
    coverage_report_sha256: String,
    exclusion_policy_sha256: String,
    source_snapshot: Value,
    catalog_sha256: String,
    card_vocabulary_sha256: String,
    training_pool_sha256: String,
}
impl<'a> Catalog<'a> {
    pub fn new(
        repo: &'a Repository,
        coverage: &[u8],
        policy: Option<&[u8]>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let report: Value = serde_json::from_slice(coverage)?;
        let mut audited = BTreeSet::new();
        for (id, v) in report["classifications"]
            .as_object()
            .ok_or("missing classifications")?
        {
            if v["coverage"] == "covered_exact" && v["is_collectible"] == true {
                let id = id.parse::<i64>()?;
                if !repo.get(id).is_some_and(|c| c.is_collectible) {
                    return Err(format!("missing or noncollectible card {id}").into());
                }
                audited.insert(id);
            }
        }
        let mut excluded = BTreeSet::new();
        if let Some(bytes) = policy {
            let data: Value = serde_json::from_slice(bytes)?;
            for entry in data["exclusions"].as_array().ok_or("missing exclusions")? {
                let id = entry["card_id"].as_i64().ok_or("invalid exclusion")?;
                if !audited.contains(&id) || !excluded.insert(id) {
                    return Err(format!("invalid or repeated exclusion {id}").into());
                }
                if !entry["ruling_ids"].as_array().is_some_and(|a| {
                    !a.is_empty() && a.iter().all(|s| s.as_str().is_some_and(|x| !x.is_empty()))
                }) {
                    return Err("missing ruling IDs".into());
                }
            }
        }
        let exact = audited
            .difference(&excluded)
            .copied()
            .collect::<BTreeSet<_>>();
        if exact.is_empty() {
            return Err("empty training pool".into());
        }
        let source = report["generated_from"]["source_snapshot"]
            .as_object()
            .cloned()
            .map(Value::Object)
            .unwrap_or(json!({}));
        if !source["card_count"].is_null() && source["card_count"] != repo.card_ids().count() {
            return Err("invalid card count".into());
        }
        for k in ["card_count", "sha256"] {
            if !source[k].is_null() && !repo.snapshot[k].is_null() && source[k] != repo.snapshot[k]
            {
                return Err(format!("source mismatch for {k}").into());
            }
        }
        let cov = digest(coverage);
        let exc = digest(policy.unwrap_or(b"disabled"));
        let cards = repo
            .all_cards()
            .map(|c| {
                let mut v = json!(c);
                let obj = v.as_object_mut().unwrap();
                for k in ["class_name", "fanfare_effects", "ability_keywords"] {
                    obj.remove(k);
                }
                obj.insert("abilities".to_owned(), json!(c.ability_keywords));
                v
            })
            .collect::<Vec<_>>();
        let mut payload = json!({"source":source,"coverage_sha256":cov,"cards":cards});
        if policy.is_some() {
            payload["audited_exact_collectible_ids"] = json!(audited);
            payload["excluded_collectible_ids"] = json!(excluded);
            payload["exclusion_policy_sha256"] = json!(exc);
        }
        payload.sort_all_objects();
        Ok(Self {
            catalog_sha256: digest(payload.to_string()),
            card_vocabulary_sha256: digest(json!(repo.card_ids().collect::<Vec<_>>()).to_string()),
            training_pool_sha256: digest(json!(exact).to_string()),
            repo,
            audited_exact_collectible_ids: audited,
            exact_collectible_ids: exact,
            excluded_collectible_ids: excluded,
            coverage_report_sha256: cov,
            exclusion_policy_sha256: exc,
            source_snapshot: source,
        })
    }
    pub fn exact_ids(&self) -> &BTreeSet<i64> {
        &self.exact_collectible_ids
    }
    pub fn pool(&self, class: Option<i64>) -> Result<Vec<&'a Card>, String> {
        if class.is_some_and(|i| !(1..=7).contains(&i)) {
            return Err("invalid class".into());
        }
        let mut cards = self
            .exact_collectible_ids
            .iter()
            .map(|id| self.repo.get(*id).unwrap())
            .filter(|c| class.is_none_or(|i| c.class_id == 0 || c.class_id == i))
            .collect::<Vec<_>>();
        cards.sort_by_key(|c| (c.cost, c.card_id));
        Ok(cards)
    }
    pub fn sample(
        &self,
        class: i64,
        rng: &mut Random,
        size: usize,
        copies: usize,
    ) -> Result<Vec<i64>, String> {
        let pool = self.pool(Some(class))?;
        let total = pool
            .len()
            .checked_mul(copies)
            .ok_or("candidate count overflow")?;
        if size == 0 || size > total {
            return Err("invalid deck size or copy limit".into());
        }
        let mut candidates = Vec::new();
        candidates
            .try_reserve_exact(total)
            .map_err(|e| e.to_string())?;
        for c in pool {
            candidates.extend(std::iter::repeat_n(c.card_id, copies))
        }
        Ok(rng.sample(&candidates, size))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusions() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let report = include_bytes!("../../data/reports/rule_coverage.json");
        let cat = Catalog::new(&repo, report, None).unwrap();
        let id = cat.exact_ids().first().unwrap();
        let rule = json!({"card_id":id,"ruling_ids":["example"]});
        for entry in [json!([rule, rule]), json!([{"card_id":id}])] {
            assert!(
                Catalog::new(
                    &repo,
                    report,
                    Some(json!({"exclusions":entry}).to_string().as_bytes())
                )
                .is_err()
            );
        }
        assert!(cat.sample(1, &mut Random::new(0), 40, 0).is_err());
        assert!(cat.pool(Some(8)).is_err());
    }
}
