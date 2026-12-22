//! Structural inventory only. No card behavior is inferred from JSON or test names.
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default, Serialize)]
struct Counts {
    total: usize,
    native_match_enabled: usize,
    inventory_only: usize,
}
impl Counts {
    fn add(&mut self, enabled: bool) {
        self.total += 1;
        if enabled {
            self.native_match_enabled += 1
        } else {
            self.inventory_only += 1
        }
    }
}
type Distribution = BTreeMap<String, BTreeMap<String, Counts>>;
#[derive(Default, Serialize)]
struct Summary {
    entries: Counts,
    sections: BTreeMap<String, Counts>,
    features: Distribution,
    source_cards: BTreeSet<i64>,
    referenced_cards: BTreeSet<i64>,
}
#[derive(Default, Serialize)]
struct Features {
    occurrences: BTreeMap<String, BTreeMap<String, usize>>,
    referenced_cards: BTreeSet<i64>,
}
impl Features {
    fn add(&mut self, category: &str, name: &str) {
        *self
            .occurrences
            .entry(category.into())
            .or_default()
            .entry(name.into())
            .or_default() += 1;
    }
    fn visit(&mut self, v: &Value, field: &str, depth: usize, root: bool) -> Result<(), String> {
        if let Some(items) = v.as_array() {
            for item in items {
                self.visit(item, field, depth, false)?
            }
            return Ok(());
        }
        let Some(obj) = v.as_object() else {
            return Ok(());
        };
        let is_effect = matches!(
            field,
            "operations" | "then" | "else" | "on_expire" | "last_words" | "on_gain" | "buckets"
        );
        if is_effect {
            let kind = v["kind"].as_str().ok_or("missing effect kind")?;
            self.add(
                if depth == 0 {
                    "top_effects"
                } else {
                    "nested_effects"
                },
                kind,
            );
            self.add("effects", kind);
            let target = match obj.get("target") {
                Some(t) => t.as_str().ok_or("invalid target")?,
                None if matches!(
                    kind,
                    "consume_evidence"
                        | "add_earth_sigils"
                        | "earth_rite"
                        | "consume_faith"
                        | "grant_faith_ability"
                        | "grant_faith_mode_selection_bonus"
                        | "buff_deck_cards"
                        | "necromancy"
                        | "reanimate"
                        | "conditional"
                        | "choose_one"
                        | "optional"
                        | "repeat"
                        | "random_choice"
                        | "random_distribute"
                ) =>
                {
                    self.add("implicit_targets", "own_leader");
                    "own_leader"
                }
                None => return Err(format!("missing target on {kind}")),
            };
            self.add("targets", target);
        }
        if let Some(t) = v["trigger"].as_str() {
            self.add("triggers", t)
        }
        if field == "listeners"
            && let Some(t) = v["event"].as_str()
        {
            self.add("listener_events", t)
        }
        if let Some(t) = v["type"].as_str() {
            self.add(
                match field {
                    "conditions" => "conditions",
                    "play_modes" => "play_modes",
                    _ => "expressions",
                },
                t,
            );
        }
        for (key, x) in obj {
            if !root
                && matches!(
                    key.as_str(),
                    "card_id"
                        | "card_ids"
                        | "source_card_id"
                        | "card_id_filter"
                        | "target_card_id_filter"
                        | "exclude_card_ids"
                        | "deck_card_id_filter"
                )
            {
                self.referenced_cards.extend(x.as_i64());
                if let Some(ids) = x.as_array() {
                    self.referenced_cards
                        .extend(ids.iter().filter_map(Value::as_i64))
                }
            }
            self.visit(x, key, depth + usize::from(is_effect), false)?;
        }
        Ok(())
    }
}
impl Summary {
    fn record(&mut self, id: i64, section: &str, features: &Features, enabled: bool) {
        self.source_cards.insert(id);
        self.entries.add(enabled);
        self.sections
            .entry(section.into())
            .or_default()
            .add(enabled);
        self.referenced_cards.extend(&features.referenced_cards);
        for (category, names) in &features.occurrences {
            let counts = self.features.entry(category.clone()).or_default();
            for (name, n) in names {
                let bucket = counts.entry(name.clone()).or_default();
                for _ in 0..*n {
                    bucket.add(enabled)
                }
            }
        }
    }
}

pub fn audit(dir: &Path, supported: &BTreeSet<i64>) -> Result<Value, String> {
    let mut files = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .map(|r| r.map(|e| e.path()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    files.sort();
    let mut all = Summary::default();
    let mut rules = Summary::default();
    let mut auxiliary = Summary::default();
    let mut by_file = BTreeMap::new();
    let mut keys = BTreeMap::new();
    let mut entries = Vec::new();
    for path in files
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
    {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
        let mut doc: Value = serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}"))?;
        let bare = doc.is_array();
        if bare {
            doc = json!({"rules":doc})
        }
        let mut file = Summary::default();
        for (section, group) in doc
            .as_object()
            .ok_or_else(|| format!("{name}: expected object or array"))?
        {
            if matches!(section.as_str(), "description" | "_note") {
                continue;
            }
            for (index, row) in group
                .as_array()
                .ok_or_else(|| format!("{name}: invalid {section}"))?
                .iter()
                .enumerate()
            {
                let source = if bare {
                    format!("{name}#/{index}")
                } else {
                    format!("{name}#/{section}/{index}")
                };
                let id = row["card_id"]
                    .as_i64()
                    .or_else(|| row["source_card_id"].as_i64())
                    .ok_or_else(|| format!("{source}: missing card ID"))?;
                let enabled = supported.contains(&id);
                let mut features = Features::default();
                features
                    .visit(row, section, 0, true)
                    .map_err(|e| format!("{source}: {e}"))?;
                if section == "rules" {
                    let trigger = row["trigger"]
                        .as_str()
                        .ok_or_else(|| format!("{source}: missing trigger"))?;
                    let key = format!("{id}:{trigger}");
                    if let Some(first) = keys.insert(key.clone(), source.clone()) {
                        return Err(format!("{source}: duplicate {key} from {first}"));
                    }
                    rules.record(id, section, &features, enabled);
                } else {
                    auxiliary.record(id, section, &features, enabled)
                }
                all.record(id, section, &features, enabled);
                file.record(id, section, &features, enabled);
                entries.push(json!({"source":source,"section":section,"card_id":id,"trigger":row["trigger"],"native_match_enabled":enabled,"features":features}));
            }
        }
        by_file.insert(name, file);
    }
    if by_file.is_empty() {
        return Err("no JSON rule files".into());
    }
    Ok(json!({
        "coverage_basis":"Counts are source occurrences grouped by the supplied native match card set. Enabled does not establish execution or test coverage. Null means not measured.",
        "actually_tested_cards":null,
        "native_match_enabled_cards":supported,
        "inventory_only_cards":all.source_cards.difference(supported).collect::<Vec<_>>(),
        "enabled_without_definition":supported.difference(&all.source_cards).collect::<Vec<_>>(),
        "all":all,"rules":rules,"auxiliary":auxiliary,"by_file":by_file,"rule_keys":keys,"entries":entries
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_nested_operations_and_separates_sections() {
        let dir = tempfile::tempdir().unwrap();
        let doc = json!({
            "rules":[{"card_id":1,"trigger":"play","operations":[{"kind":"conditional","conditions":[{"type":"not","conditions":[{"type":"x"}]}],"then":[{"kind":"add_card","target":"own_leader","card_id":3,"amount":{"type":"constant","value":1}}]}]}],
            "listeners":[{"card_id":2,"event":"attack","operations":[{"kind":"draw","target":"own_leader"}]}]
        });
        fs::write(dir.path().join("a.json"), doc.to_string()).unwrap();
        let r = audit(dir.path(), &BTreeSet::from([1, 4])).unwrap();
        assert_eq!(r["rule_keys"]["1:play"], "a.json#/rules/0");
        assert_eq!(r["all"]["referenced_cards"], json!([3]));
        assert_eq!(r["enabled_without_definition"], json!([4]));
        let f = &r["rules"]["features"];
        assert_eq!(f["nested_effects"]["add_card"]["native_match_enabled"], 1);
        assert_eq!(f["conditions"]["x"]["total"], 1);
        assert_eq!(f["expressions"]["constant"]["total"], 1);
        assert_eq!(f["targets"]["own_leader"]["total"], 2);
        assert_eq!(
            r["auxiliary"]["features"]["top_effects"]["draw"]["inventory_only"],
            1
        );
        assert!(r["actually_tested_cards"].is_null());
        fs::write(dir.path().join("b.json"), doc["rules"].to_string()).unwrap();
        assert!(
            audit(dir.path(), &BTreeSet::new())
                .unwrap_err()
                .contains("duplicate")
        );
    }
}
