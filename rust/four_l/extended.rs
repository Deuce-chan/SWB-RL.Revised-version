// Layout for the fixed Four L snapshot. No opponent private identities.
mod native_layout {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/four_l/native/map.rs"));
}
impl Battle<'_> {
    fn visible_materials(&self, seat: usize, entity: u64, out: &mut [f32],
                         vocab: &std::collections::HashMap<i64, u32>) {
        if let Some(items) = self.fused.get(&entity) {
            // The row is zeroed before encoding. Preserve the slots of hidden cards.
            for (dst, (card, material)) in out.iter_mut().zip(items) {
                if self.known_materials[seat].contains(material) {
                    *dst = vocab.get(card).copied().unwrap_or_default() as f32;
                }
            }
        }
    }

    pub fn extended(
        &self,
        vocab: &std::collections::HashMap<i64, u32>,
        initial: &[i64],
        row: &mut [f32],
    ) {
        use native_layout::*;
        use sha2::{Digest, Sha256};
        const C: usize = 15757;
        let mut small = [0f32; 292];
        self.solo_row(vocab, &mut small);
        row.fill(0.);
        let flag = |b: bool| u8::from(b) as f32;
        let ix = |id: &i64| vocab.get(id).copied().unwrap_or_default();
        for (j, &col) in XIDS.iter().enumerate() {
            row[col] = small[j];
        }
        for (j, &col) in CIDS.iter().enumerate() {
            row[C + col] = small[j + 233];
        }
        let i = self.active();
        let p = &self.state.players[i];
        row[69] = flag(self.mulligan_pending() || self.state.phase == Phase::AwaitingChoice);
        for (side, k) in [i, 1 - i].into_iter().enumerate() {
            let player = &self.state.players[k];
            row[28 * side + 22] = flag(k != self.state.first_player && player.turns_started >= 6);
            row[28 * side + 23] = flag(player.extra_pp_pending);
            for (j, u) in self.boards[k].iter().enumerate() {
                let pos = 5 * side + j;
                let base = 459 + 49 * pos;
                let def = &self.programs[&u.card_id];
                if !u.amulet {
                    row[base + 8] = (u.health + u.wounds) as f32 / 40.;
                    let limit = if u.silenced { 1 } else { def.attack_limit }
                        .max(u.granted_limit)
                        .max(u.temporary_limit);
                    row[base + 11] = limit.saturating_sub(u.attacks_made) as f32 / 4.;
                    row[base + 12] = limit as f32 / 4.;
                    row[base + 13] = flag(u.ready && !u.used);
                    row[base + 14] = flag(u.ready && !u.face);
                    row[base + 17] = (usize::from(u.barrier) + u.extra_barriers) as f32 / 4.;
                    row[base + 18] = flag(u.ambush);
                    row[base + 20] = flag(u.silenced);
                    row[base + 21] = flag(self.no_last_words.contains(&u.entity_id));
                    row[base + 26] = flag(self.granted_immunity.contains(&u.entity_id));
                } else {
                    row[base + 23] = flag(u.activated_turn == Some(self.state.turn));
                    row[base + 24] = flag(u.summoned_this_turn);
                }
                for (c, word) in KW.iter().enumerate() {
                    row[base + 31 + c] = flag(def.keywords.contains(*word));
                    row[1030 + pos * 9 + c] = flag(
                        [
                            u.drain,
                            u.intimidate,
                            u.ward,
                            u.barrier,
                            u.bane,
                            u.ambush,
                            u.aura,
                            u.storm,
                            u.granted_rush || (!u.silenced && def.keywords.contains("突进")),
                        ][c],
                    );
                }
                if k == i {
                    let start = C + 216 + 9 * pos;
                    self.visible_materials(i, u.entity_id, &mut row[start..start + 9], vocab);
                }
            }
            if !self.mulligan_pending() {
                for (j, (_, v, bonus)) in self.faiths[k].values().take(5).enumerate() {
                    let off = 10586 + 24 * (side * 5 + j);
                    row[off + 5] = *bonus as f32 / 8.;
                    row[off..off + 4].copy_from_slice(&[1., 1., 1. + side as f32, *v as f32 / 50.]);
                }
                for (j, e) in self.emblems[k].iter().take(5).enumerate() {
                    let pos = 10 + side * 5 + j;
                    let off = 10586 + 24 * pos;
                    row[off..off + 3].copy_from_slice(&[1., 2., 1. + side as f32]);
                    row[C + 19 + pos] = ix(&e.source) as f32;
                    row[off + 6] = e.countdown.unwrap_or_default() as f32 / 20.;
                }
            } else {
                row[side * 28 + 18] = 0.;
            }
        }
        for (j, &(id, e)) in p.hand.iter().enumerate() {
            let def = &self.programs[&id];
            let base = 72 + 43 * j;
            let (origin, source) = self.queue.hand_origins.get(&e).copied().unwrap_or((1, 0));
            row[base..base + 3].copy_from_slice(&[origin as f32, source as f32, flag(source != 0)]);
            // Rust stores totals per lifetime. Do not invent individual source effects.
            let mut slot = j * 56;
            for (duration, discounts) in [(1, &self.discounts), (2, &self.turn_discounts)] {
                if let Some(&d) = discounts.get(&e).filter(|&&d| d != 0) {
                    row[1120 + slot] = 1.;
                    row[1624 + slot] = if d > 0 { 3. } else { 2. };
                    row[2128 + slot] = duration as f32;
                    row[3136 + slot * 4] = d.abs() as f32 / 20.;
                    row[base + 16] += 0.1;
                    row[5152 + j * 14] += 0.1;
                    slot += 1;
                }
            }
            if let Some(&(atk, hp)) = self.hand_buffs.get(&e) {
                row[1120 + slot] = 2.;
                row[2128 + slot] = 1.;
                row[3136 + slot * 4] = atk as f32 / 40.;
                row[3137 + slot * 4] = hp as f32 / 40.;
                row[base + 17] = 0.1;
                row[5154 + j * 14] = 0.1;
            }
            row[base + 6] = def.boost_reduction as f32 / 10.;
            row[base + 10] = flag(def.unplayable);
            row[base + 12] = flag(self.granted_immunity.contains(&e));
            row[base + 15] = (p.turns_started as f32
                + self.burst_bonus.get(&e).copied().unwrap_or_default() as f32)
                / 15.;
            for (c, word) in KW.iter().enumerate() {
                let printed = def.keywords.contains(*word);

                row[949 + 9 * j + c] = flag(
                    printed
                        || self
                            .hand_keywords
                            .get(&e)
                            .is_some_and(|l| l.iter().any(|x| x == word)),
                );
            }
            let start = C + 135 + 9 * j;
            self.visible_materials(i, e, &mut row[start..start + 9], vocab);
        }
        let mut deck: Vec<_> = p
            .deck
            .iter()
            .enumerate()
            .map(|(j, id)| {
                let c = self.repo.get(*id).unwrap();
                let (d, b) = self.deck_changes[i].get(j).copied().unwrap_or_default();
                let old = self.returned[i].get(j).copied().flatten();
                let (a, h) = old.and_then(|e| self.hand_buffs.get(&e).copied()).unwrap_or_default();
                let cost = old.map_or(c.cost, |e| self.cost(*id, e));
                (
                    ix(id),
                    (cost - d).max(0),
                    c.attack.map_or(0, |v| (v + a + b).max(0)),
                    c.life.map_or(0, |v| (v + h + b).max(1)),
                )
            })
            .collect();
        deck.sort_unstable();
        for (j, &(_, cost, a, h)) in deck.iter().take(40).enumerate() {
            let off = 13639 + 4 * j;
            row[off..off + 4].copy_from_slice(&[
                1.,
                cost as f32 / 20.,
                a as f32 / 40.,
                h as f32 / 40.,
            ]);
        }
        let mut zone = |g: usize, ids: Vec<i64>| {
            let mut counts = std::collections::BTreeMap::new();
            for id in ids {
                let x = ix(&id);
                if x > 0 {
                    *counts.entry(x).or_insert(0u32) += 1;
                }
            }
            row[13613 + 2 * g] = counts.len().saturating_sub(64) as f32 / vocab.len().max(1) as f32;
            row[13614 + 2 * g] = counts.values().skip(64).sum::<u32>() as f32 / 40.;
            for (j, (id, n)) in counts.into_iter().take(64).enumerate() {
                row[C + 322 + 64 * g + j] = id as f32;
                row[12781 + 64 * g + j] = n as f32 / 40.;
            }
        };
        zone(0, initial.to_vec());
        zone(2, p.deck.clone());
        zone(3, p.graveyard.iter().map(|v| v.0).collect());
        zone(
            4,
            self.destroyed_followers[1 - i]
                .iter()
                .chain(&self.destroyed_amulets[1 - i])
                .copied()
                .collect(),
        );
        for (side, k) in [i, 1 - i].into_iter().enumerate() {
            zone(7 + side, self.destroyed_followers[k].clone());
            zone(9 + side, self.destroyed_amulets[k].clone());
            zone(
                11 + side,
                self.entered[k]
                    .iter()
                    .flat_map(|(&id, &n)| std::iter::repeat_n(id, n))
                    .collect(),
            );
            zone(5 + side, self.banished[k].iter().map(|x| x.0).collect());
        }
        if self.state.phase == Phase::AwaitingChoice && !self.mulligan_pending() {
            let options = &self.queue.options;
            let (kind, name) = if let Some(page) = self.queue.grave_page {
                let pages = options.len().div_ceil(16);
                row[70] = page as f32 / pages.saturating_sub(1).max(1) as f32;
                row[71] = pages as f32 / 16.;
                for (z, e) in options.iter().skip(page * 16).take(16).enumerate() {
                    if let Some(&(id, _)) = p.graveyard.iter().find(|x| x.1 == *e) {
                        let card = self.repo.get(id).unwrap();
                        let (origin, parent) =
                            self.queue.hand_origins.get(e).copied().unwrap_or((1, 0));
                        let cause = self.queue.causes_l.get(e).copied().unwrap_or("unknown");
                        row[C + 39 + z] = ix(&id) as f32;
                        let off = 13933 + 5 * z;
                        row[off..off + 5].copy_from_slice(&[
                            1.,
                            origin as f32,
                            parent as f32,
                            flag(origin != 1),
                            flag(card.card_set_id == 90000 || origin == 3),
                        ]);
                        let hash =
                            Sha256::digest(serde_json::to_vec(&(cause, &card.name)).unwrap());
                        let off = 14013 + 5 * z;
                        row[off] = 1.;
                        for n in 0..4 {
                            row[off + n + 1] = hash[n] as f32;
                        }
                    }
                }
                (3., "graveyard")
            } else if self.fusion_target.is_some() {
                (7., "fusion")
            } else if !self.mode_options.is_empty() {
                (4., "mode")
            } else if options.iter().any(|e| p.hand.iter().any(|h| h.1 == *e)) {
                (2., "hand")
            } else {
                (1., "board")
            };
            row[13799..13805].copy_from_slice(&[
                kind,
                1.,
                options.len() as f32 / 64.,
                self.queue.required as f32 / 16.,
                self.queue.selected.len() as f32 / 16.,
                0.,
            ]);
            for (z, &e) in options.iter().take(16).enumerate() {
                if name == "mode" || name == "graveyard" {
                    continue;
                }
                let payload = if e == 0 && name == "fusion" {
                    if z + 1 == options.len() {
                        serde_json::to_vec(&(name, "fusion:cancel", "取消融合"))
                    } else {
                        serde_json::to_vec(&(name, "fusion:confirm", "确认融合"))
                    }
                } else {
                    if e >= u64::MAX - 1 {
                        row[13821 + z] = if e == u64::MAX { 2. } else { 1. };
                    }
                    for (side, k) in [i, 1 - i].into_iter().enumerate() {
                        if let Some((j, u)) = self.boards[k]
                            .iter()
                            .enumerate()
                            .find(|(_, u)| u.entity_id == e)
                        {
                            row[13805 + z] = (1 + side * 5 + j) as f32;
                            row[C + 55 + z] = ix(&u.card_id) as f32;
                        }
                    }
                    if let Some((j, h)) = p.hand.iter().enumerate().find(|(_, h)| h.1 == e) {
                        row[13805 + z] = (11 + j) as f32;
                        row[C + 55 + z] = ix(&h.0) as f32;
                    }
                    row[13837 + z] = flag(self.queue.selected.contains(&e));
                    serde_json::to_vec(&(name, "entity-or-leader"))
                }
                .unwrap();
                let hash = Sha256::digest(payload);
                let off = 13853 + 5 * z;
                row[off] = 1.;
                for j in 0..4 {
                    row[off + 1 + j] = hash[j] as f32;
                }
            }
        }
        if self.mulligan_pending() {
            row[13799..13805].copy_from_slice(&[6., 1., 0.25, 0.0625, 0., 0.]);
            for m in 0..16 {
                let names: Vec<_> = p
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| m & (1 << j) != 0)
                    .map(|(_, c)| self.repo.get(c.0).unwrap().name.as_str())
                    .collect();
                let label = if m == 0 {
                    "保留全部".to_string()
                } else {
                    format!("更换：{}", names.join("、"))
                };
                let payload =
                    serde_json::to_vec(&("generic", format!("mulligan:{m}"), label)).unwrap();
                let hash = Sha256::digest(payload);
                let off = 13853 + 5 * m;
                row[off] = 1.;
                for z in 0..4 {
                    row[off + 1 + z] = hash[z] as f32;
                }
            }
        }
        self.encode_modifiers_l(vocab, row);
        self.encode_listeners_l(vocab, row);
        self.encode_modes_l(row);
    }
    // Public attack projection. No rollout of private hand, future RNG or deck order.
    // This is a tactical suggestion. The engine revalidates after each move.
    pub fn face_finish(&self) -> Option<usize> {
        if self.state.phase != Phase::Main {
            return None;
        }
        let i = self.active();
        if self.leader_protected[1 - i] {
            return None;
        }
        let hp = self.state.players[1 - i].health as i64;
        let mut hits = Vec::new();
        self.visit_legal(|a| {
            if let Action::Attack(id, None) = a
                && let Some(u) = self.boards[i].iter().find(|u| u.entity_id == id)
            {
                let limit = if u.silenced {
                    1
                } else {
                    self.programs[&u.card_id].attack_limit
                }
                .max(u.granted_limit)
                .max(u.temporary_limit);
                for _ in u.attacks_made..limit {
                    hits.push((u.attack, self.slot(a)));
                }
            }
        });
        if hits.is_empty() {
            return None;
        }
        let blocks = self.leader_barriers[1 - i] as usize;
        let boost = self.leader_vulnerability[1 - i];
        hits.sort_unstable();
        let mut best = None;
        // Try every legal opener followed by cheapest shield breaks then highest damage.
        for (j, &(attack, a)) in hits.iter().enumerate() {
            let mut left = hits.clone();
            left.remove(j);
            let mut h = hp;
            let mut shield = blocks;
            for k in 0..hits.len() {
                let power = if k == 0 {
                    attack
                } else if shield > 0 {
                    left.remove(0).0
                } else {
                    left.pop()?.0
                };
                if power <= 0 {
                    continue;
                }
                if shield > 0 {
                    shield -= 1;
                    continue;
                }
                h -= power + boost;
                if h <= 0 {
                    let key = (k, h, a);
                    if best.is_none_or(|old| key < old) {
                        best = Some(key);
                    }
                    break;
                }
            }
        }
        best.map(|x| x.2)
    }
}

#[cfg(test)]
mod observation_l_tests {
    use super::*;
    fn cards(r: &Repository) -> Vec<i64> {
        r.training_pool(Some(2), None)
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect()
    }
    #[test]
    fn private_inputs_and_future_order_do_not_affect_the_row() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = cards(&r);
        let vocab = ids
            .iter()
            .enumerate()
            .map(|(k, &id)| (id, 1 + k as u32))
            .collect();
        for mull in [true, false] {
            let mut g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids.clone()], mull).unwrap();
            let mut a = vec![0.; 17047];
            let mut b = vec![0.; 17047];
            let i = g.active();
            g.extended(&vocab, &ids, &mut a);
            let recipe: [i64; 40] = ids.clone().try_into().unwrap();
            let before = g.scenario(&recipe, 1);
            g.state.players[i].deck.reverse();
            let foe = &mut g.state.players[1 - i];
            std::mem::swap(&mut foe.hand[0].0, &mut foe.deck[0]);
            if mull {
                g.faiths[1 - i].insert("test".into(), (700, 8, 0));
            }
            g.extended(&vocab, &ids, &mut b);
            assert_eq!(a, b);
            if !mull {
                assert_eq!(
                    serde_json::to_value(before).unwrap(),
                    serde_json::to_value(g.scenario(&recipe, 1)).unwrap()
                );
            }
            assert!(
                b[15757 + 322 + 64..15757 + 322 + 128]
                    .iter()
                    .all(|v| *v == 0.)
            );
        }
    }
    #[test]
    fn confirmed_fusion_is_public_but_material_and_cancel_are_private() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = cards(&r);
        let mut g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids], false).unwrap();
        let book = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        g.programs = std::sync::Arc::new(book.compile(&r));
        let i = g.active();
        g.state.players[i].mana = 2;
        g.state.players[i].hand = vec![(10934110, 800), (10702110, 801), (10702110, 802)];
        let mut log = PublicLog::default();
        for n in [2, 1] {
            for a in [
                Action::BeginFusion(800),
                Action::Choose(0),
                Action::Choose(n),
            ] {
                let slot = g.slot(a);
                log.advance(&mut g, slot).unwrap();
            }
            if n == 2 {
                assert!(log.actions.is_empty());
                assert!(log.facts[i].is_empty());
            }
        }
        assert_eq!(log.facts[i], vec![("card_fused".into(), Some(10934110), 1)]);
        assert!(
            log.actions
                .iter()
                .any(|e| e.0 == (51, i, 10934110, 0) && e.1 == 1)
        );
        assert!(
            log.actions
                .iter()
                .all(|e| e.0.2 != 10702110 && e.0.3 != 10702110)
        );
    }
    #[test]
    fn real_leader_damage_source() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let ids = cards(&r);
        let mut g = Battle::with_rules(&r, 17, [2, 2], [ids.clone(), ids], false, &rules).unwrap();
        let i = g.active();
        g.state.players[i].hand = vec![(10474120, 800)];
        g.state.players[i].mana = 10;
        for _ in 0..2 {
            g.summon(1 - i, 11054120).unwrap();
        }
        let mut log = PublicLog::default();
        let slot = g.slot(Action::PlayCard(0));
        log.advance(&mut g, slot).unwrap();
        for _ in 0..2 {
            if g.state.phase == Phase::AwaitingChoice {
                log.advance(&mut g, 45).unwrap();
            }
        }
        assert_eq!(g.leader_vulnerability[1 - i], 1);
        let mut x = vec![0.; 17047];
        g.encode_listeners_l(&std::collections::HashMap::from([(10474120, 42)]), &mut x);
        assert_eq!(x[15757 + 306 + 8], 42.);
        assert_eq!(&x[12725..12732], &[1., 1., 1., 0., 1., 10., 0.1]);
    }
    #[test]
    fn history_spell_and_last_words() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let ids = cards(&r);
        let mut g = Battle::with_rules(&r, 17, [2, 2], [ids.clone(), ids], false, &rules).unwrap();
        let i = g.active();
        g.state.players[i].hand = vec![(10052310, 800)];
        g.state.players[i].mana = 10;
        g.summon(i, 11054120).unwrap();
        let mut log = PublicLog::default();
        let slot = g.slot(Action::PlayCard(0));
        log.advance(&mut g, slot).unwrap();
        if g.state.phase == Phase::AwaitingChoice {
            log.advance(&mut g, 45).unwrap();
        }
        let kinds = log.actions.iter().map(|x| x.0.0).collect::<Vec<_>>();
        assert_eq!(g.state.players[i].shadows, 0, "{kinds:?}");
        assert_eq!(
            kinds
                .into_iter()
                .filter(|k| matches!(k, 3 | 15 | 37 | 39))
                .collect::<Vec<_>>(),
            [15, 37, 3, 3, 37, 39, 3]
        );
    }
    #[test]
    fn private_history() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = cards(&r);
        let g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids], false).unwrap();
        let mut log = PublicLog::default();
        for k in [3, 19, 23, 36, 52] {
            log.push((k, 1 - g.active(), 10052310, 10052310));
            let mut row = vec![0.; 17047];
            log.encode(
                &g,
                &std::collections::HashMap::from([(10052310, 33)]),
                &mut row,
            );
            assert_eq!(row[15757 + 71 + 31], 0.);
            assert_eq!(row[15757 + 103 + 31], 0.);
        }
    }
    #[test]
    fn choice_public_references_and_hand_modifiers() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = cards(&r);
        let mut g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids.clone()], false).unwrap();
        let i = g.active();
        let (id, e) = g.state.players[i].hand[0];
        let vocab = std::collections::HashMap::from([(id, 7)]);
        g.queue.options = vec![e];
        g.queue.required = 1;
        g.state.phase = Phase::AwaitingChoice;
        g.discounts.insert(e, 2);
        g.hand_buffs.insert(e, (1, 2));
        let mut x = vec![0.; 17047];
        g.extended(&vocab, &ids, &mut x);
        assert_eq!((x[13799], x[13805], x[15757 + 55]), (2., 11., 7.));
        assert_eq!((x[1120], x[1121], x[3136], x[3141]), (1., 2., 0.1, 0.05));
        g.queue.options = vec![u64::MAX];
        g.extended(&vocab, &ids, &mut x);
        assert_eq!((x[13799], x[13821], x[15757 + 55]), (1., 2., 0.));
    }
    #[test]
    fn attack_projection_uses_shield_and_requires_legal_face_target() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = cards(&r);
        let mut g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids], false).unwrap();
        let i = g.active();
        let id = g.state.players[i].hand[0].0;
        g.boards[i] = (0..2)
            .map(|n| Unit {
                card_id: id,
                entity_id: 90 + n,
                attack: 1 + 4 * n as i64,
                health: 3,
                ready: true,
                face: true,
                ..Default::default()
            })
            .collect();
        g.state.players[1 - i].health = 5;
        g.leader_barriers[1 - i] = 1;
        assert_eq!(g.face_finish(), Some(10));
        g.leader_protected[1 - i] = true;
        assert_eq!(g.face_finish(), None);
        g.leader_protected[1 - i] = false;
        g.boards[1 - i] = vec![Unit {
            card_id: id,
            entity_id: 99,
            health: 3,
            ward: true,
            ..Default::default()
        }];
        assert_eq!(g.face_finish(), None);
    }
}

include!("search.rs");

include!("history.rs");

include!("guidance.rs");
include!("events.rs");
include!("modes.rs");
include!("listeners.rs");
include!("modifiers.rs");
