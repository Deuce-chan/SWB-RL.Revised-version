pub mod audit;
pub const CLASS_NAMES: [&str; 8] = [
    "中立",
    "精灵",
    "皇家护卫",
    "巫师",
    "龙族",
    "梦魇",
    "主教",
    "超越者",
];
pub mod hash;
pub mod rules;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, serde::Serialize)]
pub struct Card {
    pub card_id: i64,
    pub card_set_id: i64,
    pub class_id: i64,
    pub class_name: String,
    pub name: String,
    pub cost: i64,
    pub card_type: String,
    pub attack: Option<i64>,
    pub life: Option<i64>,
    pub keywords: BTreeSet<String>,
    pub support_level: String,
    pub is_collectible: bool,
    pub fanfare_effects: Vec<rules::EffectDefinition>,
    pub ability_keywords: BTreeSet<String>,
    pub tribe_id: i64,
    pub tribe_name: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Deck,
    Generated,
    Token,
    Reanimated,
    Returned,
    Transformed,
    Unknown,
}
impl Origin {
    pub fn generated(self) -> bool {
        matches!(self, Self::Generated | Self::Token | Self::Reanimated)
    }
    pub fn derived(self) -> bool {
        self.generated() || self == Self::Transformed
    }
}
impl Card {
    pub fn is_token(&self, origin: Option<Origin>) -> bool {
        self.card_set_id == 90000 || origin == Some(Origin::Token)
    }
    pub fn added_origin(&self) -> Origin {
        if self.is_token(None) {
            Origin::Token
        } else {
            Origin::Generated
        }
    }
    pub fn initial_eligible(&self) -> bool {
        self.is_collectible && !self.is_token(None)
    }
    pub fn reanimate_eligible(&self) -> bool {
        self.card_type == "随从"
    }
}
pub struct Repository {
    cards: BTreeMap<i64, Card>,
    pool: Vec<i64>,
    keyword_tokens: BTreeSet<i64>,
    pub snapshot: Value,
}
impl Repository {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let tx = db.transaction()?;
        let mut cards = BTreeMap::new();
        let mut pool = vec![];
        let mut keyword_tokens = BTreeSet::new();
        let mut stmt = tx.prepare(include_str!("cards.sql"))?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let parts = |i: usize| -> rusqlite::Result<Vec<String>> {
                Ok(r.get::<_, Option<String>>(i)?
                    .map(|v| v.split('\x1e').map(str::to_owned).collect())
                    .unwrap_or_default())
            };
            let c = Card {
                card_id: r.get(0)?,
                card_set_id: r.get(1)?,
                class_id: r.get(2)?,
                class_name: r.get(3)?,
                name: r.get(4)?,
                cost: r.get(5)?,
                card_type: r.get(6)?,
                attack: r.get(7)?,
                life: r.get(8)?,
                keywords: serde_json::from_str(&r.get::<_, String>(9)?)?,
                support_level: r.get(10)?,
                is_collectible: r.get(11)?,
                fanfare_effects: rules::parse_fanfare(&parts(12)?).0,
                tribe_id: r.get(13)?,
                tribe_name: r.get(14)?,
                ability_keywords: parts(15)?.into_iter().collect(),
            };
            if r.get::<_, i64>(16)? == 1
                && c.is_collectible
                && c.attack.is_some()
                && c.life.is_some()
                && matches!(c.support_level.as_str(), "basic" | "keyword")
            {
                pool.push(c.card_id);
            }
            if c.is_token(None) && c.card_type == "随从" && !c.ability_keywords.is_empty() {
                let printed = parts(12)?;
                let labels = printed
                    .iter()
                    .map(|text| {
                        let cleaned = rules::clean_printed_text(text);
                        let label = cleaned.strip_prefix('【')?.strip_suffix('】')?;
                        Some(
                            match label {
                                "虹吸" => "吸血",
                                other => other,
                            }
                            .to_owned(),
                        )
                    })
                    .collect::<Option<BTreeSet<_>>>();
                if labels.as_ref() == Some(&c.ability_keywords) {
                    keyword_tokens.insert(c.card_id);
                }
            }
            cards.insert(c.card_id, c);
        }
        pool.sort_by_key(|id| (cards[id].cost, *id));
        let snapshot=tx.query_row("SELECT source_url,fetched_at,sha256,card_count FROM source_imports ORDER BY id DESC LIMIT 1",[],|r|Ok(json!({"source_url":r.get::<_,String>(0)?,"fetched_at":r.get::<_,String>(1)?,"sha256":r.get::<_,String>(2)?,"card_count":r.get::<_,i64>(3)?}))).optional()?.unwrap_or(json!({}));
        Ok(Self {
            cards,
            pool,
            keyword_tokens,
            snapshot,
        })
    }
    pub fn get(&self, id: i64) -> Option<&Card> {
        self.cards.get(&id)
    }
    pub fn all_cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.values()
    }
    pub fn card_ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.cards.keys().copied()
    }
    pub fn cards_with_ability(&self, key: &str, collectible_only: bool) -> Vec<&Card> {
        self.all_cards()
            .filter(|c| (!collectible_only || c.is_collectible) && c.ability_keywords.contains(key))
            .collect()
    }
    pub fn training_pool(&self, class: Option<i64>, limit: Option<usize>) -> Vec<&Card> {
        self.pool
            .iter()
            .map(|id| &self.cards[id])
            .filter(|c| class.is_none_or(|i| c.class_id == 0 || c.class_id == i))
            .take(limit.unwrap_or(usize::MAX))
            .collect()
    }
}
pub fn validate_deck(deck: &[&Card], class: i64, player: usize) -> Result<(), String> {
    if !(1..=7).contains(&class) {
        return Err(format!(
            "Player {player} class_id must be one of [1, 2, 3, 4, 5, 6, 7]"
        ));
    }
    let bad = deck
        .iter()
        .filter(|c| !c.initial_eligible())
        .take(5)
        .map(|c| format!("{}({})", c.name, c.card_id))
        .collect::<Vec<_>>();
    if !bad.is_empty() {
        return Err(format!(
            "Player {player} deck contains non-collectible cards: {}",
            bad.join(", ")
        ));
    }
    let off = deck
        .iter()
        .filter(|c| c.class_id != 0 && c.class_id != class)
        .take(5)
        .map(|c| format!("{}({})", c.name, c.class_name))
        .collect::<Vec<_>>();
    if !off.is_empty() {
        return Err(format!(
            "Player {player} {} deck contains off-class cards: {}",
            CLASS_NAMES[class as usize],
            off.join(", ")
        ));
    }
    if deck.len() != 40 {
        return Err(format!(
            "Player {player} deck must contain exactly 40 cards, got {}",
            deck.len()
        ));
    }
    Ok(())
}

pub mod catalog;
pub mod import;
pub mod inventory;
pub mod native_env;
pub mod opening;
pub mod pfsp;
pub mod plans;
pub mod ppo;
pub mod qr;
pub mod registry;
pub mod reply;
pub mod reserve;
pub mod rng;
pub mod rulebook;
pub mod sample;
pub mod save;
pub mod tactics;
pub mod three;
pub mod three_opening;
