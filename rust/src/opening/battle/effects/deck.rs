use super::*;

impl Battle<'_> {
    pub(super) fn effect_modify_deck_followers(&mut self, i: usize, op: &Op) {
        let deck = &self.state.players[i].deck;
        self.deck_changes[i].resize(deck.len(), (0, 0));
        for (&id, (discount, buff)) in deck.iter().zip(self.deck_changes[i].iter_mut()) {
            let def = self.repo.get(id).unwrap();
            // Raio cannot bank a discount below zero for later cost increases.
            let current = (def.cost - *discount).max(0);
            match op.kind.as_str() {
                "halve_deck_cost" => *discount += current.div_euclid(2),
                "discount_deck_followers" if def.card_type == "随从" => {
                    *discount += current.min(3)
                }
                "buff_deck_followers" if def.card_type == "随从" => *buff += 1,
                _ => {}
            }
        }
    }

    pub(super) fn effect_replace_deck(&mut self, i: usize, op: &Op) {
        self.deck_changes[i].clear();
        self.returned[i].clear();
        let deck = &mut self.state.players[i].deck;
        deck.clone_from(&op.replacement);
        self.state.rng.shuffle(deck);
    }

    pub(super) fn effect_add_card_to_deck(&mut self, i: usize, op: &Op) {
        let deck = &mut self.state.players[i].deck;
        let index = self.state.rng.randbelow(deck.len() + 1);
        deck.insert(index, op.card_id.unwrap());
        if !self.returned[i].is_empty() {
            self.returned[i].insert(index, None);
        }
        if !self.deck_changes[i].is_empty() {
            self.deck_changes[i].insert(index, (0, 0));
        }
    }

    pub(super) fn effect_transform_deck_cards(&mut self, i: usize, op: &Op) {
        for (idx, id) in self.state.players[i].deck.iter_mut().enumerate() {
            if Some(*id) == op.card_id_filter {
                if let Some(slot) = self.returned[i].get_mut(idx) {
                    *slot = None;
                }
                if let Some(delta) = self.deck_changes[i].get_mut(idx) {
                    *delta = (0, 0);
                }
                *id = op.card_id.unwrap();
            }
        }
    }

    pub(super) fn effect_copy_random_enemy_deck_to_hand(&mut self, i: usize, op: &Op, amount: i64) {
        let len = self.state.players[1 - i].deck.len();
        let selected = self
            .state
            .rng
            .sample(&(0..len).collect::<Vec<_>>(), len.min(amount as usize));
        let mut bound = Vec::new();
        for index in selected {
            let card = self.state.players[1 - i].deck[index];
            let entity = self.state.next_entity_id;
            if let Some(&Some(old)) = self.returned[1 - i].get(index) {
                self.inherit_entity(old, entity);
            }
            if self.state.players[i].hand.len() < 9
                && let Some(&change) = self.deck_changes[1 - i].get(index)
            {
                self.inherit_deck(entity, change);
            }
            self.enter_hand(i, card);
            if self.state.players[i].hand.last() == Some(&(card, entity)) {
                bound.push((entity, card));
            }
        }
        if let Some(key) = &op.target_key {
            self.queue.bindings.insert(key.clone(), bound);
        }
    }

    pub(super) fn effect_draw_filtered(&mut self, i: usize, op: &Op, amount: i64) {
        let mut drawn_names = Vec::new();
        let limit = if op.draw_all_named.is_some() {
            self.state.players[i].deck.len()
        } else {
            amount as usize
        };
        for _ in 0..limit {
            let candidates = self.state.players[i]
                .deck
                .iter()
                .enumerate()
                .filter_map(|(idx, id)| {
                    let c = self.repo.get(*id)?;
                    ((!op.combo_cost || c.cost as usize == self.played[i])
                        && !drawn_names.contains(&c.name)
                        && op.deck_card_id_filter.is_none_or(|wanted| *id == wanted)
                        && op
                            .life_min_filter
                            .is_none_or(|n| c.life.is_some_and(|v| v >= n))
                        && op
                            .life_max_filter
                            .is_none_or(|n| c.life.is_some_and(|v| v <= n))
                        && op.draw_all_named.is_none_or(|wanted| *id == wanted)
                        && op
                            .deck_ability_filter
                            .as_ref()
                            .is_none_or(|kw| c.ability_keywords.contains(kw))
                        && op
                            .card_type_filter
                            .as_ref()
                            .is_none_or(|t| t == &c.card_type)
                        && op.class_id_filter.is_none_or(|cl| cl == c.class_id)
                        && op.cost_min_filter.is_none_or(|v| v <= c.cost)
                        && op.cost_max_filter.is_none_or(|v| v >= c.cost))
                    .then_some(idx)
                })
                .collect::<Vec<_>>();
            let Some(&index) = self.state.rng.choice(&candidates) else {
                break;
            };
            let card = self.state.players[i].deck.remove(index);
            if op.distinct_card_names {
                drawn_names.push(self.repo.get(card).unwrap().name.clone());
            }
            if let Some(key) = &op.target_key {
                self.queue
                    .bindings
                    .entry(key.clone())
                    .or_default()
                    .push((self.state.next_entity_id, card));
            }
            self.draw_modified(i, card, index);
        }
    }

    pub(super) fn effect_draw_summon_forest_follower(&mut self, i: usize) {
        let entity = self.state.next_entity_id;
        self.draw_for(i);
        if self.boards[i].len() < 5
            && let Some(&(id, last)) = self.state.players[i].hand.last()
            && last == entity
            && let Some(card) = self.repo.get(id)
            && card.class_id == 1
            && card.card_type == "随从"
        {
            self.state.players[i].hand.pop();
            self.turn_discounts.remove(&entity);
            if self.summon_entity(i, id, entity).is_some()
                && let Some((attack, life)) = self.hand_buffs.remove(&entity)
            {
                let u = self.boards[i].last_mut().unwrap();
                u.modify_attack(attack);
                u.health += life;
            }
        }
    }

    pub(super) fn effect_banish_deck_duplicates(&mut self, i: usize) {
        let mut seen = std::collections::BTreeSet::new();
        let mut pos = 0;
        self.state.players[i].deck.retain(|&card| {
            if seen.insert(card) {
                pos += 1;
                true
            } else {
                self.banished[i].push((card, 0));
                if !self.returned[i].is_empty() {
                    self.returned[i].remove(pos);
                }
                if !self.deck_changes[i].is_empty() {
                    self.deck_changes[i].remove(pos);
                }
                false
            }
        });
    }

    pub(super) fn effect_draw(&mut self, i: usize, op: &Op, amount: i64) {
        let i = if op.target == "enemy_leader" {
            1 - i
        } else {
            i
        };
        for _ in 0..amount {
            let fresh = self.state.next_entity_id;
            let card = self.state.players[i].deck.last().copied();
            self.draw_for(i);
            if let (Some(key), Some(card)) = (&op.target_key, card) {
                self.queue
                    .bindings
                    .entry(key.clone())
                    .or_default()
                    .push((fresh, card));
            }
            if self.winner().is_some() {
                break;
            }
        }
    }
}
