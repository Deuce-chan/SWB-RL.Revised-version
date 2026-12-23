use super::*;

impl Battle<'_> {
    pub(super) fn effect_summon_hand_copy(&mut self, i: usize, op: &Op, targets: &[u64]) {
        let mut bound = vec![];
        for &old in targets {
            let Some(&(card, _)) = self.state.players[i].hand.iter().find(|h| h.1 == old) else {
                continue;
            };
            let Some(entity) = self.summon(i, card) else {
                break;
            };
            self.inherit_entity(old, entity);
            let unit = self.boards[i].last_mut().unwrap();
            if let Some(&(a, h)) = self.hand_buffs.get(&old) {
                unit.modify_attack(a);
                unit.health += h;
            }
            if let Some(keys) = self.hand_keywords.get(&old) {
                for key in keys {
                    unit.grant(key, unit.storm);
                }
            }
            if self.no_last_words.contains(&old) {
                self.no_last_words.insert(entity);
            }
            bound.push((entity, card));
        }
        if let Some(key) = &op.target_key {
            self.queue.bindings.insert(key.clone(), bound);
        }
    }

    pub(super) fn effect_summon_from_hand(&mut self, i: usize, targets: &[u64]) {
        for &entity in targets {
            if self.boards[i].len() >= 5 {
                break;
            }
            if let Some(index) = self.state.players[i]
                .hand
                .iter()
                .position(|h| h.1 == entity)
            {
                let (id, _) = self.state.players[i].hand.remove(index);
                #[cfg(feature = "four-l")]
                self.queue.log_l(53, i, id, entity, 1, self.state.turn);
                self.summon_entity(i, id, entity);
                let u = self.boards[i].last_mut().unwrap();
                if let Some((a, h)) = self.hand_buffs.remove(&entity) {
                    u.modify_attack(a);
                    u.health += h;
                }
                if let Some(keys) = self.hand_keywords.remove(&entity) {
                    for key in keys {
                        u.grant(&key, u.storm);
                    }
                }
            }
        }
    }

    pub(super) fn effect_summon_from_deck(&mut self, i: usize, op: &Op, amount: i64) {
        let deck = &mut self.state.players[i].deck;
        let mut choices = deck
            .iter()
            .enumerate()
            .filter_map(|(idx, &id)| {
                let c = self.repo.get(id)?;
                (op.card_type_filter.as_ref() == Some(&c.card_type)
                    && op.class_id_filter.is_none_or(|cl| cl == c.class_id)
                    && op.cost_min_filter.is_none_or(|v| v <= c.cost)
                    && op.cost_max_filter.is_none_or(|v| v >= c.cost))
                .then_some((idx, id))
            })
            .collect::<Vec<_>>();
        let mut selected = vec![];
        for _ in 0..(amount as usize).min(5 - self.boards[i].len()) {
            let Some(&(idx, id)) = self.state.rng.choice(&choices) else {
                break;
            };
            selected.push((idx, id));
            let name = &self.repo.get(id).unwrap().name;
            choices.retain(|&(_, other)| &self.repo.get(other).unwrap().name != name);
        }
        let mut indices = selected.iter().map(|&(idx, _)| idx).collect::<Vec<_>>();
        indices.sort_unstable();
        let mut buffs = std::collections::BTreeMap::new();
        let mut returned = std::collections::BTreeMap::new();
        for index in indices.into_iter().rev() {
            if !self.returned[i].is_empty() {
                returned.insert(index, self.returned[i].remove(index));
            }
            deck.remove(index);
            if !self.deck_changes[i].is_empty() {
                buffs.insert(index, self.deck_changes[i].remove(index).1);
            }
        }
        let mut bound = vec![];
        for (index, card) in selected {
            if let Some(entity) =
                self.summon_modified(i, card, buffs.get(&index).copied().unwrap_or_default())
            {
                if let Some(Some(old)) = returned.remove(&index) {
                    self.apply_returned_unit(i, old, entity);
                }
                bound.push((entity, card));
            }
        }
        if let Some(key) = &op.target_key {
            self.queue.bindings.insert(key.clone(), bound);
        }
    }

    pub(super) fn effect_summon_copy(&mut self, i: usize, op: &Op, targets: &[u64]) {
        let mut bound = vec![];
        for &original in targets {
            if let Some(pair) = self.summon_snapshot(i, original, op.secondary_amount) {
                bound.push(pair);
            }
        }
        if let Some(key) = &op.target_key {
            self.queue.bindings.insert(key.clone(), bound);
        }
    }

    pub(super) fn effect_reanimate(&mut self, i: usize, op: &Op, amount: i64) {
        let mut best = Vec::new();
        let mut highest = -1;
        for (index, &id) in self.destroyed_followers[i].iter().enumerate() {
            let cost = self.repo.get(id).unwrap().cost;
            if cost > amount || cost < highest {
                continue;
            }
            if cost > highest {
                best.clear();
                highest = cost;
            }
            best.push((index, id));
        }
        let selected = self.state.rng.choice(&best).copied();
        #[cfg(feature = "four-l")]
        if let Some((index, id)) = selected
            && self.boards[i].len() < 5
        {
            let parent = self.queue.destroyed_origins_l[i]
                .get(index)
                .copied()
                .unwrap_or(1);
            let e = self.state.next_entity_id;
            self.queue.log_l(40, i, id, e, amount, self.state.turn);
            self.queue.hand_origins.insert(e, (4, parent));
        }
        let summoned = selected.and_then(|(_, card)| self.summon(i, card).map(|id| (id, card)));
        if let Some(key) = &op.target_key {
            self.queue
                .bindings
                .insert(key.clone(), summoned.into_iter().collect());
        }
    }

    pub(super) fn effect_shuffle_highest_destroyed(&mut self, i: usize) {
        let history = &self.destroyed_followers[i];
        if let Some(max) = history
            .iter()
            .map(|id| self.repo.get(*id).unwrap().cost)
            .max()
        {
            let candidates = history
                .iter()
                .copied()
                .filter(|id| self.repo.get(*id).unwrap().cost == max)
                .collect::<Vec<_>>();
            let card = *self.state.rng.choice(&candidates).unwrap();
            let deck = &mut self.state.players[i].deck;
            let idx = self.state.rng.randbelow(deck.len() + 1);
            deck.insert(idx, card);
            if !self.returned[i].is_empty() {
                self.returned[i].insert(idx, None);
            }
            if !self.deck_changes[i].is_empty() {
                self.deck_changes[i].insert(idx, (0, 0));
            }
        }
    }

    pub(super) fn effect_summon_distinct_destroyed(&mut self, i: usize, amount: i64) {
        let mut index = std::collections::BTreeMap::new();
        let mut cards = vec![];
        for &card in &self.destroyed_followers[i] {
            let name = &self.repo.get(card).unwrap().name;
            if let Some(&idx) = index.get(name) {
                cards[idx] = card;
            } else {
                index.insert(name, cards.len());
                cards.push(card);
            }
        }
        for id in self
            .state
            .rng
            .sample(&cards, cards.len().min(amount as usize))
        {
            self.summon(i, id);
        }
    }

    pub(super) fn effect_summon_destroyed_amulets(&mut self, i: usize, op: &Op, amount: i64) {
        let mut names = std::collections::BTreeSet::new();
        let mut options = self.destroyed_amulets[i]
            .iter()
            .copied()
            .filter(|&id| {
                let card = self.repo.get(id).unwrap();
                op.history_filter
                    .as_ref()
                    .is_none_or(|f| f.matches_as(card, "护符"))
                    && (!op.distinct_card_names || names.insert(&card.name))
            })
            .collect::<Vec<_>>();
        if op.highest_base_cost_only
            && let Some(high) = options
                .iter()
                .map(|id| self.repo.get(*id).unwrap().cost)
                .max()
        {
            options.retain(|id| self.repo.get(*id).unwrap().cost == high);
        }
        for id in self.state.rng.sample(
            &options,
            options
                .len()
                .min(amount as usize)
                .min(5 - self.boards[i].len()),
        ) {
            if let Some(n) = self.programs[&id].crystal {
                let entity = self.state.next_entity_id;
                self.state.next_entity_id += 1;
                self.boards[i].push(Unit {
                    listener_flags: self.programs[&id].listener_flags,
                    card_id: id,
                    entity_id: entity,
                    amulet: true,
                    countdown: Some(n),
                    aura: self.repo.get(id).unwrap().ability_keywords.contains("灵气"),
                    ..Default::default()
                });
            } else {
                self.summon(i, id);
            }
        }
    }

    pub(super) fn effect_copy_destroyed_followers_to_hand(
        &mut self,
        i: usize,
        op: &Op,
        amount: i64,
    ) {
        let mut names = std::collections::BTreeSet::new();
        let candidates = self.destroyed_followers[i]
            .iter()
            .copied()
            .filter(|&card| {
                let c = self.repo.get(card).unwrap();
                op.history_filter.as_ref().is_none_or(|f| f.matches(c))
                    && (!op.distinct_card_names || names.insert(&c.name))
            })
            .collect::<Vec<_>>();
        for card in self
            .state
            .rng
            .sample(&candidates, candidates.len().min(amount as usize))
        {
            self.enter_hand(i, card);
        }
    }

    pub(super) fn effect_summon(&mut self, i: usize, op: &Op) {
        let card = op.card_id.unwrap();
        let summoned = self.summon(
            if op.target == "enemy_leader" {
                1 - i
            } else {
                i
            },
            card,
        );
        if let Some(key) = &op.target_key {
            self.queue.bindings.insert(
                key.clone(),
                summoned.into_iter().map(|id| (id, card)).collect(),
            );
        }
    }

    pub(super) fn effect_resolve_graveyard(&mut self, i: usize, op: &Op, targets: &[u64]) {
        for &entity in targets {
            let Some(n) = self.state.players[i]
                .graveyard
                .iter()
                .position(|x| x.1 == entity)
            else {
                continue;
            };
            let (id, _) = self.state.players[i].graveyard[n];
            match op.kind.as_str() {
                "return_from_graveyard_to_hand" if self.state.players[i].hand.len() >= 9 => {
                    continue;
                }
                "summon_from_graveyard" if self.boards[i].len() >= 5 => continue,
                _ => {}
            }
            self.state.players[i].graveyard.remove(n);
            // Entity identity survives the move. Effects attached to its old zone do not.
            self.discounts.remove(&entity);
            self.turn_discounts.remove(&entity);
            self.hand_buffs.remove(&entity);
            self.hand_keywords.remove(&entity);
            self.spellboosts.remove(&entity);
            self.no_last_words.remove(&entity);
            self.granted_words.remove(&entity);
            self.granted_immunity.remove(&entity);
            self.fused.remove(&entity);
            self.fusion_used.remove(&entity);
            self.burst_bonus.remove(&entity);
            self.temporary_attack.remove(&entity);
            for costs in &mut self.opponent_surcharges {
                costs.remove(&entity);
            }
            #[cfg(feature = "four-l")]
            self.queue.stat_history.remove(&entity);
            match op.kind.as_str() {
                "return_from_graveyard_to_hand" => {
                    self.state.players[i].hand.push((id, entity));
                    #[cfg(feature = "four-l")]
                    self.queue.log_l(41, i, id, entity, 0, self.state.turn);
                }
                "summon_from_graveyard" => {
                    #[cfg(feature = "four-l")]
                    self.queue.log_l(42, i, id, entity, 0, self.state.turn);
                    self.summon_entity(i, id, entity);
                }
                _ => {
                    self.banished[i].push((id, entity));
                    #[cfg(feature = "four-l")]
                    self.queue.log_l(43, i, id, entity, 0, self.state.turn);
                }
            }
        }
    }
}
