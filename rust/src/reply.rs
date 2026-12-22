//! Public reply review. Positions carry opposing board information and a
//! probability distribution only, never opposing hand identities or deck order.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

const MAGIC: i64 = 90031310;
const SNACK: i64 = 10732310;
const SWEET: i64 = 10733110;
const CAT: i64 = 10752110;
const BUFF_SEP: i64 = 10754110;
const BORED: i64 = 11032110;
const CHIMERA: i64 = 11034120;
const GARO: i64 = 10954120;
const BUFF: i64 = 10803310;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Body {
    key: i64,
    attack: i64,
    hp: i64,
    guard: bool,
    shield: bool,
    bane: bool,
    ready: bool,
    card: i64,
}
#[derive(Deserialize)]
struct Position {
    mine: Vec<Body>,
    foes: Vec<Body>,
    hp: i64,
    enemy_hp: i64,
    slots: i64,
    pp: i64,
    evo: i64,
    #[serde(default)]
    hand: i64,
    #[serde(default)]
    mana: i64,
    #[serde(default)]
    finisher: i64,
    #[serde(default)]
    barrier: i64,
    #[serde(default)]
    enemy_barrier: i64,
    #[serde(default = "full")]
    cap: i64,
}
fn full() -> i64 {
    20
}
#[derive(Deserialize)]
struct Card {
    card_id: i64,
    cost: i64,
    current_cost: i64,
    attack: Option<i64>,
    life: Option<i64>,
    #[serde(default)]
    keywords: Vec<String>,
}
impl Card {
    fn has(&self, k: &str) -> bool {
        self.keywords.iter().any(|s| s == k)
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Me {
    earth_sigils: i64,
    hand: Vec<Card>,
    deck_size: i64,
    max_mana: i64,
    board_size: i64,
    shadows: i64,
    emblem_count: i64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Foe {
    board_size: i64,
    emblem_count: i64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct View {
    hand: BTreeMap<i64, f64>,
}
impl View {
    fn chance(&self, c: i64) -> f64 {
        self.hand.get(&c).copied().unwrap_or(0.0)
    }
}
#[derive(Deserialize)]
struct Command {
    #[serde(rename = "type")]
    kind: String,
    hand_index: Option<usize>,
    target_id: Option<i64>,
    unit_id: Option<i64>,
    mode_id: Option<String>,
}
#[derive(Deserialize)]
struct Row {
    utility: f64,
    expected: f64,
    risk: f64,
    slots: Option<i64>,
}
#[derive(Deserialize)]
struct Pending {
    choice_kind: String,
    continuation_id: String,
}
#[derive(Deserialize)]
struct Choice {
    option_id: Option<String>,
}
type Plan = (i64, String);
type Scores = BTreeMap<i64, f64>;
type Plans = BTreeMap<i64, Plan>;
type Menu = Vec<(&'static str, f64)>;
#[derive(Deserialize)]
struct Query {
    position: Position,
    #[serde(default)]
    me: Me,
    #[serde(default)]
    foe: Foe,
    #[serde(default)]
    view: View,
    #[serde(default)]
    actions: BTreeMap<i64, Command>,
    #[serde(default)]
    rows: BTreeMap<i64, Row>,
    #[serde(default)]
    cid: i64,
    #[serde(default)]
    evolving: bool,
    #[serde(default)]
    paid: i64,
    request: Option<Pending>,
    plan: Option<Plan>,
    #[serde(default)]
    choices: Vec<(i64, Choice)>,
}
impl Query {
    fn visible(&self) -> i64 {
        self.position.foes.iter().map(|u| u.attack).sum()
    }
    fn future(&self, u: &Body) -> f64 {
        let p = &self.position;
        let mut bonus: f64 = 0.0;
        if p.slots != 0 && p.pp >= 5 && p.evo != 0 {
            bonus += 0.65 * self.view.chance(CAT)
        }
        if p.slots != 0 && p.pp >= 7 && p.evo == 3 {
            bonus += 2.0 * self.view.chance(BUFF_SEP)
        }
        u.attack as f64 + bonus.min(2.0)
    }
    fn trade(&self, card: &Card) -> f64 {
        let attack = card.attack.unwrap_or_default();
        let life = card.life.unwrap_or_default();
        if attack == 0 || life == 0 || card.has("威慑") {
            return 0.0;
        }
        let guard = card.has("守护");
        if !guard && self.visible() >= self.position.hp {
            return 0.0;
        }
        let mut best = 0.0_f64;
        for u in self.position.foes.iter().filter(|u| u.attack > 0) {
            let dies = !u.shield && attack >= u.hp;
            let removed = u.attack >= life || u.bane;
            let chance = if guard {
                0.80
            } else if removed {
                0.60
            } else if dies {
                0.08
            } else {
                0.19
            };
            let exchange = 0.32 * u.attack as f64 + if dies { 0.26 * self.future(u) } else { 0.0 };
            best = best.max(chance * exchange);
        }
        best.min(1.9)
    }
    fn clear(&self, damage: i64, random: bool, defense: bool) -> f64 {
        let foes = &self.position.foes;
        let value = foes
            .iter()
            .filter(|u| !u.shield || defense)
            .map(|u| {
                if u.hp <= damage {
                    0.42 * self.future(u) + 0.45
                } else {
                    0.08 * damage as f64
                }
            })
            .sum::<f64>();
        if random && !foes.is_empty() {
            value / foes.len() as f64
        } else {
            value
        }
    }
    // Order is significant: ties choose the first listed mode.
    fn options(&self, cid: i64, evolving: bool, paid: i64) -> Menu {
        let p = &self.position;
        let me = &self.me;
        let earth = me.earth_sigils;
        let free = (9 - p.hand + i64::from(!evolving)).max(0);
        let draw = 0.63 * 2.min(free).min((me.deck_size - 1).max(0)) as f64;
        let mana = 0.53 * (me.max_mana - p.mana + paid).clamp(0, 2) as f64;
        let ready = p.mine.iter().filter(|u| u.ready).count() as f64;
        let aoe = |d| self.clear(d, false, false);
        let hit = |d| self.clear(d, true, false);
        let face = |d| {
            if p.enemy_hp <= d && p.enemy_barrier == 0 {
                12.0
            } else {
                0.53 * d as f64
            }
        };
        let heal = |d| 0.5 * (p.cap - p.hp).min(d) as f64;
        match cid {
            SNACK => vec![
                (
                    "earth_sigils",
                    0.85 + if me.hand.iter().any(|c| c.card_id == CHIMERA) {
                        0.55
                    } else {
                        0.0
                    },
                ),
                (
                    "earth_rite_damage",
                    if earth >= 2 { aoe(2) - 0.35 } else { -2.0 },
                ),
            ],
            SWEET if earth != 0 => vec![("damage_all", aoe(3)), ("draw_two", draw)],
            10514120 => vec![
                ("add_fairies", 0.42 * free.min(2) as f64),
                ("restore_mana", mana),
                ("distribute_damage", hit(3)),
            ],
            BUFF => vec![
                ("damage", hit(3)),
                (
                    "reanimate",
                    if me.board_size < 5 && me.shadows != 0 {
                        0.94
                    } else {
                        0.0
                    },
                ),
                ("buff", 0.65 * ready + 0.2 * p.mine.len() as f64),
            ],
            10804110 => vec![
                (
                    "banish_followers",
                    aoe(99)
                        - p.mine
                            .iter()
                            .map(|u| 0.4 * u.attack as f64 + 0.45)
                            .sum::<f64>(),
                ),
                (
                    "banish_amulets",
                    0.7 * (self.foe.board_size - p.foes.len() as i64 - me.board_size
                        + p.mine.len() as i64) as f64,
                ),
                (
                    "banish_emblems",
                    0.7 * (self.foe.emblem_count - me.emblem_count) as f64,
                ),
            ],
            10823310 => vec![("damage", hit(4)), ("heal", heal(2))],
            10854110 if evolving => vec![("draw_two", draw), ("restore_two_mana", mana)],
            10854110 => vec![
                ("leader_swing", face(4) + heal(4)),
                ("board_and_ep", aoe(5) + 0.35),
            ],
            10864120 => vec![
                ("damage_followers", aoe(3)),
                ("damage_leader", face(3)),
                ("heal_leader", heal(3)),
            ],
            10944120 => vec![
                ("first", heal(3) + draw / 2.0),
                ("second", self.clear(4, false, true)),
            ],
            GARO => vec![
                (
                    "first",
                    if p.hp <= 2 {
                        -10.0
                    } else if p.foes.iter().any(|u| u.guard) {
                        0.4
                    } else {
                        face(8)
                    },
                ),
                ("second", aoe(8) + 0.8),
            ],
            11063310 => vec![
                ("mode1", hit(4) + 0.45),
                ("mode2", if p.hand > 1 { 1.15 } else { 0.7 }),
            ],
            _ => vec![],
        }
    }
    fn committed(&self) -> Option<i64> {
        let req = self.request.as_ref()?;
        let (cid, option) = self.plan.as_ref()?;
        if req.choice_kind != "mode" || req.continuation_id.split(':').next()? != cid.to_string() {
            return None;
        }
        self.choices
            .iter()
            .find(|(_, c)| c.option_id.as_ref() == Some(option))
            .map(|(k, _)| *k)
    }
    // Compute per-card values once with zero expected loss. Rows below scale
    // that common opportunity cost by their action-specific safety factor.
    fn reserve(&self, path: &Path) -> Result<Value, String> {
        if self.me.hand.is_empty()
            || !self
                .actions
                .values()
                .any(|c| matches!(c.kind.as_str(), "play_card" | "begin_fusion"))
        {
            return Ok(json!({"fusion":0.0,"costs":[]}));
        }
        let p = &self.position;
        let hand=self.me.hand.iter().enumerate().map(|(i,c)|json!({"entity_id":i,"cost":c.cost,"current_cost":c.current_cost,"card_id":c.card_id})).collect::<Vec<_>>();
        crate::reserve::evaluate(
            path,
            &json!({"hand":hand,"hp":p.hp,"enemy_hp":p.enemy_hp,"cap":p.cap,"finisher":p.finisher,
            "attack":p.mine.iter().map(|u|u.attack).sum::<i64>(),"expected":0.0,"risk":0.0,"utility":0.0}),
        )
    }
    fn review(&self, path: &Path) -> Result<(Scores, Plans), String> {
        let p = &self.position;
        let reserve = self.reserve(path)?;
        let mut scores = Scores::new();
        let mut plans = Plans::new();
        let end = self
            .actions
            .iter()
            .find(|(_, c)| c.kind == "end_turn")
            .map(|(&id, _)| id);
        let visible = self.visible();
        let mut free_magic = false;
        for (&id, c) in &self.actions {
            let row = self.rows.get(&id).ok_or("Missing candidate row")?;
            let evo = matches!(c.kind.as_str(), "evolve" | "super_evolve");
            let mut cid = 0;
            let mut paid = 0;
            let safe = if row.utility >= 90.0 {
                0.0
            } else {
                (1.0 - row.expected / p.hp.max(1) as f64).max(0.0) * (1.0 - row.risk)
            };
            let mut score = row.utility;
            if c.kind == "begin_fusion" {
                score -= 0.36 * safe * reserve["fusion"].as_f64().ok_or("Invalid fusion cost")?;
            }
            if evo {
                let card = p
                    .mine
                    .iter()
                    .find(|u| Some(u.key) == c.unit_id)
                    .map_or(0, |u| u.card);
                if matches!(card, 10514120 | SWEET | 10854110 | 10944120) {
                    cid = card
                }
            }
            if c.kind == "play_card" {
                let i = c.hand_index.ok_or("Missing hand index")?;
                let card = self.me.hand.get(i).ok_or("Invalid hand index")?;
                free_magic |= card.card_id == MAGIC && card.current_cost == 0;
                if c.mode_id.as_deref().unwrap_or("normal") == "normal" {
                    score -=
                        0.36 * safe * reserve["costs"][i].as_f64().ok_or("Invalid reserve cost")?;
                    cid = card.card_id;
                    paid = card.current_cost;
                    score += self.trade(card);
                    if cid == MAGIC {
                        let mut benefit = self.clear(3, true, false);
                        if p.slots == 0 && visible + p.evo < p.hp && p.pp >= 8 {
                            benefit -= 3.0 * self.view.chance(GARO)
                        }
                        score += if p.foes.is_empty() { -0.58 } else { benefit };
                        if let Some(k) = end
                            && p.barrier == 0
                            && paid == 0
                            && visible >= p.hp
                        {
                            let saved = p
                                .foes
                                .iter()
                                .filter(|u| u.hp <= 3 && !u.shield)
                                .map(|u| u.attack)
                                .sum::<i64>();
                            if saved != 0 {
                                score = score.max(
                                    self.rows.get(&k).ok_or("Missing end turn row")?.utility + 4.0,
                                )
                            }
                        }
                    }
                    if cid == BORED && p.hp == p.cap && p.foes.is_empty() {
                        score -= 0.32
                    }
                }
            }
            if cid != 0 {
                let menu = self.options(cid, evo, paid);
                if cid == 10823310 && self.me.board_size >= 2 {
                    score += menu.iter().map(|(_, value)| value).sum::<f64>();
                } else if let Some((name, value)) = menu
                    .into_iter()
                    .reduce(|a, b| if b.1 > a.1 { b } else { a })
                {
                    score += value;
                    plans.insert(id, (cid, format!("choose_one:{name}")));
                }
            }
            if c.kind == "attack"
                && let Some(key) = c.target_id
            {
                let target = p
                    .foes
                    .iter()
                    .find(|u| u.key == key)
                    .ok_or("Unknown attack target")?;
                if row.slots.ok_or("Missing projected slots")? > p.slots && p.slots > 0 {
                    score += 0.4 * (self.future(target) - target.attack as f64);
                }
            }
            scores.insert(id, score);
        }
        if let Some(k) = end
            && p.barrier == 0
            && visible >= p.hp
            && p.foes.len() == 1
            && p.foes[0].hp <= 3
            && !p.foes[0].shield
            && free_magic
        {
            *scores.get_mut(&k).ok_or("Missing pass action")? -= 6.0;
        }
        Ok((scores, plans))
    }
}

pub fn evaluate(path: &Path, input: &Value) -> Result<Value, String> {
    let q: Query = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let (scores, plans) = q.review(path)?;
    let options = q
        .options(q.cid, q.evolving, q.paid)
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    let future = q
        .position
        .foes
        .iter()
        .map(|u| q.future(u))
        .collect::<Vec<_>>();
    let trade = q.me.hand.iter().map(|c| q.trade(c)).collect::<Vec<_>>();
    Ok(
        json!({"future":future,"trade":trade,"options":options,"scores":scores,"plans":plans,"committed":q.committed()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> Value {
        json!({"position":{"mine":[],"foes":[{"key":1,"attack":3,"hp":2}],"hp":13,"enemy_hp":16,"slots":4,"pp":8,"evo":3},
            "me":{"earth_sigils":2,"hand":[{"card_id":BORED,"attack":3,"life":3,"cost":4,"current_cost":3}],"deck_size":20,"max_mana":4}})
    }
    #[test]
    fn pressure_and_trade() {
        let mut x = base();
        x["view"] = json!({"hand":{"10752110":1.0,"10754110":1.0}});
        let run = |v: &Value| evaluate(Path::new(""), v).unwrap();
        assert_eq!(run(&x)["future"][0], 5.0);
        assert!(run(&x)["trade"][0].as_f64().unwrap() > 0.0);
        x["position"]["hp"] = json!(3);
        x["position"]["pp"] = json!(4);
        assert_eq!(run(&x)["trade"][0], 0.0);
        assert_eq!(run(&x)["future"][0], 3.0);
    }
    #[test]
    fn modes_only_commit_exact_source() {
        let mut x = base();
        x["cid"] = json!(SNACK);
        x["request"] = json!({"choice_kind":"mode","continuation_id":"10732310:1"});
        x["plan"] = json!([SNACK, "choose_one:earth_sigils"]);
        x["choices"] = json!([[9,{"option_id":"choose_one:earth_sigils"}]]);
        let v = evaluate(Path::new(""), &x).unwrap();
        assert_eq!(v["committed"], 9);
        let opts = &v["options"];
        assert!(opts["earth_rite_damage"].as_f64() > opts["earth_sigils"].as_f64());
        x["plan"][0] = json!(1);
        assert!(evaluate(Path::new(""), &x).unwrap()["committed"].is_null());
    }
    #[test]
    fn avoid_pass_into_lethal() {
        let mut x = base();
        x["position"]["hp"] = json!(3);
        x["me"]["hand"] = json!([{"card_id":MAGIC,"current_cost":0,"cost":1}]);
        x["actions"] = json!({"0":{"type":"end_turn"},"1":{"type":"play_card","hand_index":0}});
        let row = json!({"utility":0.0,"expected":5.0,"risk":1.0});
        x["rows"] = json!({"0":row,"1":row});
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/cards.sqlite3");
        let v = evaluate(&path, &x).unwrap();
        assert_eq!(v["scores"]["0"], -6.0);
        assert_eq!(v["scores"]["1"], 4.0);
    }
}
