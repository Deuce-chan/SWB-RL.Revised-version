/// Public history, deck priors and the legal actions for one search decision.
#[derive(Clone, Copy)]
pub struct SearchInput<'a> {
    pub log: &'a PublicLog,
    pub own: usize,
    pub pool: &'a [(i64, [i64; 40])],
    pub mask: &'a [u8; 112],
    pub prior: usize,
}

pub type SearchExpert<'a, B> = dyn Fn(usize, &B) -> [f32; 112] + 'a;
type RoutedExpert<'a, B> = (usize, &'a SearchExpert<'a, B>);

// Simulated draws come from a shuffled multiset, never the live deck order.
// Rival recipes are class priors, not the hidden deck in the engine.
impl Battle<'_> {
    fn scenario(&self, recipe: &[i64; 40], salt: u64) -> Self {
        let i = self.active();
        let j = 1 - i;
        let mut g = self.clone();
        g.state.rng = Random::new(salt);
        g.state.players[i].deck.fill(0);
        g.deck_changes[i].clear(); g.returned[i].clear();
        let cards = *recipe;
        let p = &mut g.state.players[j];
        let mut ids = cards.into_iter().cycle();
        for (n, pair) in p.hand.iter_mut().enumerate() {
            let e = pair.1;
            g.hand_buffs.remove(&e);
            g.hand_keywords.remove(&e);
            g.spellboosts.remove(&e);
            g.discounts.remove(&e);
            g.turn_discounts.remove(&e);
            g.burst_bonus.remove(&e);
            g.granted_words.remove(&e);
            g.granted_immunity.remove(&e);
            g.fused.remove(&e);
            g.fusion_used.remove(&e);
            g.no_last_words.remove(&e);
            g.opponent_surcharges[j].remove(&e);
            g.queue.hand_origins.remove(&e);
            *pair = (ids.next().unwrap(), 1000000 + n as u64);
        }
        // Only the identities of destroyed cards are public.
        p.graveyard.clear();
        g.banished[j].clear();
        p.deck = cards.into_iter().cycle().take(p.deck.len()).collect();
        g.deck_changes[j].clear(); g.returned[j].clear();
        for u in &g.boards[j] {
            g.fused.remove(&u.entity_id);
        }
        // Copied hosts can still refer to the rival's private materials. Draw
        // hypotheses from the same shuffled prior, without touching the live RNG.
        for items in g.fused.values_mut() {
            for (slot, (card, material)) in items.iter_mut().enumerate() {
                if !g.known_materials[i].contains(material) {
                    *card = recipe[slot % recipe.len()];
                }
            }
        }
        g
    }
    // Key only the information available to the active player.
    pub fn line_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let i = self.active();
        (
            i,
            self.state.turn,
            self.state.players[i].mana,
            self.state.players[i].extra_pp_available,
        )
            .hash(&mut h);
        for &(id, e) in &self.state.players[i].hand {
            (id, e, self.cost(id, e), self.spellboosts.get(&e)).hash(&mut h);
        }
        for (k, p) in self.state.players.iter().enumerate() {
            (
                p.hand.len(),
                p.health,
                p.shadows,
                p.evolution_points,
                p.super_evolution_points,
                p.deck.len(),
            )
                .hash(&mut h);
            for u in &self.boards[k] {
                (
                    u.card_id,
                    u.entity_id,
                    u.health,
                    u.attack,
                    u.face,
                    u.evolved,
                    u.used,
                    u.evidence_count,
                    u.earth_sigil_count,
                    u.countdown,
                )
                    .hash(&mut h);
            }
            for e in &self.emblems[k] {
                (e.source, e.countdown).hash(&mut h);
            }
        }
        h.finish()
    }
    fn plan_order(&self, a: Action, style: usize) -> f64 {
        let i = self.active();
        let p = &self.state.players[i];
        let enemy = &self.boards[1 - i];
        let enemies = enemy.iter().any(|u| !u.amulet);
        let engine = |id| guidance().systems.contains(&id);
        match a {
            Action::Choose(j) => self
                .queue
                .options
                .get(j as usize)
                .and_then(|e| enemy.iter().find(|u| !u.amulet && u.entity_id == *e))
                .map_or(1., |t| {
                    5. + t.attack as f64 + engine(t.card_id) as u8 as f64
                }),
            Action::EndTurn => 0.,
            Action::Attack(e, t) => {
                let Some(u) = self.boards[i].iter().find(|x| x.entity_id == e) else {
                    return -99.;
                };
                if let Some(v) = enemy.iter().find(|x| Some(x.entity_id) == t) {
                    (if v.health <= u.attack { 4. } else { -2. })
                        + 0.65 * v.attack as f64
                        + engine(v.card_id) as u8 as f64
                        - 2. * (v.attack >= u.health) as u8 as f64
                } else if u.attack >= self.state.players[1 - i].health as i64 {
                    40.
                } else if style == 1 {
                    7.
                } else {
                    3.
                }
            }
            Action::Evolve(e) | Action::SuperEvolve(e) => {
                let system = self.boards[i]
                    .iter()
                    .any(|x| x.entity_id == e && engine(x.card_id));
                (if system {
                    8.
                } else if enemies {
                    4.
                } else {
                    -1.
                }) + if matches!(a, Action::Evolve(_)) {
                    0.2
                } else {
                    0.
                }
            }
            Action::ActivateAmulet(_) => {
                if style == 0 || enemies {
                    6.
                } else {
                    2.
                }
            }
            Action::UseExtraPp => {
                if p.hand
                    .iter()
                    .any(|&(id, e)| self.cost(id, e) == p.mana as i64 + 1)
                {
                    1.
                } else {
                    -2.
                }
            }
            Action::PlayCard(k) | Action::PlayMode(k) => {
                let id = p.hand[k].0;
                let [act, draw, damage, heal] =
                    guidance().tags.get(&id).copied().unwrap_or_default();
                let body = self.repo.get(id).unwrap().attack.is_some();
                if act {
                    return if self.amulet_acted_turn[i] == Some(self.state.turn) && enemies {
                        8.
                    } else {
                        -1.
                    };
                }
                if draw && p.hand.len() < 8 {
                    return if style == 0 { 8. } else { 3. };
                }
                if damage && enemies && !body {
                    return if style == 2 { 7. } else { 4. };
                }
                if body {
                    return if style == 1 {
                        6.
                    } else if enemies {
                        1.
                    } else {
                        -0.1
                    };
                }
                if heal && p.health < p.max_health {
                    return 4.;
                }
                if style == 1 { 1. } else { -0.1 }
            }
            Action::GravePage(_) => -1.,
            Action::BeginFusion(_) => -99.,
        }
    }
    fn continue_line(
        &mut self,
        player: usize,
        style: usize,
        limit: usize,
        path: &mut Vec<(u64, usize)>,
        expert: Option<RoutedExpert<'_, Self>>,
    ) -> bool {
        let reply = limit != 0;
        for depth in 0..if reply { limit } else { 13 } {
            if self.winner().is_some() || self.active() != player {
                return true;
            }
            let bias = expert.map(|(idx, model)| model(idx, self));
            let priority = |a: Action| {
                self.plan_order(a, style)
                    + bias.as_ref().map_or(0., |scores| {
                        scores.get(self.slot(a)).copied().unwrap_or_default() as f64
                    })
                    + if reply && style == 1 && matches!(a, Action::Attack(_, None)) {
                        4.
                    } else {
                        0.
                    }
            };
            let Some(a) = self
                .legal()
                .into_iter()
                .rev()
                .max_by(|a, b| priority(*a).total_cmp(&priority(*b)))
            else {
                return false;
            };
            let a = if !reply && depth >= 9 && self.state.phase == Phase::Main {
                Action::EndTurn
            } else {
                a
            };
            if priority(a) < -50. {
                return false;
            }
            let slot = self.slot(a);
            if !reply && self.state.phase == Phase::Main {
                path.push((self.line_key(), slot));
            }
            if !self.mode_step_l(slot) {
                return false;
            }
            if a == Action::EndTurn && self.state.phase != Phase::AwaitingChoice {
                return true;
            }
        }
        reply || self.winner().is_some() || self.active() != player
    }
    pub fn decision_turn(&self) -> Option<u32> {
        (self.state.phase == Phase::Main).then_some(self.state.turn)
    }
    fn masked_l(&self, own: &[i64; 40], other: &[i64; 40], seed: u64) -> Self {
        let i = self.active();
        let mut mine = own.to_vec();
        for &(id, _) in &self.state.players[i].hand {
            if let Some(k) = mine.iter().position(|&c| c == id) {
                mine.remove(k);
            }
        }
        let mut rng = Random::new(seed);
        rng.shuffle(&mut mine);
        let mut cards = *other;
        rng.shuffle(&mut cards);
        // L samples the initial rival deck and hand from the same shuffled prefix.
        let mut root = self.scenario(&cards, seed);
        root.state.players[i].deck = mine
            .into_iter()
            .cycle()
            .take(self.state.players[i].deck.len())
            .collect();
        root.deck_changes[i].clear(); root.returned[i].clear();
        root
    }
    // Two stratified draws from class priors. Sample without replacement after
    // removing public plays. Generated cards need not belong to the recipe.
    fn condition_rival_l(
        &mut self,
        j: usize,
        mem: &crate::three::Memory,
        recipe: &[i64; 40],
        seed: u64,
    ) {
        let mut cards = recipe.to_vec();
        for (&id, &n) in &mem.seen {
            for _ in 0..n {
                if let Some(k) = cards.iter().position(|&x| x == id) {
                    cards.remove(k);
                } else {
                    break;
                }
            }
        }
        let p = &mut self.state.players[j];
        let mut known = Vec::new();
        for (&id, &n) in &mem.known {
            for _ in 0..n.min(p.hand.len() - known.len()) {
                if let Some(k) = cards.iter().position(|&x| x == id) {
                    cards.remove(k);
                }
                known.push(id);
            }
        }
        let mut rng = Random::new(seed);
        rng.shuffle(&mut cards);
        let mut pool = cards.into_iter().chain(recipe.iter().copied().cycle());
        let mut cost = mem.discounts;
        for x in &mut p.hand {
            x.0 = known.pop().unwrap_or_else(|| pool.next().unwrap());
            self.discounts.remove(&x.1);
            if x.0 == crate::three::BULLET && cost > 0 {
                self.discounts.insert(x.1, 1);
                cost -= 1;
            }
        }
        p.deck = pool.take(p.deck.len()).collect();
    }
    pub fn plan_l(
        &self,
        input: SearchInput<'_>,
        reply_limit: usize,
        hints: &[f32; 1034],
        path: &mut Vec<(u64, usize)>,
    ) -> (usize, usize, usize) {
        self.plan_with_experts(input, reply_limit, hints, path, None)
    }

    pub fn plan_with_experts(
        &self,
        input: SearchInput<'_>,
        reply_limit: usize,
        hints: &[f32; 1034],
        path: &mut Vec<(u64, usize)>,
        expert: Option<&SearchExpert<'_, Self>>,
    ) -> (usize, usize, usize) {
        let SearchInput { log, own, pool, mask, prior } = input;
        if self.state.phase != Phase::Main {
            return (prior, 0, 0);
        }
        let i = self.active();
        let recipes: Vec<_> = pool
            .iter()
            .filter(|d| d.0 == self.state.players[1 - i].class_id)
            .collect();
        if recipes.is_empty() {
            return (prior, 0, 0);
        }
        let options = self
            .legal()
            .into_iter()
            .filter_map(|a| {
                let slot = self.slot(a);
                if mask[slot] == 0 || a == Action::EndTurn {
                    return None;
                }
                let order = self.plan_order(a, 0);
                if order <= -50. {
                    return None;
                }
                Some((
                    slot,
                    order,
                    self.plan_order(a, 2),
                    hints[26 + 9 * slot] as f64,
                ))
            })
            .collect::<Vec<_>>();
        if options.len() < 2 {
            return (prior, 0, 0);
        }
        let mut picks = rank_l(options);
        if mask[0] != 0 {
            picks.push((0, 0));
        }
        let seed = 1729 + u64::from(self.state.turn) * 83 + self.played[i] as u64;
        let mut root = self.masked_l(&pool[own].1, &recipes[0].1, seed);
        let j = 1 - i;
        let mut mem = crate::three::Memory::new(self.state.players[j].class_id);
        mem.update(log.facts[j].clone(), self.state.players[j].hand.len());
        let mut alternatives = [&recipes[0].1, &recipes.last().unwrap().1];
        if reply_limit == 30 {
            let classes: Vec<_> = recipes
                .iter()
                .enumerate()
                .map(|(n, r)| crate::three::Recipe {
                    name: n.to_string(),
                    leader: r.0,
                    cards: r.1.to_vec(),
                })
                .collect();
            let posterior = mem
                .estimate(&classes, false, None)
                .expect("unique indexed recipe names");
            let probs: Vec<_> = classes
                .iter()
                .map(|r| posterior["decks"][&r.name].as_f64().unwrap_or_default())
                .collect();
            let total = probs.iter().sum::<f64>();
            let u = Random::new(seed + 47).randbelow(1000000) as f64 / 1000000.;
            for (k, r) in alternatives.iter_mut().enumerate() {
                let mut pos = (u + k as f64) * 0.5 * total;
                for (idx, &p) in probs.iter().enumerate() {
                    pos -= p;
                    if pos < 0. {
                        *r = &recipes[idx].1;
                        break;
                    }
                }
            }
            root.condition_rival_l(j, &mem, alternatives[0], seed + 53);
        }
        let mut lines = vec![];
        for (a, style) in picks {
            let mut b = root.clone();
            let mut tail = vec![];
            if !b.mode_step_l(a)
                || !b.continue_line(i, style, 0, &mut tail, expert.map(|e| (own, e)))
            {
                continue;
            }
            let (raw, mut score) = b.values_l(i);
            if expert.is_some() && b.winner().is_none() {
                let deck = &pool[own].1;
                let old = root.plan_state42(i, deck);
                let new = b.plan_state42(i, deck);
                score += (0.25 * old.exchange(new)
                    + old.future(new, b.state.players[i].extra_pp_available))
                .clamp(-4., 4.);
            }
            lines.push((score, a, raw, b, tail));
        }
        let count = lines.len();
        if count < 2 {
            return (prior, count, 0);
        }
        lines.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut best = (f64::NEG_INFINITY, prior);
        let mut replies = 0;
        for (mut value, a, raw, b, tail) in lines.into_iter().take(2) {
            if b.winner().is_none() && b.active() == 1 - i {
                let mut alt = b.clone();
                let j = 1 - i;
                let mut cards = recipes.last().unwrap().1;
                alt.state.rng = Random::new(seed + 91);
                Random::new(seed + 91).shuffle(&mut cards);
                let mut ids = cards.into_iter().cycle();
                let foe = &mut alt.state.players[j];
                for pair in &mut foe.hand {
                    pair.0 = ids.next().unwrap();
                }
                foe.deck = ids.take(foe.deck.len()).collect();
                alt.deck_changes[j].clear(); alt.returned[j].clear();
                if reply_limit == 30 {
                    alt.condition_rival_l(j, &mem, alternatives[1], seed + 91);
                }
                for (branch, (mut sim, style)) in [(b, 2), (alt, 1)].into_iter().enumerate() {
                    let routed = expert.map(|e| {
                        let idx = pool
                            .iter()
                            .position(|r| std::ptr::eq(&r.1, alternatives[branch]))
                            .expect("sampled recipe belongs to pool");
                        (idx, e)
                    });
                    if sim.continue_line(j, style, reply_limit, &mut vec![], routed) {
                        replies += 1;
                        value += 0.32 * (sim.values_l(i).0 - raw).clamp(-50., 50.);
                    }
                }
            }
            if value > best.0 {
                best = (value, a);
                *path = tail;
            }
        }
        (best.1, count, replies)
    }
}

// Python enumerates np.flatnonzero(mask) in slot order, not engine order.
// Retain full tactical score differences until after search.
fn rank_l(mut options: Vec<(usize, f64, f64, f64)>) -> Vec<(usize, usize)> {
    options.sort_unstable_by_key(|o| o.0);
    let mut result = vec![];
    for style in [0, 2, 1, 0, 2, 1] {
        let score = |o: &(usize, f64, f64, f64)| match style {
            0 => o.1 + 0.18 * o.3,
            2 => o.2 + 0.18 * o.3,
            _ => o.3,
        };
        let Some((j, _)) = options
            .iter()
            .enumerate()
            .rev()
            .max_by(|(_, a), (_, b)| score(a).total_cmp(&score(b)))
        else {
            break;
        };
        result.push((options.remove(j).0, style));
    }
    result
}
#[test]
fn frozen_l_ranks_before_clipping_and_ties_by_slot() {
    let rows = vec![
        (8, 7., 0., -40.),
        (2, 4., 0., 0.),
        (3, 1., 5., -6.),
        (7, 1., 1., -9.),
        (6, 1., 1., -9.),
        (9, 1., 1., -7.),
        (5, 1., 1., -9.),
    ];
    assert_eq!(
        rank_l(rows),
        // On the fourth pick slot 8 scores 7 - 7.2 = -0.2, above
        // slots 5/6/7 at 1 - 1.62 = -0.62. The last two ties go to 5 and 6.
        [(2, 0), (3, 2), (9, 1), (8, 0), (5, 2), (6, 1)]
    );
}

#[test]
fn masked_l_uses_only_public_seed_and_prior() {
    let r = Repository::open("../data/cards.sqlite3").unwrap();
    let ids: Vec<_> = r
        .training_pool(Some(2), None)
        .iter()
        .cycle()
        .take(40)
        .map(|c| c.card_id)
        .collect();
    let mut g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids.clone()], false).unwrap();
    let recipe: [i64; 40] = ids.try_into().unwrap();
    let i = g.active();
    let root = g.masked_l(&recipe, &recipe, 1729);
    assert_eq!(root.state.players[1 - i].hand[0].1, 1000000);
    let mut conditioned = root.clone();
    let mut mem = crate::three::Memory::new(2);
    mem.known.insert(crate::three::BULLET, 2);
    mem.discounts = 2;
    conditioned.condition_rival_l(1 - i, &mem, &recipe, 1729);
    for &(id, e) in conditioned.state.players[1 - i].hand.iter().take(2) {
        assert_eq!(id, crate::three::BULLET);
        assert_eq!(conditioned.discounts.get(&e), Some(&1));
    }
    assert!(
        root.state.players[i]
            .deck
            .iter()
            .all(|id| recipe.contains(id))
    );
    g.state.players[i].deck.reverse();
    g.state.players[1 - i].hand[0].0 = 999999;
    g.banished[1 - i].push((999999, 99));
    assert_eq!(
        serde_json::to_value(root).unwrap(),
        serde_json::to_value(g.masked_l(&recipe, &recipe, 1729)).unwrap()
    );
}
include!("plan42.rs");

include!("search44.rs");

include!("search444.rs");
