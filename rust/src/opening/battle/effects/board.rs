use super::*;

impl Battle<'_> {
    pub(super) fn effect_destroy_same_name(&mut self, i: usize, targets: &[u64]) {
        if let Some(unit) = self.boards[1 - i]
            .iter()
            .find(|u| targets.contains(&u.entity_id))
        {
            let name = &self.repo.get(unit.card_id).unwrap().name;
            for u in &mut self.boards[1 - i] {
                if !u.amulet
                    && !(u.super_evolved && self.state.active_player == 1 - i)
                    && (u.silenced || !self.programs[&u.card_id].destroy_immune)
                    && !self.granted_immunity.contains(&u.entity_id)
                    && self.repo.get(u.card_id).unwrap().name == *name
                {
                    u.health = 0;
                }
            }
        }
    }

    pub(super) fn effect_distribute_damage(&mut self, i: usize, op: &Op, amount: i64) {
        let mut remaining = amount;
        let mut board = self.boards[1 - i]
            .iter_mut()
            .filter(|u| !u.amulet)
            .collect::<Vec<_>>();
        let n = board.len();
        for (index, u) in board.iter_mut().enumerate() {
            if remaining <= 0 {
                break;
            }
            let damage = if !op.include_leader && index + 1 == n {
                remaining
            } else {
                remaining.min(u.health.max(0))
            };
            remaining -= damage;
            if damage > 0 {
                let protected = u.super_evolved && self.state.active_player == 1 - i;
                let _applied_l = u.damage(if protected { 0 } else { damage });
                #[cfg(feature = "four-l")]
                {
                    self.queue.log_l(
                        14,
                        1 - i,
                        u.card_id,
                        u.entity_id,
                        _applied_l,
                        self.state.turn,
                    );
                }
            }
        }
        if op.include_leader && remaining > 0 {
            self.deal_to_leader(1 - i, remaining);
        }
    }

    pub(super) fn effect_transform(&mut self, i: usize, op: &Op, targets: &[u64]) {
        let candidates = if op.kind == "transform_board_from_random_own_deck" {
            self.state.players[i]
                .deck
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, id)| self.repo.get(*id).unwrap().card_type == "随从")
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        for &entity in targets {
            let Some((pos, id)) = op
                .card_id
                .map(|id| (usize::MAX, id))
                .or_else(|| self.state.rng.choice(&candidates).copied())
            else {
                continue;
            };
            if op.target.ends_with("hand") {
                self.transform_hand(i, entity, id, false);
                continue;
            }
            let mut fresh = self.fresh_unit(id, entity);
            if let Some(&Some(old)) = self.returned[i].get(pos) {
                self.inherit_entity(old, entity);
                if let Some((a, h)) = self.hand_buffs.remove(&entity) {
                    fresh.modify_attack(a);
                    fresh.health += h;
                }
                if let Some(keys) = self.hand_keywords.remove(&entity) {
                    for key in keys {
                        fresh.grant(&key, fresh.storm);
                    }
                }
            }
            if let Some(&(_, buff)) = self.deck_changes[i].get(pos) {
                fresh.modify_attack(buff);
                fresh.health += buff;
            }
            if let Some(old) = self
                .boards
                .iter_mut()
                .flatten()
                .find(|u| u.entity_id == entity)
            {
                #[cfg(feature = "four-l")]
                {
                    let prev = self.queue.hand_origins.get(&entity).map_or(2, |x| x.0);
                    self.queue.hand_origins.insert(entity, (6, prev));
                    self.queue.stat_history.remove(&entity);
                    self.queue.log_l(62, i, id, entity, 0, self.state.turn);
                }
                if !old.amulet && !fresh.amulet {
                    fresh.summoned_this_turn = old.summoned_this_turn;
                    fresh.attacks_made = old.attacks_made;
                    fresh.used = old.attacks_made > 0;
                    fresh.ready = (fresh.ready || (old.ready && !old.summoned_this_turn))
                        && (!fresh.used
                            || (fresh.ready && !fresh.storm && fresh.summoned_this_turn));
                    fresh.face = fresh.ready && (fresh.storm || !fresh.summoned_this_turn);
                }
                *old = fresh;
                self.temporary_attack.remove(&entity);
                self.no_last_words.remove(&entity);
            }
        }
    }

    pub(super) fn effect_grant_effect_destroy_immunity(&mut self, targets: &[u64]) {
        self.granted_immunity.extend(targets.iter().copied());
    }

    pub(super) fn effect_grant_last_words(&mut self, i: usize, op: &Op, targets: &[u64]) {
        for &entity in targets {
            let card = if op.kind == "grant_resummon" {
                self.boards[i]
                    .iter()
                    .find(|u| u.entity_id == entity)
                    .map(|u| u.card_id)
            } else {
                op.card_id
            };
            let word = if op.kind == "grant_puppet_damage" {
                GrantedWord::PuppetDamage
            } else if op.kind == "grant_draw" {
                GrantedWord::Draw
            } else if let Some(id) = card {
                GrantedWord::Summon(id)
            } else {
                continue;
            };
            self.granted_words.entry(entity).or_default().push(word);
        }
    }

    pub(super) fn effect_select_targets(&mut self, i: usize, op: &Op, targets: &[u64]) {
        if let Some(key) = &op.target_key {
            self.queue.own_amulet_targets.remove(key);
            if self.boards[i]
                .iter()
                .any(|u| u.amulet && targets.contains(&u.entity_id))
            {
                self.queue.own_amulet_targets.insert(key.clone());
            }
        }
    }

    fn effect_grant_attacks_per_turn(
        &mut self,
        _i: usize,
        op: &Op,
        amount: i64,
        owner: usize,
        idx: usize,
    ) {
        let u = &mut self.boards[owner][idx];

        #[cfg(feature = "four-l")]
        self.queue.grant_l(
            u.entity_id,
            5,
            (amount, 0),
            op.duration.as_deref(),
            if op.duration.as_deref() == Some("until_end_of_turn") {
                self.state.active_player
            } else {
                _i
            },
        );
        let limit = if op.duration.is_some() {
            &mut u.temporary_limit
        } else {
            &mut u.granted_limit
        };
        *limit = (*limit).max(amount as u8);
        u.used = u.attacks_made
            >= self.programs[&u.card_id]
                .attack_limit
                .max(u.granted_limit)
                .max(u.temporary_limit);
    }

    fn effect_evolve_unit(&mut self, op: &Op, owner: usize, idx: usize) {
        let u = &self.boards[owner][idx];
        let id = u.entity_id;

        if !u.evolved && !u.amulet {
            let sup = op.kind == "super_evolve_unit";
            let card = self.evolve_stats(owner, id, sup);
            let pending_play = self
                .queue
                .jobs
                .iter()
                .position(
                    |job| matches!(job, Job::ResolvePlay(_, _, entity, _, _) if *entity == id),
                )
                .map(|pos| self.queue.jobs.split_off(pos));
            self.before_last_words(|g| {
                g.queue(owner, card, id, "self_evolved");
                g.schedule_evolution_listeners(owner);
                if sup {
                    g.queue(owner, card, id, "self_super_evolved");
                    g.on_super_evolution(owner, id, card);
                }
            });
            if let Some(mut jobs) = pending_play {
                self.queue.jobs.append(&mut jobs);
            }
        }
    }

    fn effect_add_attack_restriction(&mut self, i: usize, op: &Op, owner: usize, idx: usize) {
        let u = &mut self.boards[owner][idx];

        #[cfg(feature = "four-l")]
        self.queue.grant_l(
            u.entity_id,
            6,
            (0, 0),
            op.duration.as_deref(),
            if op.duration.as_deref() == Some("until_end_of_turn") {
                self.state.active_player
            } else {
                i
            },
        );
        if op.duration.as_deref() == Some("permanent") {
            u.permanent_lock = true;
        } else {
            u.cannot_attack[if op.duration.as_deref() == Some("until_end_of_turn") {
                i
            } else {
                1 - i
            }] = true;
        }
    }

    fn effect_remove_all_abilities(&mut self, i: usize, owner: usize, idx: usize) {
        let u = &mut self.boards[owner][idx];

        #[cfg(feature = "four-l")]
        self.queue
            .log_l(84, owner, u.card_id, u.entity_id, 0, self.state.turn);
        u.silenced = true;
        u.ward = false;
        u.storm = false;
        u.bane = false;
        u.drain = false;
        u.barrier = false;
        u.extra_barriers = 0;
        u.ambush = false;
        u.aura = false;
        u.intimidate = false;
        u.ambush_until = None;
        u.granted_rush = false;
        u.granted_limit = 0;
        u.temporary_limit = 0;
        u.used = u.attacks_made > 0;
        u.permanent_lock = false;
        u.cannot_attack = [false; 2];
        #[cfg(feature = "four-l")]
        self.queue.clear_l(u.entity_id, false);
        u.end_curses = 0;
        u.damage_replace = None;
        u.banish_at_end = false;
        u.destroy_at_end = [false; 2];
        if u.summoned_this_turn {
            u.face = false;
            u.ready = u.evolved && owner == i && !u.used;
        }
        self.granted_words.remove(&u.entity_id);
        self.granted_immunity.remove(&u.entity_id);
        self.no_last_words.insert(u.entity_id);
    }

    fn effect_set_stats(&mut self, op: &Op, owner: usize, idx: usize) {
        let u = &mut self.boards[owner][idx];

        #[cfg(feature = "four-l")]
        {
            self.queue.clear_l(u.entity_id, true);
        }
        if let Some(value) = op.attack {
            self.temporary_attack.remove(&u.entity_id);
            u.attack_deficit = 0;
            u.attack = value;
        }
        if let Some(value) = op.health {
            u.health = value;
            u.wounds = 0;
        }
    }

    fn effect_heal_unit(&mut self, amount: i64, owner: usize, idx: usize) {
        let u = &mut self.boards[owner][idx];

        let restored = u.wounds.min(amount);
        u.health += restored;
        u.wounds -= restored;
        #[cfg(feature = "four-l")]
        {
            self.queue
                .log_l(79, owner, u.card_id, u.entity_id, restored, self.state.turn);
        }
    }

    fn effect_buff_unit(&mut self, _i: usize, op: &Op, amount: i64, owner: usize, idx: usize) {
        let u = &mut self.boards[owner][idx];

        if op.duration.is_some() {
            *self.temporary_attack.entry(u.entity_id).or_default() += amount;
        }
        u.modify_attack(amount);
        let health = if op.mirror_amount {
            amount
        } else {
            op.secondary_amount
        };
        #[cfg(feature = "four-l")]
        {
            self.queue.grant_l(
                u.entity_id,
                2,
                (amount, health),
                op.duration.as_deref(),
                if op.duration.as_deref() == Some("until_end_of_turn") {
                    self.state.active_player
                } else {
                    _i
                },
            );
            self.queue.log_l(
                if amount >= 0 && health >= 0 { 80 } else { 81 },
                owner,
                u.card_id,
                u.entity_id,
                amount,
                self.state.turn,
            );
        }
        u.health += health;
        if amount > 0 || health > 0 {
            let (card, entity) = (u.card_id, u.entity_id);
            self.stats_increased(owner, card, entity);
        }
        if health < 0 {
            self.life_reduced(owner);
        }
    }

    fn effect_destroy(&mut self, owner: usize, idx: usize, protected: bool) {
        let u = &mut self.boards[owner][idx];

        if u.earth_sigil_count == 0
            && !protected
            && (u.silenced || !self.programs[&u.card_id].destroy_immune)
            && !self.granted_immunity.contains(&u.entity_id)
        {
            if u.amulet {
                u.destroyed = true;
            } else {
                u.health = 0;
            }
        }
    }

    fn effect_return_to_hand(&mut self, owner: usize, idx: usize) {
        let u = self.boards[owner].remove(idx);
        if !u.amulet {
            self.follower_left(owner);
        }
        if (u.silenced || !self.programs[&u.card_id].banish_on_leave)
            && self.state.players[owner].hand.len() < 9
        {
            #[cfg(feature = "four-l")]
            {
                self.queue
                    .log_l(25, owner, u.card_id, u.entity_id, 0, self.state.turn);
                self.queue.tag_l("cause", "return_to_hand");
            }
            self.enter_hand(owner, u.card_id);
            #[cfg(feature = "four-l")]
            if let Some(ev) = self
                .queue
                .events_l
                .as_mut()
                .and_then(|v| v.last_mut())
                .filter(|x| x.kind == 19)
            {
                ev.kind = 21;
            }
            #[cfg(feature = "four-l")]
            self.queue
                .hand_origins
                .insert(self.state.next_entity_id - 1, (5, 0));
        } else {
            self.banished[owner].push((u.card_id, u.entity_id));
            self.board_banished(owner, &u);
        }
    }

    pub(super) fn effect_resolve_board_targets(
        &mut self,
        i: usize,
        op: &Op,
        targets: &[u64],
        amount: i64,
    ) {
        for owner in 0..2 {
            for id in targets {
                let Some(idx) = self.boards[owner].iter().position(|u| u.entity_id == *id) else {
                    continue;
                };
                let u = &mut self.boards[owner][idx];
                let protected = u.super_evolved && owner == self.state.active_player;
                match op.kind.as_str() {
                    "grant_attacks_per_turn" => {
                        self.effect_grant_attacks_per_turn(i, op, amount, owner, idx)
                    }
                    "evolve_unit" | "super_evolve_unit" => self.effect_evolve_unit(op, owner, idx),
                    "add_attack_restriction" => {
                        self.effect_add_attack_restriction(i, op, owner, idx)
                    }
                    "grant_turn_end_destroy" => {
                        u.destroy_at_end[if op.turn_end_destroy_timing.as_deref()
                            == Some("owner_turn")
                        {
                            owner
                        } else {
                            1 - owner
                        }] = true
                    }
                    "grant_turn_end_banish" => u.banish_at_end = true,
                    "add_random_keywords" => {
                        for k in self.state.rng.sample(&op.keywords, amount as usize) {
                            u.grant(&k, u.storm);
                        }
                    }
                    "remove_keyword" => u.ward = false,
                    "add_keyword" if op.keyword.as_deref() == Some("潜行") => {
                        u.ambush = true;
                        if op.duration.is_some() {
                            u.ambush_until = Some(1 - i);
                            #[cfg(feature = "four-l")]
                            self.queue.grant_l(
                                u.entity_id,
                                3,
                                (0, 0),
                                op.duration.as_deref(),
                                if op.duration.as_deref() == Some("until_end_of_turn") {
                                    self.state.active_player
                                } else {
                                    i
                                },
                            );
                        }
                    }
                    "add_keyword" => u.grant(op.keyword.as_deref().unwrap(), u.storm),
                    "remove_all_abilities" => self.effect_remove_all_abilities(i, owner, idx),
                    "grant_curse" => u.end_curses = u.end_curses.saturating_add(1),
                    "inherit_shikigami" => {
                        let (a, h) = self.fallen_shikigami[i];
                        u.modify_attack(a);
                        u.health += h;
                    }
                    "double_stats" => {
                        #[cfg(feature = "four-l")]
                        self.queue.clear_l(u.entity_id, true);
                        self.temporary_attack.remove(&u.entity_id);
                        u.attack_deficit = 0;
                        u.attack *= 2;
                        u.health *= 2;
                        u.wounds = 0;
                    }
                    "set_stats" => self.effect_set_stats(op, owner, idx),
                    "heal_full" => {
                        u.health += u.wounds;
                        u.wounds = 0;
                    }
                    "heal_unit" => self.effect_heal_unit(amount, owner, idx),
                    "buff_unit" => self.effect_buff_unit(i, op, amount, owner, idx),
                    "damage_unit" => {
                        let _applied_l = u.damage(if protected { 0 } else { amount });
                        #[cfg(feature = "four-l")]
                        {
                            self.queue.log_l(
                                14,
                                owner,
                                u.card_id,
                                u.entity_id,
                                _applied_l,
                                self.state.turn,
                            );
                        }
                    }
                    "reduce_countdown" | "increase_countdown" => {
                        if let Some(timer) = &mut u.countdown {
                            *timer = if op.kind == "reduce_countdown" {
                                timer.saturating_sub(amount as u8)
                            } else {
                                timer.saturating_add(amount as u8)
                            };
                        }
                    }
                    "destroy" => self.effect_destroy(owner, idx, protected),
                    "return_to_hand" => self.effect_return_to_hand(owner, idx),
                    "banish" | "banish_same_name" => {
                        let u = self.boards[owner].remove(idx);
                        self.banished[owner].push((u.card_id, u.entity_id));
                        self.queue(owner, u.card_id, u.entity_id, "banished_from_board");
                        self.board_banished(owner, &u);
                    }
                    _ => unreachable!("validated operation"),
                }
            }
        }
    }
}
