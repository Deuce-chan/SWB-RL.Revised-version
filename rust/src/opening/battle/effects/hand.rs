use super::*;

impl Battle<'_> {
    pub(super) fn effect_transform_free_spell(&mut self, i: usize, op: &Op, targets: &[u64]) {
        for &entity in targets {
            let id = op.card_id.unwrap();
            self.transform_hand(i, entity, id, false);
            self.turn_discounts
                .insert(entity, self.repo.get(id).unwrap().cost);
        }
    }

    pub(super) fn effect_spellboost_hand(&mut self, i: usize, targets: &[u64], amount: i64) {
        for &entity in targets {
            self.boost_in_hand(i, entity, amount);
        }
    }

    pub(super) fn effect_copy_to_hand(&mut self, i: usize, op: &Op, targets: &[u64], amount: i64) {
        for &target in targets {
            if op.target == "own_unit" {
                if let Some(card) = self.boards[i]
                    .iter()
                    .find(|u| u.entity_id == target)
                    .map(|u| u.card_id)
                {
                    let fresh = self.state.next_entity_id;
                    if self.state.players[i].hand.len() < 9 {
                        self.discounts.insert(fresh, amount);
                    }
                    self.enter_hand(i, card);
                }
                continue;
            }
            if let Some(&(card, _)) = self.state.players[1 - i]
                .hand
                .iter()
                .find(|h| h.1 == target)
            {
                let fresh = self.state.next_entity_id;
                if self.state.players[i].hand.len() < 9 {
                    self.inherit_entity(target, fresh);
                    *self.discounts.entry(fresh).or_default() +=
                        if op.mode.as_deref() == Some("subtract") {
                            amount
                        } else {
                            -amount
                        };
                }
                self.enter_hand(i, card);
            }
        }
    }

    pub(super) fn effect_change_enemy_hand_cost(&mut self, i: usize, targets: &[u64], amount: i64) {
        for &entity in targets {
            *self.opponent_surcharges[1 - i].entry(entity).or_default() += amount;
        }
    }

    pub(super) fn effect_change_cost_temporarily(&mut self, op: &Op, targets: &[u64], amount: i64) {
        for &entity in targets {
            *self.turn_discounts.entry(entity).or_default() += if op.mode.as_deref() == Some("add")
            {
                -amount
            } else {
                amount
            };
        }
    }

    pub(super) fn effect_change_cost(&mut self, i: usize, op: &Op, targets: &[u64], amount: i64) {
        for &entity in targets {
            if let Some(&(card, _)) = self.state.players[i].hand.iter().find(|h| h.1 == entity) {
                if op.mode.as_deref() == Some("set") {
                    self.discounts
                        .insert(entity, self.repo.get(card).unwrap().cost - amount);
                } else if op.mode.as_deref() == Some("add") {
                    *self.discounts.entry(entity).or_default() -= amount;
                } else {
                    *self.discounts.entry(entity).or_default() += amount;
                }
            }
        }
    }

    pub(super) fn effect_buff_hand_card(
        &mut self,
        i: usize,
        op: &Op,
        targets: &[u64],
        amount: i64,
    ) {
        let i = if op.target == "all_enemy_hand" {
            1 - i
        } else {
            i
        };
        for &entity in targets {
            if !self.state.players[i].hand.iter().any(|h| h.1 == entity) {
                continue;
            }
            let delta = self.hand_buffs.entry(entity).or_default();
            delta.0 += amount;
            delta.1 += op.secondary_amount;
        }
    }

    pub(super) fn effect_transform_hand_from_random_enemy_deck(
        &mut self,
        i: usize,
        targets: &[u64],
    ) {
        for &entity in targets {
            let len = self.state.players[1 - i].deck.len();
            if len == 0 {
                continue;
            }
            let pos = self.state.rng.randbelow(len);
            let replacement = self.state.players[1 - i].deck[pos];
            self.transform_hand(i, entity, replacement, false);
            if let Some(&Some(old)) = self.returned[1 - i].get(pos) {
                self.inherit_entity(old, entity);
            }
            if let Some(&change) = self.deck_changes[1 - i].get(pos) {
                self.inherit_deck(entity, change);
            }
        }
    }

    pub(super) fn effect_remove_hand_cards(&mut self, i: usize, op: &Op, targets: &[u64]) {
        let hand;
        let targets = if op.kind == "redraw_hand" {
            hand = self.state.players[i]
                .hand
                .iter()
                .map(|h| h.1)
                .collect::<Vec<_>>();
            hand.as_slice()
        } else {
            targets
        };
        for id in targets {
            let p = &mut self.state.players[i];
            if let Some(index) = p.hand.iter().position(|item| item.1 == *id) {
                let (card, entity) = p.hand.remove(index);
                let cost = self.cost(card, entity);
                let p = &mut self.state.players[i];
                if op.kind == "discard" {
                    self.discounts.remove(&entity);
                    self.hand_buffs.remove(&entity);
                    self.spellboosts.remove(&entity);
                    self.hand_keywords.remove(&entity);
                    self.no_last_words.remove(&entity);
                    #[cfg(feature = "four-l")]
                    {
                        self.queue.log_l(23, i, card, entity, 1, self.state.turn);
                    }
                    p.shadows += 1;
                    #[cfg(feature = "four-l")]
                    {
                        self.queue.causes_l.insert(entity, "discard");
                    }
                    p.graveyard.push((card, entity));
                    self.queue.costs.insert(entity, cost);
                    self.queue(i, card, entity, "discarded");
                    continue;
                }
                #[cfg(feature = "four-l")]
                self.queue.log_l(22, i, card, entity, 1, self.state.turn);
                let dest = self.state.rng.randbelow(p.deck.len() + 1);
                self.returned[i].resize(p.deck.len(), None);
                self.returned[i].insert(dest, Some(entity));
                if let Some(gauge) = self.burst_bonus.remove(&entity) {
                    self.queue.pending_burst.insert(entity, gauge);
                }
                p.deck.insert(dest, card);
                if !self.deck_changes[i].is_empty() {
                    self.deck_changes[i].insert(dest, (0, 0));
                }
            }
        }
        if op.kind == "redraw_hand" {
            for _ in targets {
                self.draw_for(i);
                if self.winner().is_some() {
                    break;
                }
            }
        }
    }

    pub(super) fn effect_copy_leftmost_hand_to_hand(&mut self, i: usize, amount: i64) {
        let originals = self.state.players[i]
            .hand
            .iter()
            .take(amount as usize)
            .copied()
            .collect::<Vec<_>>();
        for (card, old) in originals {
            let fresh = self.state.next_entity_id;
            if self.state.players[i].hand.len() < 9 {
                self.inherit_entity(old, fresh);
            }
            self.enter_hand(i, card);
        }
    }

    pub(super) fn effect_discard_evidence_damage(&mut self, i: usize, op: &Op) {
        let ids = self.state.players[i]
            .hand
            .iter()
            .filter_map(|&(card, id)| {
                let c = self.repo.get(card).unwrap();
                (c.tribe_id == 21 && c.card_type == "护符").then_some(id)
            })
            .collect::<Vec<_>>();
        let mut discard = op.clone();
        discard.banish_costs = None;
        discard.kind = "discard".into();
        self.perform(i, &discard, &ids);
        let mut hit = discard;
        hit.kind = "damage_unit".into();
        hit.target = "random_enemy_unit".into();
        for _ in ids {
            self.queue.jobs.push_back(Job::Effect {
                owner: i,
                source: 0,
                op: Box::new(hit.clone()),
            });
        }
    }

    pub(super) fn effect_banish_lowest_cost_hand(&mut self, i: usize) {
        let mut cheapest = i64::MAX;
        let mut options = vec![];
        for (index, &(card, entity)) in self.state.players[i].hand.iter().enumerate() {
            let cost = self.cost(card, entity);
            if cost > cheapest {
                continue;
            }
            if cost < cheapest {
                cheapest = cost;
                options.clear();
            }
            options.push(index);
        }
        if let Some(&index) = self.state.rng.choice(&options) {
            let (card, entity) = self.state.players[i].hand.remove(index);
            #[cfg(feature = "four-l")]
            self.queue.log_l(1002, i, card, entity, 1, self.state.turn);
            self.discounts.remove(&entity);
            self.hand_buffs.remove(&entity);
            self.spellboosts.remove(&entity);
            self.hand_keywords.remove(&entity);
            self.no_last_words.remove(&entity);
            self.banished[i].push((card, entity));
        }
    }

    pub(super) fn effect_add_card(&mut self, i: usize, op: &Op, amount: i64) {
        let card = op.card_id.unwrap();
        let fresh = self.state.next_entity_id;
        if op.mode.as_deref() == Some("set") && self.state.players[i].hand.len() < 9 {
            self.discounts
                .insert(fresh, self.repo.get(card).unwrap().cost - amount);
        }
        self.enter_hand(i, card);
        #[cfg(feature = "four-l")]
        if card == crate::three::BULLET
            && let Some(ev) = self
                .queue
                .events_l
                .as_mut()
                .and_then(|v| v.last_mut())
                .filter(|x| x.kind == 19 && x.entity == fresh)
        {
            ev.kind = 1001;
        }
        if let Some(key) = &op.target_key {
            self.queue.bindings.insert(key.clone(), vec![(fresh, card)]);
        }
    }
}
