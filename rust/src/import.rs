use crate::rules::{clean_printed_text, parse_fanfare};
use regex::Regex;
use rusqlite::{Connection, params};
use serde_json::{Value as V, json};
use std::{collections::BTreeSet, path::Path, sync::LazyLock};

static META: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("lookup.json")).unwrap());
const LANG: [(&str, &str); 5] = [
    ("zh-CN", "chs"),
    ("zh-TW", "cht"),
    ("en", "eng"),
    ("ja", "jpn"),
    ("ko", "kor"),
];
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn s<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn rows(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn loc<'a>(c: &'a V, k: &str, l: &str) -> &'a str {
    let a = s(c, &format!("{k}_name_{l}"));
    if !a.is_empty() {
        return a;
    }
    let b = s(c, &format!("{k}_name"));
    if l == "chs" && !b.is_empty() {
        return b;
    }
    s(&META["localized"][k][c[k].to_string()], l)
}
// Python json.dumps uses spaces after separators, including in nested values.
fn spaced(v: &V) -> String {
    match v {
        V::Array(a) => format!("[{}]", a.iter().map(spaced).collect::<Vec<_>>().join(", ")),
        V::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, x)| format!("{}: {}", json!(k), spaced(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => v.to_string(),
    }
}
fn chs(v: &V) -> &str {
    v["text_chs"].as_str().unwrap_or_else(|| s(v, "text"))
}
fn classify(c: &V) -> (&'static str, BTreeSet<String>, String) {
    static KEY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("<color=Keyword>(.*?)</color>").unwrap());
    let texts = rows(&c["skill_texts"])
        .iter()
        .map(|x| chs(x).to_owned())
        .collect::<Vec<_>>();
    let clean = clean_printed_text(&texts.join("\n"));
    if clean.is_empty() {
        return ("basic", BTreeSet::new(), "No printed ability.".into());
    }
    let joined = texts
        .iter()
        .map(String::as_str)
        .chain(rows(&c["alt_modes"]).iter().map(chs))
        .collect::<Vec<_>>()
        .join("\n");
    let mut keys = KEY
        .captures_iter(&joined)
        .map(|m| m[1].to_owned())
        .collect::<BTreeSet<_>>();
    if joined.contains("纹章：") || joined.contains("纹章:") {
        keys.insert("纹章".into());
    }
    if joined.contains("信仰值") || joined.contains("自己的信仰") {
        keys.insert("信仰".into());
    }
    let (effects, ok) = parse_fanfare(&texts);
    let simple = |k: &str| matches!(k, "守护" | "疾驰" | "突进");
    if ok && keys.iter().all(|k| simple(k) || k == "入场曲") {
        return (
            "keyword",
            keys,
            format!("Supported fanfare with {} effect(s).", effects.len()),
        );
    }
    if !keys.is_empty()
        && keys.iter().all(|k| simple(k))
        && keys
            .iter()
            .fold(clean, |t, k| t.replace(&format!("【{k}】"), ""))
            .trim()
            .is_empty()
    {
        return ("keyword", keys, "Supported keyword-only card.".into());
    }
    (
        "unsupported",
        keys,
        "Printed effects are preserved but not executed.".into(),
    )
}

fn insert(db: &Connection, c: &V) -> Result<()> {
    let num = |k: &str| c[k].as_i64().ok_or_else(|| format!("invalid {k}"));
    let id = num("card_id")?;
    let pack = num("card_set_id")?;
    for key in ["atk", "life"] {
        if c.get(key).is_none() {
            return Err(format!("missing {key}").into());
        }
    }
    let evo = match &c["is_evolution"] {
        V::Bool(b) => i64::from(*b),
        _ => num("is_evolution")?,
    };
    macro_rules! add {($query:expr,$($p:expr),+)=>{db.prepare_cached($query)?.execute(params![$($p),+])?};}
    add!(
        "INSERT OR IGNORE INTO card_sets(id,is_collectible) VALUES (?,?)",
        pack,
        rows(&META["rotation"]).contains(&c["card_set_id"])
    );
    for (k, t) in [
        ("class", "classes"),
        ("rarity", "rarities"),
        ("type", "card_types"),
    ] {
        add!(
            &format!("INSERT OR IGNORE INTO {t}(id,name) VALUES (?,?)"),
            num(k)?,
            loc(c, k, "chs")
        );
    }
    add!(
        "INSERT INTO cards(card_id,base_card_id,card_set_id,class_id,rarity_id,type_id,cost,attack,life,is_evolution,evolves_to,tribe_id,tribe_name,name_pinyin,name_romaji,raw_json) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        id,
        num("base_card_id")?,
        pack,
        num("class")?,
        num("rarity")?,
        num("type")?,
        num("cost")?,
        c["atk"].as_i64(),
        c["life"].as_i64(),
        evo,
        c["evolves_to"].as_i64(),
        c["tribe"].as_i64().unwrap_or(0),
        s(c, "tribe_name"),
        s(c, "name_pinyin"),
        s(c, "name_romaji"),
        c.to_string()
    );
    for (lang, l) in LANG {
        add!(
            "INSERT INTO card_names VALUES (?,?,?)",
            id,
            lang,
            c[format!("name_{l}")]
                .as_str()
                .ok_or("missing localized name")?
        );
        add!(
            "INSERT INTO card_localizations VALUES (?,?,?,?,?,?)",
            id,
            lang,
            loc(c, "class", l),
            loc(c, "rarity", l),
            loc(c, "type", l),
            c[format!("tribe_name_{l}")]
                .as_str()
                .unwrap_or_else(|| s(c, "tribe_name"))
        );
    }
    for (i, x) in rows(&c["skills"]).iter().enumerate() {
        add!(
            "INSERT INTO skills VALUES (?,?,?,?,?)",
            id,
            i,
            x["skill_id"].as_i64(),
            x["type"].as_i64(),
            x["subtype"].as_i64()
        );
    }
    for (i, x) in rows(&c["skill_texts"]).iter().enumerate() {
        add!(
            "INSERT INTO skill_texts(card_id,position,text_key,text,text_chs,text_cht,text_eng,text_jpn,text_kor) VALUES (?,?,?,?,?,?,?,?,?)",
            id,
            i,
            x["key"].as_str(),
            chs(x),
            chs(x),
            s(x, "text_cht"),
            s(x, "text_eng"),
            s(x, "text_jpn"),
            s(x, "text_kor")
        );
    }
    let mut flavor = c["flavor_texts"].clone();
    if !flavor.is_array() {
        let mut v = json!({"key":format!("FT_{id}_01")});
        for (_, l) in LANG {
            let text = s(c, &format!("flavor_{l}"));
            if !text.is_empty() {
                v[format!("text_{l}")] = json!(text)
            }
        }
        if v.as_object().unwrap().len() > 1 {
            flavor = json!([v])
        }
    }
    for (i, x) in rows(&flavor).iter().enumerate() {
        add!(
            "INSERT INTO flavor_texts VALUES (?,?,?,?,?,?,?,?)",
            id,
            i,
            x["key"].as_str(),
            s(x, "text_chs"),
            s(x, "text_cht"),
            s(x, "text_eng"),
            s(x, "text_jpn"),
            s(x, "text_kor")
        );
    }
    for (i, x) in rows(&c["alt_modes"]).iter().enumerate() {
        add!(
            "INSERT INTO alt_modes VALUES (?,?,?,?,?,?,?,?,?)",
            id,
            i,
            s(x, "type"),
            x["cost"].as_i64(),
            s(x, "text_chs"),
            s(x, "text_cht"),
            s(x, "text_eng"),
            s(x, "text_jpn"),
            s(x, "text_kor")
        );
    }
    for (i, x) in rows(&c["references"]).iter().enumerate() {
        add!(
            "INSERT INTO card_references VALUES (?,?,?,?)",
            id,
            i,
            x["card_id"].as_i64(),
            s(x, "name")
        );
    }
    let mut voices = c["voices"].clone();
    if !voices.is_object() {
        voices = json!({});
        for l in [
            "chs", "cht", "eng", "jpn", "kor", "pinyin", "romaji", "engcv",
        ] {
            let k = if l == "engcv" {
                l.into()
            } else {
                format!("cv_{l}")
            };
            if !s(c, &k).is_empty() {
                voices[l] = c[k].clone()
            }
        }
    }
    let empty = json!({});
    add!(
        "INSERT INTO card_extra_data VALUES (?,?,?,?)",
        id,
        spaced(c.get("skin_names").unwrap_or(&empty)),
        spaced(&voices),
        spaced(
            c.get("voice_variants")
                .filter(|v| !v.is_null() && v != &&json!([]))
                .unwrap_or(&empty)
        )
    );
    if let Some(textures) = c["textures"].as_object() {
        for (k, v) in textures {
            add!("INSERT INTO textures VALUES (?,?,?)", id, k, v.as_str());
        }
    }
    let (level, keys, notes) = classify(c);
    add!(
        "INSERT INTO rule_support VALUES (?,?,?,?)",
        id,
        level,
        spaced(&json!(keys)),
        notes
    );
    let mut seen = BTreeSet::new();
    for k in keys {
        if let Some(norm) = META["keywords"][&k].as_str()
            && seen.insert(norm)
        {
            add!("INSERT INTO card_abilities VALUES (?,?,?)", id, norm, k);
        }
    }
    Ok(())
}

pub fn import_cards(source: &Path, path: &Path) -> Result<usize> {
    let cards: Vec<V> = serde_json::from_slice(&std::fs::read(source)?)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut db = Connection::open(path)?;
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction()?;
    tx.execute_batch(&include_str!("../../swb/db/schema.sql").replace("\r\n", "\n"))?;
    for (table, cols) in [
        ("card_sets", &["is_collectible"][..]),
        (
            "cards",
            &["tribe_id", "tribe_name", "name_pinyin", "name_romaji"][..],
        ),
        (
            "skill_texts",
            &["text_chs", "text_cht", "text_eng", "text_jpn", "text_kor"][..],
        ),
    ] {
        for col in cols {
            if !tx.column_exists(None, table, col)? {
                let kind = match *col {
                    "is_collectible" => "INTEGER NOT NULL DEFAULT 1",
                    "tribe_id" => "INTEGER NOT NULL DEFAULT 0",
                    _ => "TEXT NOT NULL DEFAULT ''",
                };
                tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col} {kind}"))?;
            }
        }
    }
    for table in [
        "card_abilities",
        "abilities",
        "rule_support",
        "card_extra_data",
        "card_references",
        "alt_modes",
        "flavor_texts",
        "card_localizations",
        "textures",
        "skill_texts",
        "skills",
        "card_names",
        "cards",
        "card_sets",
        "classes",
        "rarities",
        "card_types",
    ] {
        tx.execute(&format!("DELETE FROM {table}"), [])?;
    }
    for a in rows(&META["abilities"]) {
        tx.execute(
            "INSERT INTO abilities(keyword,status,events,aliases) VALUES (?,?,?,?)",
            params![a[0].as_str(), a[1].as_str(), spaced(&a[2]), spaced(&a[3])],
        )?;
    }
    for c in &cards {
        insert(&tx, c).map_err(|e| format!("card {}: {e}", c["card_id"]))?;
    }
    tx.commit()?;
    Ok(cards.len())
}
