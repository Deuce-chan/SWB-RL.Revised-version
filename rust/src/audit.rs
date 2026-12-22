use crate::{CLASS_NAMES, Repository, hash::parse_official_deck_payload, validate_deck};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub fn manifest(repo: &Repository, payload: &str, report: &[u8]) -> Result<Value, String> {
    let payload = payload.trim();
    let d = parse_official_deck_payload(payload)?;
    let data: Value = serde_json::from_slice(report).map_err(|e| e.to_string())?;
    let classifications = data["classifications"]
        .as_object()
        .ok_or("rule coverage report has no classifications")?;
    for field in ["sha256", "card_count"] {
        let expected = &data["generated_from"]["source_snapshot"][field];
        let actual = &repo.snapshot[field];
        if !expected.is_null() && !actual.is_null() && expected != actual {
            return Err(format!(
                "rule coverage report/database mismatch for {field}"
            ));
        }
    }
    let counts = d.card_counts();
    let mut seen = HashSet::new();
    let mut issues = Vec::new();
    let mut cards = Vec::new();
    let mut definitions = Vec::new();
    for &id in &d.card_ids {
        if !seen.insert(id) {
            continue;
        }
        let coverage = classifications
            .get(&id.to_string())
            .and_then(|v| v["coverage"].as_str())
            .unwrap_or("missing");
        let card = repo.get(id);
        if let Some(c) = card {
            definitions.extend(std::iter::repeat_n(c, counts[&id]));
            if !c.is_collectible {
                issues.push(format!("non_collectible_card:{id}"))
            }
            if c.class_id != 0 && c.class_id != d.class_id {
                issues.push(format!("off_class_card:{id}"))
            }
            if coverage != "covered_exact" {
                issues.push(format!("rule_not_exact:{id}:{coverage}"))
            }
        } else {
            issues.push(format!("missing_card:{id}"))
        }
        cards.push(json!({"card_id":id,"count":counts[&id],"coverage":coverage,
"name":card.map(|c|&c.name),"class_id":card.map(|c|c.class_id),"class_name":card.map(|c|&c.class_name),
"cost":card.map(|c|c.cost),"card_type":card.map(|c|&c.card_type),"is_collectible":card.map(|c|c.is_collectible)}));
    }
    if definitions.len() != 40 {
        issues.push(format!("unresolved_deck_cards:{}", 40 - definitions.len()))
    } else if let Err(e) = validate_deck(&definitions, d.class_id, 0) {
        issues.push(format!("illegal_deck:{e}"))
    }
    let lower = payload.to_ascii_lowercase();
    let kind = if lower.contains("shadowverse-wb.com") {
        "international_official_qr"
    } else if lower.contains("163.com") {
        "netease_official_qr"
    } else if payload == d.source_hash {
        "official_deck_hash"
    } else {
        "official_qr"
    };
    let sha = d.content_sha256();
    let class = CLASS_NAMES[d.class_id as usize];
    Ok(
        json!({"schema_version":1,"name":format!("qr_class_{}_{}",d.class_id,&sha[..12]),
"display_name":format!("二维码导入·{class}·{}",&sha[..8]),"format_id":d.format_id,"class_id":d.class_id,"class_name":class,
"card_ids":d.card_ids,"card_counts":counts,"cards":cards,"source_deck_hash":d.source_hash,"content_sha256":sha,
"source":{"kind":kind,"payload":payload},"validation":{"trainable":issues.is_empty(),"issues":issues,"coverage_report_sha256":format!("{:x}",Sha256::digest(report)),"database_source":repo.snapshot}}),
    )
}
