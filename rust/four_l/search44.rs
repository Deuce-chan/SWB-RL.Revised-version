pub type SearchObjective<'a, B> = dyn Fn(&B, &[usize]) -> f64 + 'a;
type SearchTrace<'a, B> = (&'a SearchObjective<'a, B>, &'a mut Vec<usize>, &'a mut f64);

impl Battle<'_> {
    fn risk44(&self, i: usize) -> f64 {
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
        let danger = (power(j) + 3. - self.state.players[i].health as f64).max(0.);
        self.values_l(i).0 + 0.42 * (power(i) - power(j)) - 1.3 * danger
    }
    fn priority44(&self, a: Action, style: usize) -> f64 {
        let mut v = self.plan_order(a, style);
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
    fn roll44(
        &mut self,
        k: usize,
        style: usize,
        expert: Option<RoutedExpert<'_, Self>>,
        trace: Option<SearchTrace<'_, Self>>,
    ) -> bool {
        let mut trace = trace;
        for depth in 0..30 {
            if self.winner().is_some() || self.active() != k {
                return true;
            }
            let bias = expert.map(|(idx, f)| f(idx, self));
            let Some(a) = self.legal().into_iter().max_by_key(|a| {
                ((self.priority44(*a, style)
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
            if let Some((f, path, bonus)) = trace.as_mut() {
                if slot == 0 && self.state.phase == Phase::Main {
                    **bonus = f(self, path);
                }
                path.push(slot);
            }
            if !self.mode_step_l(slot) {
                return false;
            }
        }
        false
    }
    pub fn search44(
        &self,
        log: &PublicLog,
        own: usize,
        pool: &[(i64, [i64; 40])],
        mask: &[u8; 112],
        base: usize,
        expert: &dyn Fn(usize, &Self) -> [f32; 112],
    ) -> usize {
        self.search448(SearchInput { log, own, pool, mask, prior: base }, expert, None)
    }
    pub fn search448(
        &self,
        input: SearchInput<'_>,
        expert: &SearchExpert<'_, Self>,
        objective: Option<&SearchObjective<'_, Self>>,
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
            -((self.priority44(*a, 0)
                + if self.slot(*a) == base || *a == Action::EndTurn {
                    100.
                } else {
                    0.
                })
                * 100.) as i64
        });
        let mut lines = vec![];
        for a in options.into_iter().take(16) {
            let slot = self.slot(a);
            for style in 0..2 {
                let mut states = vec![];
                let mut score = 0.;
                for (_, root) in &worlds {
                    let mut b = root.clone();
                    let mut bonus = 0.;
                    let mut path = Vec::new();
                    if slot == 0 && let Some(f) = objective {
                        bonus = f(&b, &[]);
                    }
                    let trace = objective.filter(|_| slot != 0).map(|f| {
                        path.push(slot);
                        (f, &mut path, &mut bonus)
                    });
                    if !b.mode_step_l(slot) || !b.roll44(i, style, None, trace) {
                        break;
                    }
                    score += (b.risk44(i) + bonus) * 0.5;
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
        let mut best = (f64::NEG_INFINITY, base);
        for (score, slot, states) in lines.into_iter().filter(|x| seen.insert(x.1)).take(4) {
            let mut result = [0.; 2];
            for (k, mut b) in states.into_iter().enumerate() {
                if !b.roll44(j, k, Some((worlds[k].0, expert)), None) {
                    result[k] = score;
                    continue;
                }
                let after = b.risk44(i);
                result[k] = if b.winner().is_some() {
                    after
                } else if b.roll44(i, k, None, None) {
                    0.6 * after + 0.4 * b.risk44(i)
                } else {
                    after
                };
            }
            let val = 0.35 * score
                + 0.25 * (result[0] + result[1])
                + 0.15 * result[0].min(result[1])
                + if slot == base { 0.6 } else { 0. };
            if val > best.0 {
                best = (val, slot)
            }
        }
        best.1
    }
}
#[test]
fn v44_evolve_before_face_and_ignore_hidden_cards() {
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
        s.search44(
            &PublicLog::default(),
            0,
            &[(1, deck)],
            &s.solo_mask(false).unwrap(),
            10,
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
