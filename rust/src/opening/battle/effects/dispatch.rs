use super::*;

impl Battle<'_> {
    pub(super) fn perform(&mut self, i: usize, op: &Op, targets: &[u64]) {
        let amount = if let Some(costs) = &op.banish_costs {
            let deck = &mut self.state.players[i].deck;
            let before = deck.len();
            let mut pos = 0;
            deck.retain(|id| {
                if costs.contains(&self.repo.get(*id).unwrap().cost) {
                    self.banished[i].push((*id, 0));
                    if !self.returned[i].is_empty() {
                        self.returned[i].remove(pos);
                    }
                    if !self.deck_changes[i].is_empty() {
                        self.deck_changes[i].remove(pos);
                    }
                    false
                } else {
                    pos += 1;
                    true
                }
            });
            (before - deck.len()) as i64
        } else {
            self.amount(i, op)
        };
        if op.target == "all_enemy_units_and_leader" {
            self.deal_to_leader(1 - i, amount);
        }
        if op.kind == "damage_unit" && (targets == [u64::MAX] || targets == [u64::MAX - 1]) {
            self.deal_to_leader(if targets[0] == u64::MAX { 1 - i } else { i }, amount);
            return;
        }
        match op.kind.as_str() {
            "random_distribute" => self.effect_distribute_crystals(i, targets),
            "grant_faith_mode_selection_bonus" | "grant_faith_ability" => {
                self.effect_grant_faith_bonus(i, op)
            }
            "transform_free_spell" => self.effect_transform_free_spell(i, op, targets),
            "buff_deck_followers" | "discount_deck_followers" | "halve_deck_cost" => {
                self.effect_modify_deck_followers(i, op)
            }
            "replace_deck" => self.effect_replace_deck(i, op),
            "add_leader_damage_modifier" => self.effect_add_leader_damage_modifier(i, amount),
            "protect_leader" => self.effect_protect_leader(i),
            "set_leader_max_health" => self.effect_set_leader_max_health(i, op, amount),
            "destroy_same_name" => self.effect_destroy_same_name(i, targets),
            "add_card_to_deck" => self.effect_add_card_to_deck(i, op),
            "distribute_damage" => self.effect_distribute_damage(i, op, amount),
            "add_union_burst_gauge" => self.advance_burst(i),
            "spellboost_hand" => self.effect_spellboost_hand(i, targets, amount),
            "copy_to_hand" => self.effect_copy_to_hand(i, op, targets, amount),
            "change_cost" if op.target == "all_enemy_hand" => {
                self.effect_change_enemy_hand_cost(i, targets, amount)
            }
            "change_cost" if op.duration.as_deref() == Some("until_end_of_turn") => {
                self.effect_change_cost_temporarily(op, targets, amount)
            }
            "change_cost" => self.effect_change_cost(i, op, targets, amount),
            "buff_hand_card" => self.effect_buff_hand_card(i, op, targets, amount),
            "transform_deck_cards" => self.effect_transform_deck_cards(i, op),
            "transform" | "transform_board_from_random_own_deck" => {
                self.effect_transform(i, op, targets)
            }
            "copy_random_enemy_deck_to_hand" => {
                self.effect_copy_random_enemy_deck_to_hand(i, op, amount)
            }
            "transform_hand_from_random_enemy_deck" => {
                self.effect_transform_hand_from_random_enemy_deck(i, targets)
            }
            "redraw_hand" | "return_to_deck" | "discard" => {
                self.effect_remove_hand_cards(i, op, targets)
            }
            "copy_leftmost_hand_to_hand" => self.effect_copy_leftmost_hand_to_hand(i, amount),
            "summon_hand_copy" => self.effect_summon_hand_copy(i, op, targets),
            "summon_from_hand" => self.effect_summon_from_hand(i, targets),
            "summon_from_deck" => self.effect_summon_from_deck(i, op, amount),
            "draw_filtered" => self.effect_draw_filtered(i, op, amount),
            "add_leader_barrier" => self.leader_barriers[i] += amount as u32,
            "add_combo" => self.effect_add_combo(i, op, amount),
            "change_leader_max_health" => self.effect_change_leader_max_health(i, op, amount),
            "increase_countdown" if op.target == "all_own_emblems" && op.emblem_id.is_none() => {
                self.effect_extend_all_emblems(i, amount)
            }
            "increase_countdown" | "remove_emblem" | "reduce_countdown"
                if op.emblem_id.is_some() =>
            {
                self.effect_modify_emblem(i, op, amount)
            }
            "discard_evidence_damage" => self.effect_discard_evidence_damage(i, op),
            "draw_summon_forest_follower" => self.effect_draw_summon_forest_follower(i),
            "remove_all_emblems" => self.effect_remove_all_emblems(),
            "win_on_empty" => self.win_on_empty[i] = true,
            "gain_emblem" => self.effect_gain_emblem(i, op),
            "banish_lowest_cost_hand" => self.effect_banish_lowest_cost_hand(i),
            "banish_deck_duplicates" => self.effect_banish_deck_duplicates(i),
            "consume_evidence" => self.effect_consume_evidence(i, amount),
            "restore_evolution_points" | "restore_super_evolution_points" => {
                self.effect_restore_evolution_points(i, op, amount)
            }
            "add_earth_sigils" => self.effect_add_earth_sigils(i, amount),
            "add_shadows" => self.state.players[i].shadows += amount as usize,
            "draw" => self.effect_draw(i, op, amount),
            "grant_effect_destroy_immunity" => self.effect_grant_effect_destroy_immunity(targets),
            "grant_puppet_damage" | "grant_draw" | "grant_summon" | "grant_resummon" => {
                self.effect_grant_last_words(i, op, targets)
            }
            "summon_copy" | "summon_exact_copy" => self.effect_summon_copy(i, op, targets),
            "reanimate" => self.effect_reanimate(i, op, amount),
            "select_targets" => self.effect_select_targets(i, op, targets),
            "shuffle_highest_destroyed" => self.effect_shuffle_highest_destroyed(i),
            "summon_distinct_destroyed" => self.effect_summon_distinct_destroyed(i, amount),
            "summon_destroyed_amulets" => self.effect_summon_destroyed_amulets(i, op, amount),
            "copy_destroyed_followers_to_hand" => {
                self.effect_copy_destroyed_followers_to_hand(i, op, amount)
            }
            "summon" => self.effect_summon(i, op),
            "add_card" => self.effect_add_card(i, op, amount),
            "damage_leader" | "heal_leader" => self.effect_modify_leader_health(i, op, amount),
            "spend_mana" => self.effect_spend_mana(i, amount),
            "restore_mana" => self.effect_restore_mana(i, amount),
            "return_from_graveyard_to_hand" | "summon_from_graveyard" | "banish_from_graveyard" => {
                self.effect_resolve_graveyard(i, op, targets)
            }
            "change_max_mana" => self.effect_change_max_mana(i, amount),
            _ => self.effect_resolve_board_targets(i, op, targets, amount),
        }
    }
}
