//! Stable semantics, independent of compiler output and CPU worker count.
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

use super::{DECKS, IMAGE_HASH, VOCAB};

// Bump the relevant revision on behavior changes even if tensor sizes stay fixed.
const SCHEMA: &[u8] = include_bytes!("../../swb/engine/rule_contract.json");
const ENGINE: &str = "swb-battle-1";
const MODEL: &str = "four-l-fixed-1/ppo-adam-1";
const OBSERVATION: &str = "extended-v4.1-2";
const ACTIONS: &str = "swb-112-1";

pub fn identity(root: &Path, width: usize, reply_limit: usize) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&(
        ENGINE,
        MODEL,
        OBSERVATION,
        ACTIONS,
        IMAGE_HASH,
        width,
        reply_limit,
        VOCAB,
    ))?);
    for (class, deck) in DECKS {
        hash.update(class.to_le_bytes());
        for card in deck {
            hash.update(card.to_le_bytes());
        }
    }
    let mut db = fs::File::open(root.join("data/cards.sqlite3"))?;
    let mut db_hash = Sha256::new();
    io::copy(&mut db, &mut db_hash)?;
    hash.update(db_hash.finalize());
    let mut paths = fs::read_dir(root.join("data/rules"))?
        .map(|e| e.map(|v| v.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    let compiled: serde_json::Value = serde_json::from_slice(SCHEMA)?;
    let schema = fs::read(root.join("swb/engine/rule_contract.json"))?;
    if compiled != serde_json::from_slice::<serde_json::Value>(&schema)? {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Rule contract changed. Rebuild Four L before training.",
        ));
    }
    hash.update(Sha256::digest(serde_json::to_vec(&compiled)?));
    for path in paths
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
    {
        let value: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
        hash.update(Sha256::digest(serde_json::to_vec(&value)?));
    }
    Ok(hash.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_ignores_spacing_and_identifies_search_database_rules_and_schema() -> io::Result<()>
    {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir_all(root.join("data/rules"))?;
        fs::create_dir_all(root.join("swb/engine"))?;
        let rules = root.join("data/rules/test.json");
        let contract = root.join("swb/engine/rule_contract.json");
        let db = root.join("data/cards.sqlite3");
        fs::write(&db, "db")?;
        fs::write(&rules, "[]")?;
        assert!(identity(root, 17047, 30).is_err());
        fs::write(&contract, SCHEMA)?;
        let key = || identity(root, 17047, 30);
        let baseline = key()?;
        fs::write(&rules, "[  ]")?;
        assert_eq!(baseline, key()?);
        assert_ne!(baseline, identity(root, 17047, 10)?);
        assert_ne!(baseline, identity(root, 17048, 30)?);
        fs::write(&db, "replacement")?;
        assert_ne!(baseline, key()?);
        fs::write(&db, "db")?;
        fs::write(&rules, "[1]")?;
        assert_ne!(baseline, key()?);
        fs::write(&rules, "[]")?;
        fs::write(&contract, "{\"revision\":2}")?;
        assert_eq!(key().unwrap_err().kind(), io::ErrorKind::InvalidData);
        Ok(())
    }
}
