impl Battle<'_> {
    pub fn solo_row(&self, vocab: &std::collections::HashMap<i64, u32>, row: &mut [f32; 292]) {
        let i = self.active();
        let s = &self.state;
        let flag = |v: bool| u8::from(v) as f32;
        let index = |id: &i64| vocab.get(id).copied().unwrap_or(0) as f32;
        for (side, k) in [i, 1 - i].into_iter().enumerate() {
            let p = &s.players[k];
            row[side * 24..side * 24 + 24].copy_from_slice(&[
                p.health as f32 / 40.,
                p.max_health as f32 / 40.,
                p.mana as f32 / 10.,
                p.max_mana as f32 / 10.,
                p.deck.len() as f32 / 40.,
                p.hand.len() as f32 / 9.,
                p.evolution_points as f32 / 4.,
                p.super_evolution_points as f32 / 4.,
                p.turns_started as f32 / 200.,
                flag(self.evolved[k]),
                flag(self.sup[k]),
                self.evolutions[k] as f32 / 20.,
                self.played[k] as f32 / 20.,
                self.attacks[k] as f32 / 10.,
                self.entries[k] as f32 / 40.,
                p.shadows as f32 / 40.,
                self.boards[k]
                    .iter()
                    .map(|u| u.earth_sigil_count)
                    .sum::<u32>() as f32
                    / 20.,
                self.faiths[k].len() as f32 / 5.,
                self.emblems[k].len() as f32 / 5.,
                flag(p.extra_pp_available),
                p.extra_pp_uses as f32 / 2.,
                self.leader_barriers[k] as f32 / 4.,
                flag(self.win_on_empty[k]),
                self.artifacts[k].len() as f32 / 40.,
            ]);
            row[48 + side] = p.class_id as f32;
            for (j, u) in self.boards[k].iter().enumerate() {
                let offset = 133 + 10 * (side * 5 + j);
                row[offset..offset + 10].copy_from_slice(&[
                    1.,
                    flag(!u.amulet),
                    flag(u.amulet),
                    u.attack as f32 / 40.,
                    u.health.max(0) as f32 / 40.,
                    u.countdown.unwrap_or_default() as f32 / 20.,
                    u.earth_sigil_count as f32 / 20.,
                    flag(u.evolved),
                    flag(u.super_evolved),
                    flag(!u.amulet && u.summoned_this_turn),
                ]);
                row[242 + side * 5 + j] = index(&u.card_id);
            }
        }
        row[50..61].copy_from_slice(&[
            s.turn as f32 / 200.,
            1.,
            0.,
            flag(s.first_player == i),
            flag(s.first_player != i),
            flag(s.phase == Phase::Mulligan),
            flag(s.phase == Phase::Main),
            flag(s.phase == Phase::AwaitingChoice),
            0.,
            flag(s.mulligan_completed[i]),
            flag(s.mulligan_completed[1 - i]),
        ]);
        let p = &s.players[i];
        for (j, &(id, e)) in p.hand.iter().enumerate() {
            let c = self.repo.get(id).unwrap();
            let (atk, life) = self.hand_stats(c, e);
            row[61 + 8 * j..69 + 8 * j].copy_from_slice(&[
                1.,
                self.cost(id, e) as f32 / 20.,
                self.spellboosts.get(&e).copied().unwrap_or_default() as f32 / 20.,
                self.fused.get(&e).map_or(0, Vec::len) as f32 / 9.,
                flag(self.fusion_used.get(&e) == Some(&s.turn)),
                flag(c.is_collectible),
                atk.unwrap_or_default() as f32 / 40.,
                life.unwrap_or_default() as f32 / 40.,
            ]);
            row[233 + j] = index(&id);
        }
        let mut deck: Vec<_> = p.deck.iter().map(index).collect();
        deck.sort_unstable_by(f32::total_cmp);
        for (j, c) in deck.iter().take(40).enumerate() {
            row[252 + j] = *c;
        }
    }
    pub fn solo_cancel(&self, action: usize) -> bool {
        self.fusion_target.is_some() && action == 45 + self.queue.options.len() - 1
    }
    pub fn solo_mask(&self, blocked: bool) -> Result<[u8; 112], String> {
        let mut m = self.checked_mask()?;
        if blocked {
            self.visit_legal(|a| {
                if matches!(a, Action::BeginFusion(_)) {
                    m[self.slot(a)] = 0;
                }
            });
        }
        Ok(m)
    }
}
