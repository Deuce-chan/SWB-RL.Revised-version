//! Rules for the basic training pool. Full-information traces are for tests only.
mod effects;
mod identity;
mod listeners;
mod slots;
use crate::rulebook::board_trigger::Event;
mod recommend;
pub mod rl;
use super::*;
use crate::Card;
use serde::Deserialize;

/// Opening choices. A specified starting seat avoids consuming a random draw.
#[derive(Clone, Copy, Debug)]
pub struct OpeningOptions {
    pub mulligan: bool,
    pub first: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
enum GrantedWord {
    PuppetDamage,
    Draw,
    Summon(i64),
}
#[derive(Debug, Clone, Serialize)]
struct Emblem {
    emblem_id: String,
    entity_id: u64,
    source: i64,
    countdown: Option<u8>,
}
#[derive(Debug, Clone, Serialize, Default)]
struct Unit {
    #[serde(skip)]
    listener_flags: u32,
    attack_deficit: i64,
    card_id: i64,
    entity_id: u64,
    attack: i64,
    health: i64,
    wounds: i64,
    evolved: bool,
    super_evolved: bool,
    ready: bool,
    storm: bool,
    face: bool,
    used: bool,
    end_count: u8,
    temporary_limit: u8,
    attacks_made: u8,
    granted_limit: u8,
    amulet: bool,
    earth_sigil_count: u32,
    evidence_count: u32,
    destroyed: bool,
    countdown: Option<u8>,
    activated_turn: Option<u32>,
    summoned_this_turn: bool,
    damage_replace: Option<(i64, i64)>,
    ward: bool,
    bane: bool,
    drain: bool,
    ambush: bool,
    intimidate: bool,
    aura: bool,
    barrier: bool,
    extra_barriers: usize,
    granted_rush: bool,
    permanent_lock: bool,
    #[serde(skip)]
    survived_hit: bool,
    silenced: bool,
    end_curses: u8,
    banish_at_end: bool,
    ambush_until: Option<usize>,
    destroy_at_end: [bool; 2],
    cannot_attack: [bool; 2],
}
#[derive(Clone, Serialize)]
pub struct Battle<'a> {
    #[serde(flatten)]
    state: Opening,
    boards: [Vec<Unit>; 2],
    evolved: [bool; 2],
    sup: [bool; 2],
    evolutions: [usize; 2],
    wheels: std::collections::BTreeMap<u64, std::collections::BTreeSet<usize>>,
    win_on_empty: [bool; 2],
    faiths: [std::collections::BTreeMap<String, (u64, i64, usize)>; 2],
    emblems: [Vec<Emblem>; 2],
    entered: [std::collections::BTreeMap<i64, usize>; 2],
    entries: [usize; 2],
    amulet_acted_turn: [Option<u32>; 2],
    evidence_acted_turn: [Option<u32>; 2],
    played_costs: [u8; 2],
    played: [usize; 2],
    deck_changes: [Vec<(i64, i64)>; 2],
    // Old hand entities aligned with deck positions. Never expose deck order to a policy.
    #[serde(skip)]
    returned: [Vec<Option<u64>>; 2],
    fallen_shikigami: [(i64, i64); 2],
    leader_vulnerability: [i64; 2],
    leader_protected: [bool; 2],
    leader_barriers: [u32; 2],
    attacks: [usize; 2],
    hit_face: [bool; 2],
    hit_face_last_turn: [bool; 2],
    temporary_attack: std::collections::BTreeMap<u64, i64>,
    extra_turn: Option<(usize, u32)>,
    #[serde(skip)]
    reductions: std::collections::BTreeMap<i64, i64>,
    fusion_target: Option<u64>,
    fusion_used: std::collections::BTreeMap<u64, u32>,
    // A copied host keeps the material entity IDs, but not permission to see them.
    #[cfg(feature = "four-l")]
    #[serde(skip)]
    known_materials: [std::collections::BTreeSet<u64>; 2],
    fused: std::collections::BTreeMap<u64, Vec<(i64, u64)>>,
    opponent_surcharges: [std::collections::BTreeMap<u64, i64>; 2],
    turn_discounts: std::collections::BTreeMap<u64, i64>,
    discounts: std::collections::BTreeMap<u64, i64>,
    burst_bonus: std::collections::BTreeMap<u64, u32>,
    spellboosts: std::collections::BTreeMap<u64, i64>,
    granted_words: std::collections::BTreeMap<u64, Vec<GrantedWord>>,
    granted_immunity: std::collections::BTreeSet<u64>,
    no_last_words: std::collections::BTreeSet<u64>,
    hand_keywords: std::collections::BTreeMap<u64, Vec<String>>,
    hand_buffs: std::collections::BTreeMap<u64, (i64, i64)>,
    #[serde(skip)]
    programs: std::sync::Arc<std::collections::BTreeMap<i64, crate::rulebook::compiler::Program>>,
    #[serde(skip)]
    queue: effects::Queue,
    mode_options: Vec<String>,
    destroyed_amulets: [Vec<i64>; 2],
    destroyed_followers: [Vec<i64>; 2],
    banished: [Vec<(i64, u64)>; 2],
    artifacts: [std::collections::BTreeSet<String>; 2],
    #[serde(skip)]
    repo: &'a Repository,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    EndTurn,
    UseExtraPp,
    Choose(u8),
    GravePage(bool),
    BeginFusion(u64),
    PlayCard(usize),
    PlayMode(usize),
    ActivateAmulet(u64),
    Evolve(u64),
    SuperEvolve(u64),
    Attack(u64, Option<u64>),
}
impl<'a> Battle<'a> {
    pub fn new(
        repo: &'a Repository,
        seed: u64,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        mulligan: bool,
    ) -> Result<Self, String> {
        Self::with_rules(
            repo,
            seed,
            classes,
            decks,
            mulligan,
            &crate::rulebook::RuleBook::default(),
        )
    }
    pub fn with_rules(
        repo: &'a Repository,
        seed: u64,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        mulligan: bool,
        rules: &crate::rulebook::RuleBook,
    ) -> Result<Self, String> {
        Self::with_programs(
            repo,
            seed,
            classes,
            decks,
            mulligan,
            rules,
            std::sync::Arc::new(rules.compile(repo)),
        )
    }
    pub(crate) fn with_programs(
        repo: &'a Repository,
        seed: u64,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        mulligan: bool,
        rules: &crate::rulebook::RuleBook,
        programs: std::sync::Arc<
            std::collections::BTreeMap<i64, crate::rulebook::compiler::Program>,
        >,
    ) -> Result<Self, String> {
        Self::with_seat(
            repo,
            seed,
            classes,
            decks,
            OpeningOptions {
                mulligan,
                first: None,
            },
            rules,
            programs,
        )
    }
    /// Select an explicit starting seat without consuming the random seat draw.
    pub fn with_first(
        repo: &'a Repository,
        seed: u64,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        mulligan: bool,
        rules: &crate::rulebook::RuleBook,
        first: usize,
    ) -> Result<Self, String> {
        if first > 1 {
            return Err("invalid seat".into());
        }
        Self::with_seat(
            repo,
            seed,
            classes,
            decks,
            OpeningOptions {
                mulligan,
                first: Some(first),
            },
            rules,
            std::sync::Arc::new(rules.compile(repo)),
        )
    }
    /// Private parity channel only. Never add this to policy inputs.
    pub fn audit_rng_index(&self) -> usize { self.state.rng.audit_index() }
    pub fn audit_v41(&self) -> Value {
        Value::Array((0..2).map(|i| {
            let p = &self.state.players[i];
            json!([p.health, p.mana, p.max_mana, p.evolution_points, p.super_evolution_points,
                p.hand, self.boards[i].iter().map(|u|
                (u.card_id, u.entity_id, u.attack, u.health)).collect::<Vec<_>>()])
        }).collect())
    }
    pub fn with_seat(
        repo: &'a Repository,
        seed: u64,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        options: OpeningOptions,
        rules: &crate::rulebook::RuleBook,
        programs: std::sync::Arc<
            std::collections::BTreeMap<i64, crate::rulebook::compiler::Program>,
        >,
    ) -> Result<Self, String> {
        let OpeningOptions { first, mulligan } = options;
        for id in decks.iter().flatten() {
            if !programs.contains_key(id) {
                return Err(format!("Unsupported rule dependencies for card {id}"));
            }
        }
        let mut offset = 0u64;
        let faiths = std::array::from_fn(|i| {
            decks[i]
                .iter()
                .filter_map(|id| rules.faiths.get(id))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .take(5)
                .map(|name| {
                    offset += 1;
                    (name.clone(), (offset, 0, 0))
                })
                .collect()
        });
        let mut state = Opening::new(repo, seed, classes, decks, first, mulligan)?;
        state.next_entity_id += offset;
        for player in &mut state.players {
            for (_, entity) in &mut player.hand {
                *entity += offset;
            }
        }
        Ok(Self {
            state,
            faiths,
            repo,
            programs,
            queue: Default::default(),
            mode_options: vec![],
            destroyed_amulets: Default::default(),
            destroyed_followers: Default::default(),
            banished: Default::default(),
            artifacts: Default::default(),
            reductions: rules.reductions.clone(),
            fusion_target: None,
            fusion_used: Default::default(),
            #[cfg(feature = "four-l")]
            known_materials: Default::default(),
            fused: Default::default(),
            opponent_surcharges: Default::default(),
            turn_discounts: Default::default(),
            discounts: Default::default(),
            burst_bonus: Default::default(),
            spellboosts: Default::default(),
            granted_words: Default::default(),
            granted_immunity: Default::default(),
            no_last_words: Default::default(),
            hand_keywords: Default::default(),
            hand_buffs: Default::default(),
            boards: Default::default(),
            evolved: [false; 2],
            sup: [false; 2],
            evolutions: [0; 2],
            wheels: Default::default(),
            win_on_empty: [false; 2],
            emblems: Default::default(),
            entered: Default::default(),
            entries: [0; 2],
            amulet_acted_turn: [None; 2],
            evidence_acted_turn: [None; 2],
            played_costs: [0; 2],
            played: [0; 2],
            deck_changes: Default::default(),
            returned: Default::default(),
            fallen_shikigami: [(0, 0); 2],
            leader_vulnerability: [0; 2],
            leader_protected: [false; 2],
            leader_barriers: [0; 2],
            attacks: [0; 2],
            hit_face: [false; 2],
            hit_face_last_turn: [false; 2],
            temporary_attack: Default::default(),
            extra_turn: None,
        })
    }
    pub fn active(&self) -> usize {
        self.state.active_player
    }
    pub fn mulligan_pending(&self) -> bool {
        self.state.phase == Phase::Mulligan
    }
    pub fn winner(&self) -> Option<usize> {
        self.state.winner
    }
    fn cost(&self, id: i64, entity: u64) -> i64 {
        self.adjusted_cost(
            self.repo.get(id).unwrap().cost,
            self.programs[&id].boost_reduction,
            entity,
        )
    }
    fn adjusted_cost(&self, cost: i64, reduction: i64, entity: u64) -> i64 {
        (cost
            + self
                .opponent_surcharges
                .iter()
                .filter_map(|costs| costs.get(&entity))
                .sum::<i64>()
            - self
                .turn_discounts
                .get(&entity)
                .copied()
                .unwrap_or_default()
            - self.discounts.get(&entity).copied().unwrap_or_default()
            - reduction * self.spellboosts.get(&entity).copied().unwrap_or_default())
        .max(0)
    }
    fn fusion_candidates(&self, i: usize, entity: u64) -> impl Iterator<Item = u64> + '_ {
        let hand = &self.state.players[i].hand;
        let card = hand.iter().find(|h| h.1 == entity).unwrap().0;
        let filter = self.programs[&card].fusion.as_ref().unwrap();
        hand.iter().filter_map(move |&(id, e)| {
            (e != entity && filter.matches(self.repo.get(id).unwrap())).then_some(e)
        })
    }
    pub fn legal(&self) -> Vec<Action> {
        let mut out = Vec::new();
        self.visit_legal(|action| out.push(action));
        out
    }
    fn visit_legal(&self, mut emit: impl FnMut(Action)) {
        if self.winner().is_some() {
            return;
        }
        if self.state.phase == Phase::Mulligan {
            (0..16).map(Action::Choose).for_each(emit);
            return;
        }
        if self.state.phase == Phase::AwaitingChoice {
            if let Some(page)=self.queue.grave_page {
                if page>0 {emit(Action::GravePage(false));}
                if (page+1)*16<self.queue.options.len(){emit(Action::GravePage(true));}
                (0..self.queue.options.len().saturating_sub(page*16).min(16) as u8).map(Action::Choose).for_each(emit);
                return;
            }
            (0..self.queue.options.len() as u8)
                .map(Action::Choose)
                .for_each(emit);
            return;
        }
        let i = self.active();
        let p = &self.state.players[i];
        emit(Action::EndTurn);
        if p.extra_pp_available {
            emit(Action::UseExtraPp)
        }
        for (index, &(id, entity)) in p.hand.iter().enumerate() {
            let program = &self.programs[&id];
            let card = self.repo.get(id).unwrap();
            if program.fusion.is_some()
                && self.fusion_used.get(&entity) != Some(&self.state.turn)
                && self.fusion_candidates(i, entity).next().is_some()
            {
                emit(Action::BeginFusion(entity));
            }
            let affordable =
                self.adjusted_cost(card.cost, program.boost_reduction, entity) <= i64::from(p.mana);
            let alternate = program.accelerate || program.crystal.is_some();
            if let Some((_, name)) = program.enhancements.range(..=p.mana).next_back()
                && (if alternate {
                    !affordable
                } else {
                    !self.suppress_fanfare(i, id)
                })
            {
                if (program.accelerate || card.card_type == "法术" || self.boards[i].len() < 5)
                    && self.valid_targets(i, entity, &program.triggers[&format!("mode:{name}")])
                {
                    emit(Action::PlayMode(index));
                }
                continue;
            }
            if affordable && self.playable(i, card, program, entity) {
                emit(Action::PlayCard(index))
            }
        }
        for u in &self.boards[i] {
            if u.amulet
                && self.programs[&u.card_id]
                    .activation_cost
                    .is_some_and(|cost| cost <= p.mana)
                && u.activated_turn != Some(self.state.turn)
                && self.programs[&u.card_id].triggers["activate"]
                    .iter()
                    .all(|op| {
                        !op.requires_target || !self.candidates(i, u.entity_id, op).is_empty()
                    })
            {
                emit(Action::ActivateAmulet(u.entity_id));
            }
        }
        let first = u8::from(i == self.state.first_player);
        if !self.evolved[i] {
            for u in self.boards[i].iter().filter(|u| !u.amulet && !u.evolved) {
                if p.evolution_points > 0 && p.turns_started >= 4 + first {
                    emit(Action::Evolve(u.entity_id))
                }
                if p.super_evolution_points > 0 && p.turns_started >= 6 + first {
                    emit(Action::SuperEvolve(u.entity_id))
                }
            }
        }
        let targets = &self.boards[1 - i];
        let (mut visible, mut wards) = (0u8, 0u8);
        for (k, t) in targets.iter().enumerate() {
            let bit = u8::from(t.attackable()) << k;
            visible |= bit;
            if t.ward {
                wards |= bit;
            }
        }
        for u in self.boards[i].iter().filter(|u| {
            u.ready
                && (u.silenced || !self.programs[&u.card_id].no_attack)
                && !u.used
                && !u.permanent_lock
                && !u.cannot_attack.contains(&true)
        }) {
            let guards = wards != 0 && (u.silenced || !self.programs[&u.card_id].ignores_ward);
            if u.face && !guards {
                emit(Action::Attack(u.entity_id, None))
            }
            let mut available = if guards { wards } else { visible };
            while available != 0 {
                let k = available.trailing_zeros() as usize;
                available &= available - 1;
                emit(Action::Attack(u.entity_id, Some(targets[k].entity_id)))
            }
        }
    }
    pub fn apply(&mut self, i: usize, a: Action) -> Result<(), String> {
        if i != self.active() || !self.legal().contains(&a) {
            return Err(format!("illegal action {a:?} by player {i}"));
        }
        self.apply_legal(i, a)
    }
    fn apply_legal(&mut self, i: usize, a: Action) -> Result<(), String> {
        let mut choice = None;
        match a {
            Action::BeginFusion(entity) => {
                self.fusion_target = Some(entity);
                self.queue.selected.clear();
                self.queue.options = self.fusion_candidates(i, entity).collect();
                self.queue.required = self.queue.options.len();
                self.queue.options.push(0);
                self.state.phase = Phase::AwaitingChoice;
                return Ok(());
            }
            Action::GravePage(next)=>{
                let page=self.queue.grave_page.as_mut().ok_or("no graveyard choice")?;
                if next {*page+=1;}else{*page-=1;}
                return Ok(());
            }
            Action::Choose(k) if self.fusion_target.is_some() => {
                let entity = self.fusion_target.unwrap();
                let remaining = self.queue.required - self.queue.selected.len();
                let k = usize::from(k);
                if k < remaining {
                    let material = self.queue.options.remove(k);
                    if self.queue.selected.is_empty() {
                        self.queue.options.insert(remaining - 1, 0);
                    }
                    self.queue.selected.push(material);
                    return Ok(());
                }
                let confirm = k == remaining && !self.queue.selected.is_empty();
                self.queue.options.clear();
                self.queue.required = 0;
                self.fusion_target = None;
                self.state.phase = Phase::Main;
                let selected = std::mem::take(&mut self.queue.selected);
                if confirm {
                    let p = &mut self.state.players[i];
                    let mut fused_treasure = false;
                    let mut fused_amulet = false;
                    for chosen in selected {
                        let index = p
                            .hand
                            .iter()
                            .position(|h| h.1 == chosen)
                            .expect("selected fusion material");
                        fused_treasure |=
                            self.repo.get(p.hand[index].0).unwrap().tribe_name == "财宝";
                        fused_amulet |= self.repo.get(p.hand[index].0).unwrap().card_type == "护符";
                        #[cfg(feature = "four-l")]
                        self.known_materials[i].insert(chosen);
                        self.fused
                            .entry(entity)
                            .or_default()
                            .push(p.hand.remove(index));
                    }
                    self.fusion_used.insert(entity, self.state.turn);
                    let card = p.hand.iter().find(|h| h.1 == entity).unwrap().0;
                    let materials = &self.fused[&entity];
                    let total = materials
                        .iter()
                        .map(|m| self.repo.get(m.0).unwrap().cost)
                        .sum::<i64>();
                    let distinct = materials
                        .iter()
                        .map(|m| m.0)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len();
                    if let Some(outcome) = self.programs[&card].transforms.iter().find(|r| {
                        r.min_total_material_cost.is_none_or(|v| total >= v)
                            && r.max_total_material_cost.is_none_or(|v| total <= v)
                            && r.min_distinct_material_cards.is_none_or(|v| distinct >= v)
                    }) {
                        let new = outcome.card_id;
                        let preserve = outcome.preserve_fused_materials;
                        self.transform_hand(i, entity, new, preserve);
                    }
                    self.queue(i, card, entity, "card_fused");
                    self.fusion_crests(i);
                    if fused_treasure {
                        self.treasure_event(i, Event::TreasureFused);
                    }
                    self.board_event(i, Event::Fusion);
                    if fused_amulet {
                        self.board_event(i, Event::AmuletFused);
                    }
                }
            }
            Action::Choose(k) if self.state.phase == Phase::AwaitingChoice => {
                if let Some(id) = self.queue.activation.take() {
                    self.pay_activation(i, id, true);
                }
                choice = Some(k);
            }
            Action::Choose(mask) => {
                self.state.apply(i, Command::Mulligan(mask))?;
                #[cfg(feature="four-l")]
                if self.state.phase!=Phase::Mulligan {
                    let k=self.active();
                    for owner in 0..2{
                        for (name,&(e,_,_)) in &self.faiths[owner]{
                            if let Some(&id)=definitions_l().faiths.get(name){
                                self.queue.log_l(65,owner,id,e,0,self.state.turn);
                            }
                        }
                    }
                    self.queue.log_l(1,k,0,0,0,self.state.turn);
                    if let Some(&(card,e))=self.state.players[k].hand.last(){self.queue.log_l(3,k,card,e,1,self.state.turn);}
                }
                if self.state.phase != Phase::Mulligan
                    && let Some(&(card, entity)) = self.state.players[self.active()].hand.last()
                    && self.programs[&card].draw_three
                {
                    self.turn_discounts
                        .insert(entity, self.repo.get(card).unwrap().cost - 3);
                }
            }
            Action::UseExtraPp => {
                self.state.apply(i, Command::UseExtraPP)?;
                #[cfg(feature="four-l")]
                self.queue.log_l(74,i,0,0,1,self.state.turn);
                self.extra_turn = Some((i, self.state.turn));
            }
            Action::EndTurn => {
                self.emblem_timing(i, "turn_end")?;
                if self.winner().is_some() {
                    return Ok(());
                }
                if self.emblems[1 - i].iter().any(|item| {
                    self.programs[&item.source]
                        .triggers
                        .contains_key(&format!("emblem:{}:opponent_turn_end", item.emblem_id))
                }) {
                    self.emblem_timing(1 - i, "opponent_turn_end")?;
                    if self.winner().is_some() {
                        return Ok(());
                    }
                }
                for idx in 0..self.boards[i].len() {
                    let u = &self.boards[i][idx];
                    let (card, entity, banish) = (u.card_id, u.entity_id, u.banish_at_end);
                    let curses = u.end_curses;
                    if u.listener_flags & Event::End.flag() != 0 {
                        self.queue(i, card, entity, "turn_end");
                    }
                    for _ in 0..curses {
                        self.schedule_curse(i, entity);
                    }
                    if banish {
                        self.schedule_end_removal(i, entity, "banish");
                    }
                }
                for side in [i, 1 - i] {
                    for idx in 0..self.boards[side].len() {
                        let u = &self.boards[side][idx];
                        if u.destroy_at_end[i] {
                            self.schedule_end_removal(side, u.entity_id, "destroy");
                        }
                    }
                }
                if self.played_costs[i] == u8::MAX {
                    self.queue_end_invocation(i);
                }
                self.resolve(None)?;
                if self.winner().is_none() && self.state.players.iter().all(|p| p.health > 0) {
                    let p = &mut self.state.players[i];
                    if p.extra_pp_pending {
                        self.extra_turn = None;
                        p.mana -= 1;
                        p.extra_pp_available = true;
                        p.extra_pp_pending = false;
                    }
                    for &(card, entity) in &self.state.players[i].hand {
                        if self.programs[&card].end_discount
                            || self.programs[&card]
                                .end_health_discount
                                .is_some_and(|threshold| self.state.players[i].health <= threshold)
                        {
                            *self.discounts.entry(entity).or_default() += 1;
#[cfg(feature="four-l")] {self.queue.hand_l(i,card,entity,"turn_ended",self.state.turn);}
                        }
                    }
                    if self.played[i] >= 3 {
                        for &(card, entity) in &self.state.players[i].hand {
                            if self.programs[&card].combo_discount {
                                *self.discounts.entry(entity).or_default() += 1;
#[cfg(feature="four-l")] {self.queue.hand_l(i,card,entity,"turn_ended",self.state.turn);}
                            }
                        }
                    }
                    self.board_event(i, Event::Ended);
                    for idx in self.listener_indices(i, Event::Sequence) {
                        let u = &mut self.boards[i][idx];
                        if u.end_count < 3 {
                            u.end_count += 1;
                            let (card, entity) = (u.card_id, u.entity_id);
                            self.queue(i, card, entity, "end_sequence");
                        }
                    }

                    self.resolve(None)?;
                    // End-of-turn expiry removes the temporary attack permission from evolution.
                    for u in &mut self.boards[i] {
                        if u.summoned_this_turn && !u.face {
                            u.face = u.storm;
                            u.ready = u.storm
                                || u.granted_rush
                                || !u.silenced
                                    && self.programs[&u.card_id].keywords.contains("突进");
                        }
                    }
                }
                self.check_lethal();
                if self.winner().is_some() {
                    return Ok(());
                }
                self.board_event(1 - i, Event::OpponentEnd);
                self.resolve(None)?;
                self.check_lethal();
                if self.winner().is_some() {
                    return Ok(());
                }
                self.state.advance_turn(i);
                #[cfg(feature="four-l")]
                self.queue.log_l(1,1-i,0,0,0,self.state.turn);
                self.evolved[1 - i] = false;
                self.sup[1 - i] = false;
                self.leader_protected[1 - i] = false;
                #[cfg(feature="four-l")]
                self.queue.grants_l[1-i].retain(|grant|!grant.3);
                self.opponent_surcharges[i].clear();
                self.turn_discounts.clear();
                self.played = [0; 2];
                self.attacks = [0; 2];
                self.fallen_shikigami = [(0, 0); 2];
                self.hit_face_last_turn[i] = std::mem::take(&mut self.hit_face[i]);
                for u in self.boards.iter_mut().flatten() {
                    if u.temporary_limit > 0 {
                        u.temporary_limit = 0;
                        u.used = u.attacks_made
                            >= (if u.silenced {
                                1
                            } else {
                                self.programs[&u.card_id].attack_limit
                            })
                            .max(u.granted_limit);
                    }
                    u.cannot_attack[i] = false;
                    if u.ambush_until == Some(i) {
                        u.ambush = false;
                        u.ambush_until = None;
                    }
                    u.modify_attack(
                        -self
                            .temporary_attack
                            .get(&u.entity_id)
                            .copied()
                            .unwrap_or(0),
                    );
                }
                self.temporary_attack.clear();
#[cfg(feature="four-l")]
self.queue.expire_l(i);
                for u in &mut self.boards[1 - i] {
                    if let Some(timer) = &mut u.countdown {
                        *timer = timer.saturating_sub(1);
                    }
                }
                self.collect();
                let deferred = self.queue.defer_deaths();
                self.emblem_timing(1 - i, "turn_start")?;
                if self.winner().is_some() {
                    return Ok(());
                }
                self.board_event(1 - i, Event::Start);
                self.invoke_start(1 - i);
                self.queue.resume_deaths(deferred);
                self.resolve(None)?;
                if self.winner().is_none() && self.state.players.iter().all(|p| p.health > 0) {
                    self.draw_for(1 - i);
                }
            }
            Action::ActivateAmulet(id) => {
                let card = self.boards[i]
                    .iter()
                    .find(|u| u.entity_id == id)
                    .unwrap()
                    .card_id;
                if let Some(op) = self.programs[&card].triggers["activate"]
                    .iter()
                    .find(|op| op.is_selected())
                {
                    let ids = self.candidates(i, id, op);
                    if !ids.is_empty() {
                        self.queue.activation = Some(id);
                        self.queue.required = 1;
                        self.queue.options = ids;
                        self.state.phase = Phase::AwaitingChoice;
                        return Ok(());
                    }
                }
                self.pay_activation(i, id, false);
            }
            Action::PlayCard(index) | Action::PlayMode(index) => {
                let (id, entity) = self.state.players[i].hand.remove(index);
                self.played[i] += 1;
                #[cfg(feature="four-l")]
                {self.queue.log_l(45,i,id,entity,1,self.state.turn);self.queue.tag_l("cause","play");}
                let base = self.repo.get(id).unwrap().cost;
                if (1..=8).contains(&base) {
                    self.played_costs[i] |= 1 << (base - 1);
                }
                self.play(
                    i,
                    self.repo.get(id).unwrap(),
                    entity,
                    matches!(a, Action::PlayMode(_)),
                );
            }
            Action::Evolve(id) | Action::SuperEvolve(id) => {
                let sup = matches!(a, Action::SuperEvolve(_));
                let p = &mut self.state.players[i];
                if sup {
                    p.super_evolution_points -= 1
                } else {
                    p.evolution_points -= 1
                }
                self.evolved[i] = true;
                self.sup[i] = sup;
                let card = self.evolve_stats(i, id, sup);
                self.queue(i, card, id, "self_evolved");
                self.queue(i, card, id, "evolve");
                self.schedule_evolution_listeners(i);
                if sup {
                    self.queue(i, card, id, "self_super_evolved");
                    self.queue(i, card, id, "super_evolve");
                    self.on_super_evolution(i, id, card);
                }
            }
            Action::Attack(id, target) => {
                let u = self.boards[i]
                    .iter_mut()
                    .find(|u| u.entity_id == id)
                    .unwrap();
                self.attacks[i] += 1;
                let card = u.card_id;
                self.queue.combat = target.map(|tid| (id, tid));
                let storm_face = u.storm && target.is_none();
                let super_attack = u.super_evolved && target.is_some();
                self.queue(i, card, id, "attack");
                self.emblem_event(i, card, id, "attack_declared");
                self.emblem_event(i, card, id, "attack_declared_once");
                if super_attack {
                    for item in self.emblems[i].clone() {
                        self.queue_bound(
                            i,
                            item.source,
                            id,
                            &format!("emblem:{}:super_attack_unit", item.emblem_id),id,item.entity_id);
                    }
                }
                if storm_face {
                    for item in self.emblems[1 - i].clone() {
                        self.queue_bound(
                            i,
                            item.source,
                            id,
                            &format!("emblem:{}:storm_face", item.emblem_id),id,item.entity_id);
                    }
                }
                self.resolve(None)?;
                if let Some(tid) = target
                    && let Some(other) = self.boards[1 - i]
                        .iter()
                        .find(|u| u.entity_id == tid)
                        .map(|u| u.card_id)
                {
                    self.queue.combat = Some((id, tid));
                    self.queue(i, card, id, "clash");
                    self.queue(1 - i, other, tid, "clash");
                    self.resolve(None)?;
                }
                self.queue.combat = None;
                if self.state.players.iter().all(|p| p.health > 0)
                    && self.boards[i].iter().any(|u| u.entity_id == id)
                {
                    self.attack(i, id, target);
                }
            }
        }
        self.resolve(choice)?;
        self.check_lethal();
        Ok(())
    }
    fn check_lethal(&mut self) {
        // The active player loses simultaneous lethal, regardless of the effect's owner.
        let active = self.active();
        for j in [active, 1 - active] {
            if self.state.players[j].health <= 0 {
                self.state.players[j].health = 0;
                self.state.finish(1 - j);
                break;
            }
        }
    }
    fn pay_activation(&mut self, i: usize, id: u64, targeted: bool) {
        let u = self.boards[i]
            .iter_mut()
            .find(|u| u.entity_id == id)
            .unwrap();
        let card = u.card_id;
        let cost = self.programs[&card].activation_cost.unwrap();
        let p = &mut self.state.players[i];
        if p.extra_pp_pending && cost == p.mana {
            p.extra_pp_pending = false;
            p.extra_pp_uses += 1;
        }
        p.mana -= cost;
        u.activated_turn = Some(self.state.turn);
        let evidence = self.repo.get(card).unwrap().tribe_id == 21;
        if !targeted {
            self.announce_act(i, evidence);
        }
        self.queue(i, card, id, "activate");
        if targeted {
            self.defer_act(i, evidence);
        }
    }

    fn hand_stats(&self, c: &Card, entity: u64) -> (Option<i64>, Option<i64>) {
        let (a, h) = self.hand_buffs.get(&entity).copied().unwrap_or_default();
        (
            c.attack.map(|v| (v + a).max(0)),
            c.life.map(|v| (v + h).max(1)),
        )
    }
    fn evolve_stats(&mut self, i: usize, id: u64, sup: bool) -> i64 {
        self.evolutions[i] += 1;
        let u = self.boards[i]
            .iter_mut()
            .find(|u| u.entity_id == id)
            .unwrap();
        u.evolved = true;
        u.super_evolved = sup;
        u.modify_attack(if sup { 3 } else { 2 });
        u.health += if sup { 3 } else { 2 };
        if !u.used {
            u.face = u.ready
                && u.face
                && (u.silenced || !self.programs[&u.card_id].no_attack)
                && !u.permanent_lock
                && !u.cannot_attack.contains(&true);
            u.ready = true;
        }
        let card = u.card_id;
        self.stats_increased(i, card, id);
        card
    }
    fn attack(&mut self, i: usize, id: u64, target: Option<u64>) {
        let mut healed = false;
        let [a, b] = &mut self.boards;
        let (mine, theirs) = if i == 0 { (a, b) } else { (b, a) };
        let u = mine.iter_mut().find(|u| u.entity_id == id).unwrap();

        u.attacks_made += 1;
        u.used = u.attacks_made
            >= (if u.silenced {
                1
            } else {
                self.programs[&u.card_id].attack_limit
            })
            .max(u.granted_limit)
            .max(u.temporary_limit);
        u.ambush = false;
        let Some(tid) = target else {
            self.hit_face[i] = true;
            let actual = Self::leader_hit(
                &mut self.state.players[1 - i].health,
                &mut self.leader_barriers[1 - i],
                self.leader_protected[1 - i],
                self.leader_vulnerability[1 - i],
                u.attack,
            );
            #[cfg(feature = "four-l")]
            { self.queue.log_l(14,1-i,0,0,actual as i64,self.state.turn); }
            if u.drain {
                let old = self.state.players[i].health;
                self.state.players[i].health =
                    (self.state.players[i].health + actual).min(self.state.players[i].max_health);
                if self.state.players[i].health > old {
                    self.heal_listeners(i);
                }
            }
            return;
        };
        let Some(t) = theirs.iter_mut().find(|t| t.entity_id == tid) else {
            // Clash destroyed the defender before the normal exchange.
            if u.super_evolved {
                Self::leader_hit(
                    &mut self.state.players[1 - i].health,
                    &mut self.leader_barriers[1 - i],
                    self.leader_protected[1 - i],
                    self.leader_vulnerability[1 - i],
                    1,
                );
            }
            return;
        };
        let cnt = u.hit(
            t.attack,
            t.bane
                && (u.silenced || !self.programs[&u.card_id].destroy_immune)
                && !self.granted_immunity.contains(&u.entity_id),
            u.super_evolved,
        );
        let hit = t.hit(
            u.attack,
            u.bane
                && (t.silenced || !self.programs[&t.card_id].destroy_immune)
                && !self.granted_immunity.contains(&t.entity_id),
            false,
        );
        #[cfg(feature = "four-l")]
        { self.queue.log_l(14,1-i,t.card_id,t.entity_id,hit,self.state.turn);self.queue.log_l(14,i,u.card_id,u.entity_id,cnt,self.state.turn); }
        if u.drain {
            let old = self.state.players[i].health;
            self.state.players[i].health =
                (self.state.players[i].health + hit as i32).min(self.state.players[i].max_health);
            healed = self.state.players[i].health > old;
        }
        if t.drain {
            self.state.players[1 - i].health = (self.state.players[1 - i].health + cnt as i32)
                .min(self.state.players[1 - i].max_health)
        }
        if t.health <= 0 && u.super_evolved {
            Self::leader_hit(
                &mut self.state.players[1 - i].health,
                &mut self.leader_barriers[1 - i],
                self.leader_protected[1 - i],
                self.leader_vulnerability[1 - i],
                1,
            );
        }
        if healed {
            self.heal_listeners(i);
        }
        self.collect();
    }
}

#[derive(Deserialize)]
pub struct Request {
    seed: u64,
    classes: [i64; 2],
    decks: [Vec<i64>; 2],
    #[serde(default)]
    mulligan: bool,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    autoplay: bool,
    #[serde(default)]
    structured: bool,
    advice: Option<Value>,
    prior: Option<Value>,
}
pub fn replay(repo: &Repository, req: Request) -> Result<Value, String> {
    replay_rows(repo, req, None)
}

/// The optional trace is kept outside the frozen JSON and never enters game state.
pub fn replay_rows(repo: &Repository, req: Request, mut rows: Option<&mut Vec<u8>>) -> Result<Value, String> {
    let vocab = rows.as_ref().map(|_| rl::vocabulary(repo)).transpose()?;
    let mut tile = rl::ObservationTile::default();
    let rules = if req.structured {
        crate::rulebook::RuleBook::load(std::path::Path::new("data/rules"))
            .map_err(|e| e.to_string())?
    } else {
        Default::default()
    };
    let mut game =
        Battle::with_rules(repo, req.seed, req.classes, req.decks, req.mulligan, &rules)?;
    if req.structured {
        game.queue.trace = Some(vec![]);
    }
    let mut policy = Random::new(req.seed);
    let mut actions = Vec::new();
    let mut inputs = req.actions.into_iter();
    let mut frames = vec![];
    loop {
        let legal = game.legal();
        let action = inputs.next().or_else(|| {
            if req.autoplay {
                policy.choice(&legal).copied()
            } else {
                None
            }
        });
        let mut frame = json!({"state":game,"legal":legal,"action":action,"mask":game.mask(),"obs":game.observation(game.active())?});
        if let (Some(out), Some(vocab)) = (rows.as_mut(), vocab.as_ref()) {
            let obs = tile.active_rows([Some(&game), None, None, None]);
            game.write_swb2(out, &obs[0], vocab, game.winner().map_or(0, |w| 1 + w as u8), &mut actions)?;
        }
        if let Some(view) = &req.advice
            && game.state.phase == Phase::Main
        {
            frame["advice"] = game.recommend(view, req.prior.as_ref().unwrap_or(&json!({})))?;
        }
        if let Some(a) = action {
            if !legal.contains(&a) {
                return Err(format!("illegal command {a:?}"));
            }
            let id = game.slot(a);
            frame["id"] = json!(id);
            frame["reward"] = json!(game.step(id)?);
            if let Some(trace) = &mut game.queue.trace {
                frame["triggers"] = json!(std::mem::take(trace));
            }
        }
        frames.push(frame);
        if action.is_none() {
            break;
        }
    }
    Ok(Value::Array(frames))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_seat_keeps_seeded_hands_and_validates_input() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let ids = repo.training_pool(Some(2), None).iter().cycle().take(40)
            .map(|c| c.card_id).collect::<Vec<_>>();
        let rules = crate::rulebook::RuleBook::default();
        let create = |seat| Battle::with_first(&repo, 17, [2, 2],
            [ids.clone(), ids.clone()], true, &rules, seat);
        let a = create(0).unwrap();
        let b = create(1).unwrap();
        assert_eq!(a.state.first_player, 0);
        assert_eq!(b.state.first_player, 1);
        for i in 0..2 {
            assert_eq!(a.state.players[i].hand, b.state.players[i].hand);
            assert_eq!(a.state.players[i].deck, b.state.players[i].deck);
        }
        assert!(create(2).is_err());
    }
    fn fixture(r: &Repository) -> Battle<'_> {
        let pool = r.training_pool(Some(2), None);
        let ids = pool
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect::<Vec<_>>();
        Battle::new(r, 17, [2, 2], [ids.clone(), ids], false).unwrap()
    }
    #[test]
    fn tiled_observations_preserve_values_and_clear_finished_lanes() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let a = fixture(&repo);
        let mut b = a.clone();
        b.step(0).unwrap();
        let mut tile = rl::ObservationTile::default();
        for games in [
            [Some(&a), Some(&b), Some(&b), Some(&a)],
            [None, Some(&a), None, None],
            [None; 4],
        ] {
            let rows = tile.active_rows(games);
            for (g, row) in games.into_iter().zip(rows) {
                let expected = g
                    .map(|g| g.observation(g.active()).unwrap())
                    .unwrap_or_default();
                assert_eq!(row.len(), expected.len());
                for (x, y) in row.iter().zip(expected) {
                    assert_eq!(x.to_bits(), y.to_bits())
                }
            }
        }
    }
    #[test]
    fn attack_masks_preserve_hidden_wards_and_board_order() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = fixture(&r);
        let i = g.active();
        let id = g.state.players[i].hand[0].0;
        g.boards[i] = vec![Unit {
            card_id: id,
            entity_id: 90,
            ready: true,
            face: true,
            ..Default::default()
        }];
        g.boards[1 - i] = (0..5)
            .map(|n| Unit {
                card_id: id,
                entity_id: 100 + n,
                ward: n == 1 || n == 3,
                ambush: n == 1,
                amulet: n == 2,
                ..Default::default()
            })
            .collect();
        let attacks = |g: &Battle<'_>| {
            g.legal()
                .into_iter()
                .filter_map(|a| {
                    if let Action::Attack(_, t) = a {
                        Some(t)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(attacks(&g), vec![Some(103)]);
        g.boards[1 - i][3].intimidate = true;
        assert_eq!(attacks(&g), vec![None, Some(100), Some(104)]);
        g.boards[i][0].face = false;
        assert_eq!(attacks(&g), vec![Some(100), Some(104)]);
    }
    #[test]
    fn hidden_information_and_illegal_actions() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = fixture(&r);
        let me = g.active();
        let obs = g.observation(me).unwrap();
        let advice = g.recommend(&json!({"hand":{}}), &json!({})).unwrap();
        let before = json!(g);
        assert!(g.step(rl::ACTION_SIZE).is_err());
        assert!(g.step(45).is_err());
        assert!(g.apply(1 - me, Action::EndTurn).is_err());
        assert_eq!(before, json!(g));
        g.state.players[me].deck.reverse();
        let opp = &mut g.state.players[1 - me];
        std::mem::swap(&mut opp.hand[0].0, &mut opp.deck[0]);
        opp.deck.reverse();
        assert_ne!(before, json!(g));
        assert_eq!(obs, g.observation(me).unwrap());
        assert_eq!(
            advice,
            g.recommend(&json!({"hand":{}}), &json!({})).unwrap()
        );
    }
    #[test]
    fn terminal_damage_and_empty_deck() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = fixture(&r);
        let i = g.active();
        g.state.players[1 - i].health = 1;
        g.boards[i].push(Unit {
            listener_flags: g.programs[&g.state.players[i].hand[0].0].listener_flags,
            attack_deficit: 0,
            card_id: g.state.players[i].hand[0].0,
            entity_id: 99,
            attack: 3,
            health: 1,
            wounds: 0,
            evolved: false,
            super_evolved: false,
            ready: true,
            storm: false,
            face: true,
            used: false,
            end_count: 0,
            temporary_limit: 0,
            attacks_made: 0,
            granted_limit: 0,
            amulet: false,
            earth_sigil_count: 0,
            evidence_count: 0,
            destroyed: false,
            countdown: None,
            activated_turn: None,
            summoned_this_turn: false,
            damage_replace: None,
            ward: false,
            bane: false,
            drain: false,
            ambush: false,
            intimidate: false,
            aura: false,
            barrier: false,
            extra_barriers: 0,
            granted_rush: false,
            permanent_lock: false,
            survived_hit: false,
            silenced: false,
            end_curses: 0,
            banish_at_end: false,
            ambush_until: None,
            destroy_at_end: [false; 2],
            cannot_attack: [false; 2],
        });
        assert_eq!(g.step(10).unwrap(), 1.);
        assert_eq!(g.state.players[1 - i].health, 0);
        assert!(g.legal().is_empty());
        assert!(g.step(0).is_err());
        let mut g = fixture(&r);
        for _ in 0..72 {
            g.step(0).unwrap();
        }
        assert!(g.winner().is_some());
        assert_eq!(g.state.players[i].hand.len(), 9);
        assert_eq!(g.state.players[i].graveyard.len(), 31);
    }
}

#[cfg(test)]
mod snapshots {
    use super::*;
    use rl::{Environment, Policy};
    #[test]
    fn checkpoint_includes_random_stream() {
        let r = Repository::open("../data/cards.sqlite3").unwrap();
        let pool = r.training_pool(Some(2), None);
        let ids = pool
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect::<Vec<_>>();
        let g = Battle::new(&r, 17, [2, 2], [ids.clone(), ids], true).unwrap();
        let mut env = Environment::new(g, None, Some(2)).unwrap();
        let saved = env.snapshot();
        let mut random = Random::new(0);
        let mut branch = env.clone();
        assert!(std::ptr::eq(env.game(), branch.game()));
        let initial = json!(env.game());
        let mut sibling = env.clone();
        sibling
            .step(
                sibling
                    .game()
                    .baseline(&mut random, Policy::Curve, 3)
                    .unwrap(),
            )
            .unwrap();
        assert!(!std::ptr::eq(sibling.game(), branch.game()));
        assert_eq!(initial, json!(branch.game()));
        assert_eq!(initial, json!(env.game()));
        sibling.restore(&saved);
        assert!(std::ptr::eq(sibling.game(), env.game()));
        for run in [&mut env, &mut branch] {
            for _ in 0..2 {
                let id = run.game().baseline(&mut random, Policy::Curve, 3).unwrap();
                run.step(id).unwrap();
            }
            assert!(run.truncated());
            assert!(run.step(0).is_err());
        }
        let expected = json!(branch.game());
        assert_eq!(expected, json!(env.game()));
        env.restore(&saved);
        assert!(!env.truncated());
        assert_eq!(env.steps(), 0);
        assert_eq!(env.version(), 3);
        for _ in 0..2 {
            let id = env.game().baseline(&mut random, Policy::Curve, 3).unwrap();
            env.step(id).unwrap();
        }
        assert_eq!(expected, json!(env.game()));
    }
}

#[cfg(feature="four-l")]
include!("../../four_l/solo_features.rs");
#[cfg(feature="four-l")]
include!("../../four_l/extended.rs");

#[cfg(feature = "four-l")]
mod local_table;
