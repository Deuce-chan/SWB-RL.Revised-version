use percent_encoding::percent_decode_str;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::LazyLock};

const ALPHABET: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-_";

#[derive(Debug, serde::Serialize)]
pub struct OfficialDeckHash {
    pub format_id: i64,
    pub class_id: i64,
    pub card_tokens: Vec<String>,
    pub card_ids: Vec<i64>,
    pub source_hash: String,
}

impl OfficialDeckHash {
    pub fn card_counts(&self) -> BTreeMap<i64, usize> {
        let mut counts = BTreeMap::new();
        for id in &self.card_ids {
            *counts.entry(*id).or_default() += 1;
        }
        counts
    }
    pub fn content_sha256(&self) -> String {
        // Match the compact, sorted Python JSON representation.
        let counts: Vec<_> = self.card_counts().into_iter().collect();
        let json = serde_json::json!({"card_counts":counts,"class_id":self.class_id,"format_id":self.format_id});
        format!("{:x}", Sha256::digest(json.to_string().as_bytes()))
    }
}

pub fn encode_card_id(id: i64) -> Result<String, String> {
    if !(1..1 << 24).contains(&id) {
        return Err("card_id must be in 1..16777215".into());
    }
    Ok((0..4)
        .rev()
        .map(|i| ALPHABET[((id >> (6 * i)) & 63) as usize] as char)
        .collect())
}

pub fn decode_card_token(token: &str) -> Result<i64, String> {
    if token.chars().count() != 4 {
        return Err("official card token must contain 4 characters".into());
    }
    let mut id = 0;
    for c in token.chars() {
        let d = ALPHABET
            .iter()
            .position(|&b| b as char == c)
            .ok_or_else(|| format!("official card token contains invalid character {c:?}"))?;
        id = id * 64 + d as i64;
    }
    if id == 0 {
        return Err("official card token decodes to an invalid card ID".into());
    }
    Ok(id)
}

pub fn extract_official_deck_hash(payload: &str) -> Result<String, String> {
    let mut decoded = payload.trim().to_owned();
    if decoded.is_empty() {
        return Err("QR payload is empty".into());
    }
    if decoded.chars().count() > 32768 {
        return Err("QR payload is too large".into());
    }
    for _ in 0..2 {
        let next = percent_decode_str(&decoded).decode_utf8_lossy();
        if next == decoded {
            break;
        }
        decoded = next.into_owned();
    }
    static HASH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:^|[^0-9A-Za-z_.-])([0-9]+\.[1-7](?:\.[0-9A-Za-z_-]{4}){40})").unwrap()
    });
    let mut found = None;
    for caps in HASH.captures_iter(&decoded) {
        let candidate = caps.get(1).unwrap();
        let tail = &decoded[candidate.end()..];
        if tail
            .strip_prefix('.')
            .unwrap_or(tail)
            .as_bytes()
            .first()
            .is_some_and(|c| ALPHABET.contains(c))
        {
            continue;
        }
        if found.is_some_and(|old| old != candidate.as_str()) {
            return Err("QR payload contains multiple official deck hashes".into());
        }
        found = Some(candidate.as_str());
    }
    found
        .map(str::to_owned)
        .ok_or_else(|| "QR payload does not contain an official deck hash".into())
}

pub fn parse_official_deck_hash(s: &str) -> Result<OfficialDeckHash, String> {
    let hash = extract_official_deck_hash(s)?;
    if hash != s.trim() {
        return Err("parse_official_deck_hash requires a bare official deck hash".into());
    }
    parse_extracted(hash)
}

pub fn parse_official_deck_payload(s: &str) -> Result<OfficialDeckHash, String> {
    parse_extracted(extract_official_deck_hash(s)?)
}

fn parse_extracted(source_hash: String) -> Result<OfficialDeckHash, String> {
    let mut parts = source_hash.split('.');
    let format_id = parts
        .next()
        .unwrap()
        .parse()
        .map_err(|_| "invalid deck format")?;
    if format_id <= 0 {
        return Err("official deck format field must be positive".into());
    }
    let class_id = parts.next().unwrap().parse().map_err(|_| "invalid class")?;
    let card_tokens: Vec<_> = parts.map(str::to_owned).collect();
    let card_ids = card_tokens
        .iter()
        .map(|t| decode_card_token(t))
        .collect::<Result<_, _>>()?;
    let deck = OfficialDeckHash {
        format_id,
        class_id,
        card_tokens,
        card_ids,
        source_hash,
    };
    if deck.card_counts().values().any(|&n| n > 3) {
        return Err("official deck exceeds the three-copy limit".into());
    }
    Ok(deck)
}

#[cfg(test)]
mod tests {
    use super::*;
    const HASH: &str = "1.1.dhqm.dhqm.e6C6.e6C6.e6C6.fFhE.fFhE.fFhE.fGAe.fGAe.fGAe.e6x8.e6x8.e6x8.fFRm.fFRm.dM5-.dM5-.dM5-.dkGs.dkGs.dkGs.dkWe.dkWe.e6hM.e6hM.e6hM.fFz-.fFz-.fFz-.di4E.di4E.fFws.fFws.fGAU.fGAU.fGAU.eVLU.eVLU.eVLU";
    #[test]
    fn tokens() {
        for (token, id) in [("dhqm", 10403120), ("dv-s", 10461110), ("____", 16777215)] {
            assert_eq!(decode_card_token(token).unwrap(), id);
            assert_eq!(encode_card_id(id).unwrap(), token);
        }
        for bad in ["0000", "bad", "aa!a"] {
            assert!(decode_card_token(bad).is_err())
        }
        assert!(encode_card_id(1 << 24).is_err());
    }
    #[test]
    fn official_payload() {
        let url = format!(
            "https://shadowverse-wb.com/?hash={}",
            HASH.replace('.', "%252E")
        );
        let deck = parse_official_deck_payload(&url).unwrap();
        assert_eq!(deck.card_ids.len(), 40);
        assert_eq!(
            deck.content_sha256(),
            "d539ae76ac71b37a2ce1e0c5380b79762a365050f402815008c8eed586c7c119"
        );
        assert!(parse_official_deck_hash(&url).is_err());
        assert!(parse_official_deck_payload(&format!("{HASH} {HASH}")).is_ok());
        for bad in [
            format!("{HASH}x"),
            format!("{HASH}.dhqm"),
            format!("x{HASH}"),
            format!("{HASH} 2{}", &HASH[1..]),
            HASH.replace("e6C6", "dhqm"),
        ] {
            assert!(parse_official_deck_payload(&bad).is_err());
        }
    }
}
