// Trigger counts are keyed by the owning entity and the original definition
// index. V4.1 puts emblem triggers and card listeners in different tensors.
type LTrigger = (String, String, bool);
#[derive(serde::Deserialize)]
struct LDefinitions {
    listeners: std::collections::BTreeMap<i64, Vec<LTrigger>>,
    emblems: std::collections::BTreeMap<String, Vec<LTrigger>>,
    faiths: std::collections::BTreeMap<String, i64>,
}
fn definitions_l() -> &'static LDefinitions {
    static DATA: std::sync::OnceLock<LDefinitions> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("native/listeners.json")).expect("V4.1 listener catalog")
    })
}
type ListenerKey = (u64, i64, bool, usize);
type TriggerCount = (u32, Option<u32>);
#[derive(Default, Clone)]
pub(super) struct ListenerLog {
    fired_l: Option<(usize, &'static str)>,
    counts: std::collections::BTreeMap<ListenerKey, TriggerCount>,
    pub(super) previous: std::collections::BTreeMap<u64, u8>,
}
impl ListenerLog {
    fn record(
        &mut self,
        id: i64,
        entity: u64,
        zone: &str,
        event: &str,
        turn: u32,
        definitions: &'static [LTrigger],
    ) {
        for (idx, (name, area, once)) in definitions.iter().enumerate() {
            if name != event || area != zone {
                continue;
            }
            let v = self
                .counts
                .entry((entity, id, zone == "emblem", idx))
                .or_default();
            self.fired_l = Some((91, name.as_str()));
            v.0 += 1;
            if *once {
                v.1 = Some(turn);
            }
            break;
        }
    }
    pub(super) fn hand(&mut self, id: i64, e: u64, event: &str, turn: u32) {
        self.fired_l = None;
        if let Some(defs) = definitions_l().listeners.get(&id) {
            self.record(id, e, "hand", event, turn, defs);
        }
    }
    fn activate(&mut self, id: i64, e: u64, key: &str, turn: u32) {
        self.fired_l = None;
        let defs = definitions_l();
        let canonical = |k: &str| match k {
            "other_summoned" | "opponent_summoned" | "changed_cost_follower" => "follower_summoned",
            "survived_once" | "crest_survived" | "survived" => "follower_damaged_survived",
            "ally_evolved" => "follower_evolved",
            "any_fused" | "amulet_fused" | "treasure_card_fused" => "card_fused",
            "treasure_card_played" | "spell_played" => "card_played",
            "amulet_cycle" => "amulet_destroyed",
            "destroyed" | "ward_destroyed" => "follower_destroyed",
            "opponent_turn_end" => "turn_end",
            _ => "",
        };
        let mut parts = key.split(':');
        let first = parts.next().unwrap_or_default();
        let emblem = if first == "emblem" {
            parts.next()
        } else {
            None
        };
        let name = if emblem.is_some() {
            parts.next().unwrap_or_default()
        } else {
            first
        };
        let event = match canonical(name) {
            "" => name,
            other => other,
        };
        if let Some(crest) = emblem {
            // e is the emitter, not the attacking/drawn entity. Names alone
            // cannot distinguish copies, and some crests repeat a trigger.
            let cost = name
                .strip_prefix("draw_cost_")
                .and_then(|s| s.parse::<usize>().ok());
            let event = match name {
                "attack_declared_once" | "super_attack_unit" | "storm_face" => "attack_declared",
                _ if cost.is_some() => "card_drawn",
                _ => event,
            };
            if let Some(d) = defs.emblems.get(crest) {
                let index = d.iter().enumerate().find(|(n, (kind, _, once))| {
                    if kind != event {
                        return false;
                    }
                    if crest == "kukishiro_mistbloom" {
                        return cost.is_some_and(|v| v % 2 == 1 - *n);
                    }
                    if matches!(name, "attack_declared_once" | "attack_declared") {
                        return *once == (name == "attack_declared_once");
                    }
                    true
                });
                if let Some((n, (label, _, once))) = index {
                    self.fired_l = Some((90, label.as_str()));
                    let v = self.counts.entry((e, id, true, n)).or_default();
                    v.0 += 1;
                    if *once {
                        v.1 = Some(turn);
                    }
                }
            }
            if let Some(d) = defs.listeners.get(&id) {
                self.record(id, e, "leader_area", event, turn, d);
            }
        } else if let Some(d) = defs.listeners.get(&id) {
            let zone = if key == "crest_survived" {
                "leader_area"
            } else {
                "board"
            };
            self.record(id, e, zone, event, turn, d);
        }
    }
    fn encode(&self, row: &mut [f32], slot: usize, e: u64, id: i64, turn: u32) {
        let start = 12006 + 17 * slot;
        for (&(entity, card, crest, n), &(count, used)) in self
            .counts
            .range((e, id, false, 0)..=(e, id, false, usize::MAX))
        {
            debug_assert_eq!((entity, card, crest), (e, id, false));
            if n >= 8 {
                row[start + 16] = 1.;
                break;
            }
            row[start + n] = count as f32 / 10.;
            row[start + 8 + n] = u8::from(used == Some(turn)) as f32;
        }
    }
}
impl Battle<'_> {
    fn record_leader_l(&mut self, i: usize, protection: bool, amount: i64) {
        let e = self.queue.source_l;
        let id = self
            .queue
            .grant_ids_l
            .get(&e)
            .copied()
            .or_else(|| {
                self.boards[i]
                    .iter()
                    .find(|u| u.entity_id == e)
                    .map(|u| u.card_id)
            })
            .unwrap_or(0);
        self.queue.grants_l[if protection { i } else { 1 - i }]
            .push((id, e, i, protection, amount));
    }
    fn leader_reference_l(&self, i: usize, e: u64) -> usize {
        if e == 0 {
            return 0;
        }
        if let Some(j) = self.state.players[i].hand.iter().position(|x| x.1 == e) {
            return j + 1;
        }
        for (n, k) in [i, 1 - i].into_iter().enumerate() {
            if let Some(j) = self.boards[k].iter().position(|u| u.entity_id == e) {
                return 10 + 5 * n + j;
            }
            if let Some(j) = self.faiths[k].values().position(|x| x.0 == e) {
                return 20 + 5 * n + j;
            }
            if let Some(j) = self.emblems[k].iter().position(|u| u.entity_id == e) {
                return 30 + 5 * n + j;
            }
        }
        0
    }
    fn encode_listeners_l(&self, vocab: &std::collections::HashMap<i64, u32>, row: &mut [f32]) {
        use sha2::{Digest, Sha256};
        let defs = definitions_l();
        let log = &self.queue.observations_l;
        let i = self.active();
        let turn = self.state.turn;
        for (j, &(id, e)) in self.state.players[i].hand.iter().take(9).enumerate() {
            log.encode(row, j, e, id, turn);
        }
        for (side, k) in [i, 1 - i].into_iter().enumerate() {
            for (j, u) in self.boards[k].iter().take(5).enumerate() {
                log.encode(row, 9 + side * 5 + j, u.entity_id, u.card_id, turn);
            }
            if self.mulligan_pending() {
                continue;
            }
            for (j, (name, &(e, _, bonus))) in self.faiths[k].iter().take(5).enumerate() {
                let slot = side * 5 + j;
                if let Some(&id) = defs.faiths.get(name) {
                    row[15757 + 19 + slot] = vocab.get(&id).copied().unwrap_or_default() as f32;
                    log.encode(row, 19 + slot, e, id, turn);
                }
                if name != "sham_nacha_entwining_faith" {
                    // V4.1 _semantic_token(FaithGrantedAbility) by granted_sequence 1..8.
                    let grant: &[[u8; 5]] = match name.as_str() {
                        "ancient_heavenspear" => &[
                            [1, 92, 183, 247, 132],
                            [1, 146, 58, 66, 110],
                            [1, 68, 194, 110, 68],
                            [1, 17, 206, 134, 157],
                            [1, 2, 28, 65, 21],
                            [1, 42, 227, 117, 153],
                            [1, 184, 47, 84, 154],
                            [1, 101, 101, 232, 58],
                        ],
                        "ancient_eldsword" => &[
                            [1, 156, 153, 183, 126],
                            [1, 32, 195, 74, 162],
                            [1, 58, 158, 202, 185],
                            [1, 202, 65, 125, 211],
                            [1, 183, 48, 246, 42],
                            [1, 42, 217, 197, 129],
                            [1, 41, 165, 212, 176],
                            [1, 59, 38, 17, 178],
                        ],
                        _ => &[],
                    };
                    for (seq, token) in grant.iter().take(bonus).enumerate() {
                        let at = 11066 + 45 * slot + 5 * seq;
                        row[at..at + 5].copy_from_slice(&token.map(f32::from));
                    }
                    row[10586 + 24 * slot + 5] = 0.;
                    row[10586 + 24 * slot + 4] = bonus as f32 / 8.;
                    row[11966 + 2 * slot] = bonus.min(8) as f32 / 8.;
                    row[11967 + 2 * slot] = u8::from(bonus > 8) as f32;
                }
            }
            for (j, c) in self.emblems[k].iter().take(5).enumerate() {
                let slot = 10 + side * 5 + j;
                log.encode(row, 19 + slot, c.entity_id, c.source, turn);
                let off = 10586 + 24 * slot;
                row[off + 7] =
                    log.previous.get(&c.entity_id).copied().unwrap_or_default() as f32 / 20.;
                for n in 0..8 {
                    if let Some(&(count, used)) = log.counts.get(&(c.entity_id, c.source, true, n))
                    {
                        row[off + 8 + n] = count as f32 / 10.;
                        row[off + 16 + n] = u8::from(used == Some(turn)) as f32;
                    }
                }
                let token = 11066 + 45 * slot;
                let digest = Sha256::digest(b"{}");
                row[token] = 2.;
                for n in 0..4 {
                    row[token + 1 + n] = digest[n] as f32;
                }
            }
            for (j, &(id, e, owner, protected, amount)) in
                self.queue.grants_l[k].iter().take(8).enumerate()
            {
                let offset = 12669 + side * 56 + j * 7;
                row[offset..offset + 7].copy_from_slice(&[
                    1.,
                    if protected { 2. } else { 1. },
                    if protected { 5. } else { 1. },
                    if !protected {
                        0.
                    } else if k == i {
                        2.
                    } else {
                        1.
                    },
                    if owner == i { 1. } else { 2. },
                    self.leader_reference_l(i, e) as f32,
                    amount as f32 / 10.,
                ]);
                row[15757 + 306 + side * 8 + j] = vocab.get(&id).copied().unwrap_or(0) as f32;
            }
        }
    }
}
#[cfg(test)]
mod listener_l_tests {
    use super::*;
    #[test]
    fn faith_semantics_and_protection_follow_perspective() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = r
            .training_pool(Some(2), None)
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect::<Vec<_>>();
        let mut g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids], false).unwrap();
        let i = g.active();
        g.faiths[i].clear();
        g.faiths[i].insert("ancient_heavenspear".into(), (777, 4, 2));
        g.leader_protected[1 - i] = true;
        g.queue.source_l = 777;
        g.queue.grant_ids_l.insert(777, 10614120);
        g.record_leader_l(1 - i, true, 0);
        let mut x = vec![0.; 17047];
        g.encode_listeners_l(&std::collections::HashMap::from([(10614120, 7)]), &mut x);
        assert_eq!(x[15757 + 19], 7.);
        assert_eq!(x[15757 + 306 + 8], 7.);
        assert_eq!(x[12729], 2.);
        assert_eq!(
            &x[11066..11076],
            &[1., 92., 183., 247., 132., 1., 146., 58., 66., 110.]
        );
        assert_eq!(&x[12725..12729], &[1., 2., 5., 1.]);
    }
    #[test]
    fn stacked_emblems_keep_distinct_trigger_slots_and_turn_flags() {
        let mut log = ListenerLog::default();
        for entity in [101, 102] {
            log.activate(
                10544120,
                entity,
                "emblem:yube_crestpetal:attack_declared",
                4,
            );
        }
        log.activate(
            10544120,
            102,
            "emblem:yube_crestpetal:attack_declared_once",
            4,
        );
        log.activate(10544120, 101, "emblem:yube_crestpetal:attack_declared", 5);
        assert_eq!(log.counts[&(101, 10544120, true, 0)], (2, None));
        assert_eq!(log.counts[&(102, 10544120, true, 0)], (1, None));
        assert_eq!(log.counts[&(102, 10544120, true, 1)], (1, Some(4)));
        assert!(!log.counts.contains_key(&(101, 10544120, true, 1)));
    }
    #[test]
    fn dual_draw_triggers_use_original_cost_groups() {
        let mut log = ListenerLog::default();
        for n in [1, 3, 5, 2, 4] {
            log.activate(
                10564120,
                300,
                &format!("emblem:kukishiro_mistbloom:draw_cost_{n}"),
                7,
            );
        }
        assert_eq!(log.counts[&(300, 10564120, true, 0)], (3, None));
        assert_eq!(log.counts[&(300, 10564120, true, 1)], (2, None));
    }
    #[test]
    fn listener_indices_follow_original_card_and_zone() {
        let mut obs = ListenerLog::default();
        obs.hand(11032110, 7, "amulet_activated", 5);
        obs.activate(11032110, 8, "amulet_activated", 5);
        let mut row = vec![0.; 17047];
        obs.encode(&mut row, 0, 7, 11032110, 5);
        obs.encode(&mut row, 9, 8, 11032110, 5);
        assert_eq!(&row[12006..12008], &[0., 0.1]);
        assert_eq!(&row[12159..12161], &[0.1, 0.]);
    }
    #[test]
    fn listener_turn_expires_and_transform_does_not_inherit_count() {
        let mut obs = ListenerLog::default();
        obs.activate(10344120, 84, "survived_once", 9);
        let mut row = vec![0.; 17047];
        obs.encode(&mut row, 0, 84, 10344120, 9);
        obs.encode(&mut row, 1, 84, 10344120, 10);
        obs.encode(&mut row, 2, 84, 11032110, 9);
        assert_eq!((row[12006], row[12014]), (0.1, 1.));
        assert_eq!((row[12023], row[12031], row[12040]), (0.1, 0., 0.));
    }
}
