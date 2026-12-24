//! Shared structural checks run before interpreting a card. A well-formed rule
//! can still be unsupported and must pass through the normal compiler gate.
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::LazyLock,
};

#[derive(Deserialize)]
struct Contract {
    version: u32,
    max_depth: usize,
    max_effect_depth: usize,
    demo_sources: BTreeSet<i64>,
    optional_target: BTreeSet<String>,
    aliases: BTreeMap<String, [String; 2]>,
    ranges: Vec<[String; 2]>,
    fields: BTreeMap<String, BTreeMap<String, String>>,
    required: BTreeMap<String, Vec<String>>,
    enums: BTreeMap<String, BTreeSet<String>>,
}

static CONTRACT: LazyLock<Contract> = LazyLock::new(|| {
    let spec: Contract =
        serde_json::from_str(include_str!("../../../swb/engine/rule_contract.json"))
            .expect("invalid embedded rule contract");
    assert_eq!(spec.version, 1, "unsupported rule contract version");
    spec
});

type CardIds = BTreeSet<i64>;

pub(super) fn sibling_card_ids(directory: &Path) -> rusqlite::Result<Option<CardIds>> {
    let db = directory.join("../cards.sqlite3");
    if !db.is_file() {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare("SELECT card_id FROM cards")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(ids))
}

pub(super) fn validate(value: &Value, file: &Path, cards: Option<&CardIds>) -> Result<(), String> {
    check(value, "root", &file.display().to_string(), cards, 0, 0)
}

fn check(
    v: &Value,
    mut kind: &str,
    path: &str,
    cards: Option<&CardIds>,
    depth: usize,
    effects: usize,
) -> Result<(), String> {
    let spec = &*CONTRACT;
    if depth > spec.max_depth {
        return Err(format!("{path}: rule nesting exceeds maximum depth"));
    }
    if let Some(element) = kind.strip_suffix("[]") {
        let items = v
            .as_array()
            .ok_or_else(|| format!("{path}: expected array"))?;
        for (i, item) in items.iter().enumerate() {
            check(
                item,
                element,
                &format!("{path}[{i}]"),
                cards,
                depth + 1,
                effects,
            )?;
        }
        return Ok(());
    }
    if kind == "number" {
        kind = if v.is_object() { "expression" } else { "int" };
    }
    if let Some(fields) = spec.fields.get(kind) {
        let map = v
            .as_object()
            .ok_or_else(|| format!("{path}: expected {kind} object"))?;
        if kind == "operation" {
            if effects > spec.max_effect_depth {
                return Err(format!("{path}: nested effect depth exceeds maximum"));
            }
            for (alias, [effect, direct]) in &spec.aliases {
                if map.contains_key(alias)
                    && (v["kind"].as_str() != Some(effect) || map.contains_key(direct))
                {
                    return Err(format!(
                        "{path}/{alias}: requires {effect} without {direct}"
                    ));
                }
            }
            if !map.contains_key("target")
                && !v["kind"]
                    .as_str()
                    .is_some_and(|k| spec.optional_target.contains(k))
            {
                return Err(format!("{path}/target: required"));
            }
        }
        for name in spec.required.get(kind).into_iter().flatten() {
            if !map.contains_key(name) {
                return Err(format!("{path}/{name}: required"));
            }
        }
        for (name, item) in map {
            let item_kind = fields
                .get(name)
                .ok_or_else(|| format!("{path}/{name}: unknown field for {kind}"))?;
            check(
                item,
                item_kind,
                &format!("{path}/{name}"),
                cards,
                depth + 1,
                effects + usize::from(kind == "operation"),
            )?;
        }
        for [lo, hi] in &spec.ranges {
            if let (Some(a), Some(b)) = (v[lo].as_i64(), v[hi].as_i64())
                && a > b
            {
                return Err(format!("{path}/{lo}: exceeds {hi}"));
            }
        }
        return Ok(());
    }
    let valid = match kind {
        "string" => v.is_string(),
        "bool" => v.is_boolean(),
        "int" | "nat" | "positive" | "card" | "source" => {
            let Some(n) = v.as_i64() else {
                return Err(format!("{path}: expected {kind} integer"));
            };
            let minimum = match kind {
                "int" => i64::from(i32::MIN),
                "nat" => 0,
                _ => 1,
            };
            let demo = kind == "source" && spec.demo_sources.contains(&n);
            if matches!(kind, "card" | "source")
                && !demo
                && cards.is_some_and(|ids| !ids.contains(&n))
            {
                return Err(format!("{path}: unknown card reference {n}"));
            }
            (minimum..=i64::from(i32::MAX)).contains(&n)
        }
        _ => v.as_str().is_some_and(|s| spec.enums[kind].contains(s)),
    };
    if !valid {
        return Err(format!("{path}: invalid {kind} value {v}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::RuleBook;
    use super::*;
    use serde_json::json;

    #[test]
    fn shared_cases() {
        let cases: Vec<(bool, Value)> =
            serde_json::from_str(include_str!("../../../tests/fixtures/rule_contract.json"))
                .unwrap();
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("rules");
        std::fs::create_dir(&dir).unwrap();
        Connection::open(parent.path().join("cards.sqlite3"))
            .unwrap()
            .execute_batch("CREATE TABLE cards(card_id INTEGER); INSERT INTO cards VALUES(1), (2);")
            .unwrap();
        for (valid, payload) in cases {
            std::fs::write(dir.join("example.json"), payload.to_string()).unwrap();
            assert_eq!(RuleBook::load(&dir).is_ok(), valid, "{payload}");
        }
    }

    #[test]
    fn depth() {
        let mut op = json!({"kind":"draw", "target":"own_leader","amount":1});
        for _ in 0..=CONTRACT.max_effect_depth {
            op = json!({"kind":"conditional","then":[op]});
        }
        let document = json!({"rules":[{"card_id":1,"trigger":"play","operations":[op]}]});
        assert!(
            validate(&document, Path::new("example"), None)
                .unwrap_err()
                .contains("depth")
        );
    }
}
