// V4.2 common plan. Inputs are the acting player's hand and public resources.
#[derive(Clone, Copy, Default)]
struct Plan42 {
    hp: f64,
    foe: f64,
    force: f64,
    threat: f64,
    hand: f64,
    ep: f64,
    stock: f64,
    setup: f64,
    pp: i64,
    key: i64,
    held: bool,
    ready: f64,
    marks: f64,
}
fn wait42(cost: i64, pp: i64, extra: bool) -> i64 {
    let need = cost - i64::from(extra);
    if need > 10 { 12 } else { (need - pp).max(1) }
}
impl Plan42 {
    fn exchange(self, b: Self) -> f64 {
        0.45 * (b.hp - self.hp + self.foe - b.foe)
            + 0.36 * (b.force - self.force + self.threat - b.threat)
            + 0.72 * (b.hand - self.hand)
            + 0.36 * (b.ep - self.ep)
    }
    fn future(self, b: Self, extra: bool) -> f64 {
        let saved = if self.key > 0 && self.pp < b.pp {
            (wait42(self.key, self.pp, extra) - wait42(self.key, b.pp, extra))
                .clamp(0, 3) as f64
        } else {
            0.
        };
        let urgency = if self.hp <= self.threat + 3. {
            0.25
        } else {
            1.
        };
        urgency
            * (0.55 * (b.stock - self.stock)
                + 0.35 * (b.setup - self.setup)
                + saved * if self.held { 1.25 } else { 0.45 }
                + 0.35 * (b.ready - self.ready))
    }
}
impl Battle<'_> {
    fn plan_state42(&self, i: usize, deck: &[i64; 40]) -> Plan42 {
        let p = &self.state.players[i];
        let g = guidance();
        let power = |k: usize| {
            self.boards[k]
                .iter()
                .filter(|u| !u.amulet)
                .map(|u| {
                    u.attack as f64
                        + 0.45 * u.health as f64
                        + f64::from(u.ward)
                        + 1.4 * f64::from(g.systems.contains(&u.card_id))
                })
                .sum::<f64>()
        };
        let has = |id: &i64| p.hand.iter().any(|h| h.0 == *id);
        let mut key = 0;
        let mut held = false;
        let mut mats = 0;
        let mut fused = 0;
        let mut discount = 0;
        for &(id, e) in &p.hand {
            let cost = self.cost(id, e);
            if (g.targets.contains(&id) || g.keys.contains(&id))
                && cost > p.max_mana as i64 && (key == 0 || cost < key)
            {
                key = cost;
                held = true;
            }
            if self.programs[&id].fusion.is_some() {
                mats = mats.max(self.fusion_candidates(i, e).count().min(2));
                fused += self.fused.get(&e).map_or(0, Vec::len);
            }
            discount += (self.repo.get(id).unwrap().cost - cost).clamp(0, 4);
        }
        if !held {
            key = deck
                .iter()
                .filter(|id| g.targets.contains(id) || g.keys.contains(id))
                .map(|id| self.repo.get(*id).unwrap().cost)
                .filter(|&c| c > p.max_mana as i64)
                .min()
                .unwrap_or(0);
        }
        let evidence = self.boards[i].iter().map(|u| u.evidence_count).sum::<u32>();
        let earth = self.boards[i]
            .iter()
            .map(|u| u.earth_sigil_count)
            .sum::<u32>();
        let links = g
            .links
            .iter()
            .filter(|(id, s, _)| has(id) && s.iter().any(has))
            .map(|v| v.2 as f64)
            .sum::<f64>();
        let ready = p
            .hand
            .iter()
            .filter(|&&(id, e)| {
                g.targets.contains(&id)
                    && self.cost(id, e)
                        <= ((p.max_mana as i64 + 1).min(10) + i64::from(p.extra_pp_available))
            })
            .count();
        Plan42 {
            hp: p.health as _,
            foe: self.state.players[1 - i].health as _,
            force: power(i),
            threat: power(1 - i),
            hand: p.hand.len() as _,
            ep: p.evolution_points as f64 + 1.6 * p.super_evolution_points as f64,
            stock: f64::from(evidence > 0) + 0.35 * earth.min(3) as f64 + 0.5 * mats as f64,
            setup: links + 0.25 * discount as f64 + 0.65 * fused.min(4) as f64,
            pp: p.max_mana as _,
            key,
            held,
            ready: ready.min(2) as f64,
            marks: self.emblems[i].len() as f64 + p.shadows as f64 * 0.1,
        }
    }
    pub fn common42(
        &self,
        own: usize,
        pool: &[(i64, [i64; 40])],
        mask: &[u8; 112],
        hint: &mut [f32; 1034],
    ) -> [usize; 5] {
        let mut stats = [0; 5];
        let i = self.active();
        let p = &self.state.players[i];
        let deck = &pool[own].1;
        if self.mulligan_pending() {
            for m in 0..16 {
                if mask[45 + m] == 0 {
                    continue;
                }
                let mut sim = self.clone();
                sim.state.players[i].hand = p
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| m & (1 << k) == 0)
                    .map(|(_, h)| *h)
                    .collect();
                let s = sim.plan_state42(i, deck);
                let early = sim.state.players[i].hand.iter().any(|&(id, e)| {
                    self.cost(id, e) <= 2 + i64::from(i != self.state.first_player)
                });
                let bonus = if early && s.held {
                    0.42
                } else if !early && s.held {
                    -0.22
                } else {
                    0.
                };
                hint[26 + 9 * (45 + m)] += bonus + 0.2 * s.setup.min(1.) as f32;
                stats[4] += 1;
            }
            return stats;
        }
        if self.state.phase != Phase::Main && self.state.phase != Phase::AwaitingChoice {
            return stats;
        }
        let Some(other) = pool
            .iter()
            .find(|d| d.0 == self.state.players[1 - i].class_id)
        else {
            return stats;
        };
        let root = self.masked_l(deck, &other.1, 8317 + self.state.turn as u64);
        let before = root.plan_state42(i, deck);
        for (a, &legal) in mask.iter().enumerate() {
            if legal == 0 || a == 0 {
                continue;
            }
            let mut b = root.clone();
            b.queue.events_l = Some(Vec::new());
            if !b.mode_step_l(a) || b.state.phase == Phase::AwaitingChoice || b.active() != i {
                continue;
            }
            let after = b.plan_state42(i, deck);
            let trade = before.exchange(after);
            let future = before.future(after, b.state.players[i].extra_pp_available);
            let mut bias = (0.40 * trade + future).clamp(-1.8, 1.8);
            // Costs (e.g. entering the graveyard) alone are not a payoff.
            let mut realized = false;
            let mut bridge = 0.;
            for ev in b.queue.events_l.take().unwrap_or_default() {
                let kind = EVENT_NAMES_L.get(ev.kind).copied().unwrap_or("");
                if ev.owner == i
                    && matches!(
                        kind,
                        "card_drawn"
                            | "card_added_to_hand"
                            | "card_returned_to_hand"
                            | "card_ability_granted"
                            | "deck_card_cost_changed"
                            | "deck_followers_buffed"
                            | "spellboosted"
                            | "leader_barrier_granted"
                            | "leader_damage_modifier_added"
                            | "follower_attack_capacity_granted"
                            | "follower_stats_increased"
                            | "hand_card_transformed"
                            | "emblem_gained"
                            | "card_fused"
                            | "evolution_points_restored"
                            | "super_evolution_points_restored"
                    )
                {
                    realized = true;
                }
                if ev.owner == i
                    && matches!(kind, "card_played" | "follower_summoned")
                    && guidance().targets.contains(&ev.card)
                    && after.force > before.force
                {
                    bridge = 0.2;
                }
            }
            // When a key play is near, value clearing its path and surviving to it.
            if before.ready > 0. || after.ready > 0. {
                bridge += 0.12 * (before.foe - after.foe).clamp(0., 5.);
                if before.hp <= before.threat + 4. {
                    bridge +=
                        0.12 * (before.threat - after.threat + after.hp - before.hp).clamp(-5., 5.);
                }
            }
            bias += bridge;
            let empty = !realized
                && after.hand < before.hand
                && after.hp <= before.hp
                && after.foe >= before.foe
                && after.force <= before.force
                && after.threat >= before.threat
                && after.pp <= before.pp
                && after.marks.floor() <= before.marks.floor()
                && future <= 0.
                && b.state.players[i].mana <= p.mana;
            if empty {
                bias -= 0.5;
                stats[0] += 1
            }
            if trade != 0. {
                stats[1] += 1
            }
            if after.stock != before.stock {
                stats[2] += 1
            }
            if after.pp > before.pp && before.key > 0 {
                stats[3] += 1
            }
            if bridge != 0. || after.setup != before.setup || after.ready != before.ready {
                stats[4] += 1
            }
            if let Some(w) = b.winner() {
                bias = if w == i { 20. } else { -20. };
            }
            hint[26 + 9 * a] += bias as f32;
        }
        stats
    }
}
#[test]
fn common42_windows() {
    assert_eq!(wait42(7, 5, false) - wait42(7, 6, false), 1);
    assert_eq!(wait42(7, 5, true) - wait42(7, 6, true), 0);
    assert_eq!(wait42(11, 10, false), 12);
    let a = Plan42 {
        hp: 14.,
        hand: 4.,
        stock: 1.,
        pp: 5,
        key: 7,
        held: true,
        ..Default::default()
    };
    let b = Plan42 {
        hand: 3.,
        stock: 0.,
        ..a
    };
    assert!(a.exchange(b) < 0. && a.future(b, false) < 0.);
    assert!(a.exchange(Plan42 { hp: 17., ..b }) > 0.);
    assert!(a.future(Plan42 { pp: 6, ..a }, false) > 1.);
}
#[test]
fn common42_real_ramp() {
    let repo = Repository::open("../data/cards.sqlite3").unwrap();
    let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
    let deck = [10042310; 40];
    let mut g = Battle::with_rules(
        &repo,
        17,
        [4, 4],
        [deck.to_vec(), deck.to_vec()],
        false,
        &rules,
    )
    .unwrap();
    let i = g.active();
    g.state.players[i].hand = vec![(10042310, 800), (10544110, 801)];
    g.state.players[i].mana = 3;
    g.state.players[i].max_mana = 3;
    let mut hint = [0.; 1034];
    let stats = g.common42(0, &[(4, deck)], &g.solo_mask(false).unwrap(), &mut hint);
    assert!(stats[3] > 0);
    assert_eq!(g.state.players[i].max_mana, 3);
    g.state.players[i].mana = 0;
    assert_eq!(
        g.common42(0, &[(4, deck)], &g.solo_mask(false).unwrap(), &mut hint)[3],
        0
    );
}
