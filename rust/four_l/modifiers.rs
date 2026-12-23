#[derive(Clone, Debug)]
struct ModifierL {
    kind: usize,
    value: (i64, i64),
    duration: u8,
    expires: Option<usize>,
}

impl effects::Queue {
    // Track each grant independently. Battle continues to own all stat changes.
    fn grant_l(
        &mut self,
        entity: u64,
        kind: usize,
        value: (i64, i64),
        duration: Option<&str>,
        controller: usize,
    ) {
        let (duration, expires) = match duration {
            None | Some("permanent") => (1, None),
            Some("until_end_of_turn") => (2, Some(controller)),
            Some("until_end_of_controller_turn") => (4, Some(controller)),
            Some("until_end_of_opponent_turn") => (5, Some(1 - controller)),
            _ => (0, None),
        };
        self.stat_history
            .entry(entity)
            .or_default()
            .push(ModifierL {
                kind,
                value,
                duration,
                expires,
            });
    }
    fn clear_l(&mut self, entity: u64, stats: bool) {
        if let Some(records) = self.stat_history.get_mut(&entity) {
            records.retain(|m| (m.kind == 2) != stats);
        }
    }
    fn expire_l(&mut self, player: usize) {
        self.stat_history.retain(|_, records| {
            records.retain(|m| m.expires != Some(player));
            !records.is_empty()
        });
    }
}
// V4.1 uses five bytes per semantic token. These constants are derived from
// _semantic_token on the tuples of _parse_operation results in compiler.rs.
// The payload includes all of the Python operation defaults, including nulls.
fn word_token_l(word: &GrantedWord) -> [u8; 5] {
    match word {
        GrantedWord::Draw => [1, 116, 113, 61, 46],
        GrantedWord::PuppetDamage => [1, 241, 84, 240, 101],
        GrantedWord::Summon(10242210) => [1, 120, 60, 112, 25],
        GrantedWord::Summon(_) => [1, 192, 48, 12, 251], // summon_copy self
    }
}
fn put_token_l(row: &mut [f32], offset: usize, token: [u8; 5]) {
    row[offset..offset + 5].copy_from_slice(&token.map(f32::from));
}
fn effect_count_l(row: &mut [f32], offset: usize, count: usize, cap: usize) {
    row[offset] = count.min(cap) as f32 / cap as f32;
    row[offset + 1] = (count > cap) as u8 as f32;
}
impl Battle<'_> {
    fn encode_modifiers_l(&self, _vocab: &std::collections::HashMap<i64, u32>, row: &mut [f32]) {
        use sha2::{Digest, Sha256};
        let me = self.active();
        // The caller initializes the full observation to zero on every step.
        for (j, &(_, e)) in self.state.players[me].hand.iter().enumerate() {
            if let Some(words) = self.granted_words.get(&e) {
                row[72 + j * 43 + 18] = words.len() as f32 / 4.;
                effect_count_l(row, 10078 + j * 2, words.len(), 4);
                for (k, word) in words.iter().take(4).enumerate() {
                    put_token_l(row, 9898 + 20 * j + 5 * k, word_token_l(word));
                }
            }
        }
        for (side, owner) in [me, 1 - me].into_iter().enumerate() {
            for (slot, u) in self.boards[owner].iter().enumerate() {
                let e = u.entity_id;
                let pos = side * 5 + slot;
                let base = 459 + 49 * pos;
                if let Some(&(origin, source)) = self.queue.hand_origins.get(&e) {
                    row[base..base + 3].copy_from_slice(&[
                        origin as f32,
                        source as f32,
                        (source != 0) as u8 as f32,
                    ]);
                }
                row[base + 22] = u.destroyed as u8 as f32;
                if u.amulet {
                    continue;
                }
                row[base + 27] = u.destroy_at_end[owner] as u8 as f32;
                row[base + 28] = u.banish_at_end as u8 as f32;
                row[base + 29] = u.destroy_at_end[1 - owner] as u8 as f32;
                let words = self
                    .granted_words
                    .get(&e)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let curses = u.end_curses as usize;
                let summary = 10546 + 4 * pos;
                effect_count_l(row, summary, words.len(), 4);
                effect_count_l(row, summary + 2, curses, 4);
                let mut index = 10096 + 45 * pos;
                for word in words.iter().take(4) {
                    put_token_l(row, index, word_token_l(word));
                    index += 5;
                }
                // GrantedTurnEndAbility(owner_turn, [damage_leader(1),damage_unit(2)]).
                for _ in 0..curses.min(4) {
                    put_token_l(row, index, [2, 113, 91, 107, 209]);
                    index += 5;
                }
                let token = if let Some(indices) = self.queue.wheel_history.get(&e) {
                    let payload =
                        serde_json::to_vec(&serde_json::json!({"slaus_positive_wheel":indices}))
                            .unwrap();
                    let hash = Sha256::digest(payload);
                    [3, hash[0], hash[1], hash[2], hash[3]]
                } else {
                    [3, 68, 19, 111, 163]
                }; // {} is a meaningful token on a follower
                put_token_l(row, index, token);
                let mut offset = pos * 56;
                let mut counts = [0usize; 7];
                let limits = [10, 10, 18, 18, 4, 3, 3];
                let mut append = |kind: usize,
                                  subtype: u8,
                                  duration: u8,
                                  expiry: Option<usize>,
                                  x: f32,
                                  y: f32| {
                    counts[kind - 1] += 1;
                    if counts[kind - 1] > limits[kind - 1] {
                        return;
                    }
                    row[5278 + offset] = kind as f32;
                    row[5838 + offset] = subtype as f32;
                    row[6398 + offset] = duration as f32;
                    row[6958 + offset] =
                        expiry.map_or(0., |player| if player == me { 1. } else { 2. });
                    row[7518 + 4 * offset] = x;
                    row[7519 + 4 * offset] = y;
                    offset += 1;
                };
                if let Some(modifiers) = self.queue.stat_history.get(&e) {
                    // V4.1 groups by kind, and preserves application order within each group.
                    for kind in [2, 3, 5, 6] {
                        for m in modifiers.iter().filter(|m| m.kind == kind) {
                            let (sub, x, y) = match kind {
                                2 => (0, m.value.0 as f32 / 40., m.value.1 as f32 / 40.),
                                3 => (6, 0., 0.),
                                5 => (0, m.value.0 as f32 / 4., 0.),
                                6 => (1, 0., 0.),
                                _ => unreachable!(),
                            };
                            append(kind, sub, m.duration, m.expires, x, y);
                        }
                    }
                }
                for k in 0..7 {
                    effect_count_l(row, 9758 + 14 * pos + 2 * k, counts[k], limits[k]);
                }
            }
        }
    }
}
#[cfg(test)]
mod effect_l_tests {
    use super::*;
    #[test]
    fn modifiers_keep_separate_expiries_and_application_order() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = repo
            .training_pool(Some(2), None)
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect::<Vec<_>>();
        let mut b = Battle::new(&repo, 17, [2, 2], [ids.clone(), ids], false).unwrap();
        let i = b.active();
        let card_id = b.state.players[i].hand[0].0;
        b.boards[i].push(Unit {
            card_id,
            entity_id: 881,
            ..Default::default()
        });
        let mut row = vec![0.; 17047];
        b.queue
            .grant_l(881, 6, (0, 0), Some("until_end_of_opponent_turn"), i);
        b.queue
            .grant_l(881, 2, (2, 0), Some("until_end_of_turn"), i);
        b.queue.grant_l(881, 2, (1, 2), None, i);
        b.queue
            .grant_l(881, 2, (-1, 0), Some("until_end_of_turn"), i);
        b.encode_modifiers_l(&Default::default(), &mut row);
        assert_eq!(&row[5278..5282], &[2., 2., 2., 6.]);
        assert_eq!(&row[6398..6402], &[2., 1., 2., 5.]);
        assert_eq!(&row[6958..6962], &[1., 0., 1., 2.]);
        assert_eq!([row[7518], row[7522], row[7526]], [0.05, 0.025, -0.025]);
        b.queue.expire_l(i);
        row.fill(0.);
        b.encode_modifiers_l(&Default::default(), &mut row);
        assert_eq!(&row[5278..5282], &[2., 6., 0., 0.]);
        assert_eq!(&row[6958..6960], &[0., 2.]);
        b.queue.expire_l(1 - i);
        assert_eq!(b.queue.stat_history[&881].len(), 1);
        b.queue.clear_l(881, true);
        assert!(b.queue.stat_history[&881].is_empty());
    }
    #[test]
    fn modifier_rows_and_words_are_bounded_and_private() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = repo
            .training_pool(Some(2), None)
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect::<Vec<_>>();
        let mut b = Battle::new(&repo, 17, [2, 2], [ids.clone(), ids], false).unwrap();
        let i = b.active();
        let (card_id, hand) = b.state.players[i].hand[0];
        b.granted_words.insert(hand, vec![GrantedWord::Draw]);
        b.granted_words
            .insert(800, vec![GrantedWord::PuppetDamage; 5]);
        b.queue.hand_origins.insert(800, (6, 1));
        for _ in 0..11 {
            b.queue.grant_l(800, 2, (2, 1), None, i);
        }
        b.queue
            .grant_l(800, 5, (2, 0), Some("until_end_of_turn"), i);
        b.boards[1 - i].push(Unit {
            card_id,
            entity_id: 800,
            end_curses: 5,
            temporary_limit: 2,
            ..Default::default()
        });
        let vocab = Default::default();
        let mut row = vec![0.; 17047];
        b.encode_modifiers_l(&vocab, &mut row);
        assert_eq!(&row[9898..9903], &[1., 116., 113., 61., 46.]);
        let offset = 10096 + 5 * 45;
        assert_eq!(row[offset + 20], 2.);
        assert_eq!(&row[offset + 40..offset + 45], &[3., 68., 19., 111., 163.]);
        assert_eq!(&row[10566..10570], &[1., 1., 1., 1.]);
        assert_eq!(&row[704..707], &[6., 1., 1.]);
        assert_eq!(row[5278 + 280 + 10], 5.);
        assert_eq!(&row[9758 + 70 + 2..9758 + 70 + 4], &[1., 1.]);
        b.granted_words
            .insert(b.state.players[1 - i].hand[0].1, vec![GrantedWord::Draw; 3]);
        let mut hidden = vec![0.; 17047];
        b.encode_modifiers_l(&vocab, &mut hidden);
        assert_eq!(row, hidden);
        b.boards[1 - i].clear();
        hidden.fill(0.);
        b.encode_modifiers_l(&vocab, &mut hidden);
        assert_eq!(hidden[offset], 0.);
    }
}
