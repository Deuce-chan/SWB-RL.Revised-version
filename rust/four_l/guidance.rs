#[derive(serde::Deserialize)]
struct Guidance {
    tags: std::collections::HashMap<i64, [bool; 4]>,
    routes: std::collections::HashMap<String, std::collections::HashMap<String, f64>>,
    targets: Vec<i64>,
    names: Vec<String>,
    systems: std::collections::HashSet<i64>,
    early: Vec<i64>,
    keys: Vec<i64>,
    links: Vec<(i64, Vec<i64>, f32)>,
    weights: crate::three_opening::Features,
    mu: [f64; 30],
    sd: [f64; 30],
    w: [f64; 31],
}
fn guidance() -> &'static Guidance {
    static G: std::sync::OnceLock<Guidance> = std::sync::OnceLock::new();
    G.get_or_init(|| serde_json::from_str(include_str!("native/guidance.json")).unwrap())
}
impl Guidance {
    fn routes_l(
        &self,
        own: usize,
        leader: i64,
        second: bool,
        hand: &[(i64, i64)],
    ) -> Result<[f64; 16], String> {
        let scores = self
            .routes
            .get(&format!(
                "{}:{leader}:{}",
                self.names[own],
                u8::from(second)
            ))
            .ok_or("unsupported matchup")?;
        let value = |k: String| scores.get(&k).copied().unwrap_or(0.);
        let mut values = [0.; 16];
        for (mask, v) in values.iter_mut().enumerate() {
            let mut kept = vec![];
            let mut low = 0;
            for (j, &(id, cost)) in hand.iter().enumerate() {
                if mask & (1 << j) == 0 {
                    kept.push(id);
                    if cost <= 3 && !self.targets.contains(&id) {
                        low += 1;
                    }
                }
            }
            kept.sort_unstable();
            let mut keys = false;
            for (j, &id) in kept.iter().enumerate() {
                if j != 0 && kept[j - 1] == id {
                    continue;
                }
                *v += value(format!("card:{id}"));
                if kept.get(j + 1) == Some(&id) {
                    *v += value(format!("double:{id}"));
                }
                if self.targets.contains(&id) {
                    keys = true;
                    *v += value(format!("covered:{id}:{}", u8::from(low > 0)));
                }
                for k in j + 1..kept.len() {
                    if k == j + 1 || kept[k - 1] != kept[k] {
                        *v += value(format!("pair:{id}:{}", kept[k]));
                    }
                }
            }
            *v += value(format!("curve:{}:{}", low.min(2), u8::from(keys)));
        }
        let mean = values.iter().sum::<f64>() / 16.;
        Ok(values.map(|v| 1.6 * (3. * (v - mean)).tanh()))
    }
}
#[test]
fn route_matches_frozen_l_with_duplicate_cards() {
    let got = guidance()
        .routes_l(
            0,
            3,
            false,
            &[(10934110, 7), (10931310, 2), (10931310, 2), (11002110, 3)],
        )
        .unwrap();
    let expected = [
        -0.2853448630778212,
        0.6887325195242874,
        -0.2853448630778212,
        0.6887325195242874,
        -0.2853448630778212,
        0.6887325195242874,
        -0.7217126987043478,
        0.33060802709783066,
        -0.2853448630778212,
        0.6887325195242874,
        -0.5949330978752567,
        0.4909223857723546,
        -0.5949330978752567,
        0.4909223857723546,
        -0.5621379616995513,
        -0.5101769085253465,
    ];
    for (a, b) in got.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-10);
    }
}
impl Battle<'_> {
    fn values_l(&self, i: usize) -> (f64, f64) {
        if let Some(w) = self.winner() {
            let v = if w == i { 1000. } else { -1000. };
            return (v, v);
        }
        let g = guidance();
        let a = &self.state.players[i];
        let b = &self.state.players[1 - i];
        let mut x = [0f64; 30];
        x[0] = a.health as _;
        x[1] = b.health as _;
        x[2] = a.hand.len() as _;
        x[5] = b.hand.len() as _;
        for &(id, e) in &a.hand {
            x[3] += (self.repo.get(id).unwrap().cost - self.cost(id, e)).clamp(0, 4) as f64;
            x[4] += self.spellboosts.get(&e).copied().unwrap_or_default().min(6) as f64;
        }
        for (j, k) in [i, 1 - i].into_iter().enumerate() {
            let o = 6 + j * 4;
            for u in &self.boards[k] {
                if u.amulet {
                    if j == 0 {
                        x[17] += u.earth_sigil_count as f64;
                        x[18] += u.evidence_count as f64;
                    }
                    continue;
                }
                x[o] += u.attack as f64;
                x[o + 1] += u.health.min(6) as f64;
                x[o + 2] += g.systems.contains(&u.card_id) as u8 as f64;
                x[o + 3] += u.ward as u8 as f64;
            }
        }
        x[14] = a.evolution_points as _;
        x[15] = a.super_evolution_points as _;
        x[16] = a.extra_pp_available as u8 as _;
        x[17] = x[17].min(10.);
        x[18] = (x[18] - 1.).max(0.);
        x[19] = self.emblems[i].len() as _;
        x[20] = a.max_mana as _;
        x[21] = (x[10] + 4. - x[0]).max(0.);
        x[22] = b.evolution_points as _;
        x[23] = b.super_evolution_points as _;
        x[24] = self.emblems[1 - i].len() as _;
        x[25] = b.max_mana as _;
        x[26] = a.shadows as _;
        x[27] = b.shadows as _;
        x[28] = self.boards[i].len() as _;
        x[29] = self.boards[1 - i].len() as _;
        let force = |o: usize| 0.64 * x[o] + 0.35 * x[o + 1] + 1.4 * x[o + 2] + 0.6 * x[o + 3];
        let raw = 0.73 * x[0] - 0.71 * x[1] + 0.72 * (0.8 * x[2] + 0.16 * x[3] + 0.06 * x[4])
            - 0.33 * x[5]
            + force(6)
            - 1.27 * force(10)
            + 0.82 * x[14]
            + 1.18 * x[15]
            + 0.68 * x[16]
            + 0.24 * x[17]
            - 0.42 * x[18]
            + 0.64 * x[19]
            + 1.25 * x[20]
            - 2.5 * x[21];
        let learned = g.w[0]
            + (0..30)
                .map(|k| (x[k] - g.mu[k]) / g.sd[k] * g.w[k + 1])
                .sum::<f64>();
        (raw, 0.42 * raw + 3.5 * learned.clamp(-5., 5.))
    }
    pub fn guide_l(
        &self,
        log: &PublicLog,
        pool: &[(i64, [i64; 40])],
        own: usize,
        mask: &[u8; 112],
        out: &mut [f32; 1034],
    ) -> Result<usize, String> {
        use crate::plans::*;
        let g = guidance();
        let i = self.active();
        let p = &self.state.players[i];
        let q = &self.state.players[1 - i];
        if self.mulligan_pending() {
            let hand = p
                .hand
                .iter()
                .map(|&(id, _)| self.repo.get(id).unwrap())
                .collect::<Vec<_>>();
            let policy = crate::three_opening::OpeningPolicy {
                weights: g.weights.clone(),
            };
            let (_, probs) = policy.options(
                &hand,
                i != self.state.first_player,
                q.class_id,
                &g.names[own],
            )?;
            let routes = g.routes_l(
                own,
                q.class_id,
                i != self.state.first_player,
                &hand.iter().map(|c| (c.card_id, c.cost)).collect::<Vec<_>>(),
            )?;
            let top = probs.iter().copied().fold(0., f64::max);
            for (m, prob) in probs.into_iter().enumerate() {
                let o = 26 + 9 * (45 + m);
                out[o] = (prob / top).ln().max(-5.) as f32 + routes[m] as f32;
                let ids = hand
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| m & (1 << j) == 0)
                    .map(|(_, c)| c.card_id)
                    .collect::<Vec<_>>();
                let syn = g
                    .links
                    .iter()
                    .filter(|(id, s, _)| ids.contains(id) && s.iter().any(|a| ids.contains(a)))
                    .map(|v| v.2)
                    .fold(0., f32::max);
                let iso = (ids.contains(&10931310) && !ids.contains(&10934110)) as u8 as f32;
                let keys = ids.iter().filter(|id| g.keys.contains(id)).count() as f32;
                let cover = ids
                    .iter()
                    .filter(|id| !g.keys.contains(id) && self.repo.get(**id).unwrap().cost <= 3)
                    .map(|id| if g.early.contains(id) { 1. } else { 0.25 })
                    .fold(0., f32::max)
                    * keys.min(1.);
                out[o + 5..o + 9].copy_from_slice(&[syn, iso, cover, keys - cover]);
            }
            return Ok(0);
        }
        if self.state.phase != Phase::Main && self.fusion_target.is_none() {
            return Ok(0);
        }
        static LABELS: std::sync::OnceLock<std::collections::BTreeMap<i64, Traits>> =
            std::sync::OnceLock::new();
        if LABELS.get().is_none() {
            let _ = LABELS.set(
                load_traits(std::path::Path::new("data/cards.sqlite3"))
                    .map_err(|e| e.to_string())?,
            );
        }
        let labels = LABELS.get().unwrap();
        if self.fusion_target.is_some() {
            let value = |eid: u64| -> f32 {
                let Some(&(id, _)) = p.hand.iter().find(|h| h.1 == eid) else {
                    return 0.;
                };
                let cost = self.cost(id, eid);
                let partners = p
                    .hand
                    .iter()
                    .filter(|&&(c, e)| e != eid && self.cost(c, e) <= 2)
                    .count()
                    .min(3);
                let traits = labels.get(&id).copied().unwrap_or_default();
                0.12 + 0.13 * (self.repo.get(id).unwrap().cost - cost).clamp(0, 5) as f32
                    + (cost <= 1) as u8 as f32 * (0.12 + 0.06 * partners as f32)
                    + traits
                        .into_iter()
                        .zip([0.13, 0.12, 0.08, 0.10, 0.10])
                        .filter(|x| x.0)
                        .map(|x| x.1)
                        .sum::<f32>()
            };
            let space = (9usize.saturating_sub(p.hand.len()) as f32 / 2.).min(1.);
            for (j, &e) in self.queue.options.iter().enumerate().take(16) {
                out[26 + 9 * (45 + j)] = space
                    * if e != 0 {
                        -value(e) - 0.14 * self.queue.selected.len() as f32
                    } else if j + 1 == self.queue.options.len() {
                        0.
                    } else {
                        -0.25 * self.queue.selected.iter().copied().map(value).sum::<f32>()
                    };
            }
            return Ok(0);
        }
        let mut profiles = Profiles::new();
        let mut recipes = vec![];
        for (n, (leader, cards)) in pool.iter().enumerate() {
            let name = g.names[n].clone();
            profiles.insert(
                name.clone(),
                profile(
                    &cards
                        .iter()
                        .map(|id| {
                            let c = self.repo.get(*id).unwrap();
                            (*id, c.cost, c.attack.is_some())
                        })
                        .collect::<Vec<_>>(),
                    labels,
                )?,
            );
            recipes.push(crate::three::Recipe {
                name,
                leader: *leader,
                cards: cards.to_vec(),
            });
        }
        let mut mem = crate::three::Memory::new(q.class_id);
        mem.update(log.facts[1 - i].clone(), q.hand.len());
        let view = mem.estimate(&recipes, true, None)?;
        let mut request = self.public_request(&view, &serde_json::json!({}))?;
        request["pp_weight"] = serde_json::json!(0.);
        let result = crate::tactics::evaluate_request(&request)?;
        let pos = Position {
            hp: p.health as _,
            enemy_hp: q.health as _,
            hand: p.hand.len() as _,
            their_hand: q.hand.len() as _,
        };
        let [me, foe] = [p, q].map(|a| Player {
            evolution_points: a.evolution_points as _,
            super_evolution_points: a.super_evolution_points as _,
            max_mana: a.max_mana as _,
        });
        let post = serde_json::from_value(view["decks"].clone()).map_err(|e| e.to_string())?;
        for (k, v) in context(&g.names[own], &profiles, &post, pos, me, foe)?
            .into_iter()
            .enumerate()
        {
            out[k] = v as _;
        }
        // Four L strategic adjustments, using the same Japanese rules text as the profiles.
        static TEXT: std::sync::OnceLock<std::collections::BTreeMap<i64, String>> =
            std::sync::OnceLock::new();
        if TEXT.get().is_none() {
            let conn = rusqlite::Connection::open_with_flags(
                "data/cards.sqlite3",
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(|e| e.to_string())?;
            let mut stmt=conn.prepare("SELECT card_id,coalesce(text_jpn,'') FROM skill_texts ORDER BY card_id,position").map_err(|e|e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| e.to_string())?;
            let mut texts = std::collections::BTreeMap::<i64, String>::new();
            let tags = regex::Regex::new("<[^>]*>").unwrap();
            for row in rows {
                let (id, text) = row.map_err(|e| e.to_string())?;
                texts
                    .entry(id)
                    .or_default()
                    .push_str(&tags.replace_all(&text, ""));
            }
            let _ = TEXT.set(texts);
        }
        let text = |id: i64| TEXT.get().unwrap().get(&id).map_or("", String::as_str);
        let evidence = self.boards[i].iter().map(|u| u.evidence_count).sum::<u32>();
        let visible = self.boards[1 - i]
            .iter()
            .filter(|u| !u.amulet)
            .map(|u| u.attack)
            .sum::<i64>();
        let foes = self.boards[1 - i].iter().any(|u| !u.amulet);
        let danger =
            visible + request["position"]["evo"].as_i64().unwrap_or(0) >= p.health as i64 - 2;
        let wounded = p.max_health - p.health;
        let legal = self.legal();
        let act = legal.iter().any(|a| matches!(a, Action::ActivateAmulet(_)));
        let crest=legal.iter().any(|a|matches!(a,Action::Evolve(e) if self.boards[i].iter().any(|u|u.entity_id==*e&&text(u.card_id).contains("クレスト")&&text(u.card_id).contains("アクト"))));
        let burst = [
            (10834110, 8.),
            (10954120, 11.),
            (10644110, 8.),
            (11044110, 11.),
            (10924110, 7.),
        ]
        .into_iter()
        .map(|(id, d)| view["hand"][id.to_string()].as_f64().unwrap_or(0.) * d)
        .sum::<f64>();
        let reserve = ((burst + visible as f64 + 8. - p.health as f64) / 6.).clamp(0., 1.);
        let strategic = |a: Action| -> f64 {
            let mut d = 0.;
            match a {
                Action::PlayCard(k) => {
                    let (id, e) = p.hand[k];
                    let s = text(id);
                    let body = self.repo.get(id).unwrap().attack.is_some();
                    if s.contains("引く") && p.hand.len() <= 7 {
                        d += 0.35 + if act && p.mana >= 3 { 0.45 } else { 0. }
                    }
                    if s.contains("スペルブースト時") && s.contains("PPを") && s.contains("回復")
                    {
                        let threshold = s
                            .split_once("Xが")
                            .and_then(|(_, b)| b.split_once("以上"))
                            .and_then(|(v, _)| v.parse::<i64>().ok());
                        if threshold.is_some_and(|v| {
                            self.spellboosts.get(&e).copied().unwrap_or_default() >= v
                        }) {
                            d += if wounded >= 2 || p.hand.len() <= 5 {
                                1.8
                            } else {
                                0.1
                            }
                        } else if p.hand.len() >= 5 && !danger {
                            d -= 1.15
                        }
                    }
                    if s.contains("『神域の物証』")
                        && s.contains("場に出す")
                        && evidence > 0
                        && !danger
                    {
                        d -= (0.3 * evidence as f64
                            + 0.25 * self.boards[i].len().saturating_sub(2) as f64)
                            .min(1.35)
                    }
                    if s.contains("アクト】していたなら") {
                        d += if self.amulet_acted_turn[i] == Some(self.state.turn) && foes {
                            1.65
                        } else if danger {
                            -0.25
                        } else {
                            -1.6
                        }
                    }
                    if body && g.systems.contains(&id) {
                        d += if foes {
                            (0.3 * visible as f64).min(1.2)
                        } else {
                            0.12
                        };
                        if s.contains("リーダーを") && s.contains("回復") && !danger && !foes
                        {
                            d -= 1.2
                                + reserve
                                + if self.cost(id, e) == p.mana as i64 {
                                    0.45
                                } else {
                                    0.
                                }
                        }
                    }
                    if !body
                        && !foes
                        && s.contains("ランダム")
                        && s.contains("フォロワー")
                        && s.contains("ダメージ")
                        && !s.contains("引く")
                        && !s.contains("リーダー")
                    {
                        d -= 1.1
                    }
                }
                Action::ActivateAmulet(e) => {
                    for u in &self.boards[i] {
                        if u.entity_id == e {
                            if u.evidence_count > 0 {
                                d += if p.hand.len() < 9 { 0.85 } else { -0.8 }
                            }
                            if u.earth_sigil_count > 0 {
                                d += 0.28
                            }
                        }
                        let s = text(u.card_id);
                        if !u.amulet && s.contains("アクト】したとき") {
                            if s.contains("ダメージ") {
                                if foes {
                                    d += 0.8
                                }
                            } else if wounded > 0 {
                                d += 0.4
                            }
                        }
                    }
                    if crest {
                        d -= 1.2
                    }
                }
                Action::Evolve(e) | Action::SuperEvolve(e) => {
                    if let Some(u) = self.boards[i]
                        .iter()
                        .find(|u| u.entity_id == e && g.systems.contains(&u.card_id))
                    {
                        d += 0.5;
                        if act && text(u.card_id).contains("アクト") {
                            d += 1.45
                        }
                    }
                }
                Action::Attack(e, Some(t)) => {
                    if let (Some(u), Some(v)) = (
                        self.boards[i].iter().find(|u| u.entity_id == e),
                        self.boards[1 - i].iter().find(|u| u.entity_id == t),
                    ) {
                        if g.systems.contains(&v.card_id) && (u.attack >= v.health || u.bane) {
                            d += 1.15
                        }
                        if g.systems.contains(&u.card_id)
                            && !danger
                            && !u.barrier
                            && !u.super_evolved
                        {
                            d -= if v.bane || v.attack >= u.health {
                                1.65
                            } else {
                                0.65
                            }
                        }
                    }
                }
                Action::UseExtraPp if !foes && p.max_mana <= 2
                    && !p.hand.iter().any(|&(id, e)| {
                        self.repo.get(id).unwrap().attack.is_some()
                            && self.cost(id, e) == p.mana as i64 + 1
                    }) => {
                    d -= 1.35
                }
                _ => {}
            }
            d
        };
        let mut best = (f32::NEG_INFINITY, 0);
        for a in self.legal() {
            let k = self.slot(a);
            if mask[k] == 0 {
                continue;
            }
            let r = &result["rows"][k.to_string()];
            let (cmd, card_id) = match a {
                Action::PlayCard(j) | Action::PlayMode(j) => (Command::PlayCard, Some(p.hand[j].0)),
                Action::Evolve(_) => (Command::Evolve, None),
                Action::SuperEvolve(_) => (Command::SuperEvolve, None),
                Action::EndTurn => (Command::EndTurn, None),
                _ => (Command::Other, None),
            };
            let row = Row {
                cmd,
                card_id,
                x: serde_json::from_value(r["x"].clone()).map_err(|e| format!("slot {k}: {e}"))?,
                expected: r["expected"].as_f64().ok_or("expected")?,
            };
            let o = 26 + 9 * k;
            out[o] = (r["utility"].as_f64().ok_or("utility")? + strategic(a)) as f32;
            if out[o] > best.0 {
                best = (out[o], k)
            }
            out[o + 1..o + 5].copy_from_slice(&motives(pos, &row, foe, labels)?.map(|v| v as f32));
        }
        Ok(best.1)
    }
}
