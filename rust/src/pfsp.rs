//! Standalone PFSP distributions and generation-boundary checks.
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

const TOL: f64 = 1e-12;
type Rows = BTreeMap<String, Estimate>;
#[derive(Deserialize)]
struct Estimate {
    opponent_id: String,
    checkpoint_sha256: String,
    games: u64,
    score_rate: Option<f64>,
    confidence_interval_95: Option<[f64; 2]>,
}
impl Estimate {
    fn reliable(&self) -> Option<f64> {
        self.confidence_interval_95.and(self.score_rate)
    }
}
fn rows(v: &Value, unique_hashes: bool) -> Result<Rows, String> {
    let mut hashes = BTreeSet::new();
    let mut out = Rows::new();
    for row in serde_json::from_value::<Vec<Estimate>>(v.clone()).map_err(|e| e.to_string())? {
        let hash = &row.checkpoint_sha256;
        if hash.len() != 64
            || !hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("invalid checkpoint_sha256".into());
        }
        if unique_hashes && !hashes.insert(hash.clone()) {
            return Err("duplicate checkpoint content".into());
        }
        if (row.games > 0) != row.score_rate.is_some()
            || row.score_rate.is_some_and(|p| !(0.0..=1.0).contains(&p))
        {
            return Err("invalid games or score_rate".into());
        }
        if let Some([lo, hi]) = row.confidence_interval_95
            && (lo < 0.0 || hi > 1.0 || !row.score_rate.is_some_and(|p| (lo..=hi).contains(&p)))
        {
            return Err("confidence interval must contain score_rate and lie in [0,1]".into());
        }
        if row.opponent_id.is_empty() || out.insert(row.opponent_id.clone(), row).is_some() {
            return Err("missing or duplicate opponent ID".into());
        }
    }
    Ok(out)
}

fn bounded(weights: &[f64], floor: f64, cap: f64) -> Result<(Vec<f64>, bool), String> {
    let n = weights.len();
    if n == 0 {
        return Err("PFSP requires at least one opponent".into());
    }
    if n == 1 {
        return Ok((vec![1.0], cap < 1.0));
    }
    if floor * n as f64 > 1.0 + TOL {
        return Err("epsilon floor is infeasible".into());
    }
    if cap < floor {
        return Err("cap below floor".into());
    }
    let exception = cap * (n as f64) < 1.0 - TOL;
    let upper = if exception { 1.0 } else { cap };
    let mut p = vec![floor; n];
    let mut remaining = 1.0 - floor * n as f64;
    let mut active: Vec<_> = (0..n).collect();
    // Saturate only overflowing opponents, recomputing shares for the rest.
    while remaining > TOL && !active.is_empty() {
        let total = active.iter().map(|&i| weights[i]).sum::<f64>();
        let shares: Vec<_> = active
            .iter()
            .map(|&i| {
                (
                    i,
                    if total <= TOL {
                        remaining / active.len() as f64
                    } else {
                        remaining * weights[i] / total
                    },
                )
            })
            .collect();
        if shares.iter().all(|&(i, s)| p[i] + s <= upper + TOL) {
            for (i, s) in shares {
                p[i] += s
            }
            remaining = 0.0;
            break;
        }
        active.clear();
        for (i, s) in shares {
            if p[i] + s > upper + TOL {
                remaining -= upper - p[i];
                p[i] = upper
            } else {
                active.push(i)
            }
        }
    }
    if remaining > 1e-9 {
        return Err("infeasible probability constraints".into());
    }
    let delta = 1.0 - p.iter().sum::<f64>();
    if delta.abs() > TOL {
        let i = p
            .iter()
            .rposition(|&v| (floor - TOL..=upper + TOL).contains(&(v + delta)))
            .ok_or("infeasible rounding correction")?;
        p[i] += delta;
    }
    Ok((p, exception))
}
fn option(v: &Value, key: &str, default: f64) -> Result<f64, String> {
    v.get(key).map_or(Ok(default), |x| {
        x.as_f64().ok_or_else(|| format!("expected numeric {key}"))
    })
}
fn distribution(input: &Value) -> Result<Value, String> {
    let floor = option(input, "epsilon_floor", 0.02)?;
    let cap = option(input, "maximum_probability", 0.35)?;
    let alpha = option(input, "hard_alpha", 1.0)?;
    if !(0.0..1.0).contains(&floor) || cap <= 0.0 || cap > 1.0 || alpha <= 0.0 {
        return Err("invalid PFSP parameters".into());
    }
    let sampler = input["sampler"].as_str().ok_or("missing sampler")?;
    let formula = match sampler {
        "uniform" => "1",
        "hard" => "(1 - p) ** alpha",
        "variance" => "p * (1 - p)",
        _ => return Err("unsupported PFSP sampler".into()),
    };
    let estimates = rows(&input["estimates"], true)?;
    let ids: Vec<_> = estimates.keys().collect();
    let raw: Vec<_> = estimates
        .values()
        .map(|row| match (sampler, row.reliable()) {
            ("uniform", _) => 1.0,
            (_, None) => 0.0,
            ("hard", Some(p)) => (1.0 - p).powf(alpha),
            (_, Some(p)) => p * (1.0 - p),
        })
        .collect();
    let (probs, exception) = bounded(&raw, floor, cap)?;
    let total = raw.iter().sum::<f64>();
    let norm: Vec<_> = raw
        .iter()
        .map(|w| {
            if total <= TOL {
                1.0 / raw.len() as f64
            } else {
                w / total
            }
        })
        .collect();
    let map = |xs: &[f64]| {
        ids.iter()
            .copied()
            .zip(xs.iter().copied())
            .collect::<BTreeMap<_, _>>()
    };
    let pick = |predicate: &dyn Fn(usize) -> bool| {
        (0..ids.len())
            .filter(|&i| predicate(i))
            .map(|i| ids[i])
            .collect::<Vec<_>>()
    };
    let mut report = json!({"sampler":sampler,"formula":formula,"epsilon_floor":floor,"maximum_probability":cap,"hard_alpha":alpha,
        "raw_weights":map(&raw),"raw_probabilities":map(&norm),"probabilities":map(&probs),
        "unreliable_opponent_ids":pick(&|i|estimates[ids[i]].reliable().is_none()),
        "epsilon_bound_opponent_ids":pick(&|i|probs[i]<=floor+TOL),
        "cap_bound_opponent_ids":pick(&|i|!exception && probs[i]>=cap-TOL),
        "cap_exception_required":exception,"probability_sum":probs.iter().sum::<f64>()});
    if let Some(sel) = input.get("selection") {
        let seed = derive(
            master(sel)?,
            "opponent",
            &[number(sel, "episode_id")?, number(sel, "learner_player")?],
        );
        let mut cumulative = 0.0;
        let positive: Vec<_> = probs
            .iter()
            .enumerate()
            .filter(|(_, p)| **p > 0.0)
            .map(|(i, p)| {
                cumulative += p;
                (i, cumulative)
            })
            .collect();
        let sample = crate::rng::Random::new(seed).random() * cumulative;
        let index = positive
            .partition_point(|&(_, c)| c <= sample)
            .min(positive.len() - 1);
        report["selected_opponent_id"] = json!(ids[positive[index].0]);
    }
    Ok(report)
}

fn queue(input: &Value) -> Result<Value, String> {
    let low = option(input, "forgotten_score_threshold", 0.40)?;
    let high = option(input, "retained_score_threshold", 0.70)?;
    if low < 0.0 || low >= high || high > 1.0 {
        return Err("invalid forgotten thresholds".into());
    }
    let previous = rows(&input["previous"], false)?;
    let mut result = Vec::new();
    for (id, row) in rows(&input["current"], false)? {
        if let (Some(before), Some(after)) = (
            previous.get(&id).and_then(Estimate::reliable),
            row.reliable(),
        ) && before >= high
            && after < low
        {
            result.push((before-after,json!({"opponent_id":id,"previous_score_rate":before,"current_score_rate":after,"drop":before-after,"checkpoint_sha256":row.checkpoint_sha256})))
        }
    }
    result.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(Value::Array(result.into_iter().map(|(_, v)| v).collect()))
}
fn number(input: &Value, key: &str) -> Result<u64, String> {
    input[key]
        .as_u64()
        .ok_or_else(|| format!("missing or invalid {key}"))
}
fn master(input: &Value) -> Result<&Value, String> {
    let v = &input["master_seed"];
    if !v.is_i64() && !v.is_u64() {
        return Err("invalid master seed".into());
    }
    Ok(v)
}
fn derive(parent: impl serde::Serialize, domain: &str, components: &[u64]) -> u64 {
    // Only fixed ASCII domains are used. Keep JSON keys sorted for Python compatibility.
    let payload = json!({"components":components,"domain":domain,"parent":parent,"version":1});
    u64::from_be_bytes(
        Sha256::digest(payload.to_string().as_bytes())[..8]
            .try_into()
            .unwrap(),
    )
}
fn seeds(input: &Value) -> Result<Value, String> {
    let master = master(input)?;
    let worker = derive(master, "worker", &[number(input, "worker_id")?]);
    let episode = derive(worker, "episode", &[number(input, "episode_id")?]);
    Ok(
        json!({"master_seed":master,"worker_seed":worker,"episode_seed":episode,
        "deck_seed_a":derive(episode,"deck",&[0]),"deck_seed_b":derive(episode,"deck",&[1]),
        "engine_seed":derive(episode,"engine",&[]),"policy_seed":derive(episode,"policy",&[]),"derivation_version":1}),
    )
}

fn load(path: &Value) -> Result<(PathBuf, Value, String), String> {
    let p = PathBuf::from(path.as_str().ok_or("missing path")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let bytes = fs::read(&p).map_err(|e| e.to_string())?;
    let data = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok((p, data, format!("{:x}", Sha256::digest(bytes))))
}
fn snapshot(input: &Value) -> Result<Value, String> {
    let (path, s, hash) = load(&input["path"])?;
    let e = &s["evaluator"];
    if s["schema_version"] != 1
        || s["report_kind"] != "ppo_league_training_payoff_snapshot"
        || s["immutable"] != true
        || e["data_partition"] != "pfsp_tuning"
        || e["payoff_update_boundary"] != "generation_end"
        || s["aggregation"] != "equal_weight_mean_across_focal_policies"
    {
        return Err("invalid snapshot contract".into());
    }
    let list =
        |x: &Value| serde_json::from_value::<Vec<i128>>(x.clone()).map_err(|e| e.to_string());
    let seeds = list(&e["match_master_seeds"])?;
    let allowed = list(&input["allowed_tuning_seeds"])?;
    let forbidden = list(&input["forbidden_final_seeds"])?;
    if seeds.is_empty()
        || seeds.iter().collect::<BTreeSet<_>>().len() != seeds.len()
        || seeds
            .iter()
            .any(|x| !allowed.contains(x) || forbidden.contains(x))
    {
        return Err("duplicate, unregistered or final evaluation seeds".into());
    }
    let (manifest, m, mhash) = load(&input["generation_manifest_path"])?;
    let source = &s["source_generation_manifest"];
    let root = input
        .get("repository_root")
        .map_or(Some("."), Value::as_str)
        .ok_or("invalid repository_root")?;
    let declared = PathBuf::from(root)
        .join(source["path"].as_str().ok_or("missing manifest path")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let generation = s["source_generation"]
        .as_i64()
        .ok_or("invalid generation")?;
    if declared != manifest
        || source["sha256"] != mhash
        || m["generation"] != generation
        || generation.checked_add(1).ok_or("generation overflow")?
            != s["target_generation"]
                .as_i64()
                .ok_or("invalid target generation")?
    {
        return Err("manifest or generation boundary mismatch".into());
    }
    let policies: Vec<String> =
        serde_json::from_value(s["focal_policy_ids"].clone()).map_err(|e| e.to_string())?;
    if policies.is_empty()
        || policies.iter().any(String::is_empty)
        || policies.iter().collect::<BTreeSet<_>>().len() != policies.len()
    {
        return Err("invalid focal_policy_ids".into());
    }
    let estimates = rows(&s["opponents"], true)?;
    let mut ids = BTreeSet::new();
    for entry in m["entries"]
        .as_array()
        .ok_or("invalid manifest entries")?
        .iter()
        .filter(|r| r["training_eligible"] == true)
    {
        let id = entry["opponent_id"]
            .as_str()
            .ok_or("missing manifest opponent ID")?;
        if !ids.insert(id)
            || entry["checkpoint_sha256"]
                != estimates
                    .get(id)
                    .ok_or("missing trainable opponent")?
                    .checkpoint_sha256
                    .as_str()
        {
            return Err("invalid checkpoint or duplicate opponent".into());
        }
    }
    if ids.len() != estimates.len() {
        return Err("non-trainable opponent".into());
    }
    Ok(
        json!({"path":path,"file_sha256":hash,"source_generation":generation,"target_generation":s["target_generation"],
        "source_generation_manifest_path":manifest,"source_generation_manifest_sha256":mhash,
        "match_master_seeds":e["match_master_seeds"],"focal_policy_ids":policies,"aggregation":s["aggregation"],
        "opponent_count":estimates.len(),"reliable_estimate_count":estimates.values().filter(|r|r.reliable().is_some()).count()}),
    )
}
pub fn evaluate(input: &Value) -> Result<Value, String> {
    match input
        .get("action")
        .map_or(Some("distribution"), Value::as_str)
    {
        Some("distribution") => distribution(input),
        Some("queue") => queue(input),
        Some("seeds") => seeds(input),
        Some("snapshot") => snapshot(input),
        _ => Err("unsupported PFSP action".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(i: u64, p: f64) -> Value {
        json!({"opponent_id":i.to_string(),"checkpoint_sha256":format!("{i:064x}"),"games":20,"score_rate":p,"confidence_interval_95":[0.0,1.0]})
    }
    #[test]
    fn python_reference() {
        let mut v = json!({"sampler":"hard","estimates":[row(2,0.9),row(1,0.5),row(0,0.0),row(3,1.0)],"selection":{"master_seed":123,"episode_id":17,"learner_player":1}});
        let r = evaluate(&v).unwrap();
        assert_eq!(r["selected_opponent_id"], "2");
        assert_eq!(r["cap_bound_opponent_ids"], json!(["0", "1"]));
        assert!((r["probabilities"]["2"].as_f64().unwrap() - 0.28).abs() < TOL);
        v["sampler"] = json!("variance");
        assert!((evaluate(&v).unwrap()["raw_weights"]["2"].as_f64().unwrap() - 0.09).abs() < TOL);
        let s =
            evaluate(&json!({"action":"seeds","master_seed":123,"worker_id":4,"episode_id":17}))
                .unwrap();
        assert_eq!(s["policy_seed"], 16662701651934102275u64);
        assert_eq!(s["engine_seed"], 1883060907120704854u64);
    }
    #[test]
    fn constraints() {
        assert_eq!(
            bounded(&[0.0; 4], 0.02, 0.35).unwrap(),
            (vec![0.25; 4], false)
        );
        assert!(bounded(&[1.0; 51], 0.02, 0.35).is_err());
        assert!(bounded(&[1.0; 2], 0.02, 0.35).unwrap().1);
        assert!(evaluate(&json!({"sampler":"hard","estimates":[row(1,0.2),row(1,0.9)]})).is_err());
        let q=evaluate(&json!({"action":"queue","previous":[row(1,0.7),row(2,0.9)],"current":[row(1,0.4),row(2,0.1)]})).unwrap();
        assert_eq!(q.as_array().unwrap().len(), 1);
        assert_eq!(q[0]["opponent_id"], "2");
    }
    #[test]
    fn snapshot_seed_boundary() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("s.json");
        let m = temp.path().join("m.json");
        let bytes=json!({"generation":2,"entries":[{"training_eligible":true,"opponent_id":"1","checkpoint_sha256":format!("{:064x}",1)}]}).to_string();
        fs::write(&m, &bytes).unwrap();
        let s = json!({"schema_version":1,"report_kind":"ppo_league_training_payoff_snapshot","immutable":true,"evaluator":{"data_partition":"pfsp_tuning","payoff_update_boundary":"generation_end","match_master_seeds":[6]},"aggregation":"equal_weight_mean_across_focal_policies","source_generation_manifest":{"path":"m.json","sha256":format!("{:x}",Sha256::digest(bytes.as_bytes()))},"source_generation":2,"target_generation":3,"focal_policy_ids":["a"],"opponents":[row(1,0.5)]});
        fs::write(&path, s.to_string()).unwrap();
        let mut v = json!({"action":"snapshot","path":path,"generation_manifest_path":m,"repository_root":temp.path(),"allowed_tuning_seeds":[6],"forbidden_final_seeds":[7]});
        assert_eq!(evaluate(&v).unwrap()["reliable_estimate_count"], 1);
        v["forbidden_final_seeds"] = json!([6]);
        assert!(evaluate(&v).is_err());
    }
}
