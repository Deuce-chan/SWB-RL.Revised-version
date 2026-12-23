impl Battle<'_> {
    fn risk444(&self, i: usize) -> f64 {
        if let Some(w) = self.winner() {
            return if w == i { 150. } else { -150. };
        }
        let j = 1 - i;
        let power = |k: usize| {
            self.boards[k]
                .iter()
                .filter(|u| !u.amulet)
                .map(|u| {
                    let system = !u.silenced && guidance().systems.contains(&u.card_id);
                    u.attack.max(0) as f64
                        + if system { 2. } else { 0. }
                        + if u.ward { 1. } else { 0. }
                })
                .sum::<f64>()
        };
        let drain = |k: usize| {
            self.boards[k]
                .iter()
                .filter(|u| u.drain && !u.silenced)
                .map(|u| u.attack.max(0) as f64)
                .sum::<f64>()
                .min(
                    (self.state.players[k].max_health - self.state.players[k].health).max(0) as f64,
                )
        };
        let danger = (power(j) + 3. - self.state.players[i].health as f64).max(0.);
        self.values_l(i).0 + 0.42 * (power(i) - power(j)) - 1.3 * danger
            + 0.75 * (drain(i) - drain(j))
    }
    // Minimise lost face damage, then overkill and number of attackers.
    fn trade444(&self, target: u64, hp: i64, barrier: bool) -> Vec<u64> {
        let i = self.active();
        let legal = self.legal();
        let units: Vec<_> = self.boards[i]
            .iter()
            .filter(|u| legal.contains(&Action::Attack(u.entity_id, Some(target))) && u.attack > 0)
            .collect();
        let mut best = None;
        for bits in 1usize..(1 << units.len()) {
            let mut face = 0;
            let mut dmg = 0;
            let mut ids = vec![];
            let mut shield = barrier;
            let mut group: Vec<_> = units
                .iter()
                .enumerate()
                .filter(|(k, _)| bits & (1 << k) != 0)
                .map(|(_, u)| *u)
                .collect();
            group.sort_by_key(|u| (u.bane, u.attack));
            for u in group {
                ids.push(u.entity_id);
                if u.face {
                    face += u.attack
                }
                if shield {
                    shield = false;
                } else {
                    dmg += if u.bane { hp } else { u.attack };
                }
            }
            if dmg >= hp {
                let key = (face, dmg - hp, ids.len(), ids);
                if best.as_ref().is_none_or(|b| &key < b) {
                    best = Some(key)
                }
            }
        }
        best.map(|b| b.3).unwrap_or_default()
    }
    fn priority444(&self, a: Action, style: usize) -> f64 {
        let mut v = self.plan_order(a, style.min(1));
        if let Action::Attack(e, t) = a {
            let i = self.active();
            let u = self.boards[i].iter().find(|u| u.entity_id == e).unwrap();
            if let Some(target) = t {
                let foe = self.boards[1 - i]
                    .iter()
                    .find(|u| u.entity_id == target)
                    .unwrap();
                let assigned = self.trade444(target, foe.health, foe.barrier);
                if assigned.contains(&e) {
                    v += 5.;
                } else {
                    v -= 3.;
                }
                if !u.face {
                    v += 3.;
                }
                if foe.drain && !foe.silenced {
                    v += 3.;
                }
                if style == 2 {
                    v += 1.5;
                }
            } else if style == 1 {
                v += 2.;
            } else if style == 2 {
                v -= 2.;
            }
        }

        if let Action::SuperEvolve(id) | Action::Evolve(id) = a {
            let u = self.boards[self.active()]
                .iter()
                .find(|u| u.entity_id == id)
                .unwrap();
            if u.used {
                v -= 6.
            } else if u.ready && u.face {
                v += if matches!(a, Action::SuperEvolve(_)) {
                    10.
                } else {
                    8.
                }
            }
        }
        v
    }
    fn roll444(
        &mut self,
        k: usize,
        style: usize,
        expert: Option<RoutedExpert<'_, Self>>,
    ) -> bool {
        for depth in 0..30 {
            if self.winner().is_some() || self.active() != k {
                return true;
            }
            if let Some(hit) = self.face_finish() {
                if !self.mode_step_l(hit) {
                    return false;
                }
                continue;
            }
            let bias = expert.map(|(idx, f)| f(idx, self));
            let Some(a) = self.legal().into_iter().max_by_key(|a| {
                ((self.priority444(*a, style)
                    + bias.as_ref().map_or(0., |b| b[self.slot(*a)] as f64))
                    * 1000.) as i64
            }) else {
                return false;
            };
            let slot = if depth >= 12 && self.state.phase == Phase::Main {
                0
            } else {
                self.slot(a)
            };
            if !self.mode_step_l(slot) {
                return false;
            }
        }
        false
    }
    pub fn search444(
        &self,
        weights: &[f64; 8],
        sample: Option<f64>,
        grad: &mut [f64; 8],
        input: SearchInput<'_>,
        expert: &SearchExpert<'_, Self>,
    ) -> usize {
        let SearchInput { log, own, pool, mask, prior: base } = input;
        if self.state.phase != Phase::Main {
            return base;
        }
        let i = self.active();
        let j = 1 - i;
        let mut options: Vec<_> = self
            .legal()
            .into_iter()
            .filter(|a| mask[self.slot(*a)] != 0)
            .collect();
        if options.len() < 2 {
            return base;
        }
        let ids: Vec<_> = (0..pool.len())
            .filter(|&d| pool[d].0 == self.state.players[j].class_id)
            .collect();
        if ids.is_empty() {
            return base;
        }
        let mut mem = crate::three::Memory::new(self.state.players[j].class_id);
        mem.update(log.facts[j].clone(), self.state.players[j].hand.len());
        let classes: Vec<_> = ids
            .iter()
            .map(|&d| crate::three::Recipe {
                name: d.to_string(),
                leader: pool[d].0,
                cards: pool[d].1.to_vec(),
            })
            .collect();
        let post = mem.estimate(&classes, false, None).unwrap();
        let seed = 1729 + 83 * self.state.turn as u64 + self.played[i] as u64;
        let worlds: Vec<_> = (0..2)
            .map(|k| {
                let mut u = (k as f64 + 0.5) / 2.;
                let idx = ids
                    .iter()
                    .copied()
                    .find(|d| {
                        u -= post["decks"][d.to_string()].as_f64().unwrap_or(0.);
                        u <= 0.
                    })
                    .unwrap_or(ids[0]);
                let mut b = self.masked_l(&pool[own].1, &pool[idx].1, seed + 101 * k);
                b.condition_rival_l(j, &mem, &pool[idx].1, seed + 53 + 101 * k);
                (idx, b)
            })
            .collect();
        options.sort_by_key(|a| {
            -((self.priority444(*a, 0)
                + if self.slot(*a) == base || *a == Action::EndTurn {
                    100.
                } else {
                    0.
                })
                * 100.) as i64
        });
        let mut lines = vec![];
        for a in options.into_iter().take(24) {
            let slot = self.slot(a);
            for style in 0..3 {
                let mut states = vec![];
                let mut score = 0.;
                for (_, root) in &worlds {
                    let mut b = root.clone();
                    if !b.mode_step_l(slot) || !b.roll444(i, style, None) {
                        break;
                    }
                    score += b.risk444(i) * 0.5;
                    states.push(b);
                }
                if states.len() != 2 {
                    continue;
                }
                if states.iter().all(|b| b.winner() == Some(i)) {
                    return slot;
                }
                lines.push((score, slot, states));
                if slot == 0 {
                    break;
                }
            }
        }
        lines.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut seen = std::collections::HashSet::new();
        let mut choices = vec![];
        for (score, slot, states) in lines.into_iter().filter(|x| seen.insert(x.1)).take(4) {
            let mut result = [0.; 2];
            let mut f = [0.; 8];
            for (k, mut b) in states.into_iter().enumerate() {
                let hp = |s: &Self, p: usize| s.state.players[p].health as f64;
                let board = |s: &Self, p: usize| {
                    s.boards[p]
                        .iter()
                        .filter(|u| !u.amulet)
                        .map(|u| u.attack.max(0) as f64)
                        .sum::<f64>()
                };
                let before = hp(&b, i);
                f[0] += (hp(self, j) - hp(&b, j)) / 10.;
                f[1] += (board(self, j) - board(&b, j)) / 10.;
                f[2] += board(&b, i) / 16.;
                f[3] += b.state.players[i].hand.len() as f64 / 12.;
                f[4] += b.state.players[i].super_evolution_points as f64 / 4.;
                let mut alt = b.clone();
                let valid = alt.roll444(j, 1, None);
                if !b.roll444(j, 2, Some((worlds[k].0, expert))) {
                    result[k] = score;
                    continue;
                }
                if valid && alt.risk444(i) < b.risk444(i) {
                    b = alt
                }
                f[5] += (hp(&b, i) - before) / 12.;
                f[6] += (hp(self, j) - hp(&b, j)) / 12.;
                let after = b.risk444(i);
                result[k] = if b.winner().is_some() {
                    after
                } else if b.roll444(i, k, None) {
                    f[7] += (hp(self, j) - hp(&b, j)) / 20.;
                    0.6 * after + 0.4 * b.risk444(i)
                } else {
                    after
                };
            }
            let val = 0.35 * score
                + 0.25 * (result[0] + result[1])
                + 0.15 * result[0].min(result[1])
                + if slot == base { 0.6 } else { 0. };

            let logit = val / 2. + weights.iter().zip(f).map(|(w, x)| w * x).sum::<f64>();
            choices.push((slot, logit, f));
        }
        let Some(&(winner, top, _)) = choices.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
            return base;
        };
        let Some(u) = sample else { return winner };
        let z = choices.iter().map(|x| (x.1 - top).exp()).sum::<f64>();
        let mut p = u;
        let mut chosen = winner;
        for &(slot, l, f) in &choices {
            let prob = (l - top).exp() / z;
            for n in 0..8 {
                grad[n] -= prob * f[n]
            }
            if p >= 0. && p < prob {
                chosen = slot
            }
            p -= prob;
        }
        for (slot, _, f) in choices {
            if slot == chosen {
                for n in 0..8 {
                    grad[n] += f[n]
                }
            }
        }
        chosen
    }
}
#[test]
fn v444_evolve_before_face_and_ignore_hidden_cards() {
    let repo = Repository::open("../data/cards.sqlite3").unwrap();
    let deck = [11012110; 40];
    let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
    let mut g = Battle::with_seat(
        &repo,
        73,
        [1, 1],
        [deck.to_vec(), deck.to_vec()],
        OpeningOptions { mulligan: true, first: Some(0) },
        &rules,
        std::sync::Arc::new(rules.compile(&repo)),
    )
    .unwrap();
    g.state.phase = Phase::Main;
    let i = g.active();
    g.state.players[i].turns_started = 8;
    g.state.players[i].super_evolution_points = 1;
    g.state.players[i].hand.clear();
    g.state.players[1 - i].health = 4;
    g.summon(i, 11012110).unwrap();
    let u = &mut g.boards[i][0];
    u.ready = true;
    u.face = true;
    let pick = |s: &Battle| {
        s.search444(
            &[0.; 8],
            None,
            &mut [0.; 8],
            SearchInput {
                log: &PublicLog::default(),
                own: 0,
                pool: &[(1, deck)],
                mask: &s.solo_mask(false).unwrap(),
                prior: 10,
            },
            &|_, _| [0.; 112],
        )
    };
    assert_eq!(pick(&g), 106);
    g.state.players[1 - i].hand[0].0 = 10814110;
    assert_eq!(pick(&g), 106);
    assert!(g.mode_step_l(106));
    assert_eq!(g.face_finish(), Some(10));
    assert!(g.mode_step_l(10));
    assert_eq!(g.winner(), Some(i));
}

#[test]
fn v444_preserves_face_attack_for_rush_trade() {
    let repo = Repository::open("../data/cards.sqlite3").unwrap();
    let deck = [11012110; 40];
    let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
    let mut g = Battle::with_seat(
        &repo,
        73,
        [1, 1],
        [deck.to_vec(), deck.to_vec()],
        OpeningOptions { mulligan: true, first: Some(0) },
        &rules,
        std::sync::Arc::new(rules.compile(&repo)),
    )
    .unwrap();
    g.state.phase = Phase::Main;
    let i = g.active();
    g.state.players[i].turns_started = 8;
    g.state.players[i].super_evolution_points = 1;
    g.state.players[i].hand.clear();
    g.state.players[1 - i].health = 4;
    g.summon(i, 11012110).unwrap();
    let u = &mut g.boards[i][0];
    u.ready = true;
    u.face = true;

    g.boards[i][0].attack = 5;
    let rush = g.summon(i, 11012110).unwrap();
    g.boards[i][1].face = false;
    g.boards[i][1].ready = true;
    g.boards[i][1].attack = 3;
    let target = g.summon(1 - i, 11012110).unwrap();
    g.boards[1 - i][0].health = 3;
    assert_eq!(g.trade444(target, 3, false), vec![rush]);
    let before = g.risk444(i);
    g.boards[1 - i][0].drain = true;
    assert!(g.risk444(i) < before);
    assert!(g.mode_step_l(17));
    assert!(g.boards[1 - i].is_empty());
    assert_eq!(g.face_finish(), Some(10));
}
