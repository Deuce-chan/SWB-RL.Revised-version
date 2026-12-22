use crate::{Card, Repository, hash::parse_official_deck_hash, validate_deck};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct TrainingDeck {
    name: String,
    display_name: String,
    class_id: i64,
    card_ids: Vec<i64>,
    source_deck_hash: String,
}
impl TrainingDeck {
    pub fn manifest(&self) -> Value {
        let mut data = json!(self);
        data.sort_all_objects();
        let sha = format!("{:x}", Sha256::digest(data.to_string().as_bytes()));
        let mut counts = BTreeMap::new();
        for id in &self.card_ids {
            *counts.entry(id).or_insert(0) += 1;
        }
        data["card_counts"] = json!(counts);
        data["sha256"] = json!(sha);
        data
    }
    pub fn build<'a>(
        &self,
        repo: &'a Repository,
        exact_ids: &BTreeSet<i64>,
    ) -> Result<Vec<&'a Card>, String> {
        let mut cards = vec![];
        for id in &self.card_ids {
            let c = repo.get(*id).ok_or_else(|| format!("missing card {id}"))?;
            if !exact_ids.contains(id) {
                return Err(format!("non-exact card {id}"));
            }
            cards.push(c);
        }
        validate_deck(&cards, self.class_id, 0)?;
        Ok(cards)
    }
}
pub fn load(dir: &Path) -> Result<Vec<TrainingDeck>, Box<dyn std::error::Error>> {
    let built_in = parse_official_deck_hash(include_str!("haven.txt").trim())?;
    let mut decks = vec![TrainingDeck {
        name: "official_qr_evolve_haven_20260727".into(),
        display_name: "官方二维码·超进化主教".into(),
        class_id: built_in.class_id,
        card_ids: built_in.card_ids,
        source_deck_hash: built_in.source_hash,
    }];
    if !dir.try_exists()? {
        return Ok(decks);
    }
    let mut paths = fs::read_dir(dir)?
        .map(|e| e.map(|v| v.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    for path in paths {
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let m: Value = serde_json::from_slice(&fs::read(&path)?)?;
        if m["schema_version"] != 1 || !m["validation"].is_object() {
            return Err(format!("invalid deck schema: {}", path.display()).into());
        }
        if m["validation"]["trainable"] != true {
            continue;
        }
        let d: TrainingDeck = serde_json::from_value(m.clone())?;
        let decoded = parse_official_deck_hash(&d.source_deck_hash)?;
        if m["validation"]["issues"] != json!([])
            || path.file_stem().and_then(|s| s.to_str()) != Some(&d.name)
            || d.class_id != decoded.class_id
            || d.card_ids != decoded.card_ids
            || m["format_id"] != decoded.format_id
            || m["content_sha256"] != decoded.content_sha256()
            || decks.iter().any(|x| x.name == d.name)
        {
            return Err(format!("invalid registered deck: {}", path.display()).into());
        }
        decks.push(d);
    }
    Ok(decks)
}
#[test]
fn reject_modified_recipe() {
    let dir = tempfile::tempdir().unwrap();
    let d = load(dir.path()).unwrap().remove(0);
    let decoded = parse_official_deck_hash(&d.source_deck_hash).unwrap();
    let mut m = d.manifest();
    m["name"] = json!("example");
    m["schema_version"] = json!(1);
    m["validation"] = json!({"trainable":true,"issues":[]});
    m["format_id"] = json!(decoded.format_id);
    m["content_sha256"] = json!(decoded.content_sha256());
    let file = dir.path().join("example.json");
    fs::write(&file, m.to_string()).unwrap();
    assert_eq!(load(dir.path()).unwrap().len(), 2);
    m["card_ids"][0] = json!(0);
    fs::write(file, m.to_string()).unwrap();
    assert!(load(dir.path()).is_err());
}
