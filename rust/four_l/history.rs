// Observable RL actions only. Store public identities before their entities leave.
// A pending choice never reveals private target cards or discarded materials.
type LoggedAction = ((usize, usize, i64, i64), i64, u64, u64);
type HistoryRecord = (i64, u32, u8, u8, &'static str);
#[derive(Clone, Default)]
pub struct PublicLog {
    revealed_additions: std::collections::BTreeSet<u64>,
    hidden_banish: std::collections::BTreeSet<u64>,
    facts: [Vec<crate::three::Fact>; 2],
    private_hand: std::collections::VecDeque<bool>,
    metadata: std::collections::VecDeque<Option<(&'static str, String)>>,
    actions: std::collections::VecDeque<LoggedAction>,
    records: [Vec<HistoryRecord>; 6],
    this_turn: [usize; 2],
    last: u32,
}
impl PublicLog {
    fn push(&mut self, item: (usize, usize, i64, i64)) {
        if self.actions.len() == 32 {
            self.actions.pop_front();
            self.metadata.pop_front();
            self.private_hand.pop_front();
        }
        self.actions.push_back((item, 0, 0, 0));
        self.metadata.push_back(None);
        self.private_hand.push_back(false);
    }
    pub fn advance(&mut self, g: &mut Battle<'_>, id: usize) -> Result<(), String> {
        let i = g.active();
        let turn = g.state.turn;
        let p = &g.state.players[i];
        let card = |eid: u64| {
            g.boards
                .iter()
                .flatten()
                .find(|u| u.entity_id == eid)
                .map_or(0, |u| u.card_id)
        };
        let mut event = None;
        let mut played_mode = None;
        let mut refs = (0, 0);
        let mut amount = 0;
        if let Some(e) = g.fusion_target {
            let n = g.queue.selected.len();
            if n > 0 && id == 45 + g.queue.required - n {
                let cid = p
                    .hand
                    .iter()
                    .find(|h| h.1 == e)
                    .ok_or("missing fusion source")?
                    .0;
                event = Some((51, i, cid, 0));
                amount = n;
                refs.0 = e;
            }
        }
        if g.state.phase == Phase::Main {
            g.visit_legal(|a| {
                if g.slot(a) == id {
                    refs = match a {
                        Action::Attack(e, t) => (e, t.unwrap_or(0)),
                        Action::Evolve(e) | Action::SuperEvolve(e) | Action::ActivateAmulet(e) => {
                            (e, 0)
                        }
                        Action::PlayCard(j) | Action::PlayMode(j) => (p.hand[j].1, 0),
                        _ => (0, 0),
                    };
                    played_mode = match a {
                        Action::PlayCard(_) => Some("normal".to_owned()),
                        Action::PlayMode(j) => g.programs[&p.hand[j].0]
                            .enhancements
                            .range(..=p.mana)
                            .next_back()
                            .map(|(_, v)| v.clone()),
                        _ => None,
                    };
                    event = match a {
                        Action::PlayCard(k) | Action::PlayMode(k) => Some((4, i, p.hand[k].0, 0)),
                        Action::Attack(e, t) => Some((11, i, card(e), t.map_or(0, card))),
                        Action::ActivateAmulet(e) => Some((64, i, card(e), 0)),
                        Action::Evolve(e) => Some((8, i, card(e), 0)),
                        Action::SuperEvolve(e) => Some((9, i, card(e), 0)),
                        Action::EndTurn => Some((2, i, 0, 0)),
                        _ => None,
                    };
                }
            });
        }
        g.queue.events_l = Some(Vec::new());
        g.queue.source_l = refs.0;
        let result = g.step(id);
        let observed = g.queue.events_l.take().unwrap();
        result?;
        if let Some(e) = event {
            let kind = match e.0 {
                4 => "card_played",
                51 => "card_fused",
                8 | 9 => "follower_evolved",
                _ => "",
            };
            if !kind.is_empty() {
                self.facts[i].push((kind.into(), Some(e.2), amount));
            }
            self.push(e);
            *self.metadata.back_mut().unwrap() = played_mode.clone().map(|m| ("mode_id", m));
            *self.actions.back_mut().unwrap() = (e, amount as i64, refs.0, refs.1);
        }
        if self.last != g.state.turn {
            self.this_turn = [0; 2];
            self.last = g.state.turn;
        }
        let mut started = false;
        for ObservedL {
            private_hand,
            meta,
            kind,
            owner,
            card,
            entity,
            value,
            turn: at,
            source,
        } in observed
        {
            // Internal visibility tags are normalized before the frozen event vocabulary.
            let kind = match kind {
                1001 => {
                    self.revealed_additions.insert(entity);
                    19
                }
                1002 => {
                    self.hidden_banish.insert(entity);
                    18
                }
                other => other,
            };
            started |= kind == 1;
            if matches!(kind, 65 | 21 | 41) {
                self.facts[owner].push((
                    if kind == 65 {
                        "faith_placed"
                    } else {
                        "card_returned_to_hand"
                    }
                    .into(),
                    Some(card),
                    1,
                ));
            }
            if matches!(kind, 22 | 23 | 52 | 53)
                || (kind == 18 && self.hidden_banish.contains(&entity))
            {
                self.facts[owner].push(("hidden_exit".into(), None, 1));
            }
            if kind == 19 && self.revealed_additions.contains(&entity) {
                self.facts[owner].push(("known".into(), Some(card), 1));
            }
            if matches!(kind, 5 | 15 | 16) {
                let (origin, parent) = g.queue.hand_origins.get(&entity).copied().unwrap_or((1, 0));
                let cause = if kind != 5 {
                    "destroy"
                } else if event.is_some_and(|e| e.0 == 4 && e.2 == card) {
                    "play"
                } else if origin == 4 {
                    "reanimate"
                } else {
                    "summon"
                };
                let group = match kind {
                    5 => 4,
                    16 => 2,
                    _ => 0,
                } + owner;
                self.records[group].push((card, at, origin, parent, cause));
                if kind == 15 && at == g.state.turn {
                    self.this_turn[owner] += 1;
                }
            }
            let target = matches!(kind, 13 | 14 | 34 | 36 | 79 | 80 | 81);
            let item = if target {
                (kind, owner, 0, card)
            } else {
                (kind, owner, card, 0)
            };
            self.push(item);
            *self.private_hand.back_mut().unwrap() = private_hand;
            *self.metadata.back_mut().unwrap() = if kind == 5
                && refs.0 == entity
                && event.is_some_and(|e| e.0 == 4 && e.2 == card)
            {
                played_mode.clone().map(|m| ("mode_id", m))
            } else {
                meta
            };
            *self.actions.back_mut().unwrap() = (
                item,
                value,
                if target { source } else { entity },
                if target { entity } else { 0 },
            );
        }
        if !started && turn != g.state.turn && g.winner().is_none() {
            self.push((1, g.active(), 0, 0));
        }
        Ok(())
    }
    pub fn encode(
        &self,
        g: &Battle<'_>,
        vocab: &std::collections::HashMap<i64, u32>,
        row: &mut [f32],
    ) {
        let i = g.active();
        let ix = |id: &i64| vocab.get(id).copied().unwrap_or_default() as f32;
        let reference = |eid: u64| -> f32 {
            if eid == 0 {
                return 0.;
            }
            for (side, k) in [i, 1 - i].into_iter().enumerate() {
                if let Some(n) = g.boards[k].iter().position(|u| u.entity_id == eid) {
                    return (1 + side * 5 + n) as f32;
                }
            }
            g.state.players[i]
                .hand
                .iter()
                .position(|h| h.1 == eid)
                .map_or(0., |n| (11 + n) as f32)
        };
        for (z, &((event, owner, src, dst), amount, source, target)) in
            self.actions.iter().rev().enumerate()
        {
            let j = 31 - z;
            use sha2::{Digest, Sha256};
            let name = EVENT_NAMES_L[event];
            let hidden = owner != i
                && (matches!(event, 3 | 22 | 23 | 36 | 52 | 53)
                    || (event == 19 && !self.revealed_additions.contains(&source))
                    || (event == 18 && self.hidden_banish.contains(&source))
                    || (event == 37
                        && matches!(
                            g.queue.causes_l.get(&source).copied(),
                            Some("discard" | "overdraw")
                        )));
            let hidden = hidden || (owner != i && self.private_hand[j + self.actions.len() - 32]);
            let origin_index = g.queue.hand_origins.get(&source).map_or(1, |x| x.0) as usize;
            let origin = [
                "unknown",
                "deck",
                "generated",
                "token",
                "reanimated",
                "returned",
                "transformed",
                "unknown",
            ]
            .get(origin_index)
            .copied()
            .unwrap_or("unknown");
            let mut metadata = match event {
                5 | 6 | 19 | 23 | 63 => serde_json::json!({"origin":origin}),
                89 => serde_json::json!({"cause":"effect"}),
                93 => serde_json::json!({"cause":"countdown"}),
                40 => {
                    let parent = g.queue.hand_origins.get(&source).map_or(1, |x| x.1) as usize;
                    let label = [
                        "unknown",
                        "deck",
                        "generated",
                        "token",
                        "reanimated",
                        "returned",
                        "transformed",
                        "unknown",
                    ]
                    .get(parent)
                    .copied()
                    .unwrap_or("unknown");
                    serde_json::json!({"origin":"reanimated","source_origin":label})
                }
                41 => serde_json::json!({"cause":"return_from_graveyard","origin":origin}),
                42 => serde_json::json!({"cause":"summon_from_graveyard","origin":origin}),
                43 => serde_json::json!({"cause":"banish_from_graveyard"}),
                37 => {
                    let cause = if let Some(&cause) = g.queue.causes_l.get(&source) {
                        cause
                    } else if g.repo.get(src).is_some_and(|c| c.card_type == "法术") {
                        "spell_resolved"
                    } else {
                        "destroy"
                    };
                    serde_json::json!({"cause":cause,"origin":origin})
                }
                _ => serde_json::json!({}),
            };
            if let Some(Some((key, value))) = self.metadata.iter().rev().nth(z) {
                metadata[*key] = serde_json::json!(value);
            }
            let public_meta = matches!(event,4..=9|15|16|18|21|22|37|41..=43|62..=64|88|89);
            let metadata = if hidden || (owner != i && !public_meta) {
                serde_json::json!({})
            } else {
                metadata
            };
            let hash = Sha256::digest(serde_json::to_vec(&(name, metadata)).unwrap());
            let off = 14253 + 5 * j;
            row[off] = 1.;
            for k in 0..4 {
                row[off + k + 1] = hash[k] as f32;
            }
            row[14157 + j] = amount.clamp(-40, 40) as f32 / 40.;
            row[14189 + j] = if hidden { 0. } else { reference(source) };
            row[14221 + j] = if hidden { 0. } else { reference(target) };
            row[14093 + j] = event as f32;
            row[14125 + j] = if owner == i { 1. } else { 2. };
            row[15757 + 71 + j] = if hidden { 0. } else { ix(&src) };
            row[15757 + 103 + j] = if hidden { 0. } else { ix(&dst) };
        }
        for (side, k) in [i, 1 - i].into_iter().enumerate() {
            row[28 * side + 14] = self.this_turn[k] as f32 / 10.;
            for kind in 0..3 {
                let group = side + kind * 2;
                use sha2::{Digest, Sha256};
                for (z, &(id, turn, origin, parent, cause)) in
                    self.records[k + kind * 2].iter().rev().take(16).enumerate()
                {
                    let j = group * 16 + 15 - z;
                    row[15757 + 1194 + j] = ix(&id);
                    let off = 14413 + 9 * j;
                    row[off..off + 3].copy_from_slice(&[1., (kind + 1) as f32, (side + 1) as f32]);
                    row[off + 7] = turn as f32 / 200.;
                    let data = if kind == 2 {
                        serde_json::to_vec(cause)
                    } else {
                        let token = g.repo.get(id).is_some_and(|c| c.card_set_id == 90000);
                        row[off + 3..off + 7].copy_from_slice(&[
                            origin as f32,
                            parent as f32,
                            (origin != 1) as u8 as f32,
                            token as u8 as f32,
                        ]);
                        serde_json::to_vec(&(cause, (), ()))
                    };
                    let hash = Sha256::digest(data.unwrap());
                    let at = 15277 + 5 * j;
                    row[at] = 1.;
                    for n in 0..4 {
                        row[at + 1 + n] = hash[n] as f32;
                    }
                }
            }
        }
    }
}

#[test]
fn hidden_addition_and_discard_do_not_reveal_names_l() {
    let r = Repository::open("../data/cards.sqlite3").unwrap();
    let ids = r
        .training_pool(Some(2), None)
        .iter()
        .cycle()
        .take(40)
        .map(|c| c.card_id)
        .collect::<Vec<_>>();
    let g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids], false).unwrap();
    let mut log = PublicLog::default();
    let vocab = std::collections::HashMap::from([(crate::three::BULLET, 9u32)]);
    let mut x = vec![0.; 17047];
    let foe = 1 - g.active();
    for (e, kind) in [(901, 19), (902, 19), (903, 23), (904, 41), (905, 18)] {
        log.push((kind, foe, crate::three::BULLET, 0));
        log.actions.back_mut().unwrap().2 = e;
    }
    log.revealed_additions.insert(902);
    log.hidden_banish.insert(905);
    log.encode(&g, &vocab, &mut x);
    assert_eq!(&x[15757 + 71 + 27..15757 + 71 + 32], &[0., 9., 0., 9., 0.]);
}
