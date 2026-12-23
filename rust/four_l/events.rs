const EVENT_NAMES_L: &[&str] = &[
    "",
    "turn_started",
    "turn_ended",
    "card_drawn",
    "card_played",
    "follower_summoned",
    "amulet_entered",
    "spell_resolved",
    "follower_evolved",
    "follower_super_evolved",
    "super_evolution_attack_bonus",
    "attack_declared",
    "combat_started",
    "damage_dealt",
    "damage_applied",
    "follower_destroyed",
    "amulet_destroyed",
    "game_ended",
    "card_banished",
    "card_added_to_hand",
    "card_added_to_deck",
    "card_returned_to_hand",
    "card_returned_to_deck",
    "card_discarded",
    "death_detected",
    "entity_left_play",
    "death_batch_start",
    "death_batch_end",
    "last_words_start",
    "last_words_complete",
    "damage_prevented",
    "barrier_consumed",
    "bane_triggered",
    "drain_healed",
    "leader_healed",
    "ambush_lost",
    "spellboosted",
    "graveyard_entered",
    "shadows_changed",
    "necromancy_activated",
    "reanimate_resolved",
    "graveyard_card_returned",
    "graveyard_card_summoned",
    "graveyard_card_banished",
    "cooperation_changed",
    "combo_changed",
    "earth_sigils_changed",
    "earth_sigils_merged",
    "earth_rite_activated",
    "earth_sigil_destroy_prevented",
    "effect_destroy_prevented",
    "card_fused",
    "hand_card_transformed",
    "hand_card_summoned",
    "card_ability_granted",
    "deck_card_cost_changed",
    "deck_card_transformed",
    "deck_duplicates_banished",
    "deck_replaced",
    "empty_deck_outcome_changed",
    "empty_deck_draw_resolved",
    "leader_max_health_changed",
    "board_card_transformed",
    "card_invoked",
    "amulet_activated",
    "faith_placed",
    "faith_value_changed",
    "faith_consumed",
    "faith_consume_failed",
    "faith_ability_granted",
    "faith_ability_triggered",
    "random_distribution_resolved",
    "random_choices_selected",
    "max_mana_changed",
    "extra_pp_used",
    "extra_pp_refreshed",
    "evolution_points_restored",
    "super_evolution_points_restored",
    "union_burst_activated",
    "follower_healed",
    "follower_stats_increased",
    "follower_stats_decreased",
    "follower_damaged_survived",
    "amulet_countdown_changed",
    "follower_abilities_removed",
    "follower_last_words_removed",
    "leader_barrier_granted",
    "leader_damage_modifier_added",
    "emblem_gained",
    "emblem_removed",
    "emblem_triggered",
    "card_listener_triggered",
    "emblem_countdown_changed",
    "emblem_expired",
    "follower_attack_capacity_granted",
    "hand_follower_stats_increased",
    "union_burst_gauge_changed",
    "follower_turn_end_destroy_granted",
    "follower_turn_end_banish_granted",
    "follower_turn_end_ability_granted",
    "faith_mode_selection_bonus_granted",
    "mode_selected",
    "deck_followers_buffed",
];
#[derive(Clone)]
struct ObservedL {
    private_hand: bool,
    meta: Option<(&'static str, String)>,
    kind: usize,
    owner: usize,
    card: i64,
    entity: u64,
    value: i64,
    turn: u32,
    source: u64,
}
impl effects::Queue {
    fn tag_l(&mut self, key: &'static str, value: &str) {
        if let Some(last) = self.events_l.as_mut().and_then(|v| v.last_mut()) {
            last.meta = Some((key, value.to_owned()));
        }
    }
    fn log_l(&mut self, kind: usize, owner: usize, card: i64, entity: u64, value: i64, turn: u32) {
        if let Some(events) = self.events_l.as_mut() {
            events.push(ObservedL {
                private_hand: false,
                meta: None,
                kind,
                owner,
                card,
                entity,
                value,
                turn,
                source: self.source_l,
            });
        }
    }
}

impl effects::Queue {
    fn hand_l(&mut self, owner: usize, card: i64, entity: u64, event: &str, turn: u32) {
        self.observations_l.hand(card, entity, event, turn);
        let fired = self.observations_l.fired_l.is_some();
        self.flush_listener_l(owner, card, entity, turn);
        if fired && let Some(ev) = self.events_l.as_mut().and_then(|v| v.last_mut()) {
            ev.private_hand = true;
        }
    }
    fn flush_listener_l(&mut self, owner: usize, card: i64, entity: u64, turn: u32) {
        if let Some((kind, event)) = self.observations_l.fired_l.take() {
            self.log_l(kind, owner, card, entity, 0, turn);
            if let Some(last) = self.events_l.as_mut().and_then(|v| v.last_mut()) {
                last.meta = Some(("trigger", event.to_owned()));
            }
        }
    }
}
#[test]
fn listener_history_uses_trigger_label_and_skips_unmatched_conditions() {
    let mut q = effects::Queue::default();
    q.events_l = Some(vec![]);
    q.hand_l(0, 11032110, 42, "amulet_activated", 7);
    q.hand_l(0, 11032110, 42, "turn_ended", 7);
    let events = q.events_l.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].kind, events[0].entity), (91, 42));
    assert_eq!(events[0].meta, Some(("trigger", "amulet_activated".into())));
}
