//! Public deck profiles and plan features from Three. Card text is a heuristic
//! for strategic potential only and does not resolve any card effects.
use crate::Repository;
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, sync::LazyLock};

pub const WIDTH: usize = 31;
pub type Traits = [bool; 5];
pub type Profile = [f64; 8];
pub type Profiles = BTreeMap<String, Profile>;

pub fn traits(s: &str) -> Traits {
    static DAMAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("相手のリーダーに.{0,6}ダメージ").unwrap());
    static HEAL: LazyLock<Regex> = LazyLock::new(|| Regex::new("リーダーを.{0,6}回復").unwrap());
    [
        s.contains("疾走") || DAMAGE.is_match(s),
        s.contains("守護") || s.contains("ドレイン") || HEAL.is_match(s),
        s.contains("引く"),
        s.contains("進化時"),
        s.contains("融合") || s.contains("クレスト"),
    ]
}

pub fn load_traits(path: &Path) -> rusqlite::Result<BTreeMap<i64, Traits>> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt=conn.prepare("SELECT c.card_id,st.text_jpn FROM cards c LEFT JOIN skill_texts st ON st.card_id=c.card_id ORDER BY c.card_id,st.position")?;
    let mut rows = stmt.query([])?;
    let tags = Regex::new("<[^>]*>").unwrap();
    let mut texts = BTreeMap::<i64, String>::new();
    while let Some(row) = rows.next()? {
        let text = row.get::<_, Option<String>>(1)?.unwrap_or_default();
        texts
            .entry(row.get(0)?)
            .or_default()
            .push_str(&tags.replace_all(&text, ""));
    }
    Ok(texts.into_iter().map(|(id, s)| (id, traits(&s))).collect())
}

pub fn profile(
    cards: &[(i64, i64, bool)],
    labels: &BTreeMap<i64, Traits>,
) -> Result<Profile, String> {
    if cards.is_empty() {
        return Err("empty deck profile".into());
    }
    let mut total = [0.; 8];
    for &(id, cost, body) in cards {
        let t = labels.get(&id).copied().unwrap_or_default();
        for (n, flag) in total
            .iter_mut()
            .zip([cost <= 2 && body, cost >= 6, body].into_iter().chain(t))
        {
            *n += u8::from(flag) as f64;
        }
    }
    Ok(total.map(|x| x / cards.len() as f64))
}

#[derive(Deserialize, Clone, Copy)]
pub struct Position {
    pub hp: f64,
    pub enemy_hp: f64,
    pub hand: f64,
    pub their_hand: f64,
}
#[derive(Deserialize, Clone, Copy)]
pub struct Player {
    pub evolution_points: f64,
    pub super_evolution_points: f64,
    #[serde(default)]
    pub max_mana: f64,
}

pub fn context(
    own: &str,
    pool: &Profiles,
    posterior: &BTreeMap<String, f64>,
    pos: Position,
    me: Player,
    foe: Player,
) -> Result<[f64; WIDTH - 5], String> {
    let own_profile = pool.get(own).ok_or("own deck not in pool")?;
    let mut result = [0.; WIDTH - 5];
    result[..8].copy_from_slice(&own_profile.map(|x| 3. * x));
    for (name, profile) in pool {
        let p = posterior.get(name).copied().unwrap_or(0.);
        for (total, v) in result[8..16].iter_mut().zip(profile) {
            *total += p * v;
        }
    }
    for v in &mut result[8..16] {
        *v *= 3.;
    }
    result[16..].copy_from_slice(&[
        posterior.get("other").copied().unwrap_or(0.),
        pos.hp / 20.,
        pos.enemy_hp / 20.,
        pos.hand / 9.,
        pos.their_hand / 9.,
        me.evolution_points / 2.,
        me.super_evolution_points / 2.,
        foe.evolution_points / 2.,
        foe.super_evolution_points / 2.,
        me.max_mana / 10.,
    ]);
    Ok(result)
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Evolve,
    SuperEvolve,
    PlayCard,
    EndTurn,
    Other,
}
#[derive(Deserialize)]
pub struct Row {
    pub x: Vec<f64>,
    pub expected: f64,
    pub cmd: Command,
    pub card_id: Option<i64>,
}

pub fn motives(
    pos: Position,
    row: &Row,
    foe: Player,
    labels: &BTreeMap<i64, Traits>,
) -> Result<[f64; 4], String> {
    let x = &row.x;
    if x.len() < 20 {
        return Err("plan feature vector needs at least 20 elements".into());
    }
    let face = x[17] * 10.;
    let own = x[2] * 20.;
    let enemy = x[3] * 20.;
    let heal = (x[0] * 20. - pos.hp).max(0.);
    let mut reserve = match row.cmd {
        Command::SuperEvolve => 1.5,
        Command::Evolve => 1.,
        _ => 0.,
    };
    let flags = if matches!(row.cmd, Command::PlayCard) {
        labels
            .get(&row.card_id.ok_or("play_card requires card_id")?)
            .copied()
            .unwrap_or_default()
    } else {
        [false; 5]
    };
    let [reach, sustain, draw, _, setup] = flags.map(|v| u8::from(v) as f64);
    let danger = (row.expected / pos.hp.max(1.)).min(1.);
    let pressure = (own / pos.enemy_hp.max(1.)).min(1.);
    let tax = pressure * (foe.evolution_points + foe.super_evolution_points).min(1.);
    reserve *= (1. - danger) * (1. - (face / pos.enemy_hp.max(1.)).min(1.));
    let safe = (1. - danger).max(0.);
    let finish = safe * (x[15] + setup + reach * pressure);
    Ok([
        0.55 * face + 0.18 * x[19] * 10. + 0.15 * x[18] * 10.,
        0.27 * (own - enemy) + 0.18 * x[4] * 5. + 0.6 * tax,
        0.4 * heal - 0.24 * row.expected + 0.5 * (draw + sustain) + 0.3 * (x[10] * 9. - pos.hand)
            - reserve
            + 0.65 * tax,
        finish + 0.3 * draw - 0.8 * reserve + 0.2 * face,
    ]
    .map(|x| x.clamp(-4., 4.)))
}

#[derive(Deserialize)]
struct Input {
    own: String,
    pool: BTreeMap<String, Vec<i64>>,
    posterior: BTreeMap<String, f64>,
    pos: Position,
    me: Player,
    foe: Player,
    #[serde(default)]
    rows: Vec<Row>,
}
pub fn evaluate(db_path: &Path, input: &Value) -> Result<Value, String> {
    let arg: Input = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let repo = Repository::open(db_path).map_err(|e| e.to_string())?;
    let labels = load_traits(db_path).map_err(|e| e.to_string())?;
    let mut profiles = Profiles::new();
    for (name, ids) in arg.pool {
        let cards = ids
            .iter()
            .map(|&id| {
                repo.get(id)
                    .map(|c| (id, c.cost, c.attack.is_some()))
                    .ok_or_else(|| format!("unknown card {id}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        profiles.insert(name, profile(&cards, &labels)?);
    }
    let ctx = context(
        &arg.own,
        &profiles,
        &arg.posterior,
        arg.pos,
        arg.me,
        arg.foe,
    )?;
    let rows = arg
        .rows
        .iter()
        .map(|r| motives(arg.pos, r, arg.foe, &labels))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"profiles":profiles,"context":ctx,"motives":rows,"traits":labels}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const POS: Position = Position {
        hp: 10.,
        enemy_hp: 18.,
        hand: 3.,
        their_hand: 4.,
    };
    const ME: Player = Player {
        evolution_points: 1.,
        super_evolution_points: 2.,
        max_mana: 5.,
    };
    #[test]
    fn japanese_traits() {
        assert_eq!(
            traits("相手のリーダーに3ダメージ。リーダーを2回復。引く進化時クレスト"),
            [true; 5]
        );
        assert_eq!(traits("相手のリーダーに1234567ダメージ"), [false; 5]);
        assert_eq!(traits("疾走ドレイン融合"), [true, true, false, false, true]);
    }
    #[test]
    fn public_profile_ignores_order_and_labels() {
        let mut cards = [(10001110, 1, true), (10052310, 2, false)];
        let labels = BTreeMap::new();
        let v = profile(&cards, &labels).unwrap();
        cards.reverse();
        assert_eq!(profile(&cards, &labels).unwrap(), v);
        let vector = |name: &str, foe: Profile| {
            context(
                name,
                &BTreeMap::from([(name.to_owned(), v), ("candidate".into(), foe)]),
                &BTreeMap::from([("other".into(), 1.)]),
                POS,
                ME,
                ME,
            )
            .unwrap()
        };
        assert_eq!(vector("x", v), vector("y", [0.; 8]));
        assert_eq!(vector("x", v).len(), 26);
    }
    #[test]
    fn reserve_matters_less_in_danger() {
        let delta = |expected| {
            let value = |cmd| {
                motives(
                    POS,
                    &Row {
                        x: vec![0.; 20],
                        expected,
                        cmd,
                        card_id: None,
                    },
                    ME,
                    &BTreeMap::new(),
                )
                .unwrap()[2]
            };
            value(Command::EndTurn) - value(Command::SuperEvolve)
        };
        assert!(delta(0.) > delta(POS.hp));
    }
}
