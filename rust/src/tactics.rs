//! Evaluate public positions without stepping the underlying match. Projections
//! approximate direct changes only: they are not legal-action validation.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
const LIVE: i64 = 10753310;
const BUFF: i64 = 10803310;
const GARO: i64 = 10954120;
const IRAN: i64 = 10544110;
const TETRA: i64 = 10834110;
const SUBJECT: i64 = 10931110;
const LOVE: i64 = 10932310;
const STORM: [(i64, i64, i64); 5] = [
    (TETRA, 6, 5),
    (GARO, 8, 8),
    (10644110, 7, 5),
    (11044110, 10, 8),
    (10924110, 7, 4),
];
fn storm(id: i64) -> Option<(i64, i64)> {
    STORM.iter().find(|v| v.0 == id).map(|v| (v.1, v.2))
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Body {
    key: i64,
    attack: i64,
    hp: i64,
    guard: bool,
    hidden: bool,
    evolved: bool,
    shield: bool,
    bane: bool,
    drain: bool,
    protected: bool,
    card: i64,
    ready: bool,
}
fn cap() -> i64 {
    20
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Position {
    mine: Arc<Vec<Body>>,
    foes: Arc<Vec<Body>>,
    hp: i64,
    enemy_hp: i64,
    slots: i64,
    pp: i64,
    evo: i64,
    shadows: i64,
    #[serde(default)]
    hand: i64,
    #[serde(default)]
    their_hand: i64,
    #[serde(default)]
    mana: i64,
    #[serde(default)]
    finisher: i64,
    #[serde(default)]
    barrier: usize,
    #[serde(default)]
    enemy_barrier: usize,
    #[serde(default = "cap")]
    cap: i64,
    #[serde(default)]
    face: i64,
    #[serde(default)]
    spent: i64,
    #[serde(default)]
    sephy: bool,
    #[serde(default)]
    subjects: i64,
}
pub fn response_damage(p: &Position, cards: &[i64]) -> i64 {
    let guards = p.mine.iter().filter(|u| u.guard && !u.hidden).count();
    let mut possible = vec![];
    if guards == 0 {
        possible.push((None, false))
    }
    for (i, u) in p.foes.iter().enumerate() {
        for v in p
            .mine
            .iter()
            .filter(|v| !v.hidden && (guards == 0 || v.guard))
        {
            let dies = !u.shield && (v.attack >= u.hp || (v.bane && v.attack > 0));
            let removes = !v.shield && (u.attack >= v.hp || (u.bane && u.attack > 0));
            if (guards == 0 && dies) || (guards == 1 && removes) {
                possible.push((Some(i), dies));
                break;
            }
        }
    }
    let burn = cards.contains(&LIVE) && p.shadows >= 6 && p.pp >= 3;
    if possible.is_empty() {
        return if burn && p.barrier == 0 { 2 } else { 0 };
    }
    let mut best = 0;
    for (loss, opens) in possible {
        let units: Vec<_> = p
            .foes
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != loss)
            .map(|(_, u)| u)
            .collect();
        let free = p.slots + i64::from(opens);
        let mut lines = vec![(0, vec![])];
        if free != 0 {
            for &id in cards {
                if let Some((cost, power)) = storm(id)
                    && (id != GARO || p.enemy_hp > 2)
                {
                    lines.push((cost, vec![power]))
                }
            }
            if p.sephy {
                for (id, cost, bonus) in [(SUBJECT, 2, 0), (LOVE, 3, 1)] {
                    if !cards.contains(&id) {
                        continue;
                    }
                    let power = if p.subjects >= 5 { 5 } else { 2 } + bonus;
                    lines.push((cost, vec![power]));
                    if free >= 2 && cards.contains(&TETRA) {
                        lines.push((cost + 6, vec![5, power]))
                    }
                }
            }
        }
        for (cost, fresh) in lines {
            let bonus = if !fresh.is_empty() || units.iter().any(|u| !u.evolved) {
                p.evo
            } else {
                0
            };
            for buff in 0..=i64::from(cards.contains(&BUFF)) {
                let remaining = p.pp - cost - 2 * buff;
                if remaining < 0 {
                    continue;
                }
                let mut hits: Vec<_> = units
                    .iter()
                    .map(|u| u.attack)
                    .chain(fresh.iter().copied())
                    .map(|x| x + buff)
                    .collect();
                if let Some(v) = hits.iter_mut().max() {
                    *v += bonus
                }
                if burn && remaining >= 3 {
                    hits.push(2)
                }
                hits.sort_unstable();
                best = best.max(hits.iter().skip(p.barrier).sum());
            }
        }
    }
    best
}
type Cases = Vec<(Vec<i64>, f64)>;
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct View {
    hand: BTreeMap<i64, f64>,
    unknown: Option<usize>,
    known: BTreeMap<i64, usize>,
}
pub fn hypotheses(view: &View, p: &Position) -> Result<Cases, String> {
    let mut cases = vec![(vec![], 1.0)];
    let mut threats: Vec<_> = STORM.iter().map(|v| v.0).collect();
    threats.extend([LIVE, BUFF]);
    if p.sephy {
        threats.extend([SUBJECT, LOVE])
    }
    for id in threats {
        let Some(&chance) = view.hand.get(&id) else {
            continue;
        };
        if chance == 0.0 {
            continue;
        }
        if !(0.0..=1.0).contains(&chance) {
            return Err("Invalid threat probability".into());
        }
        let mut next: Cases = cases
            .iter()
            .map(|(cs, w)| {
                let mut c = cs.clone();
                c.push(id);
                (c, w * chance)
            })
            .collect();
        if chance < 1.0 {
            next.extend(cases.into_iter().map(|(cs, w)| (cs, w * (1.0 - chance))))
        }
        cases = next
    }
    if let Some(n) = view.unknown {
        cases.retain(|(cs, _)| cs.iter().filter(|id| !view.known.contains_key(id)).count() <= n)
    }
    let total = cases.iter().map(|x| x.1).sum::<f64>();
    if total <= 0.0 {
        return Err("Inconsistent known cards and unknown count".into());
    }
    for (_, w) in &mut cases {
        *w /= total
    }
    Ok(cases)
}

fn damage(u: &mut Body, hit: i64, bane: bool) {
    if hit <= 0 || u.protected {
        return;
    }
    if u.shield {
        u.shield = false
    } else if bane {
        u.hp = 0
    } else {
        u.hp -= hit
    }
}
#[derive(Deserialize)]
pub struct HandCard {
    card_id: i64,
    current_cost: i64,
    attack: Option<i64>,
    life: Option<i64>,
    #[serde(default)]
    keywords: Vec<String>,
}
#[derive(Deserialize)]
pub struct Command {
    #[serde(rename = "type")]
    kind: String,
    attacker_id: Option<i64>,
    target_id: Option<i64>,
    unit_id: Option<i64>,
    hand_index: Option<usize>,
    mode_id: Option<String>,
}
pub fn project(p: &Position, c: &Command, hand: &[HandCard]) -> Result<Position, String> {
    let mut q = p.clone();
    match c.kind.as_str() {
        "attack" => {
            let i = q
                .mine
                .iter()
                .position(|a| Some(a.key) == c.attacker_id)
                .ok_or("Unknown attacker")?;
            let mut a = Arc::make_mut(&mut q.mine).remove(i);
            a.hidden = false;
            a.ready = false;
            let hit = if let Some(id) = c.target_id {
                let j = q
                    .foes
                    .iter()
                    .position(|b| b.key == id)
                    .ok_or("Unknown target")?;
                let mut b = Arc::make_mut(&mut q.foes).remove(j);
                let hit = if b.shield || b.protected { 0 } else { a.attack };
                damage(&mut a, b.attack, b.bane);
                damage(&mut b, a.attack, a.bane);
                if b.hp > 0 {
                    Arc::make_mut(&mut q.foes).push(b)
                } else {
                    q.slots += 1;
                    q.shadows += 1
                }
                hit
            } else {
                q.face = if p.enemy_barrier > 0 { 0 } else { a.attack };
                q.enemy_barrier = p.enemy_barrier.saturating_sub(1);
                q.enemy_hp -= q.face;
                q.face
            };
            if a.drain {
                q.hp = q.cap.min(q.hp + hit)
            }
            if a.hp > 0 || c.target_id.is_none() {
                Arc::make_mut(&mut q.mine).push(a)
            }
        }
        "evolve" | "super_evolve" => {
            let extra = if c.kind == "super_evolve" { 3 } else { 2 };
            for u in Arc::make_mut(&mut q.mine)
                .iter_mut()
                .filter(|u| Some(u.key) == c.unit_id)
            {
                u.evolved = true;
                u.attack += extra;
                u.hp += extra;
                u.protected = extra == 3;
                if u.card == IRAN {
                    u.guard = false;
                    u.hidden = true
                }
            }
        }
        "play_card" => {
            let index = c.hand_index.ok_or("Missing hand index")?;
            let card = hand.get(index).ok_or("Invalid hand index")?;
            q.mana = (p.mana - card.current_cost).max(0);
            q.hand -= 1;
            q.spent = card.current_cost;
            if let Some(attack) = card.attack
                && c.mode_id.as_deref().unwrap_or("normal") == "normal"
            {
                let has = |k: &str| card.keywords.iter().any(|x| x == k);
                Arc::make_mut(&mut q.mine).push(Body {
                    key: -1,
                    attack,
                    hp: card.life.ok_or("Missing life")?,
                    guard: has("守护"),
                    hidden: has("威慑"),
                    ready: has("疾驰"),
                    card: card.card_id,
                    ..Default::default()
                });
                if storm(card.card_id).is_some() {
                    q.finisher = hand
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != index)
                        .filter_map(|(_, v)| storm(v.card_id))
                        .map(|x| x.1)
                        .max()
                        .unwrap_or(0)
                }
            }
        }
        _ => {}
    }
    Ok(q)
}
#[derive(Serialize)]
pub struct Evaluation {
    utility: f64,
    risk: f64,
    expected: f64,
    x: [f64; 20],
    slots: i64,
    worst: i64,
}
fn ready(p: &Position) -> f64 {
    p.mine
        .iter()
        .filter(|u| u.ready)
        .map(|u| u.attack)
        .sum::<i64>() as f64
}
#[derive(Clone, Copy, Default)]
struct Terms {
    tempo_plan: f64,
    risk: f64,
    remaining: f64,
    spent: f64,
    lethal: bool,
}
impl Terms {
    fn base(self, weight: f64) -> f64 {
        (1. - self.risk) * (self.tempo_plan + 0.12 * self.remaining) - 9. * self.risk
            + 0.12 * self.spent * weight
    }
    fn finish(self, base: f64, expected: f64) -> f64 {
        if self.lethal {
            100.
        } else if self.risk >= 1. - 1e-9 {
            base + (0.25 * self.tempo_plan - 0.05 * expected)
        } else {
            base
        }
    }
}
fn utilities(group: [Terms; 4], weight: f64) -> [f64; 4] {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        return unsafe { packed_utilities(&group, weight) };
    }
    group.map(|t| t.base(weight))
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn packed_utilities(group: &[Terms; 4], weight: f64) -> [f64; 4] {
    use std::arch::x86_64::*;
    macro_rules! field {
        ($name:ident) => {
            _mm256_setr_pd(
                group[0].$name,
                group[1].$name,
                group[2].$name,
                group[3].$name,
            )
        };
    }
    let risk = field!(risk);
    let pct = _mm256_set1_pd(0.12);
    let plan = _mm256_add_pd(field!(tempo_plan), _mm256_mul_pd(pct, field!(remaining)));
    let safe = _mm256_mul_pd(_mm256_sub_pd(_mm256_set1_pd(1.), risk), plan);
    let penalty = _mm256_mul_pd(_mm256_set1_pd(9.), risk);
    let spent = _mm256_mul_pd(_mm256_mul_pd(pct, field!(spent)), _mm256_set1_pd(weight));
    let mut result = [0.; 4];
    // Store four f64 values without contraction to a fused multiply-add.
    unsafe {
        _mm256_storeu_pd(
            result.as_mut_ptr(),
            _mm256_add_pd(_mm256_sub_pd(safe, penalty), spent),
        );
    }
    result
}
pub fn evaluate(p: &Position, cases: &Cases, weight: f64) -> Evaluation {
    let (mut ev, t) = features(p, cases);
    ev.utility = t.finish(t.base(weight), ev.expected);
    ev
}
fn features(p: &Position, cases: &Cases) -> (Evaluation, Terms) {
    let mut expected = 0.0;
    let mut risk = 0.0;
    let mut worst = 0;
    for (cards, w) in cases {
        let d = response_damage(p, cards);
        expected += d as f64 * w;
        if d >= p.hp {
            risk += w
        }
        if *w > 0.0 {
            worst = worst.max(d)
        }
    }
    let ours = p.mine.iter().map(|u| u.attack).sum::<i64>() as f64;
    let theirs = p.foes.iter().map(|u| u.attack).sum::<i64>() as f64;
    let ready = ready(p);
    let end_hit = if p.enemy_barrier > 0 {
        0.0
    } else {
        8.0 * p
            .mine
            .iter()
            .filter(|u| u.card == IRAN && u.evolved)
            .count() as f64
    };
    let pressure = ((ours + p.finisher as f64 + end_hit) / p.enemy_hp.max(1) as f64).min(1.0);
    let tempo = (ours - theirs) * 0.19
        + 0.09 * p.mine.iter().map(|u| u.hp).sum::<i64>() as f64
        + 0.14 * (p.hand - p.their_hand) as f64;
    let plan = pressure * 2.0 + 0.45 * end_hit + 0.85 * p.face as f64 + 0.16 * ready;
    let terms = Terms {
        tempo_plan: tempo + plan,
        risk,
        remaining: p.hp as f64 - expected,
        spent: p.spent as f64,
        lethal: p.enemy_hp <= 0,
    };
    let x = [
        p.hp as f64 / 20.0,
        p.enemy_hp as f64 / 20.0,
        ours / 20.0,
        theirs / 20.0,
        p.mine.len() as f64 / 5.0,
        p.foes.len() as f64 / 5.0,
        p.slots as f64 / 5.0,
        p.mana as f64 / 10.0,
        p.pp as f64 / 11.0,
        p.evo as f64 / 3.0,
        p.hand as f64 / 9.0,
        p.their_hand as f64 / 9.0,
        p.finisher as f64 / 10.0,
        risk,
        expected / 20.0,
        pressure,
        u8::from(p.mine.iter().any(|u| u.guard)) as f64,
        p.face as f64 / 10.0,
        end_hit / 10.0,
        ready / 10.0,
    ];
    (
        Evaluation {
            utility: 0.,
            risk,
            expected,
            x,
            slots: p.slots,
            worst,
        },
        terms,
    )
}
#[derive(Deserialize)]
pub struct Request {
    position: Position,
    #[serde(default)]
    view: View,
    #[serde(default)]
    cards: Vec<i64>,
    #[serde(default)]
    actions: BTreeMap<i64, Command>,
    #[serde(default)]
    hand: Vec<HandCard>,
    #[serde(default)]
    prior: BTreeMap<i64, f64>,
    pp_weight: Option<f64>,
    predictions: Option<BTreeMap<i64, [f64; 3]>>,
}
#[derive(Serialize)]
struct Row<'a> {
    #[serde(flatten)]
    eval: Evaluation,
    kind: &'a str,
    prior: f64,
    score: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    prediction: Option<[f64; 3]>,
}
fn rank<'a>(
    r: &'a Request,
    cases: &Cases,
    projected: &BTreeMap<i64, Position>,
) -> Result<BTreeMap<i64, Row<'a>>, String> {
    let p = &r.position;
    let weight = r.pp_weight.unwrap_or(1.0);
    let mut rows = BTreeMap::new();
    let mut pending = r.actions.iter();
    loop {
        let group: [Option<_>; 4] = std::array::from_fn(|_| {
            pending.next().map(|(&id, cmd)| {
                let (ev, t) = features(&projected[&id], cases);
                (id, cmd, ev, t)
            })
        });
        if group[0].is_none() {
            break;
        }
        let base = utilities(
            std::array::from_fn(|i| group[i].as_ref().map(|r| r.3).unwrap_or_default()),
            weight,
        );
        for ((id, command, mut eval, terms), value) in group.into_iter().flatten().zip(base) {
            eval.utility = terms.finish(value, eval.expected);
            match command.kind.as_str() {
                "end_turn" => eval.utility -= 0.13 * p.mana as f64 * weight + 0.25 * ready(p),
                "use_extra_pp" => eval.utility -= 0.1,
                _ => {}
            }
            let prediction = r
                .predictions
                .as_ref()
                .map(|map| map.get(&id).copied().ok_or("Missing action prediction"))
                .transpose()?;
            if let Some([win, harm, surviving]) = prediction {
                eval.utility += 2.0 * win - harm + surviving
            }
            rows.insert(
                id,
                Row {
                    eval,
                    kind: &command.kind,
                    prior: r.prior.get(&id).copied().unwrap_or(0.0),
                    score: 0.0,
                    prediction,
                },
            );
        }
    }
    let avoidable = rows.values().any(|r| r.eval.risk < 1.0 - 1e-9);
    for row in rows.values_mut() {
        if avoidable && row.eval.risk >= 1.0 - 1e-9 && row.eval.utility < 90.0 {
            row.eval.utility -= 12.0
        }
        row.score = row.eval.utility + 0.32 * row.prior.clamp(-5.0, 0.0)
    }
    Ok(rows)
}
fn projections(r: &Request) -> Result<BTreeMap<i64, Position>, String> {
    r.actions
        .iter()
        .map(|(&id, cmd)| Ok((id, project(&r.position, cmd, &r.hand)?)))
        .collect()
}

fn select(rows: &BTreeMap<i64, Row<'_>>) -> Result<i64, String> {
    // The map is ordered by numeric slot, so ties retain the smaller action.
    let mut best = None;
    let mut high = f64::NEG_INFINITY;
    for (&id, row) in rows {
        if !row.score.is_finite() {
            return Err("invalid score".into());
        }
        if row.score > high {
            best = Some(id);
            high = row.score;
        }
    }
    best.ok_or_else(|| "no legal moves".into())
}

pub(crate) fn advice(input: Value, actor: usize, turn: u32) -> Result<Value, String> {
    let r: Request = serde_json::from_value(input).map_err(|e| e.to_string())?;
    let cases = hypotheses(&r.view, &r.position)?;
    let projected = projections(&r)?;
    let rows = rank(&r, &cases, &projected)?;
    let pick = select(&rows)?;
    let neutral = hypotheses(&View::default(), &r.position)?;
    let without = if cases == neutral {
        pick
    } else {
        select(&rank(&r, &neutral, &projected)?)?
    };
    let best = &rows[&pick].eval;
    let safest = rows.values().map(|r| r.eval.risk).fold(1., f64::min);
    let risk = best.risk;
    let label = if best.utility > 90. {
        "lethal"
    } else if risk >= 0.99999 {
        "no_safe_reply"
    } else if risk > safest + 0.00001 {
        "accept_risk"
    } else if r.position.slots == 0
        && best.slots == 0
        && rows
            .values()
            .any(|r| r.eval.slots != 0 && r.eval.expected > best.expected)
    {
        "lock"
    } else if rows.values().any(|r| r.eval.risk > risk) {
        "care"
    } else if risk > 0. {
        "residual_risk"
    } else {
        "tempo"
    };
    Ok(
        json!({"actor":actor,"turn":turn,"action":pick,"without":without,"label":label,"chosen":rows[&pick],"alternative":rows[&without],"safest":safest}),
    )
}

pub fn evaluate_request(input: &Value) -> Result<Value, String> {
    let r: Request = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let p = &r.position;
    let cases = hypotheses(&r.view, p)?;
    let projected = projections(&r)?;
    let rows = rank(&r, &cases, &projected)?;
    Ok(
        json!({"damage":response_damage(p,&r.cards),"cases":cases,"evaluation":evaluate(p,&cases,r.pp_weight.unwrap_or(1.0)),"projected":projected,"rows":rows}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn exact_batch_scores() {
        for seed in 0..256 {
            let group = std::array::from_fn(|i| {
                let x = (seed + i) as f64;
                super::Terms {
                    tempo_plan: x / 7.,
                    risk: x / 255.,
                    remaining: 17. - x / 3.,
                    spent: x / 11.,
                    lethal: i == 3,
                }
            });
            let actual = super::utilities(group, 0.92);
            assert_eq!(
                actual.map(f64::to_bits),
                group.map(|t| t.base(0.92).to_bits())
            );
        }
    }
    use super::*;
    #[test]
    fn crest_and_slot() {
        let mut p:Position=serde_json::from_value(json!({"mine":[],"foes":[],"slots":2,"hp":13,"enemy_hp":16,"pp":8,"evo":3,"shadows":6,"sephy":true,"subjects":5})).unwrap();
        assert_eq!(response_damage(&p, &[TETRA, SUBJECT]), 13);
        p.slots = 1;
        assert_eq!(response_damage(&p, &[TETRA, SUBJECT]), 8);
        p.slots = 2;
        p.pp = 9;
        assert_eq!(response_damage(&p, &[TETRA, LOVE]), 14);
    }
    #[test]
    fn threat_changes_choice() {
        for (chance, attack_face) in [(0.001, true), (0.95, false)] {
            let result=evaluate_request(&json!({"position":{"mine":[{"key":7,"attack":3,"hp":5,"ready":true}],"foes":[{"key":1,"attack":3,"hp":1}],"slots":4,"hp":12,"enemy_hp":16,"pp":8,"evo":3,"shadows":6},"view":{"hand":{"10954120":chance}},"actions":{"0":{"type":"attack","attacker_id":7},"1":{"type":"attack","attacker_id":7,"target_id":1}}})).unwrap();
            let rows = &result["rows"];
            assert_eq!(rows["1"]["risk"], 0.0);
            assert_eq!(
                rows["0"]["score"].as_f64() > rows["1"]["score"].as_f64(),
                attack_face
            );
        }
    }
}
