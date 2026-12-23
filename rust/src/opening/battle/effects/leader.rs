use super::*;

impl Battle<'_> {
    pub(super) fn effect_distribute_crystals(&mut self, i: usize, targets: &[u64]) {
        let mut counts = [0i64; 3];
        for _ in 0..self.faiths[i].get("eld_crystals").map_or(0, |f| f.1) {
            counts[self.state.rng.randbelow(3)] += 1;
        }
        #[cfg(feature = "four-l")]
        self.queue.log_l(
            71,
            i,
            0,
            self.queue.source_l,
            counts.iter().sum(),
            self.state.turn,
        );
        for u in &mut self.boards[i] {
            if targets.contains(&u.entity_id) {
                #[cfg(feature = "four-l")]
                if counts[0] > 0 {
                    self.queue
                        .grant_l(u.entity_id, 2, (counts[0], counts[0]), None, i);
                    self.queue
                        .log_l(80, i, u.card_id, u.entity_id, counts[0], self.state.turn);
                }
                u.modify_attack(counts[0]);
                u.health += counts[0];
            }
        }
        let p = &mut self.state.players[i];
        let old = p.health;
        p.health = (old + counts[1] as i32).min(p.max_health);
        #[cfg(feature = "four-l")]
        if p.health > old {
            self.queue
                .log_l(34, i, 0, 0, (p.health - old) as i64, self.state.turn);
        }
        if p.health > old {
            self.heal_listeners(i);
        }
        if counts[2] > 0 {
            self.deal_to_leader(1 - i, counts[2]);
        }
    }

    pub(super) fn effect_grant_faith_bonus(&mut self, i: usize, op: &Op) {
        if let Some(f) = self.faiths[i].get_mut(op.faith_id.as_ref().unwrap()) {
            f.2 += 1;
        }
    }

    pub(super) fn effect_add_leader_damage_modifier(&mut self, i: usize, amount: i64) {
        #[cfg(feature = "four-l")]
        {
            self.record_leader_l(i, false, amount);
            self.queue
                .log_l(87, i, 0, self.queue.source_l, amount, self.state.turn);
        }
        self.leader_vulnerability[1 - i] += amount
    }

    pub(super) fn effect_protect_leader(&mut self, i: usize) {
        #[cfg(feature = "four-l")]
        {
            self.record_leader_l(i, true, 0);
            self.queue
                .log_l(87, i, 0, self.queue.source_l, 0, self.state.turn);
        }
        self.leader_protected[i] = true
    }

    pub(super) fn effect_set_leader_max_health(&mut self, i: usize, op: &Op, amount: i64) {
        let p = &mut self.state.players[if op.target == "own_leader" { i } else { 1 - i }];
        p.max_health = if op.halve_health {
            (p.max_health + 1) / 2
        } else {
            amount as i32
        };
        p.health = p.health.min(p.max_health);
    }

    pub(super) fn effect_add_combo(&mut self, i: usize, op: &Op, amount: i64) {
        let owner = if op.target == "enemy_leader" {
            1 - i
        } else {
            i
        };
        self.played[owner] += amount as usize;
        #[cfg(feature = "four-l")]
        {
            self.queue
                .log_l(45, owner, 0, self.queue.source_l, amount, self.state.turn);
            self.queue.tag_l("cause", "effect");
        }
    }

    pub(super) fn effect_change_leader_max_health(&mut self, i: usize, op: &Op, amount: i64) {
        let owner = if op.target == "enemy_leader" {
            1 - i
        } else {
            i
        };
        let p = &mut self.state.players[owner];
        p.max_health = (p.max_health + amount as i32).max(1);
        p.health = p.health.min(p.max_health);
    }

    pub(super) fn effect_extend_all_emblems(&mut self, i: usize, amount: i64) {
        for crest in &mut self.emblems[i] {
            if let Some(n) = &mut crest.countdown {
                *n = n.saturating_add(amount as u8);
            }
        }
    }

    pub(super) fn effect_modify_emblem(&mut self, i: usize, op: &Op, amount: i64) {
        let name = op.emblem_id.as_ref().unwrap();
        if let Some(index) = self.emblems[i]
            .iter()
            .position(|item| item.emblem_id == *name)
        {
            let item = &mut self.emblems[i][index];
            if op.kind == "increase_countdown" {
                if let Some(n) = item.countdown.as_mut() {
                    *n = n.saturating_add(amount as u8);
                }
                return;
            }
            if op.kind == "reduce_countdown" {
                let Some(n) = item.countdown.as_mut() else {
                    return;
                };
                *n = n.saturating_sub(amount as u8);
                if *n > 0 {
                    return;
                }
            }
            let expired = self.emblems[i].remove(index);
            #[cfg(feature = "four-l")]
            {
                self.queue
                    .log_l(93, i, expired.source, expired.entity_id, 0, self.state.turn);
            }
            self.queue(
                i,
                expired.source,
                expired.entity_id,
                &format!("emblem:{name}:expire"),
            );
        }
    }

    pub(super) fn effect_remove_all_emblems(&mut self) {
        #[cfg(feature = "four-l")]
        for (owner, side) in self.emblems.iter().enumerate() {
            for crest in side {
                self.queue
                    .log_l(89, owner, crest.source, crest.entity_id, 0, self.state.turn);
            }
        }
        for side in &mut self.emblems {
            side.clear();
        }
    }

    pub(super) fn effect_gain_emblem(&mut self, i: usize, op: &Op) {
        let owner = if op.target == "enemy_leader" {
            1 - i
        } else {
            i
        };
        let name = op.emblem_id.as_ref().unwrap();
        let (countdown, replace) = self.programs[&op.emblem_source].emblems[name];
        let list = &mut self.emblems[owner];
        if let Some(idx) = list.iter().position(|a| a.emblem_id == *name) {
            if !replace {
                return;
            }
            #[cfg(feature = "four-l")]
            {
                self.queue.log_l(
                    89,
                    owner,
                    list[idx].source,
                    list[idx].entity_id,
                    0,
                    self.state.turn,
                );
                self.queue.tag_l("cause", "replace");
            }
            list.remove(idx);
        }
        if list.len() + self.faiths[owner].len() < 5 {
            #[cfg(feature = "four-l")]
            self.queue.log_l(
                88,
                owner,
                op.emblem_source,
                self.state.next_entity_id,
                0,
                self.state.turn,
            );
            list.push(Emblem {
                emblem_id: name.clone(),
                entity_id: self.state.next_entity_id,
                source: op.emblem_source,
                countdown,
            });
            self.state.next_entity_id += 1;
            self.queue(
                owner,
                op.emblem_source,
                self.state.next_entity_id - 1,
                &format!("emblem:{name}:gain"),
            );
        }
    }

    pub(super) fn effect_consume_evidence(&mut self, i: usize, amount: i64) {
        if let Some(u) = self.boards[i].iter_mut().find(|u| u.evidence_count > 0) {
            u.evidence_count = u.evidence_count.saturating_sub(amount as u32);
            u.destroyed = u.evidence_count == 0;
        }
    }

    pub(super) fn effect_restore_evolution_points(&mut self, i: usize, op: &Op, amount: i64) {
        let p = &mut self.state.players[i];
        let points = if op.kind == "restore_evolution_points" {
            &mut p.evolution_points
        } else {
            &mut p.super_evolution_points
        };
        let old = *points;
        *points = old.saturating_add(amount.min(2) as u8).min(2);
        #[cfg(feature = "four-l")]
        if old != *points {
            self.queue.log_l(
                if op.kind == "restore_evolution_points" {
                    76
                } else {
                    77
                },
                i,
                0,
                0,
                (*points - old) as i64,
                self.state.turn,
            );
        }
    }

    pub(super) fn effect_add_earth_sigils(&mut self, i: usize, amount: i64) {
        if let Some(u) = self.boards[i].iter_mut().find(|u| u.earth_sigil_count > 0) {
            u.earth_sigil_count += amount as u32;
        } else if self.summon(i, 90031210).is_some() {
            self.boards[i].last_mut().unwrap().earth_sigil_count = amount as u32;
        }
    }

    pub(super) fn effect_modify_leader_health(&mut self, i: usize, op: &Op, amount: i64) {
        let scores = op.candidate_extreme.map(|extreme| {
            self.state
                .players
                .each_ref()
                .map(|p| extreme.key(0, i64::from(p.health)))
        });
        for j in [i, 1 - i] {
            if scores.is_some_and(|s| s[j] < s[1 - j]) {
                continue;
            }
            if (op.target == "own_leader" && j != i) || (op.target == "enemy_leader" && j == i) {
                continue;
            }
            if op.kind == "damage_leader" {
                self.deal_to_leader(j, amount);
                continue;
            }
            let maximum = self.state.players[j].max_health;
            let hp = &mut self.state.players[j].health;
            let old = *hp;
            *hp = (*hp + amount as i32).min(maximum);
            if *hp > old {
                #[cfg(feature = "four-l")]
                {
                    self.queue
                        .log_l(34, j, 0, 0, (*hp - old) as i64, self.state.turn);
                }
                self.heal_listeners(j);
            }
        }
    }

    pub(super) fn effect_spend_mana(&mut self, i: usize, amount: i64) {
        let p = &mut self.state.players[i];
        let n = amount as u8;
        if n <= p.mana {
            if p.extra_pp_pending && p.mana == n {
                p.extra_pp_pending = false;
                p.extra_pp_uses += 1;
            }
            p.mana -= n;
        }
    }

    pub(super) fn effect_restore_mana(&mut self, i: usize, amount: i64) {
        let p = &mut self.state.players[i];
        let cap = p.max_mana + u8::from(self.extra_turn == Some((i, self.state.turn)));
        p.mana += amount.min(i64::from(cap.saturating_sub(p.mana))) as u8
    }

    pub(super) fn effect_change_max_mana(&mut self, i: usize, amount: i64) {
        let p = &mut self.state.players[i];
        let old = p.max_mana;
        p.max_mana = (old as i64 + amount).min(10) as u8;
        #[cfg(feature = "four-l")]
        if old != p.max_mana {
            self.queue
                .log_l(73, i, 0, 0, p.max_mana as i64 - old as i64, self.state.turn);
        }
    }
}
