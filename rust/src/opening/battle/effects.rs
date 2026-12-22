//! A bounded FIFO of operations. A selected operation is resumed by entity ID.
use super::*;
use crate::rulebook::compiler::{Condition, Op};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub(super) enum Job {
    ResolvePlay(usize, i64, u64, String, u32),
    OnceEmblem(usize, i64, u64, u64, String),
    SuperHand(usize, i64, u64, bool, i64),
    DrawCrest(usize, i64, u64, String),
    CopyBanished(usize, i64),
    ConsumeCrest(usize, u64),
    EndInvocation(usize),
    ActCrest(usize),
    AnnounceAct(usize, bool),
    Trigger(i64, String),
    Discount(usize, u64, i64),
    MatchCountdown(usize, u64, u64, i64),
    PlayDiscount(usize, u64),
    SpellListener(usize, i64, u64),
    SpellCountdown(usize, u64, u8),
    Effect {
        owner: usize,
        source: u64,
        op: Box<Op>,
    },
    LastWords,
    EndLastWords,
    Grave(usize, i64, u64),
}
#[derive(Default, Clone)]
pub(super) struct Queue {
    summon_turn: std::collections::BTreeMap<u64, u32>,
    amulet_cycles: std::collections::BTreeMap<u64, u8>,
    emblem_activations: std::collections::BTreeMap<u64, usize>,
    emblem_turn: std::collections::BTreeMap<(u64, String), u32>,
    spell_turn: std::collections::BTreeMap<u64, u32>,
    pub(super) combat: Option<(u64, u64)>,
    jobs: VecDeque<Job>,
    pub activation: Option<u64>,
    pub options: Vec<u64>,
    pub selected: Vec<u64>,
    pub required: usize,
    source_boosts: std::collections::BTreeMap<u64, i64>,
    dead_evolved: std::collections::BTreeSet<u64>,
    dead_amulets: std::collections::BTreeSet<u64>,
    costs: std::collections::BTreeMap<u64, i64>,
    pending_spell: Option<usize>,
    own_amulet_targets: std::collections::BTreeSet<String>,
    bindings: std::collections::BTreeMap<String, Vec<(u64, i64)>>,
    in_last_words: bool,
    start_deaths: Option<VecDeque<Job>>,
    steps: usize,
    pub trace: Option<Vec<String>>,
}

impl Queue {
    pub(super) fn defer_deaths(&mut self) -> Self {
        self.start_deaths = Some(VecDeque::new());
        Self {
            jobs: std::mem::take(&mut self.jobs),
            dead_amulets: std::mem::take(&mut self.dead_amulets),
            ..Default::default()
        }
    }
    pub(super) fn resume_deaths(&mut self, deferred: Self) {
        self.jobs.extend(deferred.jobs);
        if let Some(pending) = self.start_deaths.take() {
            self.jobs.extend(pending);
        }
        self.dead_amulets.extend(deferred.dead_amulets);
    }
}
impl Battle<'_> {
    pub(super) fn suppress_fanfare(&self, i: usize, id: i64) -> bool {
        self.repo.get(id).unwrap().card_type == "随从"
            && self.emblems[i]
                .iter()
                .any(|a| a.emblem_id == "milteo_luzen_truth")
    }
    pub(super) fn emblem_event(&mut self, i: usize, card: i64, entity: u64, event: &str) {
        if self.emblems[i].is_empty() {
            return;
        }
        let def = self.repo.get(card).unwrap();
        for item in self.emblems[i].clone() {
            let key = format!("emblem:{}:{event}", item.emblem_id);
            if let Some((filter, own_turn, once)) = self.programs[&item.source].events.get(&key)
                && (!own_turn || self.active() == i)
                && filter.matches(def)
            {
                if *once {
                    if self.queue.emblem_turn.get(&(item.entity_id, key.clone()))
                        == Some(&self.state.turn)
                    {
                        continue;
                    }
                    if let Some(Job::OnceEmblem(_,_,target,_,_))=self.queue.jobs.iter_mut().find(|j|matches!(j,Job::OnceEmblem(_,_,_,id,k) if *id==item.entity_id && k==&key)){
*target=entity;
}else{self.queue.jobs.push_back(Job::OnceEmblem(i,item.source,entity,item.entity_id,key));}
                } else {
                    self.queue(i, item.source, entity, &key);
                }
            }
        }
    }
    pub(super) fn emblem_timing(&mut self, i: usize, timing: &str) -> Result<(), String> {
        if timing == "turn_start" {
            let mut expired = vec![];
            for emblem in &mut self.emblems[i] {
                if let Some(n) = &mut emblem.countdown {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        expired.push(emblem.clone());
                    }
                }
            }
            for item in &expired {
                self.queue(
                    i,
                    item.source,
                    item.entity_id,
                    &format!("emblem:{}:turn_start", item.emblem_id),
                );
            }
            self.resolve(None)?;
            self.check_lethal(i);
            if self.winner().is_some() {
                return Ok(());
            }
            self.emblems[i].retain(|a| a.countdown != Some(0));
            for item in expired {
                self.queue(
                    i,
                    item.source,
                    item.entity_id,
                    &format!("emblem:{}:expire", item.emblem_id),
                );
                self.resolve(None)?;
                self.check_lethal(i);
                if self.winner().is_some() {
                    return Ok(());
                }
            }
            // Units entering during expiry are already present when attack permissions refresh.
            for u in self.boards[i].iter_mut().filter(|u| !u.amulet) {
                u.ready = true;
                u.face = true;
                u.summoned_this_turn = false;
                u.attacks_made = 0;
                u.used = false;
            }
        }
        for item in self.emblems[i].clone() {
            let key = format!("emblem:{}:{timing}", item.emblem_id);
            if timing == "turn_end" && self.programs[&item.source].triggers.contains_key(&key) {
                *self
                    .queue
                    .emblem_activations
                    .entry(item.entity_id)
                    .or_default() += 1;
            }
            self.queue(i, item.source, item.entity_id, &key);
        }
        self.resolve(None)?;
        self.check_lethal(i);
        Ok(())
    }
    pub(super) fn treasure_event(&mut self, i: usize, kind: Event) {
        self.board_event(i, kind);
        let event = kind.name();
        for crest in self.emblems[i].clone() {
            self.queue(
                i,
                crest.source,
                crest.entity_id,
                &format!("emblem:{}:{event}", crest.emblem_id),
            );
        }
    }
    pub(super) fn fusion_crests(&mut self, i: usize) {
        if self.active() != i {
            return;
        }
        for item in self.emblems[i].clone() {
            self.queue(
                i,
                item.source,
                item.entity_id,
                &format!("emblem:{}:card_fused", item.emblem_id),
            );
        }
    }
    fn owner_emblem_event(&mut self, i: usize, event: &str) {
        if self.active() != i {
            return;
        }
        for item in self.emblems[i].clone() {
            let key = format!("emblem:{}:{event}", item.emblem_id);
            let program = &self.programs[&item.source];
            if program.triggers.contains_key(&key) {
                if self
                    .queue
                    .emblem_turn
                    .insert((item.entity_id, key.clone()), self.state.turn)
                    != Some(self.state.turn)
                {
                    self.queue(i, item.source, item.entity_id, &key);
                }
            } else if program.triggers.contains_key(&format!("{key}:1")) {
                let count = self
                    .queue
                    .emblem_activations
                    .entry(item.entity_id)
                    .or_default();
                *count += 1;
                let n = *count;
                self.queue(i, item.source, item.entity_id, &format!("{key}:{n}"));
                if n == 3 {
                    self.queue
                        .jobs
                        .push_back(Job::ConsumeCrest(i, item.entity_id));
                }
            }
        }
    }
    pub(super) fn heal_listeners(&mut self, i: usize) {
        if self.active() != i {
            return;
        }
        self.board_event(i, Event::Heal);
        self.owner_emblem_event(i, "leader_healed");
    }
    fn spell_listeners(&mut self, i: usize) {
        for idx in self.listener_indices(i, Event::Spell) {
            let u = &self.boards[i][idx];
            let p = &self.programs[&u.card_id];
            if p.spell_evolved && !u.evolved {
                continue;
            }
            let turn = self.state.turn;
            if p.spell_once && self.queue.spell_turn.insert(u.entity_id, turn) == Some(turn) {
                continue;
            }
            self.queue
                .jobs
                .push_back(Job::SpellListener(i, u.card_id, u.entity_id));
        }
    }
    pub(super) fn defer_act(&mut self, i: usize, evidence: bool) {
        self.queue.jobs.push_back(Job::AnnounceAct(i, evidence));
    }
    pub(super) fn announce_act(&mut self, i: usize, evidence: bool) {
        self.amulet_acted_turn[i] = Some(self.state.turn);
        if evidence {
            self.evidence_acted_turn[i] = Some(self.state.turn);
            for &(id, entity) in &self.state.players[i].hand {
                if self.programs[&id].evidence_swap {
                    let c = self.repo.get(id).unwrap();
                    let (a, h) = self.hand_stats(c, entity);
                    self.hand_buffs.insert(
                        entity,
                        (
                            h.unwrap() + 1 - c.attack.unwrap(),
                            a.unwrap().max(1) - c.life.unwrap(),
                        ),
                    );
                }
            }
        }
        for &(card, entity) in &self.state.players[i].hand {
            if self.programs[&card].act_discount {
                *self.discounts.entry(entity).or_default() += 1;
            }
        }
        self.board_event(i, Event::Act);
        self.queue.jobs.push_back(Job::ActCrest(i));
    }
    fn faith_event(&mut self, i: usize, name: &str) {
        let Some(f) = self.faiths[i].get_mut(name) else {
            return;
        };
        f.1 += 1;
        for _ in 0..f.2 {
            let raw = if name == "ancient_heavenspear" {
                serde_json::json!({"kind":"damage_leader","target":"enemy_leader","amount":1})
            } else {
                serde_json::json!({"kind":"buff_unit","target":"all_own_units","amount":1,"secondary_amount":1})
            };
            self.queue.jobs.push_back(Job::Effect {
                owner: i,
                source: f.0,
                op: Box::new(Op::parse(&raw).unwrap()),
            });
        }
    }
    pub(super) fn on_super_evolution(&mut self, i: usize, entity: u64, card: i64) {
        use crate::rulebook::compiler::SuperListener as S;
        for owner in [i, 1 - i] {
            for &(id, hand) in &self.state.players[owner].hand {
                if self
                    .programs
                    .get(&id)
                    .is_some_and(|p| p.super_listener.is_some())
                {
                    self.queue.jobs.push_back(Job::SuperHand(
                        owner,
                        id,
                        hand,
                        owner == i,
                        self.repo.get(card).unwrap().cost,
                    ));
                }
            }
        }
        let mut bonus = 0;
        for u in &mut self.boards[i] {
            if u.entity_id != entity
                && self
                    .programs
                    .get(&u.card_id)
                    .is_some_and(|p| matches!(p.super_listener, Some(S::BuffPair)))
            {
                u.modify_attack(2);
                bonus += 2;
            }
        }
        if let Some(u) = self.boards[i].iter_mut().find(|u| u.entity_id == entity) {
            u.modify_attack(bonus);
        }
    }
    fn super_hand(&mut self, owner: usize, id: i64, hand: u64, own: bool, cost: i64) {
        use crate::rulebook::compiler::SuperListener as S;
        if !self.state.players[owner].hand.contains(&(id, hand)) {
            return;
        }
        let Some(listener) = self
            .programs
            .get(&id)
            .and_then(|p| p.super_listener.as_ref())
        else {
            return;
        };
        match listener {
            S::OpponentKeyword(key) if !own => {
                let keys = self.hand_keywords.entry(hand).or_default();
                if !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
            S::Discount(n) if own => *self.discounts.entry(hand).or_default() += n,
            S::Set(n) if own => {
                self.discounts
                    .insert(hand, self.repo.get(id).unwrap().cost - n);
            }
            S::FreeOnThree if own && self.active() == owner && cost == 3 => {
                self.turn_discounts
                    .insert(hand, self.repo.get(id).unwrap().cost);
            }
            _ => {}
        }
    }
    pub(super) fn schedule_evolution_listeners(&mut self, i: usize) {
        self.faith_event(i, "ancient_heavenspear");
        self.board_event(i, Event::Evolve);
        self.advance_burst(i);
        for (card, entity) in &self.state.players[i].hand {
            if let Some(&n) = self.reductions.get(card) {
                self.queue.jobs.push_back(Job::Discount(i, *entity, n));
            }
        }
    }
    pub(super) fn queue(&mut self, i: usize, id: i64, entity: u64, trigger: &str) {
        self.queue_event(i, id, entity, trigger, entity);
    }
    fn queue_event(&mut self, i: usize, id: i64, entity: u64, trigger: &str, event_source: u64) {
        if let Some(ops) = self.programs[&id].triggers.get(trigger) {
            if self.boards[i]
                .iter()
                .any(|u| u.entity_id == entity && u.silenced && u.card_id == id)
            {
                return;
            }
            if self.queue.trace.is_some() || ops.iter().any(|op| op.target_key.is_some()) {
                self.queue.jobs.push_back(Job::Trigger(id, trigger.into()));
            }
            self.queue
                .jobs
                .extend(ops.iter().cloned().map(|op| Job::Effect {
                    owner: i,
                    source: if op.use_event_source {
                        event_source
                    } else {
                        entity
                    },
                    op: Box::new(op),
                }));
        }
    }
    fn condition(&self, i: usize, source: u64, c: &Condition) -> bool {
        match c {
            Condition::ControllerHandTopBaseCostSumGreaterThanOpponent { value } => {
                let total = |p: usize| {
                    let mut costs = self.state.players[p]
                        .hand
                        .iter()
                        .map(|(id, _)| self.repo.get(*id).unwrap().cost)
                        .collect::<Vec<_>>();
                    costs.sort_unstable_by(|a, b| b.cmp(a));
                    costs.into_iter().take(*value).sum::<i64>()
                };
                total(i) > total(1 - i)
            }
            Condition::ControllerBoardHas {
                keyword_filter,
                card_id_filter,
                card_type_filter,
                cost_min,
                cost_max,
                value,
                evolved_filter,
                super_evolved_filter,
            } => {
                self.boards[i]
                    .iter()
                    .filter(|u| {
                        let c = self.repo.get(u.card_id).unwrap();
                        (keyword_filter.is_none() || self.has_last_words(u))
                            && card_id_filter.is_none_or(|id| u.card_id == id)
                            && card_type_filter.as_ref().is_none_or(|t| {
                                if u.amulet {
                                    t == "护符"
                                } else {
                                    t == &c.card_type
                                }
                            })
                            && cost_min.is_none_or(|n| c.cost >= n)
                            && cost_max.is_none_or(|n| c.cost <= n)
                            && evolved_filter.is_none_or(|b| u.evolved == b)
                            && super_evolved_filter.is_none_or(|b| u.super_evolved == b)
                    })
                    .count()
                    >= value.unwrap_or(1).max(1)
            }
            Condition::ControllerEnteredFollowerDistinctCountAtLeast { value, .. } => {
                self.artifacts[i].len() >= *value
            }
            Condition::ControllerEnteredFollowerCountAtLeast { value, filter } => {
                self.entered[i].get(&filter.card_id).copied().unwrap_or(0) >= *value
            }
            Condition::ControllerHealthAtMost { value } => self.state.players[i].health <= *value,
            Condition::ControllerHealthAtLeast { value } => self.state.players[i].health >= *value,
            Condition::ControllerHealthGreaterThanOpponent => {
                self.state.players[i].health > self.state.players[1 - i].health
            }
            Condition::OpponentHealthAtMost { value } => self.state.players[1 - i].health <= *value,
            Condition::OpponentHealthAtLeast { value } => {
                self.state.players[1 - i].health >= *value
            }
            Condition::ControllerBoardCountAtLeast { value } => self.boards[i].len() >= *value,
            Condition::OpponentBoardCountAtLeast { value } => self.boards[1 - i].len() >= *value,
            Condition::ControllerHandSameCurrentCostCountAtLeast { value } => {
                let mut counts = std::collections::BTreeMap::new();
                self.state.players[i].hand.iter().any(|&(id, entity)| {
                    let n = counts.entry(self.cost(id, entity)).or_insert(0usize);
                    *n += 1;
                    *n >= *value
                })
            }
            Condition::ControllerHandCountAtLeast { value, filter } => {
                self.state.players[i]
                    .hand
                    .iter()
                    .filter(|h| {
                        filter
                            .as_ref()
                            .is_none_or(|f| f.matches(self.repo.get(h.0).unwrap()))
                    })
                    .count()
                    >= *value
            }
            Condition::SourceHealthAtMost { value } => self.boards[i]
                .iter()
                .any(|u| u.entity_id == source && u.health <= *value),
            Condition::ControllerEvolutionsThisMatchAtLeast { value } => {
                self.evolutions[i] >= *value
            }
            Condition::OpponentEvolutionsThisMatchAtLeast { value } => {
                self.evolutions[1 - i] >= *value
            }
            Condition::SourceAttackBelowHealth => self.boards[i]
                .iter()
                .any(|u| u.entity_id == source && u.attack < u.health),
            Condition::SourceAttackAboveHealth => self.boards[i]
                .iter()
                .any(|u| u.entity_id == source && u.attack > u.health),
            Condition::SourceSpellboostCountAtLeast { value } => {
                self.queue
                    .source_boosts
                    .get(&source)
                    .copied()
                    .unwrap_or_default()
                    >= *value
            }
            Condition::EvidenceActedThisTurn => {
                self.evidence_acted_turn[i] == Some(self.state.turn)
            }
            Condition::AmuletActedThisTurn => self.amulet_acted_turn[i] == Some(self.state.turn),
            Condition::EmblemActivationOdd => self
                .queue
                .emblem_activations
                .get(&source)
                .is_some_and(|count| count % 2 == 1),
            Condition::ListenerActivationCountEquals { value } => self.boards[i]
                .iter()
                .any(|u| u.entity_id == source && u.end_count == *value),
            Condition::AttackTargetExists => self.queue.combat.is_some(),
            Condition::SourceFusionCountAtLeast { value } => {
                self.fused.get(&source).map_or(0, Vec::len) >= *value
            }
            Condition::AvailableManaAtLeast { value } => self.state.players[i].mana >= *value,

            Condition::ControllerEvidenceAtLeast { value } => {
                self.boards[i].iter().map(|u| u.evidence_count).sum::<u32>() >= *value
            }
            Condition::PlayedCostRange { value } => {
                (1..=8).contains(value)
                    && (1..=*value).all(|n| self.played_costs[i] & (1 << (n - 1)) != 0)
            }
            Condition::SourceEvolved => {
                self.queue.dead_evolved.contains(&source)
                    || self.boards[i]
                        .iter()
                        .any(|u| u.entity_id == source && u.evolved)
            }
            Condition::AttackedLeaderLastTurn => self.hit_face_last_turn[i],
            Condition::ControllerSuperEvolutionUnlocked => {
                self.state.players[i].turns_started >= 6 + u8::from(i == self.state.first_player)
            }
            Condition::ControllerMaxManaAtLeast { value } => {
                self.state.players[i].max_mana >= *value
            }
            Condition::OpponentMaxManaAtLeast { value } => {
                self.state.players[1 - i].max_mana >= *value
            }
            Condition::ControllerDeckHasNoDuplicates => {
                let mut seen = std::collections::BTreeSet::new();
                self.state.players[i].deck.iter().all(|id| seen.insert(id))
            }
            Condition::ControllerOverflow => self.state.players[i].max_mana >= 7,
            Condition::OpponentOverflow => self.state.players[1 - i].max_mana >= 7,
            Condition::SourceCardTypeIs { card_type } => {
                let amulet = self.queue.dead_amulets.contains(&source)
                    || self.boards[i]
                        .iter()
                        .any(|u| u.entity_id == source && u.amulet);
                matches!(
                    (card_type.as_str(), amulet),
                    ("护符", true) | ("随从", false)
                )
            }
            Condition::SourceCostEquals { value } => self.queue.costs.get(&source) == Some(value),
            Condition::SourceSuperEvolved => self.boards[i]
                .iter()
                .any(|u| u.entity_id == source && u.super_evolved),
            Condition::ControllerFollowerAttacksThisTurnAtMost { value } => {
                self.attacks[i] <= *value
            }
            Condition::ControllerComboAtLeast { value } => self.played[i] >= *value,
            Condition::ControllerCooperationAtLeast { value } => self.entries[i] >= *value,
            Condition::Not { conditions } => {
                !conditions.iter().all(|k| self.condition(i, source, k))
            }
        }
    }
    fn has_last_words(&self, u: &Unit) -> bool {
        !self.no_last_words.contains(&u.entity_id)
            && (self.programs[&u.card_id]
                .triggers
                .contains_key("last_words")
                || self.granted_words.contains_key(&u.entity_id))
    }
    pub(super) fn candidates(&self, i: usize, source: u64, op: &Op) -> Vec<u64> {
        if op.target == "attack_target" {
            let Some((a, b)) = self.queue.combat else {
                return vec![];
            };
            let id = if a == source { b } else { a };
            return self
                .boards
                .iter()
                .flatten()
                .filter(|u| {
                    u.entity_id == id
                        && op
                            .target_damaged_filter
                            .is_none_or(|flag| flag == (u.wounds > 0))
                })
                .map(|u| u.entity_id)
                .collect();
        }
        if op.target == "all_enemy_hand" {
            return self.state.players[1 - i]
                .hand
                .iter()
                .filter_map(|&(card, entity)| {
                    op.hand_filter
                        .as_ref()
                        .is_none_or(|f| f.matches(self.repo.get(card).unwrap()))
                        .then_some(entity)
                })
                .collect();
        }
        if op.target == "random_enemy_hand" {
            return self.state.players[1 - i].hand.iter().map(|h| h.1).collect();
        }
        if matches!(
            op.target.as_str(),
            "own_hand" | "all_own_hand" | "random_own_hand"
        ) {
            return self.state.players[i]
                .hand
                .iter()
                .filter_map(|&(card, entity)| {
                    (entity != source
                        && op
                            .hand_filter
                            .as_ref()
                            .is_none_or(|f| f.matches(self.repo.get(card).unwrap()))
                        && op.target_card_id_filter.is_none_or(|id| id == card))
                    .then_some(entity)
                })
                .collect();
        }
        let mut out = Vec::new();
        for owner in [i, 1 - i] {
            let enemy = owner != i;
            let want = match op.target.as_str() {
                "self" if op.use_event_source => true,
                "self" | "own_unit" | "all_own_units" | "random_own_unit" | "own_board"
                | "random_own_board" | "all_own_board" | "all_own_amulets" => !enemy,
                "enemy_unit_or_leader"
                | "random_enemy_unit_or_leader"
                | "enemy_unit"
                | "all_enemy_units_and_leader"
                | "all_enemy_units"
                | "random_enemy_unit"
                | "enemy_board"
                | "random_enemy_board"
                | "all_enemy_board"
                | "all_enemy_amulets" => enemy,
                "random_any_unit"
                | "random_any_unit_or_leader"
                | "any_unit"
                | "all_units"
                | "any_board"
                | "all_board" => true,
                _ => false,
            };
            if !want {
                continue;
            }
            for u in &self.boards[owner] {
                let amulet = u.amulet;
                if (op.target.ends_with("_amulets") && !amulet)
                    || (amulet
                        && op.target != "self"
                        && !op.target.ends_with("_board")
                        && !op.target.ends_with("_amulets"))
                {
                    continue;
                }
                let card = self.repo.get(u.card_id).unwrap();
                if (op.last_words_only && !self.has_last_words(u))
                    || (op.target_keyword_filter.is_some() && !u.ward)
                    || op
                        .target_damaged_filter
                        .is_some_and(|flag| flag != (u.wounds > 0))
                    || op
                        .target_super_evolved_filter
                        .is_some_and(|v| v != u.super_evolved)
                    || op
                        .target_attacked_this_turn_filter
                        .is_some_and(|v| v != (u.attacks_made > 0))
                    || op
                        .target_exclude_tribe_name_filter
                        .as_ref()
                        .is_some_and(|v| v == &card.tribe_name)
                    || op
                        .target_class_id_filter
                        .is_some_and(|v| v != card.class_id)
                    || op
                        .target_tribe_id_filter
                        .is_some_and(|id| id != card.tribe_id)
                    || op
                        .target_tribe_name_filter
                        .as_ref()
                        .is_some_and(|name| name != &card.tribe_name)
                    || op
                        .target_evolved_filter
                        .is_some_and(|flag| flag != u.evolved)
                    || op.target_cost_min.is_some_and(|n| card.cost < n)
                    || op.target_cost_max.is_some_and(|n| card.cost > n)
                    || op
                        .target_card_type_filter
                        .as_ref()
                        .is_some_and(|t| t != &card.card_type)
                {
                    continue;
                }
                if (op.target == "self" && u.entity_id != source)
                    || (op.exclude_attack_target
                        && self
                            .queue
                            .combat
                            .is_some_and(|(_, defender)| defender == u.entity_id))
                    || (op.exclude_source && u.entity_id == source)
                    || !op.filters.iter().all(|f| f.matches(u.attack, u.health))
                    || op.target_card_id_filter.is_some_and(|x| x != u.card_id)
                {
                    continue;
                }
                if enemy && op.is_selected() && (u.aura || u.ambush || u.earth_sigil_count > 0) {
                    continue;
                }
                out.push(u.entity_id)
            }
        }
        let forced = matches!(
            op.target.as_str(),
            "enemy_unit"
                | "any_unit"
                | "enemy_unit_or_leader"
                | "any_unit_or_leader"
                | "enemy_board"
                | "any_board"
        ) && self.boards[1 - i]
            .iter()
            .any(|u| !u.silenced && self.programs[&u.card_id].forced_target);
        if forced {
            out.retain(|id| {
                self.boards[1 - i].iter().any(|u| {
                    u.entity_id == *id && !u.silenced && self.programs[&u.card_id].forced_target
                })
            });
        }
        if op.leftmost_one {
            out.truncate(1);
        }
        if op.leftmost_two {
            out.truncate(2);
        }
        if let Some(extreme) = op.candidate_extreme {
            let score = |id: &u64| {
                let u = self
                    .boards
                    .iter()
                    .flatten()
                    .find(|u| u.entity_id == *id)
                    .unwrap();
                extreme.key(u.attack, u.health)
            };
            if let Some(best) = out.iter().map(score).max() {
                out.retain(|id| score(id) == best);
            }
        }
        if op.target == "random_any_unit_or_leader" {
            out.extend([u64::MAX - 1, u64::MAX]);
        }
        if !forced
            && matches!(
                op.target.as_str(),
                "enemy_unit_or_leader" | "random_enemy_unit_or_leader"
            )
        {
            out.push(u64::MAX);
        }
        out
    }
    pub(super) fn playable(
        &self,
        i: usize,
        card: &Card,
        program: &crate::rulebook::compiler::Program,
        entity: u64,
    ) -> bool {
        if program.unplayable {
            return false;
        }
        if card.card_type != "法术" {
            return self.boards[i].len() < 5;
        }
        self.valid_targets(i, entity, &program.triggers["play"])
    }
    pub(super) fn valid_targets(&self, i: usize, entity: u64, ops: &[Op]) -> bool {
        let mut legal = false;
        for op in ops {
            let has = !(op.is_selected() || op.requires_target && op.target == "random_enemy_unit")
                || !op.conditions.iter().all(|c| self.condition(i, entity, c))
                || self.candidates(i, entity, op).len()
                    >= if op.requires_full_target_count {
                        op.target_count.unwrap_or(1)
                    } else {
                        1
                    };
            if op.requires_target && !has {
                return false;
            }
            legal |= has;
        }
        legal || ops.is_empty()
    }
    fn enter_hand(&mut self, i: usize, id: i64) {
        let item = (id, self.state.next_entity_id);
        self.state.next_entity_id += 1;
        let p = &mut self.state.players[i];
        if p.hand.len() < 9 {
            p.hand.push(item)
        } else {
            p.shadows += 1;
            p.graveyard.push(item)
        }
    }
    fn take_deck_change(&mut self, i: usize, index: usize) -> (i64, i64) {
        if self.deck_changes[i].is_empty() {
            return (0, 0);
        }
        self.deck_changes[i].remove(index)
    }
    fn draw_modified(&mut self, i: usize, id: i64, index: usize) {
        let (discount, buff) = self.take_deck_change(i, index);
        let entity = self.state.next_entity_id;
        if self.state.players[i].hand.len() < 9 {
            if discount != 0 {
                self.discounts.insert(entity, discount);
            }
            if buff != 0 {
                self.hand_buffs.insert(entity, (buff, buff));
            }
        }
        self.drawn_card(i, id);
    }
    fn summon_modified(&mut self, i: usize, id: i64, buff: i64) -> Option<u64> {
        let entity = self.summon(i, id)?;
        if buff != 0 {
            let unit = self.boards[i].last_mut().unwrap();
            unit.modify_attack(buff);
            unit.health += buff;
        }
        Some(entity)
    }
    fn drawn_card(&mut self, i: usize, id: i64) {
        let entity = self.state.next_entity_id;
        self.enter_hand(i, id);
        if self.state.players[i].hand.last() != Some(&(id, entity)) {
            return;
        }
        if self.programs[&id].draw_three {
            self.turn_discounts
                .insert(entity, self.repo.get(id).unwrap().cost - 3);
        }
        if self.active() != i {
            return;
        }
        let before = self.queue.jobs.len();
        self.board_event(i, Event::Draw);
        if !self.emblems[i].is_empty() {
            let cost = self.cost(id, entity);
            for item in self.emblems[i].clone() {
                let key = format!("emblem:{}:draw_cost_{cost}", item.emblem_id);
                if self.programs[&item.source].triggers.contains_key(&key) {
                    self.queue
                        .jobs
                        .push_back(Job::DrawCrest(i, item.source, item.entity_id, key));
                }
            }
        }
        if self.queue.in_last_words {
            // Keep successive draw listeners in deck order before the death batch closes.
            if let Some(pos) = self
                .queue
                .jobs
                .iter()
                .take(before)
                .position(|job| matches!(job, Job::EndLastWords))
            {
                let mut draws = self.queue.jobs.split_off(before);
                let mut tail = self.queue.jobs.split_off(pos);
                self.queue.jobs.append(&mut draws);
                self.queue.jobs.append(&mut tail);
            }
        }
    }
    pub(super) fn draw_for(&mut self, i: usize) {
        if let Some(id) = self.state.players[i].deck.pop() {
            self.draw_modified(i, id, self.state.players[i].deck.len())
        } else {
            self.state
                .finish(if self.win_on_empty[i] { i } else { 1 - i })
        }
    }
    pub(super) fn queue_end_invocation(&mut self, i: usize) {
        self.queue.jobs.push_back(Job::EndInvocation(i));
    }
    pub(super) fn invoke_start(&mut self, i: usize) {
        if self.boards[i].len() >= 5 {
            return;
        }
        let Some(idx) = self.state.players[i].deck.iter().rposition(|id| {
            self.programs
                .get(id)
                .and_then(|p| p.invoke_after)
                .is_some_and(|n| self.evolutions[i] as u32 >= n)
        }) else {
            return;
        };
        let id = self.state.players[i].deck.remove(idx);
        let (_, buff) = self.take_deck_change(i, idx);
        let entity = self
            .summon_modified(i, id, buff)
            .expect("invocation board space");
        self.queue(i, id, entity, "invoke");
    }
    fn fresh_unit(&self, id: i64, entity: u64) -> Unit {
        let card = self.repo.get(id).unwrap();
        let program = &self.programs[&id];
        let keys = &program.keywords;
        Unit {
            listener_flags: program.listener_flags,
            card_id: id,
            entity_id: entity,
            attack_deficit: 0,
            attack: card.attack.unwrap_or(0),
            health: card.life.unwrap_or(0),
            wounds: 0,
            amulet: card.card_type == "护符",
            earth_sigil_count: u32::from(
                card.card_type == "护符" && card.ability_keywords.contains("土之印"),
            ),
            evidence_count: u32::from(card.tribe_id == 21 && card.card_type == "护符"),
            destroyed: false,
            activated_turn: None,
            countdown: self.programs[&id].countdown,
            evolved: false,
            super_evolved: false,
            ready: keys.contains("疾驰") || keys.contains("突进"),
            storm: keys.contains("疾驰"),
            face: keys.contains("疾驰"),
            used: false,
            end_count: 0,
            temporary_limit: 0,
            attacks_made: 0,
            granted_limit: 0,
            summoned_this_turn: true,
            damage_replace: self.programs[&id].damage_replace,
            ward: keys.contains("守护"),
            bane: keys.contains("必杀"),
            drain: keys.contains("吸血"),
            ambush: keys.contains("潜行"),
            intimidate: keys.contains("威慑"),
            aura: keys.contains("灵气"),
            barrier: keys.contains("屏障"),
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
        }
    }
    pub(super) fn summon(&mut self, i: usize, id: i64) -> Option<u64> {
        if self.boards[i].len() >= 5 {
            return None;
        }
        let entity = self.state.next_entity_id;
        self.state.next_entity_id += 1;
        self.summon_entity(i, id, entity)
    }
    fn summon_entity(&mut self, i: usize, id: i64, entity: u64) -> Option<u64> {
        let card = self.repo.get(id).unwrap();
        if card.card_type == "随从" {
            self.entries[i] += 1;
            *self.entered[i].entry(id).or_default() += 1;
        }
        if card.card_type == "随从" && card.tribe_name == "创造物" {
            self.artifacts[i].insert(card.name.clone());
        }
        self.boards[i].push(self.fresh_unit(id, entity));
        if card.card_type == "护符" && card.ability_keywords.contains("土之印") {
            while let Some(idx) = self.boards[i]
                .iter()
                .position(|u| u.entity_id != entity && u.earth_sigil_count > 0)
            {
                let old = self.boards[i].remove(idx);
                self.boards[i].last_mut().unwrap().earth_sigil_count += old.earth_sigil_count;
                self.banished[i].push((old.card_id, old.entity_id));
                self.board_banished(i, old.card_id, old.amulet);
            }
        }
        if card.tribe_id == 21 && card.card_type == "护符" {
            while let Some(index) = self.boards[i]
                .iter()
                .position(|u| u.entity_id != entity && u.evidence_count > 0)
            {
                let old = self.boards[i].remove(index);
                self.boards[i].last_mut().unwrap().evidence_count += old.evidence_count;
                self.banished[i].push((old.card_id, old.entity_id));
                self.board_banished(i, old.card_id, old.amulet);
                self.queue(i, old.card_id, old.entity_id, "banished_from_board");
            }
        }
        self.queue(i, id, entity, "entered");
        if card.card_type == "随从" {
            if card.cost >= 5 {
                for &(other, key) in &self.state.players[i].hand {
                    if self.programs[&other].summon_discount {
                        *self.turn_discounts.entry(key).or_default() += 1;
                    }
                }
            }
            for idx in self.listener_indices(i, Event::Summoned) {
                let u = &self.boards[i][idx];
                let listener = &self.programs[&u.card_id];
                if (u.entity_id != entity || listener.include_self)
                    && (!listener.owner_turn_only || i == self.active())
                    && listener
                        .other_filter
                        .as_ref()
                        .is_some_and(|f| f.matches(card))
                {
                    if listener.once_summoned
                        && self.queue.summon_turn.insert(u.entity_id, self.state.turn)
                            == Some(self.state.turn)
                    {
                        continue;
                    }
                    self.queue_event(i, u.card_id, u.entity_id, "other_summoned", entity);
                }
            }
            for idx in self.listener_indices(1 - i, Event::OpponentSummon) {
                let u = &self.boards[1 - i][idx];
                if self.programs[&u.card_id].opponent_filter.as_ref().is_some_and(|f| f.matches(card))
                    && !self.queue.jobs.iter().any(|job| matches!(job, Job::Effect{source,op,..} if *source==u.entity_id && op.kind=="destroy" && op.target=="self")) {
                    self.queue_event(1-i,u.card_id,u.entity_id,"opponent_summoned",entity);
                }
            }
            if id == 10631110 {
                if let Some(f) = self.faiths[i].get_mut("eld_crystals") {
                    f.1 += 1;
                }
                for &(card, hand) in &self.state.players[i].hand {
                    if self.programs[&card].crystal_reduction {
                        self.queue.jobs.push_back(Job::Discount(i, hand, 1));
                    }
                }
            }
            self.emblem_event(i, id, entity, "follower_summoned");
        }
        Some(entity)
    }
    fn queue_play(&mut self, i: usize, id: i64, entity: u64, trigger: &str, gauge: u32) {
        let bursts = &self.programs[&id].bursts;
        let lower = bursts
            .range(..=gauge)
            .rev()
            .find(|(_, (_, replace))| *replace)
            .map_or(0, |(&n, _)| n);
        let active = bursts.range(lower..=gauge);
        let replace = active.clone().any(|(_, (replace, _))| *replace);
        let levels = active.map(|(&n, _)| n).collect::<Vec<_>>();
        if !replace {
            self.queue(i, id, entity, trigger);
        }
        for n in levels {
            self.queue(i, id, entity, &format!("burst:{n}"));
        }
    }
    pub(super) fn play(&mut self, i: usize, c: &Card, entity: u64, enhanced: bool) {
        let hand_cost = self.cost(c.card_id, entity);
        let (cost, mode) = if enhanced {
            let (&cost, name) = self.programs[&c.card_id]
                .enhancements
                .range(..=self.state.players[i].mana)
                .next_back()
                .unwrap();
            (cost, Some(format!("mode:{name}")))
        } else {
            (hand_cost as u8, None)
        };
        let matching = self.boards[i]
            .iter()
            .filter(|u| {
                self.programs[&u.card_id]
                    .triggers
                    .contains_key("matching_cost")
            })
            .map(|u| (u.card_id, u.entity_id))
            .collect::<Vec<_>>();
        let gauge = u32::from(self.state.players[i].turns_started)
            + self.burst_bonus.remove(&entity).unwrap_or_default();
        self.queue.costs.insert(entity, i64::from(cost));
        let p = &mut self.state.players[i];
        let boosts = self.spellboosts.remove(&entity).unwrap_or_default();
        self.queue.source_boosts.insert(entity, boosts);
        self.discounts.remove(&entity);
        if p.extra_pp_pending && cost == p.mana {
            p.extra_pp_pending = false;
            p.extra_pp_uses += 1
        }
        p.mana -= cost;
        let mut played_entity = entity;
        let spell = c.card_type == "法术" || (enhanced && self.programs[&c.card_id].accelerate);
        if !spell {
            for &(id, key) in &p.hand {
                if self.programs[&id].play_discount {
                    *self.turn_discounts.entry(key).or_default() += 1;
                }
            }
        }
        if enhanced && let Some(n) = self.programs[&c.card_id].crystal {
            self.boards[i].push(Unit {
                listener_flags: self.programs[&c.card_id].listener_flags,
                card_id: c.card_id,
                entity_id: entity,
                amulet: true,
                countdown: Some(n),
                aura: c.ability_keywords.contains("灵气"),
                ..Default::default()
            });
            self.queue(i, c.card_id, entity, mode.as_deref().unwrap());
        } else if spell {
            self.queue_play(
                i,
                c.card_id,
                entity,
                mode.as_deref().unwrap_or("play"),
                gauge,
            );
            self.queue.jobs.push_back(Job::Grave(i, c.card_id, entity));
            for unit in &self.boards[i] {
                let amount = self.programs[&unit.card_id].spell_countdown;
                if amount > 0 {
                    self.queue
                        .jobs
                        .push_back(Job::SpellCountdown(i, unit.entity_id, amount));
                }
            }
            self.queue.pending_spell = Some(i);
            self.spell_listeners(i);
        } else {
            let eid = self.summon(i, c.card_id).expect("validated board slot");
            played_entity = eid;
            self.queue.costs.insert(eid, i64::from(cost));
            self.queue.source_boosts.insert(eid, boosts);
            if let Some(materials) = self.fused.remove(&entity) {
                self.fused.insert(eid, materials);
            }
            if self.no_last_words.remove(&entity) {
                self.no_last_words.insert(eid);
            }
            if let Some(words) = self.granted_words.remove(&entity) {
                self.granted_words.insert(eid, words);
            }
            if self.granted_immunity.remove(&entity) {
                self.granted_immunity.insert(eid);
            }
            if let Some(keys) = self.hand_keywords.remove(&entity) {
                let u = self.boards[i].last_mut().unwrap();
                for key in keys {
                    u.grant(&key, u.storm);
                }
            }
            if self.hand_buffs.contains_key(&entity) {
                let (attack, health) = self.hand_stats(c, entity);
                self.hand_buffs.remove(&entity);
                let u = self.boards[i].last_mut().unwrap();
                u.attack = attack.unwrap();
                u.health = health.unwrap();
            }
            if enhanced {
                self.emblem_event(i, c.card_id, entity, "card_enhanced");
            }
            self.emblem_event(i, c.card_id, eid, "card_played");
            if c.card_type == "随从" && hand_cost != c.cost {
                self.board_event(i, Event::ChangedCost);
            }
            self.queue.jobs.push_back(Job::ResolvePlay(
                i,
                c.card_id,
                eid,
                mode.unwrap_or_else(|| {
                    if c.card_type == "护符" {
                        "play".into()
                    } else {
                        "fanfare".into()
                    }
                }),
                gauge,
            ));
        }
        if enhanced
            && !self.programs[&c.card_id].accelerate
            && self.programs[&c.card_id].crystal.is_none()
        {
            self.faith_event(i, "ancient_eldsword");
            if spell {
                self.emblem_event(i, c.card_id, entity, "card_enhanced");
            }
        }
        for (_, source) in matching {
            let job = Job::MatchCountdown(i, source, played_entity, c.cost);
            if c.card_type == "随从"
                && let Some(pos) = self.queue.jobs.iter().position(|job| {
                    matches!(job,Job::ResolvePlay(_,_,eid,_,_) if *eid==played_entity)
                        || matches!(job,Job::Effect{owner,..} if *owner!=i)
                })
            {
                self.queue.jobs.insert(pos, job);
            } else {
                self.queue.jobs.push_back(job);
            }
        }
        if c.tribe_name == "财宝" {
            self.treasure_event(i, Event::TreasurePlayed);
        }
        if spell {
            self.emblem_event(i, c.card_id, played_entity, "card_played");
        }
        if spell {
            for &(id, key) in &self.state.players[i].hand {
                if self.programs[&id].play_discount {
                    self.queue.jobs.push_back(Job::PlayDiscount(i, key));
                }
            }
        }
    }
    pub(super) fn schedule_end_removal(&mut self, i: usize, entity: u64, kind: &str) {
        let op =
            Op::parse(&serde_json::json!({"kind":kind,"target":"self"})).expect("self removal");
        self.queue.jobs.push_back(Job::Effect {
            owner: i,
            source: entity,
            op: Box::new(op),
        });
    }
    fn before_last_words(&mut self, enqueue: impl FnOnce(&mut Self)) {
        let pending = self
            .queue
            .jobs
            .iter()
            .position(|job| matches!(job, Job::LastWords))
            .map(|pos| self.queue.jobs.split_off(pos));
        enqueue(self);
        if let Some(mut jobs) = pending {
            self.queue.jobs.append(&mut jobs);
        }
    }
    pub(super) fn leader_hit(
        hp: &mut i32,
        barriers: &mut u32,
        protected: bool,
        vulnerability: i64,
        amount: i64,
    ) -> i32 {
        let amount = if amount > 0 {
            amount.saturating_add(vulnerability)
        } else {
            amount
        };
        if protected && amount > 0 {
            return 0;
        }
        if *barriers > 0 {
            *barriers -= 1;
            return 0;
        }
        let actual = amount.clamp(0, i64::from((*hp).max(0))) as i32;
        *hp -= actual;
        actual
    }
    fn deal_to_leader(&mut self, side: usize, amount: i64) {
        Self::leader_hit(
            &mut self.state.players[side].health,
            &mut self.leader_barriers[side],
            self.leader_protected[side],
            self.leader_vulnerability[side],
            amount,
        );
    }
    fn life_reduced(&mut self, owner: usize) {
        let side = 1 - owner;
        if self.active() != side {
            return;
        }
        for idx in self.listener_indices(side, Event::EnemyLife) {
            let unit = &self.boards[side][idx];
            let key = Event::EnemyLife.name();
            if self
                .queue
                .emblem_turn
                .insert((unit.entity_id, key.into()), self.state.turn)
                != Some(self.state.turn)
            {
                self.queue(side, unit.card_id, unit.entity_id, key);
            }
        }
    }
    pub(super) fn schedule_curse(&mut self, owner: usize, source: u64) {
        for raw in [
            serde_json::json!({"kind":"damage_leader","target":"own_leader","amount":1}),
            serde_json::json!({"kind":"damage_unit","target":"self","amount":2}),
        ] {
            self.queue.jobs.push_back(Job::Effect {
                owner,
                source,
                op: Box::new(Op::parse(&raw).unwrap()),
            });
        }
    }
    fn advance_burst(&mut self, i: usize) {
        for &(card, entity) in &self.state.players[i].hand {
            if !self.programs[&card].bursts.is_empty() {
                *self.burst_bonus.entry(entity).or_default() += 1;
            }
        }
    }
    fn follower_left(&mut self, i: usize) {
        for &(id, entity) in &self.state.players[i].hand {
            if self.programs[&id].leave_discount {
                *self.discounts.entry(entity).or_default() += 1;
            }
        }
    }
    fn board_banished(&mut self, i: usize, card: i64, amulet: bool) {
        if self.active() != i {
            if !amulet {
                self.before_last_words(|g| {
                    for u in &g.boards[1 - i] {
                        if !u.silenced && g.programs[&u.card_id].copy_banished {
                            g.queue.jobs.push_back(Job::CopyBanished(1 - i, card));
                        }
                    }
                });
            }
            return;
        }
        self.before_last_words(|g| {
            for idx in 0..g.boards[i].len() {
                let u = &g.boards[i][idx];
                g.queue(i, u.card_id, u.entity_id, "own_board_banished");
            }
        });
    }
    pub(super) fn collect(&mut self) {
        let mut hits = vec![];
        let mut ward_deaths = [0; 2];
        let mut leaving = Vec::new();
        let mut dead = Vec::new();
        let i = self.active();
        for owner in [i, 1 - i] {
            self.boards[owner].retain_mut(|u| {
                if std::mem::take(&mut u.survived_hit) && owner == i && !u.destroyed && u.health > 0
                {
                    hits.push((u.card_id, u.entity_id));
                }
                if u.destroyed
                    || if u.amulet {
                        u.countdown == Some(0)
                    } else {
                        u.health <= 0
                    }
                {
                    if u.evolved {
                        self.queue.dead_evolved.insert(u.entity_id);
                    }
                    if u.amulet {
                        self.queue.dead_amulets.insert(u.entity_id);
                    }
                    if !u.silenced && self.programs[&u.card_id].banish_on_leave {
                        leaving.push((owner, u.card_id, u.amulet));
                        self.banished[owner].push((u.card_id, u.entity_id));
                    } else {
                        if !u.amulet && u.ward {
                            ward_deaths[owner] += 1;
                        }
                        dead.push((owner, u.card_id, u.entity_id));
                    }
                    false
                } else {
                    true
                }
            });
        }
        // A survivor reacts to this hit before the next repetition or death effects.
        let later = (!hits.is_empty()).then(|| std::mem::take(&mut self.queue.jobs));
        for (card, entity) in hits {
            self.before_last_words(|g| g.queue(i, card, entity, "survived"));
            if self.programs[&card].triggers.contains_key("survived_once")
                && self
                    .queue
                    .emblem_turn
                    .insert((entity, "survived_once".into()), self.state.turn)
                    != Some(self.state.turn)
            {
                self.before_last_words(|g| g.queue(i, card, entity, "survived_once"));
            }
            for crest in self.emblems[i].clone() {
                if self.programs[&crest.source]
                    .triggers
                    .contains_key("crest_survived")
                    && self
                        .queue
                        .emblem_turn
                        .insert((crest.entity_id, "crest_survived".into()), self.state.turn)
                        != Some(self.state.turn)
                {
                    self.before_last_words(|g| {
                        g.queue(i, crest.source, crest.entity_id, "crest_survived")
                    });
                }
            }
        }
        if let Some(mut later) = later {
            self.queue.jobs.append(&mut later);
        }
        for (owner, card, amulet) in leaving {
            if !amulet {
                self.follower_left(owner);
            }
            self.board_banished(owner, card, amulet);
        }
        for &(owner, id, entity) in &dead {
            if !self.queue.dead_amulets.contains(&entity) {
                self.follower_left(owner);
            }
            if self.queue.dead_amulets.contains(&entity) {
                if let Some(f) = self.faiths[owner].get_mut("ancient_tome") {
                    f.1 += 1;
                }
                self.destroyed_amulets[owner].push(id);
            } else if self.repo.get(id).unwrap().reanimate_eligible() {
                let def = self.repo.get(id).unwrap();
                if def.tribe_name == "式神" {
                    self.fallen_shikigami[owner].0 += def.attack.unwrap_or(0);
                    self.fallen_shikigami[owner].1 += def.life.unwrap_or(0);
                }
                self.destroyed_followers[owner].push(id);
            }
            self.state.players[owner].shadows += 1;
            self.state.players[owner].graveyard.push((id, entity))
        }
        let death_start = self.queue.jobs.len();
        if !dead.is_empty() {
            // Consecutive deaths pending before resolution share a single trigger window.
            if !self.queue.in_last_words
                && matches!(self.queue.jobs.back(), Some(Job::EndLastWords))
            {
                self.queue.jobs.pop_back();
            } else {
                self.queue.jobs.push_back(Job::LastWords);
            }
        }
        if dead.is_empty() {
            return;
        }
        for owner in [i, 1 - i] {
            for _ in 0..ward_deaths[owner] {
                self.board_event(owner, Event::WardDestroyed);
            }
        }
        for &(owner, _, entity) in &dead {
            if !self.queue.dead_amulets.contains(&entity) {
                continue;
            }
            for idx in self.listener_indices(owner, Event::AmuletCycle) {
                let u = &self.boards[owner][idx];
                let phase = self.queue.amulet_cycles.entry(u.entity_id).or_default();
                let key = format!("amulet_cycle:{phase}");
                *phase = (*phase + 1) % 3;
                self.queue(owner, u.card_id, u.entity_id, &key);
            }
        }
        for &(_, id, _) in &dead {
            if self.repo.get(id).unwrap().card_type != "随从" {
                continue;
            }
            let mut key = None;
            for side in [i, 1 - i] {
                for idx in self.listener_indices(side, Event::Destroyed) {
                    let u = &self.boards[side][idx];
                    let key = key.get_or_insert_with(|| format!("destroyed:{id}"));
                    self.queue(side, u.card_id, u.entity_id, key);
                }
            }
        }
        for (owner, id, entity) in dead {
            if !self.no_last_words.remove(&entity) {
                let triggers = &self.programs[&id].triggers;
                let trigger = if !triggers.contains_key("last_words")
                    && triggers.contains_key("countdown_expired")
                {
                    "countdown_expired"
                } else {
                    "last_words"
                };
                self.queue(owner, id, entity, trigger);
                if let Some(ops) = self.granted_words.remove(&entity) {
                    for word in ops {
                        let raw = match word {
                            GrantedWord::PuppetDamage => {
                                serde_json::json!({"kind":"damage_leader","target":"enemy_leader","amount":2})
                            }
                            GrantedWord::Draw => {
                                serde_json::json!({"kind":"draw","target":"own_leader","amount":1})
                            }
                            GrantedWord::Summon(id) => {
                                serde_json::json!({"kind":"summon","target":"own_leader","card_id":id})
                            }
                        };
                        self.queue.jobs.push_back(Job::Effect {
                            owner,
                            source: entity,
                            op: Box::new(Op::parse(&raw).unwrap()),
                        });
                    }
                }
            }
        }
        self.queue.jobs.push_back(Job::EndLastWords);
        // Deaths during crest expiration join the turn-start deferral window.
        if let Some(pending) = &mut self.queue.start_deaths {
            pending.extend(self.queue.jobs.split_off(death_start));
        }
    }
    fn amount(&self, i: usize, op: &Op) -> i64 {
        if let Some(key) = &op.count_key {
            return self.queue.bindings.get(key).map_or(0, |v| {
                v.iter()
                    .filter(|(entity, _)| self.queue.dead_amulets.contains(entity))
                    .count() as i64
            });
        }
        if let Some(key) = &op.health_key {
            let Some([(entity, _)]) = self.queue.bindings.get(key).map(Vec::as_slice) else {
                return 0;
            };
            return self.boards[i]
                .iter()
                .find(|u| u.entity_id == *entity)
                .map_or(0, |u| u.health.max(0));
        }
        op.expression.as_ref().map_or(op.amount, |expr| {
            expr.evaluate(
                &|side, filter| {
                    self.boards[[i, 1 - i][side]]
                        .iter()
                        .filter(|u| {
                            filter.is_none_or(|f| {
                                !u.amulet
                                    && f.tribe_name.as_ref().is_none_or(|name| {
                                        name == &self.repo.get(u.card_id).unwrap().tribe_name
                                    })
                                    && (f.keyword.is_none() || u.ward)
                                    && f.cost_min.is_none_or(|min| {
                                        self.repo.get(u.card_id).unwrap().cost >= min
                                    })
                            })
                        })
                        .count() as i64
                },
                [self.played[i], self.played[1 - i]],
                [
                    self.boards[i]
                        .iter()
                        .map(|u| i64::from(u.earth_sigil_count))
                        .sum(),
                    self.boards[i]
                        .iter()
                        .map(|u| i64::from(u.evidence_count))
                        .sum(),
                    i64::from(self.evidence_acted_turn[i] == Some(self.state.turn)),
                    self.artifacts[i].len() as i64,
                    self.emblems[i].len() as i64,
                    i64::from(
                        (self.state.players[1 - i].max_health - self.state.players[1 - i].health)
                            .max(0),
                    ),
                ],
                &self.entered[i],
                &|key, attack| {
                    let Some([(entity, card)]) = self.queue.bindings.get(key).map(Vec::as_slice)
                    else {
                        return 0;
                    };
                    if attack {
                        return (self.repo.get(*card).unwrap().attack.unwrap_or(0)
                            + self.hand_buffs.get(entity).map_or(0, |v| v.0))
                        .max(0);
                    }
                    self.queue
                        .costs
                        .get(entity)
                        .copied()
                        .unwrap_or_else(|| self.repo.get(*card).unwrap().cost)
                },
                &|filter| {
                    self.state.players[i]
                        .hand
                        .iter()
                        .filter(|(id, _)| {
                            filter.is_none_or(|f| f.matches(self.repo.get(*id).unwrap()))
                        })
                        .count() as i64
                },
            )
            .max(0)
        })
    }
    pub(super) fn transform_hand(
        &mut self,
        i: usize,
        entity: u64,
        replacement: i64,
        preserve: bool,
    ) {
        let Some(h) = self.state.players[i]
            .hand
            .iter_mut()
            .find(|h| h.1 == entity)
        else {
            return;
        };
        self.granted_words.remove(&entity);
        self.granted_immunity.remove(&entity);
        self.burst_bonus.remove(&entity);
        h.0 = replacement;
        if !preserve {
            self.fused.remove(&entity);
        }
        self.fusion_used.remove(&entity);
        self.discounts.remove(&entity);
        self.turn_discounts.remove(&entity);
        for costs in &mut self.opponent_surcharges {
            costs.remove(&entity);
        }
        self.hand_buffs.remove(&entity);
        self.hand_keywords.remove(&entity);
        self.spellboosts.remove(&entity);
        self.no_last_words.remove(&entity);
    }
    fn boost_in_hand(&mut self, i: usize, entity: u64, amount: i64) {
        let Some(&(card, _)) = self.state.players[i].hand.iter().find(|h| h.1 == entity) else {
            return;
        };
        let Some(program) = self.programs.get(&card) else {
            return;
        };
        let count = self.spellboosts.entry(entity).or_default();
        *count += amount;
        if program.boost_buff {
            let buff = self.hand_buffs.entry(entity).or_default();
            buff.0 += amount;
            buff.1 += amount;
        }
        if let Some((threshold, id)) = program.boost_transform
            && *count >= threshold
        {
            self.transform_hand(i, entity, id, false);
        }
    }
    fn perform(&mut self, i: usize, op: &Op, targets: &[u64]) {
        let amount = if let Some(costs) = &op.banish_costs {
            let deck = &mut self.state.players[i].deck;
            let before = deck.len();
            let mut pos = 0;
            deck.retain(|id| {
                if costs.contains(&self.repo.get(*id).unwrap().cost) {
                    self.banished[i].push((*id, 0));
                    if !self.deck_changes[i].is_empty() {
                        self.deck_changes[i].remove(pos);
                    }
                    false
                } else {
                    pos += 1;
                    true
                }
            });
            (before - deck.len()) as i64
        } else {
            self.amount(i, op)
        };
        if op.target == "all_enemy_units_and_leader" {
            self.deal_to_leader(1 - i, amount);
        }
        if op.kind == "damage_unit" && (targets == [u64::MAX] || targets == [u64::MAX - 1]) {
            self.deal_to_leader(if targets[0] == u64::MAX { 1 - i } else { i }, amount);
            return;
        }
        match op.kind.as_str() {
            "random_distribute" => {
                let mut counts = [0i64; 3];
                for _ in 0..self.faiths[i].get("eld_crystals").map_or(0, |f| f.1) {
                    counts[self.state.rng.randbelow(3)] += 1;
                }
                for u in &mut self.boards[i] {
                    if targets.contains(&u.entity_id) {
                        u.modify_attack(counts[0]);
                        u.health += counts[0];
                    }
                }
                let p = &mut self.state.players[i];
                let old = p.health;
                p.health = (old + counts[1] as i32).min(p.max_health);
                if p.health > old {
                    self.heal_listeners(i);
                }
                if counts[2] > 0 {
                    self.deal_to_leader(1 - i, counts[2]);
                }
            }
            "grant_faith_mode_selection_bonus" | "grant_faith_ability" => {
                if let Some(f) = self.faiths[i].get_mut(op.faith_id.as_ref().unwrap()) {
                    f.2 += 1;
                }
            }
            "transform_free_spell" => {
                for &entity in targets {
                    let id = op.card_id.unwrap();
                    self.transform_hand(i, entity, id, false);
                    self.turn_discounts
                        .insert(entity, self.repo.get(id).unwrap().cost);
                }
            }
            "buff_deck_followers" | "discount_deck_followers" | "halve_deck_cost" => {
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
            "replace_deck" => {
                self.deck_changes[i].clear();
                let deck = &mut self.state.players[i].deck;
                deck.clone_from(&op.replacement);
                self.state.rng.shuffle(deck);
            }
            "add_leader_damage_modifier" => self.leader_vulnerability[1 - i] += amount,
            "protect_leader" => self.leader_protected[i] = true,
            "set_leader_max_health" => {
                let p = &mut self.state.players[if op.target == "own_leader" { i } else { 1 - i }];
                p.max_health = if op.halve_health {
                    (p.max_health + 1) / 2
                } else {
                    amount as i32
                };
                p.health = p.health.min(p.max_health);
            }
            "destroy_same_name" => {
                if let Some(unit) = self.boards[1 - i]
                    .iter()
                    .find(|u| targets.contains(&u.entity_id))
                {
                    let name = &self.repo.get(unit.card_id).unwrap().name;
                    for u in &mut self.boards[1 - i] {
                        if !u.amulet
                            && (u.silenced || !self.programs[&u.card_id].destroy_immune)
                            && !self.granted_immunity.contains(&u.entity_id)
                            && self.repo.get(u.card_id).unwrap().name == *name
                        {
                            u.health = 0;
                        }
                    }
                }
            }
            "add_card_to_deck" => {
                let deck = &mut self.state.players[i].deck;
                let index = self.state.rng.randbelow(deck.len() + 1);
                deck.insert(index, op.card_id.unwrap());
                if !self.deck_changes[i].is_empty() {
                    self.deck_changes[i].insert(index, (0, 0));
                }
            }
            "distribute_damage" => {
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
                        u.damage(damage);
                    }
                }
                if op.include_leader && remaining > 0 {
                    self.deal_to_leader(1 - i, remaining);
                }
            }
            "add_union_burst_gauge" => self.advance_burst(i),
            "spellboost_hand" => {
                for &entity in targets {
                    self.boost_in_hand(i, entity, amount);
                }
            }
            "copy_to_hand" => {
                for &target in targets {
                    if op.target == "own_unit" {
                        if let Some(card) = self.boards[i]
                            .iter()
                            .find(|u| u.entity_id == target)
                            .map(|u| u.card_id)
                        {
                            let fresh = self.state.next_entity_id;
                            if self.state.players[i].hand.len() < 9 {
                                self.discounts.insert(fresh, amount);
                            }
                            self.enter_hand(i, card);
                        }
                        continue;
                    }
                    if let Some(&(card, _)) = self.state.players[1 - i]
                        .hand
                        .iter()
                        .find(|h| h.1 == target)
                    {
                        let fresh = self.state.next_entity_id;
                        if self.state.players[i].hand.len() < 9 {
                            self.discounts.insert(
                                fresh,
                                if op.mode.as_deref() == Some("subtract") {
                                    amount
                                } else {
                                    -amount
                                },
                            );
                        }
                        self.enter_hand(i, card);
                    }
                }
            }
            "change_cost" if op.target == "all_enemy_hand" => {
                for &entity in targets {
                    *self.opponent_surcharges[1 - i].entry(entity).or_default() += amount;
                }
            }
            "change_cost" if op.duration.as_deref() == Some("until_end_of_turn") => {
                for &entity in targets {
                    *self.turn_discounts.entry(entity).or_default() +=
                        if op.mode.as_deref() == Some("add") {
                            -amount
                        } else {
                            amount
                        };
                }
            }
            "change_cost" => {
                for &entity in targets {
                    if let Some(&(card, _)) =
                        self.state.players[i].hand.iter().find(|h| h.1 == entity)
                    {
                        if op.mode.as_deref() == Some("set") {
                            self.discounts
                                .insert(entity, self.repo.get(card).unwrap().cost - amount);
                        } else if op.mode.as_deref() == Some("add") {
                            *self.discounts.entry(entity).or_default() -= amount;
                        } else {
                            *self.discounts.entry(entity).or_default() += amount;
                        }
                    }
                }
            }
            "buff_hand_card" => {
                let i = if op.target == "all_enemy_hand" {
                    1 - i
                } else {
                    i
                };
                for &entity in targets {
                    if !self.state.players[i].hand.iter().any(|h| h.1 == entity) {
                        continue;
                    }
                    let delta = self.hand_buffs.entry(entity).or_default();
                    delta.0 += amount;
                    delta.1 += op.secondary_amount;
                }
            }
            "transform_deck_cards" => {
                for (idx, id) in self.state.players[i].deck.iter_mut().enumerate() {
                    if Some(*id) == op.card_id_filter {
                        if let Some(delta) = self.deck_changes[i].get_mut(idx) {
                            *delta = (0, 0);
                        }
                        *id = op.card_id.unwrap();
                    }
                }
            }
            "transform" | "transform_board_from_random_own_deck" => {
                let candidates = if op.kind == "transform_board_from_random_own_deck" {
                    self.state.players[i]
                        .deck
                        .iter()
                        .copied()
                        .filter(|id| self.repo.get(*id).unwrap().card_type == "随从")
                        .collect::<Vec<_>>()
                } else {
                    vec![]
                };
                for &entity in targets {
                    let Some(id) = op
                        .card_id
                        .or_else(|| self.state.rng.choice(&candidates).copied())
                    else {
                        continue;
                    };
                    if op.target.ends_with("hand") {
                        self.transform_hand(i, entity, id, false);
                        continue;
                    }
                    let mut fresh = self.fresh_unit(id, entity);
                    if let Some(old) = self
                        .boards
                        .iter_mut()
                        .flatten()
                        .find(|u| u.entity_id == entity)
                    {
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
            "copy_random_enemy_deck_to_hand" => {
                let deck = &self.state.players[1 - i].deck;
                let selected = self.state.rng.sample(deck, deck.len().min(amount as usize));
                let mut bound = Vec::new();
                for card in selected {
                    let entity = self.state.next_entity_id;
                    self.enter_hand(i, card);
                    if self.state.players[i].hand.last() == Some(&(card, entity)) {
                        bound.push((entity, card));
                    }
                }
                if let Some(key) = &op.target_key {
                    self.queue.bindings.insert(key.clone(), bound);
                }
            }
            "transform_hand_from_random_enemy_deck" => {
                for &entity in targets {
                    let Some(&replacement) = self.state.rng.choice(&self.state.players[1 - i].deck)
                    else {
                        continue;
                    };
                    self.transform_hand(i, entity, replacement, false);
                }
            }
            "redraw_hand" | "return_to_deck" | "discard" => {
                let hand;
                let targets = if op.kind == "redraw_hand" {
                    hand = self.state.players[i]
                        .hand
                        .iter()
                        .map(|h| h.1)
                        .collect::<Vec<_>>();
                    hand.as_slice()
                } else {
                    targets
                };
                for id in targets {
                    let p = &mut self.state.players[i];
                    if let Some(index) = p.hand.iter().position(|item| item.1 == *id) {
                        let (card, entity) = p.hand.remove(index);
                        let cost = self.cost(card, entity);
                        let p = &mut self.state.players[i];
                        self.discounts.remove(&entity);
                        self.hand_buffs.remove(&entity);
                        self.spellboosts.remove(&entity);
                        self.hand_keywords.remove(&entity);
                        self.no_last_words.remove(&entity);
                        if op.kind == "discard" {
                            p.shadows += 1;
                            p.graveyard.push((card, entity));
                            self.queue.costs.insert(entity, cost);
                            self.queue(i, card, entity, "discarded");
                            continue;
                        }
                        let dest = self.state.rng.randbelow(p.deck.len() + 1);
                        p.deck.insert(dest, card);
                        if !self.deck_changes[i].is_empty() {
                            self.deck_changes[i].insert(dest, (0, 0));
                        }
                    }
                }
                if op.kind == "redraw_hand" {
                    for _ in targets {
                        self.draw_for(i);
                        if self.winner().is_some() {
                            break;
                        }
                    }
                }
            }
            "copy_leftmost_hand_to_hand" => {
                let originals = self.state.players[i]
                    .hand
                    .iter()
                    .take(amount as usize)
                    .copied()
                    .collect::<Vec<_>>();
                for (card, old) in originals {
                    let fresh = self.state.next_entity_id;
                    if self.state.players[i].hand.len() < 9 {
                        if let Some(&bonus) = self.burst_bonus.get(&old) {
                            self.burst_bonus.insert(fresh, bonus);
                        }
                        if let Some(materials) = self.fused.get(&old).cloned() {
                            self.fused.insert(fresh, materials);
                        }
                        if let Some(&turn) = self.fusion_used.get(&old) {
                            self.fusion_used.insert(fresh, turn);
                        }
                    }
                    if self.state.players[i].hand.len() < 9
                        && let Some(&buff) = self.hand_buffs.get(&old)
                    {
                        self.hand_buffs.insert(fresh, buff);
                    }
                    if self.state.players[i].hand.len() < 9
                        && let Some(keys) = self.hand_keywords.get(&old).cloned()
                    {
                        self.hand_keywords.insert(fresh, keys);
                    }
                    if self.state.players[i].hand.len() < 9
                        && let Some(&boost) = self.spellboosts.get(&old)
                    {
                        self.spellboosts.insert(fresh, boost);
                    }
                    if self.state.players[i].hand.len() < 9 {
                        for costs in &mut self.opponent_surcharges {
                            if let Some(&amount) = costs.get(&old) {
                                costs.insert(fresh, amount);
                            }
                        }
                    }
                    if self.state.players[i].hand.len() < 9
                        && let Some(&discount) = self.turn_discounts.get(&old)
                    {
                        self.turn_discounts.insert(fresh, discount);
                    }
                    if self.state.players[i].hand.len() < 9
                        && let Some(&discount) = self.discounts.get(&old)
                    {
                        self.discounts.insert(fresh, discount);
                    }
                    self.enter_hand(i, card);
                }
            }
            "summon_hand_copy" => {
                let mut bound = vec![];
                for &old in targets {
                    let Some(&(card, _)) = self.state.players[i].hand.iter().find(|h| h.1 == old)
                    else {
                        continue;
                    };
                    let Some(entity) = self.summon(i, card) else {
                        break;
                    };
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
            "summon_from_hand" => {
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
            "summon_from_deck" => {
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
                for index in indices.into_iter().rev() {
                    deck.remove(index);
                    if !self.deck_changes[i].is_empty() {
                        buffs.insert(index, self.deck_changes[i].remove(index).1);
                    }
                }
                let mut bound = vec![];
                for (index, card) in selected {
                    if let Some(entity) = self.summon_modified(
                        i,
                        card,
                        buffs.get(&index).copied().unwrap_or_default(),
                    ) {
                        bound.push((entity, card));
                    }
                }
                if let Some(key) = &op.target_key {
                    self.queue.bindings.insert(key.clone(), bound);
                }
            }
            "draw_filtered" => {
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
            "add_leader_barrier" => self.leader_barriers[i] += amount as u32,
            "add_combo" => {
                let owner = if op.target == "enemy_leader" {
                    1 - i
                } else {
                    i
                };
                self.played[owner] += amount as usize;
            }
            "change_leader_max_health" => {
                let owner = if op.target == "enemy_leader" {
                    1 - i
                } else {
                    i
                };
                let p = &mut self.state.players[owner];
                p.max_health = (p.max_health + amount as i32).max(1);
                p.health = p.health.min(p.max_health);
            }
            "increase_countdown" if op.target == "all_own_emblems" && op.emblem_id.is_none() => {
                for crest in &mut self.emblems[i] {
                    if let Some(n) = &mut crest.countdown {
                        *n = n.saturating_add(amount as u8);
                    }
                }
            }
            "increase_countdown" | "remove_emblem" | "reduce_countdown"
                if op.emblem_id.is_some() =>
            {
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
                    self.queue(
                        i,
                        expired.source,
                        expired.entity_id,
                        &format!("emblem:{name}:expire"),
                    );
                }
            }
            "discard_evidence_damage" => {
                let ids = self.state.players[i]
                    .hand
                    .iter()
                    .filter_map(|&(card, id)| {
                        let c = self.repo.get(card).unwrap();
                        (c.tribe_id == 21 && c.card_type == "护符").then_some(id)
                    })
                    .collect::<Vec<_>>();
                let mut discard = op.clone();
                discard.banish_costs = None;
                discard.kind = "discard".into();
                self.perform(i, &discard, &ids);
                let mut hit = discard;
                hit.kind = "damage_unit".into();
                hit.target = "random_enemy_unit".into();
                for _ in ids {
                    self.queue.jobs.push_back(Job::Effect {
                        owner: i,
                        source: 0,
                        op: Box::new(hit.clone()),
                    });
                }
            }
            "draw_summon_forest_follower" => {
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
            "remove_all_emblems" => {
                for side in &mut self.emblems {
                    side.clear();
                }
            }
            "win_on_empty" => self.win_on_empty[i] = true,
            "gain_emblem" => {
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
                    list.remove(idx);
                }
                if list.len() + self.faiths[owner].len() < 5 {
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
            "banish_lowest_cost_hand" => {
                let mut cheapest = i64::MAX;
                let mut options = vec![];
                for (index, &(card, entity)) in self.state.players[i].hand.iter().enumerate() {
                    let cost = self.cost(card, entity);
                    if cost > cheapest {
                        continue;
                    }
                    if cost < cheapest {
                        cheapest = cost;
                        options.clear();
                    }
                    options.push(index);
                }
                if let Some(&index) = self.state.rng.choice(&options) {
                    let (card, entity) = self.state.players[i].hand.remove(index);
                    self.discounts.remove(&entity);
                    self.hand_buffs.remove(&entity);
                    self.spellboosts.remove(&entity);
                    self.hand_keywords.remove(&entity);
                    self.no_last_words.remove(&entity);
                    self.banished[i].push((card, entity));
                }
            }
            "banish_deck_duplicates" => {
                let mut seen = std::collections::BTreeSet::new();
                let mut pos = 0;
                self.state.players[i].deck.retain(|&card| {
                    if seen.insert(card) {
                        pos += 1;
                        true
                    } else {
                        self.banished[i].push((card, 0));
                        if !self.deck_changes[i].is_empty() {
                            self.deck_changes[i].remove(pos);
                        }
                        false
                    }
                });
            }
            "consume_evidence" => {
                if let Some(u) = self.boards[i].iter_mut().find(|u| u.evidence_count > 0) {
                    u.evidence_count = u.evidence_count.saturating_sub(amount as u32);
                    u.destroyed = u.evidence_count == 0;
                }
            }
            "restore_evolution_points" | "restore_super_evolution_points" => {
                let p = &mut self.state.players[i];
                let points = if op.kind == "restore_evolution_points" {
                    &mut p.evolution_points
                } else {
                    &mut p.super_evolution_points
                };
                *points = points.saturating_add(amount.min(2) as u8).min(2);
            }
            "add_earth_sigils" => {
                if let Some(u) = self.boards[i].iter_mut().find(|u| u.earth_sigil_count > 0) {
                    u.earth_sigil_count += amount as u32;
                } else if self.summon(i, 90031210).is_some() {
                    self.boards[i].last_mut().unwrap().earth_sigil_count = amount as u32;
                }
            }
            "add_shadows" => self.state.players[i].shadows += amount as usize,
            "draw" => {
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
            "grant_effect_destroy_immunity" => {
                self.granted_immunity.extend(targets.iter().copied());
            }
            "grant_puppet_damage" | "grant_draw" | "grant_summon" | "grant_resummon" => {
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
            "summon_copy" => {
                for &entity in targets {
                    if let Some(unit) = self.boards[i].iter().find(|u| u.entity_id == entity) {
                        self.summon(i, unit.card_id);
                    }
                }
            }
            "summon_exact_copy" => {
                let mut bound = vec![];
                for &original in targets {
                    let Some(mut copy) = self.boards[i]
                        .iter()
                        .find(|u| u.entity_id == original)
                        .cloned()
                    else {
                        continue;
                    };
                    let Some(fresh) = self.summon(i, copy.card_id) else {
                        break;
                    };
                    if let Some(words) = self.granted_words.get(&original).cloned() {
                        self.granted_words.insert(fresh, words);
                    }
                    if self.granted_immunity.contains(&original) {
                        self.granted_immunity.insert(fresh);
                    }
                    if self.no_last_words.contains(&original) {
                        self.no_last_words.insert(fresh);
                    }
                    copy.health += op.secondary_amount;
                    copy.entity_id = fresh;
                    copy.used = false;
                    copy.attacks_made = 0;
                    copy.summoned_this_turn = true;
                    copy.face = copy.storm;
                    copy.ready = copy.face
                        || copy.granted_rush
                        || self.programs[&copy.card_id].keywords.contains("突进");
                    if let Some(&bonus) = self.temporary_attack.get(&original) {
                        self.temporary_attack.insert(fresh, bonus);
                    }
                    bound.push((fresh, copy.card_id));
                    *self.boards[i].last_mut().unwrap() = copy;
                }
                if let Some(key) = &op.target_key {
                    self.queue.bindings.insert(key.clone(), bound);
                }
            }
            "reanimate" => {
                let mut best = Vec::new();
                let mut highest = -1;
                for &id in &self.destroyed_followers[i] {
                    let cost = self.repo.get(id).unwrap().cost;
                    if cost > amount || cost < highest {
                        continue;
                    }
                    if cost > highest {
                        best.clear();
                        highest = cost;
                    }
                    best.push(id);
                }
                let summoned = self
                    .state
                    .rng
                    .choice(&best)
                    .copied()
                    .and_then(|card| self.summon(i, card).map(|id| (id, card)));
                if let Some(key) = &op.target_key {
                    self.queue
                        .bindings
                        .insert(key.clone(), summoned.into_iter().collect());
                }
            }
            "select_targets" => {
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
            "shuffle_highest_destroyed" => {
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
                    if !self.deck_changes[i].is_empty() {
                        self.deck_changes[i].insert(idx, (0, 0));
                    }
                }
            }
            "summon_distinct_destroyed" => {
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
            "summon_destroyed_amulets" => {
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
            "copy_destroyed_followers_to_hand" => {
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
            "summon" => {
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
            "add_card" => {
                let card = op.card_id.unwrap();
                let fresh = self.state.next_entity_id;
                if op.mode.as_deref() == Some("set") && self.state.players[i].hand.len() < 9 {
                    self.discounts
                        .insert(fresh, self.repo.get(card).unwrap().cost - amount);
                }
                self.enter_hand(i, card);
                if let Some(key) = &op.target_key {
                    self.queue.bindings.insert(key.clone(), vec![(fresh, card)]);
                }
            }
            "damage_leader" | "heal_leader" => {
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
                    if (op.target == "own_leader" && j != i)
                        || (op.target == "enemy_leader" && j == i)
                    {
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
                        self.heal_listeners(j);
                    }
                }
            }
            "spend_mana" => {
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
            "restore_mana" => {
                let p = &mut self.state.players[i];
                let cap = p.max_mana + u8::from(self.extra_turn == Some((i, self.state.turn)));
                p.mana += amount.min(i64::from(cap.saturating_sub(p.mana))) as u8
            }
            "change_max_mana" => {
                let p = &mut self.state.players[i];
                p.max_mana = (p.max_mana as i64 + amount).min(10) as u8
            }
            _ => {
                for owner in 0..2 {
                    for id in targets {
                        let Some(idx) = self.boards[owner].iter().position(|u| u.entity_id == *id)
                        else {
                            continue;
                        };
                        let u = &mut self.boards[owner][idx];
                        let protected = u.super_evolved && owner == self.state.active_player;
                        match op.kind.as_str() {
                            "grant_attacks_per_turn" => {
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
                            "evolve_unit" | "super_evolve_unit" => {
                                if !u.evolved && !u.amulet {
                                    let sup = op.kind == "super_evolve_unit";
                                    let card = self.evolve_stats(owner, *id, sup);
                                    let pending_play=self.queue.jobs.iter().position(|job|matches!(job,Job::ResolvePlay(_,_,entity,_,_) if entity==id)).map(|pos|self.queue.jobs.split_off(pos));
                                    self.before_last_words(|g| {
                                        g.queue(owner, card, *id, "self_evolved");
                                        g.schedule_evolution_listeners(owner);
                                        if sup {
                                            g.queue(owner, card, *id, "self_super_evolved");
                                            g.on_super_evolution(owner, *id, card);
                                        }
                                    });
                                    if let Some(mut jobs) = pending_play {
                                        self.queue.jobs.append(&mut jobs);
                                    }
                                }
                            }
                            "add_attack_restriction" => {
                                if op.duration.as_deref() == Some("permanent") {
                                    u.permanent_lock = true;
                                } else {
                                    u.cannot_attack[if op.duration.as_deref()
                                        == Some("until_end_of_turn")
                                    {
                                        i
                                    } else {
                                        1 - i
                                    }] = true;
                                }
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
                                }
                            }
                            "add_keyword" => u.grant(op.keyword.as_deref().unwrap(), u.storm),
                            "remove_all_abilities" => {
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
                                u.end_curses = 0;
                                u.damage_replace = None;
                                u.banish_at_end = false;
                                u.destroy_at_end = [false; 2];
                                if u.summoned_this_turn {
                                    u.face = false;
                                    u.ready = u.evolved && owner == i && !u.used;
                                }
                                self.granted_words.remove(id);
                                self.granted_immunity.remove(id);
                                self.no_last_words.insert(*id);
                            }
                            "grant_curse" => u.end_curses = u.end_curses.saturating_add(1),
                            "inherit_shikigami" => {
                                let (a, h) = self.fallen_shikigami[i];
                                u.modify_attack(a);
                                u.health += h;
                            }
                            "double_stats" => {
                                self.temporary_attack.remove(&u.entity_id);
                                u.attack_deficit = 0;
                                u.attack *= 2;
                                u.health *= 2;
                                u.wounds = 0;
                            }
                            "set_stats" => {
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
                            "heal_full" => {
                                u.health += u.wounds;
                                u.wounds = 0;
                            }
                            "heal_unit" => {
                                let restored = u.wounds.min(amount);
                                u.health += restored;
                                u.wounds -= restored;
                            }
                            "buff_unit" => {
                                if op.duration.is_some() {
                                    *self.temporary_attack.entry(u.entity_id).or_default() +=
                                        amount;
                                }
                                u.modify_attack(amount);
                                let health = if op.mirror_amount {
                                    amount
                                } else {
                                    op.secondary_amount
                                };
                                u.health += health;
                                if amount > 0 || health > 0 {
                                    let (card, entity) = (u.card_id, u.entity_id);
                                    if self.programs[&card].triggers.contains_key("buffed") {
                                        self.queue(owner, card, entity, "buffed");
                                    }
                                    if self.programs[&card].triggers.contains_key("first_buff")
                                        && owner == self.active()
                                        && self
                                            .queue
                                            .emblem_turn
                                            .insert((entity, "first_buff".into()), self.state.turn)
                                            != Some(self.state.turn)
                                    {
                                        self.queue(owner, card, entity, "first_buff");
                                    }
                                }
                                if health < 0 {
                                    self.life_reduced(owner);
                                }
                            }
                            "damage_unit" => {
                                u.damage(if protected { 0 } else { amount });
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
                            "destroy" => {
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
                            "return_to_hand" => {
                                let u = self.boards[owner].remove(idx);
                                if !u.amulet {
                                    self.follower_left(owner);
                                }
                                if (u.silenced || !self.programs[&u.card_id].banish_on_leave)
                                    && self.state.players[owner].hand.len() < 9
                                {
                                    self.enter_hand(owner, u.card_id);
                                } else {
                                    self.banished[owner].push((u.card_id, u.entity_id));
                                    self.board_banished(owner, u.card_id, u.amulet);
                                }
                            }
                            "banish" | "banish_same_name" => {
                                let u = self.boards[owner].remove(idx);
                                self.banished[owner].push((u.card_id, u.entity_id));
                                self.queue(owner, u.card_id, u.entity_id, "banished_from_board");
                                self.board_banished(owner, u.card_id, u.amulet);
                            }
                            _ => unreachable!("validated operation"),
                        }
                    }
                }
            }
        }
    }
    fn finish_spellboost(&mut self) {
        if let Some(owner) = self.queue.pending_spell.take()
            && self.state.players.iter().all(|p| p.health > 0)
        {
            for n in 0..self.state.players[owner].hand.len() {
                let entity = self.state.players[owner].hand[n].1;
                self.boost_in_hand(owner, entity, 1);
            }
        }
    }
    pub(super) fn resolve(&mut self, mut choice: Option<u8>) -> Result<(), String> {
        while self.winner().is_none() || self.queue.jobs.iter().any(|j| matches!(j, Job::Grave(..)))
        {
            if self.winner().is_some() {
                self.queue.jobs.retain(|j| matches!(j, Job::Grave(..)));
            }
            let Some(job) = self.queue.jobs.pop_front() else {
                self.finish_spellboost();
                self.queue.dead_evolved.clear();
                self.queue.dead_amulets.clear();
                self.queue.costs.clear();
                self.queue.source_boosts.clear();
                self.queue.steps = 0;
                break;
            };
            if !matches!(&job, Job::Trigger(..)) {
                self.queue.steps += 1;
            }
            if self.queue.steps > 512 {
                return Err(format!(
                    "effect resolution exceeded 512 operations at {job:?}"
                ));
            }
            match job {
                Job::OnceEmblem(i, card, entity, id, key) => {
                    self.queue
                        .emblem_turn
                        .insert((id, key.clone()), self.state.turn);
                    let pending = self
                        .queue
                        .jobs
                        .iter()
                        .position(|job| matches!(job,Job::ResolvePlay(_,_,eid,_,_) if *eid==entity))
                        .map(|pos| self.queue.jobs.split_off(pos));
                    self.queue(i, card, entity, &key);
                    if let Some(mut later) = pending {
                        self.queue.jobs.append(&mut later);
                    }
                }
                Job::ResolvePlay(owner, id, entity, trigger, gauge) => {
                    if self.boards[owner]
                        .iter()
                        .any(|u| u.entity_id == entity && u.card_id == id)
                    {
                        let mut later = std::mem::take(&mut self.queue.jobs);
                        if !self.suppress_fanfare(owner, id) {
                            self.queue_play(owner, id, entity, &trigger, gauge);
                        }
                        self.queue.jobs.append(&mut later);
                    }
                }
                Job::PlayDiscount(owner, entity) => {
                    if self.state.players[owner]
                        .hand
                        .iter()
                        .any(|&(id, k)| k == entity && self.programs[&id].play_discount)
                    {
                        *self.turn_discounts.entry(entity).or_default() += 1;
                    }
                }
                Job::SpellListener(owner, id, entity) => {
                    if self.boards[owner]
                        .iter()
                        .any(|u| u.entity_id == entity && u.card_id == id)
                    {
                        self.queue(owner, id, entity, "spell_played");
                    }
                }
                Job::MatchCountdown(owner, entity, played, cost) => {
                    if self.boards.iter().flatten().any(|u| {
                        u.entity_id != played && self.repo.get(u.card_id).unwrap().cost == cost
                    }) && let Some(timer) = self.boards[owner]
                        .iter_mut()
                        .find(|u| u.entity_id == entity)
                        .and_then(|u| u.countdown.as_mut())
                    {
                        *timer = timer.saturating_sub(1);
                        let pending = self
                            .queue
                            .jobs
                            .iter()
                            .position(
                                |job| matches!(job,Job::ResolvePlay(_,_,eid,_,_) if *eid==played),
                            )
                            .map(|pos| self.queue.jobs.split_off(pos));
                        self.collect();
                        if let Some(mut later) = pending {
                            self.queue.jobs.append(&mut later);
                        }
                    }
                }
                Job::SpellCountdown(owner, entity, n) => {
                    if let Some(timer) = self.boards[owner]
                        .iter_mut()
                        .find(|u| u.entity_id == entity)
                        .and_then(|u| u.countdown.as_mut())
                    {
                        *timer = timer.saturating_sub(n);
                        self.collect();
                    }
                }
                Job::SuperHand(owner, id, hand, own, cost) => {
                    self.super_hand(owner, id, hand, own, cost)
                }
                Job::DrawCrest(owner, card, entity, key) => self.queue(owner, card, entity, &key),
                Job::CopyBanished(owner, id) => {
                    self.summon(owner, id);
                }
                Job::ConsumeCrest(owner, id) => {
                    self.emblems[owner].retain(|a| a.entity_id != id);
                    self.queue.emblem_activations.remove(&id);
                }
                Job::EndInvocation(i) => {
                    if self.boards[i].len() < 5
                        && let Some(idx) = self.state.players[i]
                            .deck
                            .iter()
                            .position(|id| self.programs.get(id).is_some_and(|p| p.end_invocation))
                    {
                        let card = self.state.players[i].deck.remove(idx);
                        let (_, buff) = self.take_deck_change(i, idx);
                        self.summon_modified(i, card, buff);
                    }
                }
                Job::ActCrest(owner) => self.owner_emblem_event(owner, "amulet_activated"),
                Job::AnnounceAct(owner, evidence) => self.announce_act(owner, evidence),
                Job::Discount(owner, entity, n) => {
                    if self.state.players[owner]
                        .hand
                        .iter()
                        .any(|item| item.1 == entity)
                    {
                        *self.discounts.entry(entity).or_default() += n;
                    }
                }
                Job::Trigger(id, name) => {
                    self.queue.bindings.clear();
                    self.queue.own_amulet_targets.clear();
                    if let Some(log) = &mut self.queue.trace {
                        log.push(format!("{id}:{name}"));
                    }
                }
                Job::EndLastWords => {
                    self.queue.in_last_words = false;
                    self.collect();
                }
                Job::LastWords => {
                    self.queue.in_last_words = true;
                    // Lethal ends the match before deferred death triggers can draw or summon.
                    if self.state.players.iter().any(|p| p.health <= 0) {
                        self.queue.jobs.clear();
                        break;
                    }
                }
                Job::Grave(i, id, e) => {
                    self.state.players[i].shadows += 1;
                    self.state.players[i].graveyard.push((id, e));
                }
                Job::Effect {
                    owner: i,
                    source,
                    op,
                } => {
                    if op.kind == "replay_source_fanfare" {
                        if let Some(u) = self.boards[i].iter().find(|u| u.entity_id == source) {
                            let id = u.card_id;
                            let before = self.queue.jobs.len();
                            self.queue(i, id, source, "fanfare");
                            self.queue.jobs.rotate_left(before);
                        }
                        continue;
                    }
                    if op.kind == "random_choice" {
                        let indices = (0..op.modes.len())
                            .filter(|idx| {
                                !op.wheel
                                    || !self
                                        .wheels
                                        .get(&source)
                                        .is_some_and(|set| set.contains(idx))
                            })
                            .collect::<Vec<_>>();
                        if indices.is_empty() {
                            continue;
                        }
                        for idx in self
                            .state
                            .rng
                            .sample(&indices, op.target_count.unwrap())
                            .into_iter()
                            .rev()
                        {
                            if op.wheel {
                                self.wheels.entry(source).or_default().insert(idx);
                            }
                            for child in op.modes[idx].1.iter().rev() {
                                self.queue.jobs.push_front(Job::Effect {
                                    owner: i,
                                    source,
                                    op: Box::new(child.clone()),
                                });
                            }
                        }
                        continue;
                    }
                    if !op.modes.is_empty() {
                        if let Some(k) = choice.take() {
                            let id = self.queue.options.remove(k as usize);
                            self.mode_options.remove(k as usize);
                            self.queue.selected.push(id);
                            if self.queue.selected.len() == self.queue.required {
                                let selected = std::mem::take(&mut self.queue.selected);
                                self.queue.required = 0;
                                self.queue.options.clear();
                                self.mode_options.clear();
                                self.state.phase = Phase::Main;
                                if let Some(f) =
                                    self.faiths[i].get_mut("sham_nacha_entwining_faith")
                                {
                                    f.1 += selected.len() as i64;
                                }
                                for (idx, (_, ops)) in op.modes.into_iter().enumerate().rev() {
                                    if selected.contains(&(idx as u64)) {
                                        for child in ops.into_iter().rev() {
                                            self.queue.jobs.push_front(Job::Effect {
                                                owner: i,
                                                source,
                                                op: Box::new(child),
                                            });
                                        }
                                    }
                                }
                                continue;
                            }
                        } else {
                            self.queue.required = (op.target_count.unwrap_or(1)
                                + self.faiths[i]
                                    .get("sham_nacha_entwining_faith")
                                    .map_or(0, |f| f.2))
                            .min(op.modes.len());
                            self.queue.options = (0..op.modes.len() as u64).collect();
                            self.mode_options = op
                                .modes
                                .iter()
                                .map(|(id, _)| format!("choose_one:{id}"))
                                .collect();
                        }
                        self.queue.jobs.push_front(Job::Effect {
                            owner: i,
                            source,
                            op,
                        });
                        self.state.phase = Phase::AwaitingChoice;
                        return Ok(());
                    }
                    let matched=op.spell_key.as_ref().is_none_or(|key|self.queue.bindings.get(key).is_some_and(|cards|matches!(cards.as_slice(),[(_,id)] if self.repo.get(*id).unwrap().card_type=="法术")))&&op.own_amulet_key.as_ref().is_none_or(|key|self.queue.own_amulet_targets.contains(key))&&op.conditions.iter().all(|c|self.condition(i,source,c)) && (op.kind!="target_exists"||!self.candidates(i,source,&op).is_empty());
                    let quantity = op.branches.as_ref().map_or(0, |_| self.amount(i, &op));
                    if let Some([yes, no]) = op.branches {
                        if op.kind == "consume_faith" {
                            let Some(f) = self.faiths[i].get_mut(op.faith_id.as_ref().unwrap())
                            else {
                                continue;
                            };
                            if f.1 < quantity {
                                continue;
                            }
                            f.1 -= quantity;
                        }
                        if op.kind == "earth_rite" {
                            let Some(u) =
                                self.boards[i].iter_mut().find(|u| u.earth_sigil_count > 0)
                            else {
                                continue;
                            };
                            let Some(left) = u.earth_sigil_count.checked_sub(quantity as u32)
                            else {
                                continue;
                            };
                            u.earth_sigil_count = left;
                            for &(card, entity) in &self.state.players[i].hand {
                                if self.programs[&card].rite_discount {
                                    self.queue.jobs.push_back(Job::Discount(i, entity, 1));
                                }
                            }
                            if left == 0 {
                                u.destroyed = true;
                                self.collect();
                            }
                        }
                        if op.kind == "necromancy" {
                            let Some(left) =
                                self.state.players[i].shadows.checked_sub(quantity as usize)
                            else {
                                continue;
                            };
                            self.state.players[i].shadows = left;
                        }
                        if op.kind == "repeat" {
                            if quantity > 100 {
                                return Err("repeat exceeds 100".into());
                            }
                            for _ in 0..quantity {
                                for child in yes.iter().rev() {
                                    self.queue.jobs.push_front(Job::Effect {
                                        owner: i,
                                        source,
                                        op: Box::new(child.clone()),
                                    });
                                }
                            }
                            continue;
                        }
                        for child in (if matched { yes } else { no }).into_iter().rev() {
                            self.queue.jobs.push_front(Job::Effect {
                                owner: i,
                                source,
                                op: Box::new(child),
                            });
                        }
                        continue;
                    }
                    if !matched {
                        continue;
                    }
                    let mut ids = self.candidates(i, source, &op);
                    if let Some(key) = &op.exclude_bound_key
                        && let Some(bound) = self.queue.bindings.get(key)
                    {
                        ids.retain(|id| !bound.iter().any(|(other, _)| other == id));
                    }
                    if op.requires_full_target_count && ids.len() < op.target_count.unwrap_or(1) {
                        continue;
                    }
                    if op.is_selected() && !ids.is_empty() {
                        if let Some(index) = choice.take() {
                            let selected = *self
                                .queue
                                .options
                                .get(index as usize)
                                .ok_or("invalid choice index")?;
                            if !ids.contains(&selected) {
                                return Err("stale target".into());
                            }
                            self.queue.selected.push(selected);
                            if self.queue.selected.len()
                                < op.target_count.unwrap_or(1).min(ids.len())
                            {
                                self.queue.options.retain(|&x| x != selected);
                                self.queue.jobs.push_front(Job::Effect {
                                    owner: i,
                                    source,
                                    op,
                                });
                                return Ok(());
                            }
                            ids = std::mem::take(&mut self.queue.selected);
                            self.queue.required = 0;
                            self.queue.options.clear();
                            self.state.phase = Phase::Main;
                        } else {
                            self.queue.required = op.target_count.unwrap_or(1).min(ids.len());
                            self.queue.options = ids;
                            self.queue.jobs.push_front(Job::Effect {
                                owner: i,
                                source,
                                op,
                            });
                            self.state.phase = Phase::AwaitingChoice;
                            return Ok(());
                        }
                    } else if op.target.starts_with("random_") && !ids.is_empty() {
                        let count = if op.crest_target_count {
                            self.emblems[i].len()
                        } else if op.other_board_count {
                            self.boards[i]
                                .iter()
                                .filter(|u| u.entity_id != source)
                                .count()
                        } else {
                            op.target_count.unwrap_or(1)
                        }
                        .min(ids.len());
                        ids = self.state.rng.sample(&ids, count);
                    }
                    if let Some(key) = &op.target_key {
                        if op.target == "previous_target" {
                            let Some(bound) = self.queue.bindings.get(key) else {
                                continue;
                            };
                            if op.kind == "remove_last_words" {
                                self.no_last_words.extend(bound.iter().map(|&(id, _)| id));
                                continue;
                            }
                            if op.kind == "add_random_keywords" {
                                for (id, _) in bound {
                                    if self.state.players[i].hand.iter().any(|h| h.1 == *id) {
                                        let selected =
                                            self.state.rng.sample(&op.keywords, op.amount as usize);
                                        self.hand_keywords.entry(*id).or_default().extend(selected);
                                    }
                                }
                                continue;
                            }
                            if op.kind == "add_keyword" {
                                for (id, _) in bound {
                                    if self.state.players[i].hand.iter().any(|h| h.1 == *id) {
                                        self.hand_keywords
                                            .entry(*id)
                                            .or_default()
                                            .push(op.keyword.clone().unwrap());
                                    }
                                }
                            }
                            if op.kind == "copy_to_hand" {
                                for (_, card) in bound.clone() {
                                    self.enter_hand(i, card);
                                }
                                continue;
                            }
                            if op.kind == "summon_copy" {
                                for (_, card) in bound.clone() {
                                    self.summon(i, card);
                                }
                                continue;
                            }
                            if op.kind == "banish_same_name" {
                                let Some(&(_, card)) = bound.first() else {
                                    continue;
                                };
                                let name = &self.repo.get(card).unwrap().name;
                                ids = self.boards[1 - i]
                                    .iter()
                                    .filter(|u| {
                                        !u.amulet && self.repo.get(u.card_id).unwrap().name == *name
                                    })
                                    .map(|u| u.entity_id)
                                    .collect();
                            } else {
                                ids = bound.iter().map(|&(id, _)| id).collect();
                            }
                        } else if matches!(op.kind.as_str(), "discard" | "select_targets")
                            && op.target == "own_hand"
                        {
                            let bound = ids
                                .iter()
                                .filter_map(|id| {
                                    self.state.players[i]
                                        .hand
                                        .iter()
                                        .find(|h| h.1 == *id)
                                        .map(|h| (*id, h.0))
                                })
                                .collect();
                            self.queue.bindings.insert(key.clone(), bound);
                        } else if op.kind != "summon" {
                            let bound = ids
                                .iter()
                                .filter_map(|id| {
                                    self.boards
                                        .iter()
                                        .flatten()
                                        .find(|u| u.entity_id == *id)
                                        .map(|u| (*id, u.card_id))
                                })
                                .collect();
                            self.queue.bindings.insert(key.clone(), bound);
                        }
                    }
                    let mut op = op;
                    if op.fusion_names {
                        op.amount = self
                            .fused
                            .get(&source)
                            .into_iter()
                            .flatten()
                            .map(|(id, _)| &self.repo.get(*id).unwrap().name)
                            .collect::<std::collections::BTreeSet<_>>()
                            .len() as i64;
                    }
                    if op.kind == "heal_unit_and_leader" {
                        let Some(u) = self.boards[i].iter_mut().find(|u| u.entity_id == source)
                        else {
                            continue;
                        };
                        op.amount = std::mem::take(&mut u.wounds);
                        u.health += op.amount;
                        op.kind = "heal_leader".into();
                        op.target = "own_leader".into();
                    }
                    if op.copy_source_stats {
                        let Some(u) = self.boards[i].iter().find(|u| u.entity_id == source) else {
                            continue;
                        };
                        op.attack = Some(u.attack);
                        op.health = Some(u.health);
                    }
                    if let Some(base) = op.boost_amount {
                        op.amount = base
                            + self
                                .queue
                                .source_boosts
                                .get(&source)
                                .copied()
                                .unwrap_or_default();
                    }
                    if op.negative_source_attack {
                        op.secondary_amount = -self.boards[i]
                            .iter()
                            .find(|u| u.entity_id == source)
                            .map_or(0, |u| u.attack.max(0));
                    }
                    if op.source_attack {
                        op.amount = self.boards[i]
                            .iter()
                            .find(|u| u.entity_id == source)
                            .map_or(0, |u| u.attack.max(0));
                    }
                    if op.use_source_cost {
                        op.amount = self.queue.costs.get(&source).copied().unwrap_or_default();
                    }
                    self.perform(i, &op, &ids);
                    if !self.queue.in_last_words {
                        self.collect();
                        if self.state.players.iter().any(|p| p.health <= 0) {
                            self.queue.jobs.retain(|job| matches!(job, Job::Grave(..)));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl Unit {
    pub(super) fn modify_attack(&mut self, delta: i64) {
        let raw = self.attack + self.attack_deficit + delta;
        self.attack = raw.max(0);
        self.attack_deficit = raw.min(0);
    }
    fn grant(&mut self, keyword: &str, storm: bool) {
        match keyword {
            "守护" => self.ward = true,
            "疾驰" => {
                self.storm = true;
                if !self.used {
                    self.face = true;
                    self.ready = true;
                }
            }
            "灵气" => self.aura = true,
            "威慑" => self.intimidate = true,
            "必杀" | "毁灭" => self.bane = true,
            "吸血" | "虹吸" => self.drain = true,
            "屏障" => {
                if self.barrier {
                    self.extra_barriers += 1;
                }
                self.barrier = true;
            }
            "突进" => {
                if !self.used {
                    self.ready = true;
                    self.face = storm;
                }
                self.granted_rush = true;
            }
            _ => unreachable!("validated keyword"),
        }
    }
    pub(super) fn attackable(&self) -> bool {
        !self.amulet && !self.ambush && !self.intimidate
    }
    fn damage(&mut self, value: i64) -> i64 {
        let value = match self.damage_replace {
            Some((threshold, replacement)) if value >= threshold => replacement,
            _ => value,
        };
        if value < 0 {
            return 0;
        }
        if self.barrier {
            if self.extra_barriers == 0 {
                self.barrier = false;
            } else {
                self.extra_barriers -= 1;
            }
            return 0;
        }
        let actual = value.min(self.health.max(0));
        self.wounds += actual;
        self.health -= actual;
        self.survived_hit |= actual > 0 && self.health > 0;
        actual
    }
    pub(super) fn hit(&mut self, amount: i64, bane: bool, protected: bool) -> i64 {
        if protected {
            return self.damage(0);
        }
        let actual = self.damage(amount);
        if bane {
            self.health = 0
        }
        actual
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(repo: &Repository) -> Battle<'_> {
        let ids: Vec<_> = repo
            .training_pool(Some(2), None)
            .iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect();
        Battle::new(repo, 17, [2, 2], [ids.clone(), ids], false).unwrap()
    }
    fn effect(kind: &str, target: &str) -> Job {
        Job::Effect {
            owner: 0,
            source: 0,
            op: serde_json::from_value(json!({"kind":kind,"target":target,"amount":1})).unwrap(),
        }
    }
    #[test]
    fn lethal_only_suppresses_later_death_batches() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for lethal_before_batch in [true, false] {
            let mut g = game(&repo);
            g.state.players[1].health = 1;
            let before = g.state.players[0].hand.len();
            let lethal = effect("damage_leader", "enemy_leader");
            let jobs = if lethal_before_batch {
                [lethal, Job::LastWords]
            } else {
                [Job::LastWords, lethal]
            };
            g.queue.jobs.extend(jobs);
            g.queue.jobs.push_back(effect("draw", "own_leader"));
            g.queue.jobs.push_back(Job::LastWords);
            g.queue.jobs.push_back(effect("draw", "own_leader"));
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[1].health, 0);
            assert_eq!(
                g.state.players[0].hand.len(),
                before + usize::from(!lethal_before_batch)
            );
        }
    }
    #[test]
    fn choice_rejects_invalid_index_and_resumes_once() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = game(&repo);
        let id = g.state.players[1].hand[0].0;
        g.summon(1, id).unwrap();
        g.queue.jobs.push_back(effect("destroy", "enemy_unit"));
        g.resolve(None).unwrap();
        let state = json!(g);
        assert!(g.apply(g.active(), Action::Choose(9)).is_err());
        assert_eq!(json!(g), state);
        g.apply(g.active(), Action::Choose(0)).unwrap();
        assert!(g.boards[1].is_empty());
        assert!(g.queue.jobs.is_empty());
        assert!(g.queue.options.is_empty());
    }

    #[test]
    fn return_to_hand_resets_unit_or_banishes_on_overflow() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for full in [false, true] {
            let mut g = game(&repo);
            let id = g.state.players[1].hand[0].0;
            let old = g.summon(1, id).unwrap();
            if full {
                while g.state.players[1].hand.len() < 9 {
                    g.enter_hand(1, id);
                }
            }
            let fresh = g.state.next_entity_id;
            g.queue
                .jobs
                .push_back(effect("return_to_hand", "enemy_unit"));
            g.resolve(None).unwrap();
            g.apply(g.active(), Action::Choose(0)).unwrap();
            assert!(g.boards[1].is_empty());
            assert!(g.state.players[1].graveyard.is_empty());
            if full {
                assert_eq!(g.banished[1], vec![(id, old)]);
                assert_eq!(g.state.next_entity_id, fresh);
            } else {
                assert_eq!(g.state.players[1].hand.last(), Some(&(id, fresh)));
                assert!(g.banished[1].is_empty());
            }
        }
    }

    #[test]
    fn multiple_targets_are_distinct_and_damage_is_deferred() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = game(&repo);
        let id = g.state.players[1].hand[0].0;
        let a = g.summon(1, id).unwrap();
        let b = g.summon(1, id).unwrap();
        let mut job = effect("destroy", "enemy_unit");
        if let Job::Effect { op, .. } = &mut job {
            op.target_count = Some(2);
        }
        g.queue.jobs.push_back(job);
        g.resolve(None).unwrap();
        assert_eq!(g.queue.options, [a, b]);
        g.apply(g.active(), Action::Choose(1)).unwrap();
        assert_eq!(g.queue.options, [a]);
        assert_eq!(g.boards[1].len(), 2);
        g.apply(g.active(), Action::Choose(0)).unwrap();
        assert!(g.boards[1].is_empty());
        assert!(g.queue.selected.is_empty());
    }

    fn structured(repo: &Repository) -> Battle<'_> {
        let book = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let mut g = game(repo);
        g.programs = std::sync::Arc::new(book.compile(repo));
        g
    }
    #[test]
    fn attack_lethal_stops_before_combat() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10851120).unwrap();
        g.boards[i][0].ready = true;
        g.boards[i][0].face = true;
        g.state.players[1 - i].health = 1;
        g.apply(i, Action::Attack(id, None)).unwrap();
        assert_eq!(g.winner(), Some(i));
        assert_eq!(g.attacks[i], 1);
        assert!(!g.boards[i][0].used);
        assert_eq!(g.state.players[i].health, 19);
    }
    #[test]
    fn end_of_turn_tokens_and_evolution_points() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let ep = g.state.players[i].evolution_points;
        g.summon(i, 90011120).unwrap();
        let ghost = g.summon(i, 90051130).unwrap();
        g.summon(i, 90071120).unwrap();
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.evolutions[i], 1);
        assert!(g.boards[i][0].evolved);
        assert_eq!(g.state.players[i].evolution_points, ep);
        assert_eq!(g.banished[i], [(90051130, ghost)]);
        assert_eq!(g.boards[i].len(), 2);
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert_eq!(g.boards[i].len(), 1);
        assert_eq!(g.state.players[i].graveyard[0].0, 90071120);
    }
    #[test]
    fn temporary_attack_bonus_expires() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10942110).unwrap();
        let base = g.boards[i][0].attack;
        g.apply(i, Action::Attack(id, None)).unwrap();
        assert_eq!(g.boards[i][0].attack, base);
        g.apply(i, Action::EndTurn).unwrap();
        g.apply(1 - i, Action::EndTurn).unwrap();
        g.apply(i, Action::Attack(id, None)).unwrap();
        assert_eq!(g.boards[i][0].attack, base + 1);
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.boards[i][0].attack, base);
    }

    #[test]
    fn stacked_barriers_and_zero_contact() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = game(&repo);
        let id = g.state.players[1].hand[0].0;
        g.summon(1, id).unwrap();
        let u = &mut g.boards[1][0];
        u.barrier = true;
        u.extra_barriers = 1;
        assert_eq!(u.hit(3, false, true), 0);
        assert!(u.barrier);
        assert_eq!(u.hit(0, false, false), 0);
        assert!(!u.barrier);
    }
    #[test]
    fn summoned_keyword_and_snapshot_copy() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10821130, 100, "fanfare");
        g.resolve(None).unwrap();
        assert!(g.boards[i][0].granted_rush);
        let card = g.boards[i][0].card_id;
        g.queue(1 - i, 10652310, 101, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert!(g.boards[i].is_empty());
        assert_eq!(g.boards[1 - i][0].card_id, card);
        assert!(!g.boards[1 - i][0].granted_rush);
    }

    #[test]
    fn conditional_draw_sees_updated_max_pp() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for pp in [8, 9, 10] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].max_mana = pp;
            let original = g.state.players[i].hand.len();
            g.queue(i, 10042310, 111, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[i].max_mana, (pp + 1).min(10));
            assert_eq!(
                g.state.players[i].hand.len(),
                original + usize::from(pp >= 9)
            );
        }
    }
    #[test]
    fn evolution_listener_waits_until_discard_resolves() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let book = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let mut g = structured(&repo);
        g.reductions = book.reductions.clone();
        let i = g.active();
        g.enter_hand(i, 10612310);
        let entity = g.state.players[i].hand.last().unwrap().1;
        g.queue(i, 10502110, 111, "evolve");
        g.schedule_evolution_listeners(i);
        g.resolve(None).unwrap();
        assert_eq!(g.queue.required, 3);
        for _ in 0..3 {
            assert!(!g.discounts.contains_key(&entity));
            g.apply(i, Action::Choose(0)).unwrap();
        }
        assert_eq!(g.discounts.get(&entity), Some(&1));
    }
    #[test]
    fn return_and_filtered_draw_preserve_deck_size_and_class() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let before = g.state.players[i].deck.len();
        g.queue(i, 10021310, 111, "play");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.state.players[i].deck.len(), before - 1);
        for (id, _) in g.state.players[i].hand.iter().rev().take(2) {
            assert_eq!(repo.get(*id).unwrap().class_id, 2);
        }
    }

    #[test]
    fn spellboost_payable_cost_and_drawn_cards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].mana = 10;
        g.state.players[i].max_mana = 10;
        g.enter_hand(i, 10832310);
        g.enter_hand(i, 10032120);
        let entity = g.state.players[i].hand[1].1;
        let original = g.cost(10032120, entity);
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.spellboosts[&entity], 2);
        assert_eq!(g.cost(10032120, entity), (original - 2).max(0));
        let mana = g.state.players[i].mana;
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(
            i64::from(mana - g.state.players[i].mana),
            (original - 2).max(0)
        );
        assert!(!g.spellboosts.contains_key(&entity));
    }
    #[test]
    fn conditional_branch_and_dependent_token() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10512110).unwrap();
        g.played[i] = 5;
        g.queue(i, 10512110, source, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        assert!(g.boards[i].iter().all(|unit| unit.evolved));
        assert_eq!(g.evolutions[i], 2);
    }

    #[test]
    fn exact_summon_copies_stats_but_keeps_distinct_ids() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let original = g.summon(i, 10711110).unwrap();
        g.boards[i][0].health = 8;
        g.queue(i, 10711110, original, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        let duplicate = &mut g.boards[i][1];
        assert_ne!(duplicate.entity_id, original);
        assert_eq!(duplicate.health, 8);
        assert_eq!(duplicate.damage(6), 3);
        assert_eq!(duplicate.health, 5);
        assert_eq!(g.boards[i][0].health, 8);
    }
    #[test]
    fn attack_limit_and_barrier_on_declaration() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 11061120).unwrap();
        assert!(!g.boards[i][0].barrier);
        let target = g.summon(1 - i, 10711110).unwrap();
        g.boards[1 - i][0].health = 20;
        for n in 1..=2 {
            g.apply(i, Action::Attack(source, Some(target))).unwrap();
            assert_eq!(g.boards[i][0].attacks_made, n);
            assert_eq!(g.boards[i][0].used, n == 2);
        }
        assert!(!g.legal().contains(&Action::Attack(source, Some(target))));
    }

    #[test]
    fn granted_rush_is_retained_when_played_from_hand() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].mana = 10;
        g.state.players[i].max_mana = 10;
        g.queue(i, 10722310, 123, "play");
        g.resolve(None).unwrap();
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert!(g.boards[i][0].ready);
        assert!(!g.boards[i][0].face);
    }
    #[test]
    fn restriction_on_older_unit_ends_after_its_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = game(&repo);
        let i = g.active();
        let card = g.state.players[i].hand[0].0;
        let id = g.summon(i, card).unwrap();
        g.apply(i, Action::EndTurn).unwrap();
        g.apply(1 - i, Action::EndTurn).unwrap();
        g.boards[i][0].cannot_attack[i] = true;
        g.evolve_stats(i, id, false);
        assert!(!g.boards[i][0].face);
        assert!(!g.legal().contains(&Action::Attack(id, None)));
        g.apply(i, Action::EndTurn).unwrap();
        assert!(g.boards[i][0].ready);
        assert!(!g.boards[i][0].cannot_attack[i]);
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.legal().contains(&Action::Attack(id, None)));
    }

    #[test]
    fn amulet_expires_before_turn_draw() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10662210).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(4));
        assert!(!g.boards[i][0].attackable());
        assert!(!g.legal().contains(&Action::Attack(id, None)));
        g.boards[i][0].countdown = Some(1);
        g.state.players[i].hand.clear();
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(1));
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.boards[i].is_empty());
        assert_eq!(g.state.players[i].graveyard, vec![(10662210, id)]);
        assert_eq!(g.state.players[i].hand.len(), 3);
    }
    #[test]
    fn spell_advances_only_friendly_flag() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for side in 0..2 {
            g.summon(side, 90021210).unwrap();
        }
        g.state.players[i].hand = vec![(10722310, 999)];
        g.state.players[i].mana = 10;
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(6));
        assert_eq!(g.boards[1 - i][0].countdown, Some(7));
    }

    #[test]
    fn lethal_countdown_skips_draw() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 90021210).unwrap();
        g.boards[i][0].countdown = Some(1);
        g.state.players[1 - i].health = 2;
        g.apply(i, Action::EndTurn).unwrap();
        let before = g.state.players[i].deck.len();
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert_eq!(g.winner(), Some(i));
        assert_eq!(g.state.players[i].deck.len(), before);
    }
    #[test]
    fn rush_grant_recomputes_leader_permission() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10702110).unwrap();
        let unit = &mut g.boards[i][0];
        unit.face = true;
        unit.grant("突进", false);
        assert!(unit.ready && !unit.face);
        unit.grant("突进", true);
        assert!(unit.face);
    }

    #[test]
    fn printed_japanese_text_overrides_inferred_ward_and_copy_surcharge() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10851110).unwrap();
        assert!(!g.boards[i][0].ward);
        assert!(g.programs[&10851110].ignores_ward);
        assert!(g.legal().contains(&Action::Attack(source, None)));
        g.state.players[1 - i].hand = vec![(10702110, 999)];
        for trigger in ["fanfare", "evolve"] {
            g.queue(i, 10912120, 123, trigger);
            g.resolve(None).unwrap();
            let &(card, entity) = g.state.players[i].hand.last().unwrap();
            assert_eq!(card, 10702110);
            assert_eq!(g.cost(card, entity), repo.get(card).unwrap().cost);
        }
    }

    #[test]
    fn activation_requires_mana_and_is_once_per_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10062210).unwrap();
        let action = Action::ActivateAmulet(id);
        g.state.players[i].mana = 0;
        assert!(g.apply(i, action).is_err());
        assert_eq!(g.boards[i][0].countdown, Some(4));
        g.state.players[i].mana = 2;
        g.apply(i, action).unwrap();
        assert_eq!(g.state.players[i].mana, 1);
        assert_eq!(g.boards[i][0].countdown, Some(3));
        assert!(!g.legal().contains(&action));
        g.apply(i, Action::EndTurn).unwrap();
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.legal().contains(&action));
    }

    #[test]
    fn merging_evidence_banishes_old_card_and_heals() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 15;
        let old = g.summon(i, 11003210).unwrap();
        let new = g.summon(i, 90001210).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 17);
        assert_eq!(g.banished[i], [(11003210, old)]);
        assert_eq!(g.boards[i][0].evidence_count, 2);
        g.state.players[i].mana = 1;
        g.apply(i, Action::ActivateAmulet(new)).unwrap();
        assert_eq!(g.boards[i][0].evidence_count, 1);
    }

    #[test]
    fn targeted_activation_waits_for_confirmation() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10162210).unwrap();
        g.summon(i, 10702110).unwrap();
        let initial = g.boards[i][1].attack;
        g.state.players[i].mana = 2;
        g.apply(i, Action::ActivateAmulet(id)).unwrap();
        assert_eq!(g.state.players[i].mana, 2);
        assert_eq!(g.boards[i][0].activated_turn, None);
        assert!(g.apply(i, Action::Choose(1)).is_err());
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.state.players[i].mana, 1);
        assert_eq!(g.boards[i][1].attack, initial + 1);
        assert_eq!(g.boards[i][0].activated_turn, Some(g.state.turn));
    }
    #[test]
    fn duplicate_banish_preserves_first_occurrence_and_order() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10702110, 10702110, 10711110, 10711110, 10702110];
        let id = g.summon(i, 10303210).unwrap();
        g.queue(i, 10303210, id, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck, [10702110, 10711110]);
        assert_eq!(g.banished[i], [(10702110, 0), (10711110, 0), (10702110, 0)]);
    }

    #[test]
    fn simultaneous_last_words_share_targets_until_batch_end() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for id in [10961210, 10661210] {
            g.summon(i, id).unwrap();
            g.boards[i].last_mut().unwrap().countdown = Some(0);
        }
        g.summon(1 - i, 10831120).unwrap();
        let mut reference = g.state.rng.clone();
        for _ in 0..2 {
            reference.randbelow(1);
        }
        g.collect();
        g.resolve(None).unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.state.rng.randbelow(1000000), reference.randbelow(1000000));
    }

    #[test]
    fn removing_ward_keeps_evolution_attack() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10544110).unwrap();
        let enemy = g.summon(1 - i, 10702110).unwrap();
        assert!(g.boards[i][0].ward);
        g.evolve_stats(i, id, true);
        g.queue(i, 10544110, id, "evolve");
        g.resolve(None).unwrap();
        assert!(!g.boards[i][0].ward && g.boards[i][0].intimidate);
        assert!(g.legal().contains(&Action::Attack(id, Some(enemy))));
        assert!(!g.legal().contains(&Action::Attack(id, None)));
    }
    #[test]
    fn three_random_keywords_without_replacement() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10603110).unwrap();
        g.queue(i, 10603110, id, "fanfare");
        g.resolve(None).unwrap();
        let u = &g.boards[i][0];
        assert_eq!(
            [u.storm, u.intimidate, u.aura, u.bane, u.drain, u.barrier]
                .into_iter()
                .filter(|v| *v)
                .count(),
            3
        );
    }

    #[test]
    fn lethal_turn_end_keeps_active_player() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10544110).unwrap();
        g.evolve_stats(i, id, true);
        g.state.players[1 - i].health = 6;
        let turn = g.state.turn;
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.state.turn, turn);
        assert_eq!(g.active(), i);
        assert_eq!(g.winner(), Some(i));
    }

    #[test]
    fn distributed_damage_allocates_before_barrier_reduction() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(1 - i, 10702110).unwrap();
        g.boards[1 - i][0].health = 2;
        g.boards[1 - i][0].barrier = true;
        let op:Op=serde_json::from_value(serde_json::json!({"kind":"distribute_damage","target":"all_enemy_units","include_leader":true,"amount":5})).unwrap();
        g.perform(i, &op, &[]);
        assert_eq!(g.boards[1 - i][0].health, 2);
        assert!(!g.boards[1 - i][0].barrier);
        assert_eq!(g.state.players[1 - i].health, 17);
    }

    // Exercise compiled token and non-collectible programs without changing deck legality.
    // This checks queue and zone invariants, not the semantics of every effect branch.
    #[test]
    fn compiled_triggers_terminate_and_preserve_zone_limits() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let base = structured(&repo);
        let i = base.active();
        let mut checked = 0;
        for (&card, program) in base.programs.iter() {
            for trigger in program.triggers.keys() {
                for populated in [false, true] {
                    let mut g = base.clone();
                    if populated {
                        for owner in [i, 1 - i] {
                            g.summon(owner, 10702110).unwrap();
                            g.summon(owner, 10711110).unwrap();
                        }
                    }
                    let source = if repo.get(card).unwrap().card_type == "法术"
                        || matches!(
                            trigger.as_str(),
                            "countdown_expired" | "last_words" | "banished_from_board"
                        ) {
                        let entity = g.state.next_entity_id;
                        g.state.next_entity_id += 1;
                        entity
                    } else {
                        g.summon(i, card).unwrap()
                    };
                    g.queue(i, card, source, trigger);
                    let mut choice = None;
                    for _ in 0..32 {
                        g.resolve(choice)
                            .unwrap_or_else(|err| panic!("{card}:{trigger}: {err}"));
                        if g.state.phase != Phase::AwaitingChoice {
                            break;
                        }
                        assert!(!g.queue.options.is_empty(), "{card}:{trigger}");
                        choice = Some(0);
                    }
                    assert!(g.state.phase != Phase::AwaitingChoice, "{card}:{trigger}");
                    assert!(
                        g.winner().is_some() || g.queue.jobs.is_empty(),
                        "{card}:{trigger}"
                    );
                    for owner in [i, 1 - i] {
                        assert!(
                            g.boards[owner].len() <= 5 && g.state.players[owner].hand.len() <= 9,
                            "{card}:{trigger}"
                        );
                    }
                    checked += 1;
                }
            }
        }
        eprintln!("trigger fixtures checked: {checked}");
    }

    fn scripted(g: &mut Battle<'_>, raw: serde_json::Value) {
        let op = Op::parse(&raw).expect("valid rule");
        g.queue.jobs.push_back(Job::Effect {
            owner: g.active(),
            source: 999,
            op: Box::new(op),
        });
        g.resolve(None).unwrap();
    }
    #[test]
    fn choice_order_and_shadow_cost() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        scripted(
            &mut g,
            serde_json::json!({"kind":"choose_one","choose_count":2,"options":[
{"id":"earn","operations":[{"kind":"add_shadows","target":"own_leader","amount":4}]},
{"id":"spend","operations":[{"kind":"necromancy","amount":4,"operations":[{"kind":"damage_leader","target":"enemy_leader","amount":3}]}]}]}),
        );
        g.apply(i, Action::Choose(1)).unwrap();
        assert_eq!(g.mode_options, ["choose_one:earn"]);
        assert!(g.apply(i, Action::Choose(1)).is_err());
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.state.players[i].shadows, 0);
        assert_eq!(g.state.players[1 - i].health, 17);
        assert!(g.mode_options.is_empty());
    }
    #[test]
    fn repeated_destruction_snapshots_count() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for _ in 0..3 {
            g.summon(1 - i, 10702110).unwrap();
        }
        scripted(
            &mut g,
            serde_json::json!({"kind":"repeat","amount":{"type":"opponent_board_count"},"operations":[{"kind":"destroy","target":"random_enemy_unit"}]}),
        );
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.destroyed_followers[1 - i].len(), 3);
    }
    #[test]
    fn reanimation_uses_history_without_removing_graveyard_cards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10702110).unwrap();
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        scripted(&mut g, serde_json::json!({"kind":"reanimate","amount":10}));
        assert_eq!(g.boards[i][0].card_id, 10702110);
        assert_ne!(g.boards[i][0].entity_id, id);
        assert_eq!(g.state.players[i].graveyard, [(10702110, id)]);
        assert_eq!(g.state.players[i].shadows, 1);
    }

    #[test]
    fn replacement_does_not_repeat_last_words() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let old = g.summon(i, 90051140).unwrap();
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        let new = g.boards[i][0].entity_id;
        assert_ne!(old, new);
        assert!(g.no_last_words.contains(&new));
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert!(g.boards[i].is_empty());
        assert_eq!(g.destroyed_followers[i], [90051140, 90051140]);
    }
    #[test]
    fn combo_and_other_followers_use_distinct_counts() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let roach = g.summon(i, 10113140).unwrap();
        g.played[i] = 4;
        let initial = g.boards[i][0].attack;
        g.queue(i, 10113140, roach, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].attack, initial + 4);
        g.summon(i, 10002210).unwrap();
        let exella = g.summon(i, 10253120).unwrap();
        let initial = g.boards[i][2].attack;
        g.queue(i, 10253120, exella, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][2].attack, initial + 1);
    }
    #[test]
    fn destruction_counts_other_cards_including_amulets_before_removal() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (card, timing) in [(10371110, "fanfare"), (10374110, "super_evolve")] {
            let mut g = structured(&repo);
            let i = g.active();
            let entity = g.summon(i, card).unwrap();
            let old = g.boards[i][0].clone();
            g.summon(i, 10002210).unwrap();
            g.summon(i, 10071130).unwrap();
            let hp = g.state.players[1 - i].health;
            g.queue(i, card, entity, timing);
            g.resolve(None).unwrap();
            assert_eq!(g.boards[i].len(), 1);
            let u = &g.boards[i][0];
            assert_eq!(u.entity_id, entity);
            if card == 10371110 {
                assert_eq!((u.attack, u.health), (old.attack + 2, old.health + 2));
            } else {
                assert_eq!(g.state.players[1 - i].health, hp - 2);
            }
        }
    }
    #[test]
    fn hand_size_heal_counts_new_draw() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10071130, 992)];
        g.state.players[i].deck = vec![10071130];
        g.state.players[i].health = 10;
        g.queue(i, 10111130, 991, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 12);
    }
    #[test]
    fn fairy_count_increases_both_stats() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let entity = g.summon(i, 10114130).unwrap();
        g.state.players[i].hand = vec![(90011110, 991), (10071130, 992), (90011110, 993)];
        let old = g.boards[i][0].clone();
        g.queue(i, 10114130, entity, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(
            (g.boards[i][0].attack, g.boards[i][0].health),
            (old.attack + 2, old.health + 2)
        );
        g.summon(1 - i, 10071130).unwrap();
        g.queue(i, 10114130, entity, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 7);
    }
    #[test]
    fn debuff_below_zero_offsets_later_buffs() {
        let mut unit = Unit {
            attack: 2,
            ..Default::default()
        };
        unit.modify_attack(-3);
        assert_eq!(unit.attack, 0);
        unit.modify_attack(3);
        assert_eq!(unit.attack, 2);
    }
    #[test]
    fn transformed_spell_listener_does_not_damage_enemies() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10571120).unwrap();
        g.summon(1 - i, 10071130).unwrap();
        g.spell_listeners(i);
        g.boards[i][0].card_id = 10071130;
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 9);
    }
    #[test]
    fn repeated_redraw_checks_current_cost_and_hits_enemy_side() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck.clear();
        g.state.players[i].hand = (991..995).map(|n| (10071130, n)).collect();
        let cond = Condition::ControllerHandSameCurrentCostCountAtLeast { value: 4 };
        assert!(g.condition(i, 999, &cond));
        g.discounts.insert(991, 1);
        assert!(!g.condition(i, 999, &cond));
        g.summon(1 - i, 10071130).unwrap();
        g.state.players[1 - i].health = 20;
        g.queue(i, 10554120, 999, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 12);
        assert_eq!(g.boards[1 - i][0].health, 1);
        assert_eq!(g.state.players[i].hand.len(), 4);
        g.queue(i, 10554120, 999, "super_evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 4);
    }
    #[test]
    fn redraw_hand_replaces_entities_and_resets_modifiers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck.clear();
        g.state.players[i].hand.clear();
        g.queue(i, 10932120, 999, "fanfare");
        g.resolve(None).unwrap();
        assert!(g.state.players[i].hand.is_empty());
        g.state.players[i].hand = vec![(10071130, 991), (10544110, 992)];
        g.discounts.insert(991, 2);
        g.queue(i, 10932120, 999, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand.len(), 2);
        assert!(
            g.state.players[i]
                .hand
                .iter()
                .all(|h| h.1 != 991 && h.1 != 992)
        );
        assert!(!g.discounts.contains_key(&991));
        assert!(g.state.players[i].deck.is_empty());
    }
    #[test]
    fn bane_draw_recognizes_normalized_keyword() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10071130, 10544110];
        scripted(
            &mut g,
            serde_json::json!({"kind":"draw_filtered","target":"own_leader","amount":1,"card_type_filter":"随从","class_id_filter":7,"deck_ability_filter":"毁灭"}),
        );
        assert_eq!(g.state.players[i].deck, [10544110]);
    }
    #[test]
    fn evidence_draw_uses_base_cost_threshold() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90001210, 993)];
        g.state.players[i].deck = vec![90001210, 10544110];
        g.queue(i, 11042310, 991, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck, [90001210]);
        assert_eq!(g.state.players[i].hand[0].0, 10544110);
    }
    #[test]
    fn evidence_discard_only_draws_from_matching_hand_cards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let ops = g.programs[&11043110].triggers["fanfare"].clone();
        g.state.players[i].hand = vec![(10544110, 992)];
        assert!(!g.condition(i, 991, &ops[0].conditions[0]));
        g.state.players[i].hand.push((90001210, 993));
        assert!(g.condition(i, 991, &ops[0].conditions[0]));
        g.queue(i, 11043110, 991, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand, [(10544110, 992)]);
        assert!(g.state.players[i].graveyard.contains(&(90001210, 993)));
    }
    #[test]
    fn spell_discard_requires_another_spell() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let ops = g.programs[&10521310].triggers["play"].clone();
        g.state.players[i].hand = vec![(10521310, 991), (10544110, 992)];
        assert!(!g.valid_targets(i, 991, &ops));
        g.state.players[i].hand.push((10521310, 993));
        assert!(g.valid_targets(i, 991, &ops));
        assert_eq!(g.candidates(i, 991, &ops[0]), [993]);
    }
    #[test]
    fn discard_uses_cost_before_removal() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10643310, 998)];
        for expected in [5, 3] {
            scripted(
                &mut g,
                serde_json::json!({"kind":"discard","target":"own_hand"}),
            );
            g.apply(i, Action::Choose(0)).unwrap();
            let &(card, entity) = g.state.players[i].hand.last().unwrap();
            assert_eq!(g.cost(card, entity), expected);
        }
    }

    #[test]
    fn lethal_mode_damage_does_not_heal_after_game_ends() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 10;
        g.state.players[1 - i].health = 2;
        let source = g.summon(i, 10854110).unwrap();
        g.queue(i, 10854110, source, "fanfare");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.winner(), Some(i));
        assert_eq!(g.state.players[i].health, 10);
    }

    #[test]
    fn expiry_summon_can_attack_but_normal_start_summon_cannot() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for _ in 0..2 {
            g.queue(i, 10864120, 999, "evolve");
        }
        g.queue(i, 11012310, 998, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i].len(), 2);
        g.apply(i, Action::EndTurn).unwrap();
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert_eq!(g.emblems[i].len(), 1);
        assert_eq!(g.emblems[i][0].countdown, Some(1));
        let zoe = g.boards[i].iter().find(|u| u.card_id == 10864120).unwrap();
        assert!(zoe.evolved && g.legal().contains(&Action::Attack(zoe.entity_id, None)));
        assert!(
            g.boards[i]
                .iter()
                .any(|u| u.card_id == 11012110 && u.summoned_this_turn)
        );
    }

    #[test]
    fn crystallize_preserves_source_type_across_start_turn_queue() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10962120, 998)];
        g.state.players[i].mana = 1;
        g.apply(i, Action::PlayMode(0)).unwrap();
        assert_eq!(g.boards[i][0].entity_id, 998);
        assert!(g.boards[i][0].amulet);
        g.boards[i][0].countdown = Some(1);
        g.apply(i, Action::EndTurn).unwrap();
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.destroyed_followers[i].is_empty());
        assert_eq!(g.boards[i][0].card_id, 10962120);
        assert!(!g.boards[i][0].amulet);
        assert!(
            !g.legal()
                .contains(&Action::ActivateAmulet(g.boards[i][0].entity_id))
        );
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.destroyed_followers[i], [10962120]);
        assert!(g.boards[i].is_empty());
    }
    #[test]
    fn enhancement_is_forced_at_threshold() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10621110, 998)];
        g.state.players[i].mana = 2;
        assert!(g.legal().contains(&Action::PlayCard(0)));
        g.state.players[i].mana = 3;
        assert!(!g.legal().contains(&Action::PlayCard(0)));
        g.apply(i, Action::PlayMode(0)).unwrap();
        assert_eq!(g.state.players[i].mana, 0);
        assert_eq!(
            g.boards[i][0].attack,
            repo.get(10621110).unwrap().attack.unwrap() + 1
        );
    }
    #[test]
    fn acceleration_is_not_a_follower_play() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10673110, 998)];
        g.state.players[i].mana = 4;
        g.apply(i, Action::PlayMode(0)).unwrap();
        assert_eq!(g.boards[i].len(), 1);
        assert_eq!(g.state.players[i].graveyard, [(10673110, 998)]);
        assert_eq!(g.entries[i], 1);
    }

    #[test]
    fn random_followup_excludes_selected_unit_even_if_it_survives() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10901110).unwrap();
        for _ in 0..2 {
            g.summon(1 - i, 10702110).unwrap();
            g.boards[1 - i].last_mut().unwrap().health = 10;
        }
        g.queue(i, 10901110, source, "fanfare");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 4);
        assert_eq!(g.boards[1 - i][1].health, 8);
    }

    #[test]
    fn sigils_merge_and_pay_only_complete_rites() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for _ in 0..2 {
            scripted(
                &mut g,
                serde_json::json!({"kind":"add_earth_sigils","target":"own_leader","amount":1}),
            );
        }
        assert_eq!(g.boards[i].len(), 1);
        for cost in [3, 2] {
            scripted(
                &mut g,
                serde_json::json!({"kind":"earth_rite","amount":cost,"operations":[{"kind":"add_earth_sigils","target":"own_leader","amount":1}]}),
            );
            assert_eq!(g.boards[i][0].earth_sigil_count, cost - 1);
        }
    }

    #[test]
    fn steel_slumber_checks_boosts_before_leaving_hand() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for count in [4, 5] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].mana = 10;
            g.state.players[i].health = 12;
            g.spellboosts.insert(999, count);
            g.play(i, repo.get(10833310).unwrap(), 999, false);
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[i].health, if count == 5 { 14 } else { 12 });
            assert!(g.queue.source_boosts.is_empty());
        }
    }

    #[test]
    fn nightmare_discount_and_precombat_damage() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10854120).unwrap();
        g.state.players[i].shadows = 20;
        g.state.players[i].hand = vec![(10654110, 810), (10702110, 811)];
        g.queue(i, 10854120, source, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].shadows, 0);
        assert_eq!(g.discounts.get(&810), Some(&2));
        assert!(!g.discounts.contains_key(&811));
        let target = g.summon(1 - i, 10702110).unwrap();
        g.boards[1 - i][0].health = 4;
        g.boards[i][0].ready = true;
        let hp = g.boards[i][0].health;
        g.apply(i, Action::Attack(source, Some(target))).unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.boards[i][0].health, hp);
        assert!(g.boards[i][0].used);
    }

    #[test]
    fn clash_kill_applies_super_evolution_damage_once() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10654110).unwrap();
        g.evolve_stats(i, source, true);
        let target = g.summon(1 - i, 10702110).unwrap();
        let hp = g.state.players[1 - i].health;
        g.apply(i, Action::Attack(source, Some(target))).unwrap();
        assert_eq!(g.state.players[1 - i].health, hp - 1);
        assert!(g.boards[1 - i].is_empty());
    }

    #[test]
    fn summon_listener_heals_only_for_successful_matching_entries() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 10;
        let source = g.summon(i, 10632110).unwrap();
        for _ in 0..3 {
            g.summon(i, 10702110).unwrap();
        }
        g.queue(i, 10632110, source, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 5);
        assert_eq!(g.state.players[i].health, 11);
    }

    #[test]
    fn ocean_listener_grants_bane_only_to_itself() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10542120).unwrap();
        g.summon(i, 90041130).unwrap();
        g.resolve(None).unwrap();
        assert!(g.boards[i][0].bane);
        assert!(!g.boards[i][1].bane);
    }

    #[test]
    fn act_triggers_hand_and_board_separately() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10062210).unwrap();
        g.summon(i, 11032110).unwrap();
        g.state.players[i].hand = vec![(11032110, 599)];
        g.state.players[i].health = 10;
        g.state.players[i].mana = 2;
        g.apply(i, Action::ActivateAmulet(id)).unwrap();
        assert_eq!(g.state.players[i].health, 11);
        assert_eq!(g.discounts.get(&599), Some(&1));
    }

    #[test]
    fn spell_goes_to_grave_even_on_deck_exhaustion() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 10;
        g.state.players[i].deck.clear();
        g.play(i, repo.get(10503310).unwrap(), 998, false);
        g.resolve(None).unwrap();
        assert!(g.winner().is_some());
        assert_eq!(g.state.players[i].graveyard.last(), Some(&(10503310, 998)));
    }

    #[test]
    fn healing_at_full_health_does_not_trigger_evolution() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10961110).unwrap();
        for hp in [20, 19] {
            g.state.players[i].health = hp;
            scripted(
                &mut g,
                serde_json::json!({"kind":"heal_leader","target":"own_leader","amount":1}),
            );
            assert_eq!(g.boards[i][0].evolved, hp == 19);
        }
    }

    #[test]
    fn pending_flag_and_fish_last_words_resolve_before_lethal() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[1 - i].health = 1;
        g.summon(i, 90021210).unwrap();
        g.summon(1 - i, 10641120).unwrap();
        g.boards[i][0].countdown = Some(0);
        g.collect();
        g.boards[1 - i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 1);
        assert!(g.winner().is_none());
    }

    #[test]
    fn earth_rite_discount_persists_but_summon_discount_expires() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10731310, 511), (10733310, 512), (10673310, 513)];
        g.summon(i, 10654110).unwrap();
        scripted(
            &mut g,
            serde_json::json!({"kind":"add_earth_sigils","target":"own_leader","amount":1}),
        );
        scripted(
            &mut g,
            serde_json::json!({"kind":"earth_rite","amount":1,"operations":[{"kind":"heal_leader","target":"own_leader","amount":1}]}),
        );
        assert_eq!(g.turn_discounts.get(&513), Some(&1));
        g.apply(i, Action::EndTurn).unwrap();
        assert!(g.turn_discounts.is_empty());
        for (card, key) in [(10731310, 511), (10733310, 512)] {
            assert_eq!(g.cost(card, key), repo.get(card).unwrap().cost - 1);
        }
    }

    #[test]
    fn researcher_does_not_inherit_bane_from_evolution_text() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10932110).unwrap();
        g.summon(i, 10931110).unwrap();
        g.queue(i, 10932110, source, "evolve");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert!(!g.boards[i][0].bane);
        assert!(g.boards[i][1].bane);
    }

    #[test]
    fn extra_pp_raises_recovery_cap_for_the_active_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.extra_turn = Some((i, g.state.turn));
        let p = &mut g.state.players[i];
        p.mana = 6;
        p.max_mana = 6;
        p.extra_pp_pending = true;
        scripted(
            &mut g,
            serde_json::json!({"kind":"restore_mana","target":"own_leader","amount":1}),
        );
        assert_eq!(g.state.players[i].mana, 7);
        g.state.turn += 2;
        g.state.players[i].extra_pp_pending = false;
        g.state.players[i].mana = 6;
        scripted(
            &mut g,
            serde_json::json!({"kind":"restore_mana","target":"own_leader","amount":1}),
        );
        assert_eq!(g.state.players[i].mana, 6);
    }
    #[test]
    fn restoring_mana_preserves_pending_extra_pp() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let p = &mut g.state.players[i];
        p.mana = 9;
        p.max_mana = 8;
        p.extra_pp_pending = true;
        scripted(
            &mut g,
            serde_json::json!({"kind":"restore_mana","target":"own_leader","amount":1}),
        );
        assert_eq!(g.state.players[i].mana, 9);
        assert!(g.state.players[i].extra_pp_pending);
    }
    #[test]
    fn board_banish_summons_and_buffs_a_single_skeleton() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 11054110).unwrap();
        g.summon(i, 90051130).unwrap();
        g.boards[i][1].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        let s = &g.boards[i][1];
        assert_eq!(
            (s.card_id, s.attack, s.health, s.ward),
            (90051110, 3, 5, true)
        );
    }

    #[test]
    fn clash_restriction_banish_and_crest_revival() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10704110).unwrap();
        g.boards[i][0].ready = true;
        let target = g.summon(1 - i, 10702110).unwrap();
        g.boards[1 - i][0].health = 20;
        g.apply(i, Action::Attack(id, Some(target))).unwrap();
        assert!(g.boards[1 - i][0].permanent_lock);
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i].len(), 1);
        g.apply(i, Action::EndTurn).unwrap();
        assert!(!g.legal().contains(&Action::Attack(target, None)));
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.banished[1 - i].iter().any(|&(_, e)| e == target));
        g.apply(i, Action::EndTurn).unwrap();
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(
            g.boards[i]
                .iter()
                .any(|u| u.card_id == 10704110 && u.evolved)
        );
    }

    #[test]
    fn transform_keeps_hand_slot_and_enemy_deck_but_resets_modifiers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10602210).unwrap();
        g.state.players[i].hand = vec![(10522110, 888)];
        g.turn_discounts.insert(888, 3);
        g.state.players[1 - i].deck = vec![10702110];
        g.apply(i, Action::ActivateAmulet(id)).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.state.players[i].hand, [(10702110, 888)]);
        assert_eq!(g.state.players[1 - i].deck, [10702110]);
        assert!(!g.turn_discounts.contains_key(&888));
    }

    #[test]
    fn babelon_discards_before_extending_and_runs_three_steps() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10703210).unwrap();
        g.state.players[i].health = 12;
        g.state.players[1 - i].health = 20;
        g.state.players[i].hand = vec![(10702110, 899), (10702110, 900)];
        for turn in 0..3 {
            if turn < 2 {
                g.state.players[i].mana = 1;
                g.apply(i, Action::ActivateAmulet(id)).unwrap();
                g.apply(i, Action::Choose(0)).unwrap();
                assert_eq!(
                    g.state.players[i].graveyard.last(),
                    Some(&(10702110, 899 + turn))
                );
                assert_eq!(g.boards[i][0].countdown, Some(2));
            }
            g.apply(i, Action::EndTurn).unwrap();
            if turn < 2 {
                g.apply(1 - i, Action::EndTurn).unwrap();
            }
        }
        assert_eq!(g.state.players[i].health, 14);
        assert_eq!(g.state.players[1 - i].health, 18);
        assert!(g.boards[i].is_empty());
    }

    #[test]
    fn bane_does_not_override_effect_immunity() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10603110).unwrap();
        let target = g.summon(1 - i, 10654110).unwrap();
        g.evolve_stats(i, source, true);
        g.boards[i][0].bane = true;
        g.boards[1 - i][0].health = 10;
        g.apply(i, Action::Attack(source, Some(target))).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 4);
    }

    #[test]
    fn fusion_selection_cancel_confirm_and_cost() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 2;
        g.state.players[i].hand = vec![(10934110, 800), (10702110, 801), (10702110, 802)];
        for action in [
            Action::BeginFusion(800),
            Action::Choose(1),
            Action::Choose(2),
        ] {
            g.apply(i, action).unwrap();
        }
        assert_eq!(g.state.players[i].hand.len(), 3);
        for action in [
            Action::BeginFusion(800),
            Action::Choose(0),
            Action::Choose(1),
        ] {
            g.apply(i, action).unwrap();
        }
        assert_eq!(g.state.players[i].mana, 0);
        assert_eq!(g.boards[i][0].card_id, 10931110);
        assert_eq!(g.fused[&800], [(10702110, 801)]);
        assert!(!g.legal().contains(&Action::BeginFusion(800)));
    }

    #[test]
    fn amulet_fusion_notifies_board_once_per_batch() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 11073110).unwrap();
        g.summon(i, 11072110).unwrap();
        g.state.players[i].health = 10;
        g.state.players[i].hand = vec![(11073310, 800), (10002210, 801), (10002210, 802)];
        g.apply(i, Action::BeginFusion(800)).unwrap();
        for _ in 0..3 {
            g.apply(i, Action::Choose(0)).unwrap();
        }
        assert_eq!(g.fused[&800].len(), 2);
        assert_eq!(g.state.players[i].health, 12);
    }
    #[test]
    fn amulet_fusion_filters_materials_and_heals_on_play() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 10;
        g.state.players[i].mana = 10;
        g.state.players[i].hand = vec![(11073310, 800), (10702110, 801), (10002210, 802)];
        g.apply(i, Action::BeginFusion(800)).unwrap();
        assert_eq!(g.queue.options.len(), 2);
        g.apply(i, Action::Choose(0)).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.fused[&800], [(10002210, 802)]);
        assert_eq!(g.state.players[i].health, 10);
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.state.players[i].health, 12);
    }

    #[test]
    fn artifact_fusion_preserves_only_marked_materials() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90071210, 800), (90071220, 801), (90071220, 802)];
        assert!(!g.legal().contains(&Action::PlayCard(0)));
        for (selection, result) in [(1, 90072110), (0, 90073120)] {
            for a in [
                Action::BeginFusion(800),
                Action::Choose(0),
                Action::Choose(selection),
            ] {
                g.apply(i, a).unwrap();
            }
            assert_eq!(g.state.players[i].hand[0], (result, 800));
            assert_eq!(g.fused[&800].len(), if result == 90072110 { 1 } else { 2 });
        }
        g.state.players[i].hand = vec![(90073110, 900), (90073120, 901), (90073130, 902)];
        for a in [
            Action::BeginFusion(900),
            Action::Choose(0),
            Action::Choose(0),
            Action::Choose(0),
        ] {
            g.apply(i, a).unwrap();
        }
        assert_eq!(g.state.players[i].hand, [(90074110, 900)]);
        assert_eq!(g.fused[&900].len(), 2);
    }

    #[test]
    fn remirami_buffs_evolved_golem_once() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10032110).unwrap();
        let golem = g.summon(i, 90031110).unwrap();
        g.evolve_stats(i, golem, false);
        let before = g.boards[i][1].attack;
        g.queue(i, 10032110, source, "super_evolve");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.boards[i][1].attack, before + 3);
        assert_eq!(g.evolutions[i], 1);
    }

    #[test]
    fn glare_transforms_only_other_copies_in_place() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10741310, 800), (10001110, 801), (10741310, 802)];
        g.state.players[i].deck = vec![10741310, 10001110, 10741310];
        g.state.players[i].mana = 10;
        g.discounts.insert(802, 1);
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.state.players[i].hand, [(10001110, 801), (10742310, 802)]);
        assert_eq!(g.state.players[i].deck, [10742310, 10001110, 10742310]);
        assert!(!g.discounts.contains_key(&802));
    }

    #[test]
    fn count_high_cost_followers_by_printed_cost() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10904110).unwrap();
        g.summon(i, 90021120).unwrap();
        let hp = g.state.players[1 - i].health;
        scripted(
            &mut g,
            serde_json::json!({"kind":"damage_leader","target":"enemy_leader","amount":{"type":"controller_board_count","filter":{"card_type":"随从","cost_min":5}}}),
        );
        assert_eq!(g.state.players[1 - i].health, hp - 1);
    }
    #[test]
    fn distinct_one_cost_spells_skip_duplicate_copies() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10012310, 10012310, 10031310, 10001110];
        scripted(
            &mut g,
            serde_json::json!({"kind":"draw_filtered","target":"own_leader","amount":2,"distinct_card_names":true,"card_type_filter":"法术","cost_min":1,"cost_max":1}),
        );
        assert_eq!(g.state.players[i].deck, vec![10012310, 10001110]);
    }
    #[test]
    fn board_transform_preserves_identity_and_spent_attack() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let j = 1 - i;
        let entity = g.summon(j, 10001110).unwrap();
        let next = g.state.next_entity_id;
        g.boards[j][0].attacks_made = 1;
        g.boards[j][0].evolved = true;
        scripted(
            &mut g,
            serde_json::json!({"kind":"transform","target":"all_units","card_id":90011110}),
        );
        let u = &g.boards[j][0];
        assert_eq!((u.entity_id, u.card_id), (entity, 90011110));
        assert!(!u.evolved && u.used);
        assert_eq!(next, g.state.next_entity_id);
        scripted(
            &mut g,
            serde_json::json!({"kind":"transform","target":"all_units","card_id":90074140}),
        );
        let rush = &g.boards[j][0];
        assert!(rush.ready && !rush.face && rush.used);
    }

    #[test]
    fn spellboost_buffs_and_transforms_at_five() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        assert!(!g.programs[&10434110].keywords.contains("屏障"));
        g.state.players[i].hand = vec![(10131110, 801), (10133310, 802), (10434110, 803)];
        for n in [4, 1] {
            scripted(
                &mut g,
                serde_json::json!({"kind":"spellboost_hand","target":"all_own_hand","amount":n}),
            );
            assert_eq!(
                g.state.players[i].hand[1],
                (if n == 4 { 10133310 } else { 90033310 }, 802)
            );
        }
        assert_eq!(g.hand_buffs[&801], (5, 5));
        assert_eq!(g.hand_buffs[&803], (5, 5));
        assert!(!g.spellboosts.contains_key(&802));
    }

    #[test]
    fn church_draws_twice_on_early_destruction_and_expiry() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for early in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            g.summon(i, 10161210).unwrap();
            if early {
                g.boards[i][0].destroyed = true;
            } else {
                g.boards[i][0].countdown = Some(0);
            }
            let before = g.state.players[i].deck.len();
            g.collect();
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[i].deck.len(), before - 2);
        }
    }
    #[test]
    fn amulet_act_recounts_crests_at_resolution() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let eid = g.summon(i, 10363210).unwrap();
        g.queue(i, 10363210, eid, "activate");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(4));
        g.queue(i, 11033310, 700, "play");
        g.resolve(None).unwrap();
        g.queue(i, 10363210, eid, "activate");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(3));
    }
    #[test]
    fn questioning_crest_counts_acts_across_turns_and_expires() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 11033310, 700, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i].len(), 1);
        g.state.players[i].health = 10;
        g.announce_act(i, true);
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 10);
        g.state.turn += 2;
        g.announce_act(i, true);
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 12);
        g.announce_act(i, true);
        g.resolve(None).unwrap();
        assert!(g.emblems[i].is_empty());
    }

    #[test]
    fn exact_hand_copy_retains_fusion_and_use_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10933110, 801)];
        g.fused.insert(801, vec![(10931110, 802)]);
        g.fusion_used.insert(801, g.state.turn);
        scripted(
            &mut g,
            serde_json::json!({"kind":"copy_leftmost_hand_to_hand","target":"own_leader","amount":1}),
        );
        let copy = g.state.players[i].hand[1].1;
        assert_ne!(copy, 801);
        assert_eq!(g.fused[&copy], g.fused[&801]);
        assert_eq!(g.fusion_used[&copy], g.state.turn);
    }

    #[test]
    fn rusty_draws_even_a_fourth_copy_and_only_grants_storm_to_draws() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = 10022120;
        let original = g.fresh_unit(id, 822);
        assert!(!original.ready && !original.storm);
        g.state.players[i].hand = vec![(id, 822)];
        g.state.players[i].deck = vec![id, id, 10001110, id, id];
        g.queue(i, id, 800, "super_evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck, [10001110]);
        assert_eq!(g.state.players[i].hand.len(), 5);
        assert!(!g.hand_keywords.contains_key(&822));
        for &(card, key) in &g.state.players[i].hand[1..] {
            assert_eq!(card, id);
            assert_eq!(g.hand_keywords[&key], ["疾驰"]);
        }
    }
    #[test]
    fn ordinary_amulet_activation_only_enables_the_unrestricted_spell() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for evidence in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            g.summon(1 - i, 10071130).unwrap();
            g.announce_act(i, evidence);
            g.queue(i, 11032310, 900, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.boards[1 - i][0].health, 6);
            g.queue(i, 11023310, 901, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.boards[i].iter().any(|u| u.card_id == 11021110), evidence);
        }
    }
    #[test]
    fn artifact_history_counts_distinct_names_after_leaving_board() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        for id in [90071130, 90071130, 90071140] {
            g.summon(i, id).unwrap();
        }
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand.len(), 2);
        g.state.players[i].hand.clear();
        assert_eq!(g.artifacts[i].len(), 2);
        g.queue(i, 10771310, 801, "play");
        g.resolve(None).unwrap();
        assert!(g.state.phase == Phase::AwaitingChoice);
        g.apply(i, Action::Choose(0)).unwrap();
        g.summon(i, 90074150).unwrap();
        g.boards[i].clear();
        g.queue(i, 10771310, 802, "play");
        g.resolve(None).unwrap();
        assert_eq!(
            g.state.players[i]
                .hand
                .iter()
                .map(|h| h.0)
                .collect::<Vec<_>>(),
            [90071130, 90071130, 90071140]
        );
        g.summon(1 - i, 10071130).unwrap();
        g.queue(i, 10773310, 803, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 6);
        g.queue(i, 10771120, 804, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
    }
    #[test]
    fn healing_during_turn_end_does_not_leave_temporary_attack_permission() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10703210).unwrap();
        g.boards[i][0].end_count = 1;
        let entity = g.summon(i, 10961110).unwrap();
        g.state.players[i].health = 12;
        g.apply(i, Action::EndTurn).unwrap();
        let unit = g.boards[i].iter().find(|u| u.entity_id == entity).unwrap();
        assert!(unit.evolved);
        assert!(!unit.ready);
    }
    #[test]
    fn evolution_attack_expires_on_lethal_turn_ended_listener() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10703210).unwrap();
        g.boards[i][0].end_count = 2;
        let entity = g.summon(i, 10531120).unwrap();
        let u = &mut g.boards[i][1];
        u.evolved = true;
        u.ready = true;
        u.face = false;
        g.state.players[1 - i].health = 2;
        g.apply(i, Action::EndTurn).unwrap();
        assert!(g.winner().is_some());
        assert!(
            !g.boards[i]
                .iter()
                .find(|u| u.entity_id == entity)
                .unwrap()
                .ready
        );
    }
    #[test]
    fn named_crest_extension_never_creates_missing_crest() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (card, trigger, count) in [
            (10744120, "fanfare", 4),
            (11064110, "evolve", 2),
            (11024120, "evolve", 4),
        ] {
            let mut g = structured(&repo);
            let i = g.active();
            g.queue(i, card, 801, "super_evolve");
            g.resolve(None).unwrap();
            assert!(g.emblems[i].is_empty());
            g.queue(i, card, 801, trigger);
            g.queue(i, card, 801, "super_evolve");
            g.resolve(None).unwrap();
            assert_eq!(g.emblems[i][0].countdown, Some(count));
        }
    }
    #[test]
    fn alternating_gifts_are_free_and_count_only_own_end_turns() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.queue(i, 11024120, 801, "evolve");
        g.queue(i, 11024120, 801, "super_evolve");
        g.resolve(None).unwrap();
        for card in [90021310, 90021320, 90021310, 90021320] {
            g.emblem_timing(1 - i, "turn_end").unwrap();
            g.emblem_timing(i, "turn_end").unwrap();
            let &(id, key) = g.state.players[i].hand.last().unwrap();
            assert_eq!(id, card);
            assert_eq!(g.cost(id, key), 0);
            g.emblem_timing(i, "turn_start").unwrap();
        }
        assert!(g.emblems[i].is_empty());
    }
    #[test]
    fn filene_evolution_sets_up_destroy_damaged_mode() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let first = g.summon(1 - i, 10071130).unwrap();
        g.queue(i, 10244110, 808, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 8);
        let second = g.summon(1 - i, 10071130).unwrap();
        g.queue(i, 90044310, 809, "play");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.boards[1 - i].len(), 1);
        assert_eq!(g.boards[1 - i][0].entity_id, second);
        assert!(
            g.state.players[1 - i]
                .graveyard
                .contains(&(10071130, first))
        );
    }
    #[test]
    fn prim_super_evolution_only_buffs_other_followers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let prim = g.summon(i, 10223120).unwrap();
        g.summon(i, 10071130).unwrap();
        let initial = g.boards[i][0].attack;
        g.queue(i, 10223120, prim, "super_evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].attack, initial);
        assert_eq!((g.boards[i][1].attack, g.boards[i][1].health), (5, 10));
    }
    #[test]
    fn rose_strike_destroys_wounded_defender_before_combat() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10223110).unwrap();
        let target = g.summon(1 - i, 10071130).unwrap();
        g.boards[1 - i][0].damage(1);
        let hp = g.boards[i][0].health;
        g.apply(i, Action::Attack(source, Some(target))).unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.boards[i][0].health, hp);
    }
    #[test]
    fn filene_freezes_only_current_enemy_hand_until_their_turn_ends() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].max_mana = 7;
        g.state.players[i].hand.clear();
        g.queue(i, 10244110, 999, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand[0].0, 90044310);
        g.state.players[1 - i].hand = vec![(10001110, 818)];
        g.queue(i, 90044310, 998, "play");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(1)).unwrap();
        assert_eq!(g.cost(10001110, 818), 3);
        g.state.players[1 - i].hand.push((10001110, 819));
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.cost(10001110, 818), 3);
        assert_eq!(g.cost(10001110, 819), 2);
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert_eq!(g.cost(10001110, 818), 2);
    }
    #[test]
    fn vice_captain_grants_two_zero_cost_cards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.queue(i, 10923110, 999, "super_evolve");
        g.resolve(None).unwrap();
        let hand = &g.state.players[i].hand;
        assert_eq!(
            hand.iter().map(|h| h.0).collect::<Vec<_>>(),
            [90021310, 90021340]
        );
        assert!(hand.iter().all(|&(card, id)| g.cost(card, id) == 0));
    }
    #[test]
    fn maid_requires_princess_on_board() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let first = g.summon(i, 90023110).unwrap();
        g.queue(i, 90023110, first, "fanfare");
        g.resolve(None).unwrap();
        assert!(!g.boards[i][0].bane);
        let princess = g.summon(i, 10223120).unwrap();
        g.queue(i, 10223120, princess, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand.last().unwrap().0, 90023110);
        let second = g.summon(i, 90023110).unwrap();
        g.queue(i, 90023110, second, "fanfare");
        g.resolve(None).unwrap();
        assert!(g.boards[i][2].bane);
        assert_eq!(g.boards[i][2].attack, g.boards[i][0].attack + 1);
    }
    #[test]
    fn rose_enhance_draws_only_matching_follower_at_zero() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 5;
        g.state.players[i].hand = vec![(10223110, 801)];
        g.state.players[i].deck = vec![10001110, 10224120, 10021110];
        g.apply(i, Action::PlayMode(0)).unwrap();
        let &(card, entity) = g.state.players[i].hand.last().unwrap();
        assert_eq!(card, 10021110);
        assert_eq!(g.cost(card, entity), 0);
    }
    #[test]
    fn puppet_leaders_grant_keywords_to_summons_only() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (id, trigger, first, size) in [
            (10174120, "super_evolve", 90074120, 4),
            (10274110, "evolve", 90074130, 3),
        ] {
            let mut g = structured(&repo);
            let i = g.active();
            let entity = g.summon(i, id).unwrap();
            for timing in ["fanfare", trigger] {
                g.queue(i, id, entity, timing);
                g.resolve(None).unwrap();
            }
            assert_eq!(g.boards[i].len(), size);
            assert_eq!(g.boards[i][1].card_id, first);
            let leader = &g.boards[i][0];
            assert!(!leader.storm && !leader.bane && !leader.ward);
            for puppet in &g.boards[i][1..] {
                if id == 10174120 {
                    assert!(puppet.storm && puppet.bane && puppet.face);
                } else {
                    assert!(puppet.ward);
                }
            }
        }
    }
    #[test]
    fn ashley_enhance_grants_ward_before_evolving_and_clearing_wards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 9;
        g.state.players[i].hand = vec![(10874110, 851)];
        g.summon(1 - i, 10001110).unwrap();
        g.summon(1 - i, 10071130).unwrap();
        let survivor = g.summon(1 - i, 10001110).unwrap();
        g.apply(i, Action::PlayMode(0)).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        let source = &g.boards[i][0];
        assert!(source.evolved && source.storm && !source.ward);
        assert_eq!(g.boards[1 - i].len(), 1);
        assert_eq!(g.boards[1 - i][0].entity_id, survivor);
    }
    #[test]
    fn governor_evolves_first_golem_only_with_one_sigil() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10533110).unwrap();
        scripted(
            &mut g,
            serde_json::json!({"kind":"add_earth_sigils","target":"own_leader","amount":1}),
        );
        g.queue(i, 10533110, source, "fanfare");
        g.resolve(None).unwrap();
        let units = &g.boards[i];
        assert_eq!(units.len(), 3);
        assert!(!units[0].evolved && !units[0].storm);
        assert!(units[1].evolved);
        assert!(!units[2].evolved);
        g.queue(i, 10533110, source, "super_evolve");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(1)).unwrap();
        assert!(!g.boards[i][1].storm);
        assert!(g.boards[i][2].storm);
    }
    #[test]
    fn random_hand_keyword_follows_only_generated_puppet() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90071120, 880)];
        g.queue(i, 11071310, 800, "play");
        g.resolve(None).unwrap();
        let key = g.state.players[i].hand[1].1;
        assert_eq!(g.hand_keywords[&key].len(), 1);
        assert!(!g.hand_keywords.contains_key(&880));
        g.state.players[i].mana = 10;
        g.apply(i, Action::PlayCard(1)).unwrap();
        let unit = &g.boards[i][0];
        assert_ne!(unit.ward, unit.bane);
    }
    #[test]
    fn puppet_pair_summons_lloyd_then_victoria() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10273310, 999, "play");
        g.resolve(None).unwrap();
        assert_eq!(
            g.boards[i].iter().map(|u| u.card_id).collect::<Vec<_>>(),
            [90074120, 90074130]
        );
    }
    #[test]
    fn lloyd_forces_only_manual_enemy_selections() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let other = g.summon(1 - i, 10071130).unwrap();
        let lloyd = g.summon(1 - i, 90074120).unwrap();
        let mut op = Op::parse(
            &serde_json::json!({"kind":"damage_unit","target":"enemy_unit_or_leader","amount":1}),
        )
        .unwrap();
        assert_eq!(g.candidates(i, 0, &op), [lloyd]);
        op.target = "random_enemy_unit".into();
        assert_eq!(g.candidates(i, 0, &op), [other, lloyd]);
        op.target = "enemy_unit".into();
        g.boards[1 - i][1].aura = true;
        assert!(g.candidates(i, 0, &op).is_empty());
    }
    #[test]
    fn victoria_strike_kills_before_retaliation() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let entity = g.summon(i, 90074130).unwrap();
        let hp = g.boards[i][0].health;
        let target = g.summon(1 - i, 10001110).unwrap();
        g.boards[1 - i][0].health = 1;
        g.apply(i, Action::Attack(entity, Some(target))).unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.boards[i][0].health, hp);
    }
    #[test]
    fn artifact_summon_listener_destroys_one_enemy_per_warden() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 12;
        for _ in 0..2 {
            g.summon(1 - i, 10071130).unwrap();
        }
        let source = g.summon(i, 10974120).unwrap();
        for (timing, remaining) in [("fanfare", 1), ("super_evolve", 0)] {
            g.queue(i, 10974120, source, timing);
            g.resolve(None).unwrap();
            assert_eq!(g.boards[1 - i].len(), remaining);
            let u = g.boards[i].last().unwrap();
            assert_eq!(u.card_id, 90074150);
            assert!(u.ward);
        }
        g.boards[i].last_mut().unwrap().health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 14);
    }
    #[test]
    fn forest_trap_triggers_once_for_a_wave() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(1 - i, 10911210).unwrap();
        for _ in 0..3 {
            g.summon(i, 90021120).unwrap();
        }
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn forest_trap_removes_played_follower_before_fanfare() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(1 - i, 10911210).unwrap();
        g.state.players[i].mana = 4;
        g.state.players[i].hand = vec![(10971120, 800)];
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert!(g.boards.iter().all(Vec::is_empty));
    }
    #[test]
    fn forest_trap_ignores_friendly_and_enemy_amulet_entries() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10911210).unwrap();
        g.summon(i, 10071130).unwrap();
        g.summon(1 - i, 10002210).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        g.summon(1 - i, 10071130).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 1);
        assert_eq!(g.boards[i][0].card_id, 10071130);
        assert_eq!(g.boards[1 - i].len(), 1);
        assert_eq!(g.boards[1 - i][0].card_id, 10002210);
    }
    #[test]
    fn julius_locks_enemy_knights_during_opponent_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 17;
        g.state.players[1 - i].health = 20;
        let entity = g.summon(i, 10224120).unwrap();
        g.queue(i, 10224120, entity, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i].len(), 2);
        assert_eq!(
            (g.state.players[i].health, g.state.players[1 - i].health),
            (19, 18)
        );
        g.apply(i, Action::EndTurn).unwrap();
        assert!(g.boards[1 - i].iter().all(|u| u.cannot_attack[1 - i]));
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.boards[1 - i].iter().all(|u| !u.cannot_attack[1 - i]));
    }
    #[test]
    fn hien_discounts_before_follower_target_selection() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 3;
        g.state.players[i].hand = vec![(10713110, 860), (10914120, 861)];
        g.summon(1 - i, 10071130).unwrap();
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert!(g.state.phase == Phase::AwaitingChoice);
        assert_eq!(g.turn_discounts.get(&861), Some(&1));
    }
    #[test]
    fn hien_waits_for_mode_resolution() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 2;
        g.state.players[i].hand = vec![(10803310, 860), (10914120, 861)];
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert!(g.state.phase == Phase::AwaitingChoice);
        assert!(!g.turn_discounts.contains_key(&861));
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.turn_discounts.get(&861), Some(&1));
    }
    #[test]
    fn hien_discounts_other_plays_only_and_revives() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = 10914120;
        g.state.players[i].mana = 2;
        g.state.players[i].hand = vec![(10001110, 860), (id, 861)];
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.cost(id, 861), repo.get(id).unwrap().cost - 1);
        let entity = g.summon(i, id).unwrap();
        assert_eq!(g.turn_discounts[&861], 1);
        g.boards[i].last_mut().unwrap().health = 0;
        g.collect();
        g.resolve(None).unwrap();
        let revived = g.boards[i].last().unwrap();
        assert_eq!(revived.card_id, id);
        assert_ne!(revived.entity_id, entity);
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.cost(id, 861), repo.get(id).unwrap().cost);
    }
    #[test]
    fn drache_counts_prior_entries_and_crest_returns_two_cost_copy() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let card = 10844110;
        for n in 0..3 {
            let entity = g.summon(i, card).unwrap();
            let initial = g.boards[i].last().unwrap().attack;
            g.queue(i, card, entity, "fanfare");
            g.resolve(None).unwrap();
            let u = g.boards[i].last().unwrap();
            assert_eq!(u.attack, initial + n + if n == 2 { 2 } else { 0 });
            assert_eq!(u.evolved, n == 2);
        }
        g.state.players[i].hand.clear();
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i].len(), 1);
        g.emblem_timing(i, "turn_start").unwrap();
        assert!(g.state.players[i].hand.is_empty());
        g.emblem_timing(i, "turn_start").unwrap();
        let &(returned, entity) = g.state.players[i].hand.last().unwrap();
        assert_eq!(returned, card);
        assert_eq!(g.cost(returned, entity), 2);
    }
    #[test]
    fn evidence_damage_counts_merged_stack_before_banish() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10002210).unwrap();
        g.summon(i, 90001210).unwrap();
        g.summon(i, 90001210).unwrap();
        g.summon(1 - i, 10071130).unwrap();
        g.queue(i, 11053310, 800, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 7);
        assert_eq!(g.boards[i].len(), 1);
        assert_eq!(g.boards[i][0].card_id, 10002210);
    }
    #[test]
    fn evidence_acted_bonus_expires_on_turn_change() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let op = g.programs[&11022310].triggers["play"][0].clone();
        g.announce_act(i, false);
        assert_eq!(g.amount(i, &op), 5);
        g.announce_act(i, true);
        assert_eq!(g.amount(i, &op), 10);
        g.state.turn += 1;
        assert_eq!(g.amount(i, &op), 5);
    }
    #[test]
    fn storm_blast_uses_two_plus_boosts_from_the_played_copy() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (id, n) in [(10131320, 0), (10831310, 3)] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].hand = vec![(id, 800)];
            g.state.players[i].mana = 10;
            g.summon(1 - i, 10071130).unwrap();
            g.boost_in_hand(i, 800, n);
            g.apply(i, Action::PlayCard(0)).unwrap();
            g.apply(i, Action::Choose(0)).unwrap();
            assert_eq!(g.boards[1 - i][0].health, 7 - n);
        }
    }
    #[test]
    fn kitty_trick_chooses_two_distinct_effects() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 10;
        g.summon(i, 90031210).unwrap();
        g.boards[i][0].earth_sigil_count = 2;
        g.queue(i, 10532310, 700, "play");
        g.resolve(None).unwrap();
        let results = [
            g.state.players[i].health == 12,
            g.boards[i].iter().any(|u| u.card_id == 90031110),
            g.boards[i].iter().any(|u| u.earth_sigil_count == 3),
        ];
        assert_eq!(results.into_iter().filter(|v| *v).count(), 2);
    }
    #[test]
    fn albion_banishes_both_players_crests_without_expiry() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for side in 0..2 {
            g.queue(side, 11033310, 700 + side as u64, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.emblems[side].len(), 1);
        }
        let source = g.summon(i, 10804110).unwrap();
        g.queue(i, 10804110, source, "fanfare");
        g.resolve(None).unwrap();
        g.resolve(Some(2)).unwrap();
        assert!(g.emblems.iter().all(Vec::is_empty));
        assert_eq!(g.boards[i].len(), 1);
    }
    #[test]
    fn tempest_only_hits_after_friendly_golem() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 11032120).unwrap();
        g.summon(1 - i, 90031120).unwrap();
        g.summon(i, 90021120).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 3);
        g.boards[1 - i][0].health = 6;
        g.summon(i, 90031120).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 3);
        g.summon(i, 90031110).unwrap();
        g.resolve(None).unwrap();
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn march_crest_checks_enhance_before_new_crest() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 10;
        g.play(i, repo.get(10622310).unwrap(), 998, true);
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i][0].countdown, Some(4));
        assert!(g.boards[i].is_empty());
        g.play(i, repo.get(10622310).unwrap(), 999, true);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].card_id, 10621110);
    }
    #[test]
    fn evidence_damage_retargets_after_each_hit() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90001210, 900), (10001110, 901), (11003210, 902)];
        g.state.players[i].deck = vec![90021120, 10904110];
        for _ in 0..2 {
            g.summon(1 - i, 90074140).unwrap();
        }
        g.queue(i, 11044110, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand, [(10001110, 901)]);
        assert_eq!(g.state.players[i].deck, [10904110]);
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn forest_draw_preserves_drawn_identity_and_keeps_spells() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let next = g.state.next_entity_id;
        g.state.players[i].deck = vec![10012310, 10011130];
        g.queue(i, 11014120, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].entity_id, next);
        assert_eq!(g.state.players[i].hand.last(), Some(&(10012310, next + 1)));
    }
    #[test]
    fn deck_transform_reuses_only_follower_without_consuming_it() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10012310, 90074140];
        for _ in 0..2 {
            g.summon(i, 90021120).unwrap();
        }
        g.summon(1 - i, 90021120).unwrap();
        g.queue(i, 10533310, 700, "play");
        g.resolve(None).unwrap();
        assert!(g.boards[i].iter().all(|u| u.card_id == 90074140));
        assert_eq!(g.boards[1 - i][0].card_id, 90021120);
        assert_eq!(g.state.players[i].deck, [10012310, 90074140]);
    }
    #[test]
    fn aristocrat_heals_by_discarded_type() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (card, hp) in [(Some(10012310), 16), (Some(10001110), 13), (None, 13)] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].health = 10;
            g.state.players[i].hand = card.into_iter().map(|id| (id, 900)).collect();
            g.queue(i, 10521110, 700, "fanfare");
            g.resolve(None).unwrap();
            if card.is_some() {
                g.resolve(Some(0)).unwrap();
            }
            assert_eq!(g.state.players[i].health, hp);
            assert!(g.state.players[i].hand.is_empty());
        }
    }
    #[test]
    fn cassius_reads_modified_attack_without_discarding() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10001110, 880), (90071130, 881)];
        g.hand_buffs.insert(881, (1, 0));
        g.summon(1 - i, 90074140).unwrap();
        g.queue(i, 10473110, 700, "fanfare");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.state.players[i].hand.len(), 2);
        assert_eq!(g.boards[1 - i][0].health, 1);
    }
    #[test]
    fn legacy_cannon_hits_random_enemy_on_fusion() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10173210).unwrap();
        g.summon(1 - i, 90074140).unwrap();
        g.state.players[i].hand = vec![(90071210, 800), (90071220, 801), (90071220, 802)];
        for a in [
            Action::BeginFusion(800),
            Action::Choose(0),
            Action::Choose(1),
        ] {
            g.apply(i, a).unwrap();
        }
        assert_eq!(g.state.players[i].hand[0], (90072110, 800));
        assert_eq!(g.boards[1 - i][0].health, 1);
    }
    #[test]
    fn march_resolves_before_enhanced_followers_fanfare() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 10;
        g.play(i, repo.get(10622310).unwrap(), 998, false);
        g.resolve(None).unwrap();
        g.state.players[i].mana = 8;
        g.play(i, repo.get(10922120).unwrap(), 999, true);
        g.resolve(None).unwrap();
        assert_eq!(
            g.boards[i].iter().map(|u| u.card_id).collect::<Vec<_>>(),
            [10922120, 10621110, 90021120, 90021120]
        );
    }
    #[test]
    fn first_buff_resets_each_turn_and_unlimited_healing_does_not_wait() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10814120).unwrap();
        g.summon(i, 10361120).unwrap();
        g.state.players[i].health = 10;
        g.state.players[i].hand.clear();
        for n in 1..=2 {
            for _ in 0..2 {
                scripted(
                    &mut g,
                    serde_json::json!({"kind":"buff_unit","target":"all_own_units","amount":1,"secondary_amount":1}),
                );
                g.resolve(None).unwrap();
            }
            assert_eq!(g.state.players[i].hand.len(), n);
            assert_eq!(g.state.players[i].hand[n - 1].0, 90014110);
            assert_eq!(g.state.players[i].health, 10 + 2 * n as i32);
            g.state.turn += 2;
        }
    }
    #[test]
    fn once_per_turn_fairy_and_ally_evolution_heal() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10812110).unwrap();
        g.summon(i, 10613110).unwrap();
        g.state.players[i].health = 10;
        for _ in 0..2 {
            scripted(
                &mut g,
                serde_json::json!({"kind":"buff_unit","target":"all_own_units","amount":1,"secondary_amount":1}),
            );
            g.resolve(None).unwrap();
        }
        assert_eq!(g.boards[i].len(), 3);
        g.schedule_evolution_listeners(i);
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 11);
    }
    #[test]
    fn riona_only_grants_ambush_to_another_ally() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10871120).unwrap();
        g.summon(i, 90021120).unwrap();
        g.queue(i, 10871120, source, "super_evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert!(g.boards[i][0].ward && !g.boards[i][0].ambush);
        assert!(g.boards[i][1].ambush);
    }
    #[test]
    fn entry_evolution_precedes_ward_granting_fanfare() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10674110).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.state.players[i].mana = 10;
        g.play(i, repo.get(10874110).unwrap(), 998, false);
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert!(g.boards[i][1].evolved);
        assert_eq!(g.boards[1 - i].len(), 1);
        assert!(g.boards[1 - i][0].ward);
    }
    #[test]
    fn gilva_uses_current_maximum_not_starting_health() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[1 - i].max_health = 13;
        g.state.players[1 - i].health = 11;
        g.summon(1 - i, 90074140).unwrap();
        g.queue(i, 11044120, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 1);
        assert_eq!(g.state.players[1 - i].health, 11);
    }
    #[test]
    fn evolve_binds_rush_and_buff_to_other_ally() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10913110).unwrap();
        g.summon(i, 90021120).unwrap();
        g.queue(i, 10913110, source, "evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        let u = &g.boards[i][1];
        assert_eq!((u.attack, u.health), (3, 3));
        assert!(u.ready && !u.face);
    }
    #[test]
    fn fatal_taker_heals_once_per_destroyed_skeleton_on_both_sides() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 10;
        for side in 0..2 {
            g.summon(side, 90021120).unwrap();
        }
        let src = g.summon(i, 10553110).unwrap();
        g.queue(i, 10553110, src, "fanfare");
        g.resolve(None).unwrap();
        for board in &g.boards {
            assert_eq!(board[0].card_id, 90051110);
        }
        g.queue(i, 10553110, src, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 12);
        assert_eq!(g.boards[i][0].entity_id, src);
    }
    #[test]
    fn world_countdown_ignores_played_card_and_counts_opposing_board() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10503210).unwrap();
        g.state.players[i].mana = 10;
        g.play(i, repo.get(90031120).unwrap(), 800, false);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(5));
        g.summon(1 - i, 90074140).unwrap();
        g.play(i, repo.get(90074140).unwrap(), 801, false);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(4));
        g.play(i, repo.get(90021120).unwrap(), 802, false);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(3));
    }
    #[test]
    fn loflad_copies_enemy_deck_and_only_discounts_with_super_evolution() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for sup in [false, true] {
            let mut g = structured(&repo);
            let i = g.active();
            let source = g.summon(i, 10514110).unwrap();
            g.boards[i][0].evolved = true;
            g.boards[i][0].super_evolved = sup;
            g.state.players[i].hand = vec![(90021120, 881), (10001110, 882)];
            g.state.players[1 - i].deck = vec![90074140, 90031120];
            g.queue(i, 10514110, source, "evolve");
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[1 - i].deck, [90074140, 90031120]);
            assert_eq!(g.state.players[i].hand.len(), 2);
            for &(card, id) in &g.state.players[i].hand {
                assert!([90074140, 90031120].contains(&card));
                assert_eq!(g.discounts.get(&id).copied().unwrap_or(0), i64::from(sup));
            }
        }
    }
    #[test]
    fn geten_discards_before_drawing_discounted_pair() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90021120, 881)];
        g.state.players[i].deck = vec![90074140, 90031120];
        g.queue(i, 10504110, 700, "fanfare");
        g.resolve(None).unwrap();
        assert!(g.state.players[i].hand.is_empty());
        g.resolve(Some(1)).unwrap();
        assert_eq!(g.state.players[i].hand.len(), 2);
        for &(_, id) in &g.state.players[i].hand {
            assert_eq!(g.discounts.get(&id), Some(&8));
        }
    }
    #[test]
    fn axe_copies_printed_follower_and_reduces_new_cost() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 90021120).unwrap();
        g.summon(i, 10904110).unwrap();
        g.queue(i, 10674120, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand.last().unwrap().0, 90074320);
        g.queue(i, 90074320, 701, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        let (card, entity) = *g.state.players[i].hand.last().unwrap();
        assert_eq!(card, 10904110);
        assert_eq!(g.discounts.get(&entity), Some(&3));
        assert_eq!(g.boards[i].len(), 2);
    }
    #[test]
    fn gaze_counts_two_followers_across_amulets() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for id in [90021120, 10503210, 90021120, 90021120] {
            g.summon(i, id).unwrap();
        }
        g.queue(i, 11043310, 700, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(1)).unwrap();
        g.resolve(Some(1)).unwrap();
        assert_eq!(
            g.boards[i]
                .iter()
                .filter(|u| !u.amulet)
                .map(|u| u.attack)
                .collect::<Vec<_>>(),
            [3, 3, 2]
        );
        assert_eq!(
            g.state.players[i]
                .hand
                .iter()
                .filter(|h| h.0 == 90001210)
                .count(),
            3
        );
    }
    #[test]
    fn galodath_drawn_by_end_turn_effect_gets_discount() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 12;
        g.state.players[i].hand.clear();
        g.state.players[i].deck = vec![10954120];
        g.summon(i, 10704120).unwrap();
        let id = g.state.next_entity_id;
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.state.players[i].hand, [(10954120, id)]);
        assert_eq!(g.discounts.get(&id), Some(&1));
    }
    #[test]
    fn galodath_discount_checks_twelve_at_owner_end() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for hp in [12, 13] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].health = hp;
            for (side, player) in g.state.players.iter_mut().enumerate() {
                player.hand = vec![(10954120, 900 + side as u64)];
            }
            g.apply(i, Action::EndTurn).unwrap();
            assert_eq!(
                g.discounts.get(&(900 + i as u64)).copied().unwrap_or(0),
                i64::from(hp == 12)
            );
            assert!(!g.discounts.contains_key(&(901 - i as u64)));
        }
    }
    #[test]
    fn moon_ring_counts_crystals_and_only_extends_the_named_amulet() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10764110).unwrap();
        g.queue(i, 10764110, src, "fanfare");
        g.resolve(None).unwrap();
        let ring = g.boards[i][1].entity_id;
        g.summon(i, 10503210).unwrap();
        g.queue(i, 10764110, src, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][1].countdown, Some(2));
        assert_eq!(g.boards[i][2].countdown, Some(5));
        let hp = g.state.players[1 - i].health;
        g.queue(i, 90064210, ring, "turn_ended");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, hp);
        g.state.players[i].mana = 10;
        g.play(i, repo.get(10661110).unwrap(), 811, true);
        g.resolve(None).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.queue(i, 90064210, ring, "turn_ended");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, hp - 3);
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn world_waits_for_amulet_choice_and_boosts_last_words_draws() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10503210).unwrap();
        g.state.players[i].mana = 10;
        g.state.players[i].hand = vec![(10001110, 801)];
        g.play(i, repo.get(10761210).unwrap(), 800, false);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(5));
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(4));
        let mut g = structured(&repo);
        let i = g.active();
        let source = g.summon(i, 10503210).unwrap();
        g.boards[i][0].countdown = Some(1);
        g.state.players[i].deck = vec![10132130, 10132130];
        g.state.players[i].hand.clear();
        g.queue.pending_spell = Some(i);
        g.queue
            .jobs
            .push_back(Job::MatchCountdown(i, source, 900, 1));
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand.len(), 2);
        for &(_, id) in &g.state.players[i].hand {
            assert_eq!(g.spellboosts.get(&id).copied().unwrap_or(0), 1);
        }
    }
    #[test]
    fn summon_listeners_banish_before_world_draws() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10503210).unwrap();
        g.boards[i][0].countdown = Some(1);
        g.state.players[i].hand = vec![(10904110, 800), (10904110, 801)];
        g.state.players[i].deck = vec![90021120, 90021120];
        g.state.players[i].mana = 8;
        let cost = repo.get(11062310).unwrap().cost;
        let match_id = g
            .programs
            .keys()
            .copied()
            .find(|id| {
                let c = repo.get(*id).unwrap();
                c.cost == cost && c.card_type == "随从" && g.programs[id].triggers.is_empty()
            })
            .unwrap();
        g.summon(1 - i, match_id).unwrap();
        g.summon(i, 90021120).unwrap();
        g.summon(i, 90021120).unwrap();
        g.play(i, repo.get(11062310).unwrap(), 802, true);
        g.resolve(None).unwrap();
        assert_eq!(
            g.state.players[i]
                .hand
                .iter()
                .map(|v| v.0)
                .collect::<Vec<_>>(),
            [90021120, 90021120]
        );
    }
    #[test]
    fn sisters_summon_and_super_evolve_only_low_cost_followers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10012310, 90021120, 10904110];
        g.queue(i, 10864110, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck, [10012310, 10904110]);
        assert!(g.boards[i][0].super_evolved);
    }
    #[test]
    fn summoned_soldier_heals_and_only_first_puppet_gets_bane() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10121130).unwrap();
        g.state.players[i].health = 12;
        g.queue(i, 10121130, src, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 13);
        g.summon(i, 10171140).unwrap();
        for first in [true, false] {
            g.summon(i, 90071120).unwrap();
            g.resolve(None).unwrap();
            assert_eq!(g.boards[i].last().unwrap().bane, first);
        }
    }
    #[test]
    fn burst_bonus_applies_to_all_eligible_copies_in_hand() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10473310, 900), (10473310, 901), (90021120, 902)];
        g.queue(i, 10471120, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.burst_bonus.get(&900), Some(&1));
        assert_eq!(g.burst_bonus.get(&901), Some(&1));
        assert!(!g.burst_bonus.contains_key(&902));
    }
    #[test]
    fn repose_rejects_duplicates_and_torrent_extends_each_timed_crest() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for attacks in [0, 1] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].health = 10;
            g.attacks[i] = attacks;
            for source in [710, 711] {
                g.queue(i, 10362110, source, "fanfare");
                g.resolve(None).unwrap();
            }
            assert_eq!(g.emblems[i].len(), 1);
            g.queue(i, 10361110, 713, "fanfare");
            g.resolve(None).unwrap();
            assert_eq!(g.emblems[i].len(), 2);
            g.summon(i, 90021120).unwrap();
            g.summon(1 - i, 90021120).unwrap();
            g.queue(i, 90064310, 712, "play");
            g.resolve(None).unwrap();
            assert!(g.boards[1 - i].is_empty());
            assert!(g.emblems[i].iter().all(|x| x.countdown == Some(5)));
            g.emblem_timing(i, "turn_end").unwrap();
            assert_eq!(
                g.state.players[i].health,
                if attacks == 0 { 11 } else { 10 }
            );
            assert_eq!(g.boards[i][0].ward, attacks == 0);
        }
    }
    #[test]
    fn repose_draws_four_life_and_marwynn_counts_crests() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for id in [10363110, 10364120] {
            g.queue(i, id, 710, "evolve");
            g.resolve(None).unwrap();
        }
        assert_eq!(g.emblems[i].len(), 2);
        let four = g
            .programs
            .keys()
            .copied()
            .find(|&id| {
                repo.get(id).unwrap().life == Some(4) && repo.get(id).unwrap().card_type == "随从"
            })
            .unwrap();
        g.state.players[i].deck = vec![four, 90021120];
        g.emblem_timing(i, "turn_end").unwrap();
        assert_eq!(g.state.players[i].deck, [90021120]);
        assert_eq!(g.state.players[1 - i].health, 18);
    }
    #[test]
    fn himeka_locks_only_low_attack_followers_while_present() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for present in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            let id = 10364110;
            if present {
                g.summon(i, id).unwrap();
            }
            g.queue(i, id, 710, "fanfare");
            g.resolve(None).unwrap();
            assert_eq!(g.emblems[i].len(), 1);
            for attack in [4, 5] {
                g.summon(1 - i, 90021120).unwrap();
                g.boards[1 - i].last_mut().unwrap().attack = attack;
            }
            g.emblem_timing(i, "turn_end").unwrap();
            assert_eq!(g.boards[1 - i][0].permanent_lock, present);
            assert_eq!(g.boards[1 - i][0].banish_at_end, present);
            assert!(!g.boards[1 - i][1].permanent_lock);
        }
    }
    #[test]
    fn temple_counts_crests_and_barrier_blocks_one_hit_including_drain() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10362210).unwrap();
        g.state.players[i].health = 14;
        for id in [10361110, 10362110] {
            g.queue(i, id, 700, "fanfare");
            g.resolve(None).unwrap();
        }
        g.queue(i, 10362210, src, "activate");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(2));
        g.queue(i, 10362210, src, "activate");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 16);
        assert_eq!(g.leader_barriers[i], 1);
        let attacker = g.summon(1 - i, 90021120).unwrap();
        g.boards[1 - i][0].drain = true;
        g.state.players[1 - i].health = 12;
        g.attack(1 - i, attacker, None);
        assert_eq!(g.state.players[1 - i].health, 12);
        assert_eq!(g.state.players[i].health, 16);
        g.deal_to_leader(i, 3);
        assert_eq!(g.state.players[i].health, 13);
        g.queue(i, 10362210, 710, "last_words");
        g.resolve(None).unwrap();
        g.deal_to_leader(i, 5);
        assert_eq!(g.state.players[i].health, 15);
    }
    #[test]
    fn ezdia_spell_discounts_in_hand_and_checks_board_at_resolution() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for on_board in [false, true] {
            let mut g = structured(&repo);
            let i = g.active();
            let id = 10314120;
            let spell = 90014320;
            g.queue(i, id, 715, "evolve");
            g.resolve(None).unwrap();
            let &(card, entity) = g.state.players[i].hand.last().unwrap();
            assert_eq!(card, spell);
            let cost = g.cost(card, entity);
            g.apply(i, Action::EndTurn).unwrap();
            assert_eq!(g.cost(card, entity), cost - 1);
            g.apply(1 - i, Action::EndTurn).unwrap();
            assert_eq!(g.cost(card, entity), cost - 1);
            if on_board {
                g.summon(i, id).unwrap();
            }
            g.queue(i, spell, entity, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[1 - i].health, if on_board { 0 } else { 14 });
        }
    }
    #[test]
    fn krulle_heals_once_for_life_loss_and_gilnelise_drains() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let krulle = 10314110;
        let src = g.summon(i, krulle).unwrap();
        g.state.players[i].health = 10;
        for _ in 0..2 {
            g.summon(1 - i, 90021120).unwrap();
        }
        g.queue(i, krulle, src, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 11);
        assert!(g.boards[1 - i].is_empty());
        g.queue(i, krulle, src, "super_evolve");
        g.resolve(None).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 1);
        assert_eq!(g.state.players[i].health, 11);
        let gil = g.summon(i, 10304120).unwrap();
        assert!(g.boards[i][1].drain);
        g.state.players[i].max_mana = 10;
        g.state.players[1 - i].max_mana = 10;
        g.queue(i, 10304120, gil, "fanfare");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.state.players[i].hand.last().unwrap().0, 90004330);
    }
    #[test]
    fn targeted_permanent_cost_shifts_apply_only_to_eligible_cards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (id, delta) in [(10333310, 1), (90034310, 1), (10243310, -2)] {
            for unit in [90021120, 10314120] {
                let mut g = structured(&repo);
                let i = g.active();
                g.state.players[i].hand = vec![(unit, 710), (90004310, 711)];
                let cost = g.cost(unit, 710);
                let spell = g.cost(90004310, 711);
                g.summon(1 - i, 90021120).unwrap();
                g.queue(i, id, 701, "play");
                g.resolve(None).unwrap();
                if id != 90034310 {
                    g.resolve(Some(0)).unwrap();
                }
                assert_eq!(g.cost(unit, 710), (cost + delta).max(0));
                assert_eq!(g.cost(90004310, 711), spell);
                assert!(g.boards[1 - i].is_empty());
            }
        }
    }
    #[test]
    fn orca_draws_only_namesake_in_overflow() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for mana in [6, 7] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].max_mana = mana;
            g.state.players[i].deck = vec![10241310, 90021120];
            g.queue(i, 10241310, 700, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.boards[i][0].card_id, 90041130);
            assert_eq!(g.state.players[i].deck.len(), if mana == 7 { 1 } else { 2 });
            assert_eq!(g.state.players[i].deck.last(), Some(&90021120));
        }
    }
    #[test]
    fn absorption_copies_banished_target_and_serpent_hits_both_leaders() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(1 - i, 90021120).unwrap();
        g.queue(i, 10443310, 700, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.banished[1 - i], [(90021120, src)]);
        assert_eq!(g.state.players[i].hand.last().unwrap().0, 90021120);
        g.queue(i, 10153310, 701, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.state.players[1 - i].health, 17);
        assert_eq!(g.state.players[i].health, 18);
    }
    #[test]
    fn jeno_gains_barrier_and_knight_on_each_attack() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10123110).unwrap();
        assert!(!g.boards[i][0].barrier);
        for n in 1..=2 {
            let def = g.summon(1 - i, 90021120).unwrap();
            g.apply(i, Action::Attack(src, Some(def))).unwrap();
            assert_eq!(g.boards[i].len(), n + 1);
            assert_eq!(g.boards[i][n].card_id, 90021110);
            assert!(!g.boards[i][0].barrier);
        }
    }
    #[test]
    fn emil_counts_new_golem_and_guard_reads_buffed_health() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(1 - i, 90021120).unwrap();
        g.summon(i, 90031110).unwrap();
        g.queue(i, 10132120, 700, "evolve");
        g.resolve(None).unwrap();
        assert!(g.boards[1 - i].is_empty());
        g.boards[i][0].ward = true;
        let life = g.boards[i][0].health;
        g.summon(1 - i, 90021120).unwrap();
        g.boards[1 - i][0].health = 10;
        g.queue(i, 10262310, 701, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 10 - life - 1);
    }
    #[test]
    fn mino_enhance_never_fires_last_words_early() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for mana in [3, 4] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].mana = mana;
            g.state.players[i].hand = vec![(10152110, 710)];
            g.apply(
                i,
                if mana == 4 {
                    Action::PlayMode(0)
                } else {
                    Action::PlayCard(0)
                },
            )
            .unwrap();
            assert_eq!(g.boards[i][0].bane, mana == 4);
            assert_eq!(g.boards[i][0].ready, mana == 4);
            assert!(g.state.players[i].hand.is_empty());
            g.boards[i][0].destroyed = true;
            g.collect();
            g.resolve(None).unwrap();
            assert_eq!(g.state.players[i].hand[0].0, 90051110);
        }
    }
    #[test]
    fn research_act_buffs_follower_then_play_draws_and_ticks() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let lab = g.summon(i, 10332210).unwrap();
        let unit = 90021120;
        g.state.players[i].hand = vec![(unit, 710), (10462210, 711)];
        let price = g.cost(10462210, 711);
        g.state.players[i].mana = 10;
        g.apply(i, Action::ActivateAmulet(lab)).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.cost(10462210, 711), price - 1);
        assert_eq!(g.cost(unit, 710), repo.get(unit).unwrap().cost + 1);
        let before = g.state.players[i].deck.len();
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.boards[i][0].countdown, Some(4));
        assert_eq!(g.state.players[i].deck.len(), before - 1);
        assert_eq!((g.boards[i][1].attack, g.boards[i][1].health), (3, 3));
        let ship = g.summon(i, 10462210).unwrap();
        g.apply(i, Action::ActivateAmulet(ship)).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert!(g.boards[i][1].evolved);
        assert_eq!(g.boards[i].len(), 2);
    }
    #[test]
    fn wasteland_draws_two_even_when_no_other_card_exists() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10372210).unwrap();
        let before = g.state.players[i].deck.len();
        g.queue(i, 10372210, src, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck.len(), before - 2);
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck.len(), before - 3);
    }
    #[test]
    fn enhanced_twins_deal_damage_only_on_evolved_death() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for enhanced in [false, true] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].hand = vec![(10203120, 711)];
            g.state.players[i].mana = if enhanced { 5 } else { 4 };
            g.summon(1 - i, 90021120).unwrap();
            g.apply(
                i,
                if enhanced {
                    Action::PlayMode(0)
                } else {
                    Action::PlayCard(0)
                },
            )
            .unwrap();
            assert_eq!(g.boards[i][0].evolved, enhanced);
            assert_eq!(g.boards[1 - i].len(), 1);
            g.boards[i][0].destroyed = true;
            g.collect();
            g.resolve(None).unwrap();
            assert_eq!(g.boards[1 - i].is_empty(), enhanced);
        }
    }
    #[test]
    fn zooey_protects_through_opposing_end_without_consuming_barrier() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 10;
        g.state.players[i].max_mana = 10;
        g.state.players[i].hand = vec![(10444120, 700)];
        g.apply(i, Action::PlayMode(0)).unwrap();
        assert!(g.boards[i][0].storm);
        assert_eq!(g.state.players[i].max_health, 1);
        assert_eq!(g.state.players[i].health, 1);
        g.leader_barriers[i] = 1;
        g.deal_to_leader(i, 3);
        g.apply(i, Action::EndTurn).unwrap();
        g.deal_to_leader(i, 4);
        assert_eq!(g.leader_barriers[i], 1);
        assert_eq!(g.state.players[i].health, 1);
        g.apply(1 - i, Action::EndTurn).unwrap();
        g.deal_to_leader(i, 3);
        assert_eq!(g.leader_barriers[i], 0);
        g.deal_to_leader(i, 2);
        assert_eq!(g.state.players[i].health, 0);
    }
    #[test]
    fn laralem_rite_returns_evolved_at_opposing_end() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for paid in [false, true] {
            let mut g = structured(&repo);
            let i = g.active();
            let id = 10734110;
            if paid {
                g.summon(i, 90031210).unwrap();
                g.boards[i][0].earth_sigil_count = 1;
            }
            g.queue(i, id, 710, "fanfare");
            g.resolve(None).unwrap();
            assert_eq!(g.emblems[i].len(), usize::from(paid));
            g.apply(i, Action::EndTurn).unwrap();
            assert!(g.boards[i].is_empty());
            g.apply(1 - i, Action::EndTurn).unwrap();
            assert!(g.emblems[i].is_empty());
            assert_eq!(g.boards[i].len(), usize::from(paid));
            if paid {
                assert_eq!(g.boards[i][0].card_id, id);
                assert!(g.boards[i][0].evolved);
            }
        }
    }
    #[test]
    fn yube_crest_buffs_both_marine_attackers_but_gives_one_orca() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90021120, 711)];
        g.state.players[i].max_mana = 4;
        g.queue(i, 10544120, 700, "evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.state.players[i].max_mana, 5);
        assert!(g.state.players[i].hand.is_empty());
        for _ in 0..2 {
            let src = g.summon(i, 90041130).unwrap();
            let u = g.boards[i].last_mut().unwrap();
            u.ready = true;
            u.face = true;
            let attack = u.attack;
            g.apply(i, Action::Attack(src, None)).unwrap();
            assert_eq!(g.boards[i].last().unwrap().attack, attack + 1);
        }
        assert_eq!(g.state.players[i].hand.len(), 1);
        assert_eq!(g.state.players[i].hand[0].0, 90041130);
    }
    #[test]
    fn deck_discounts_round_up_again_and_new_copies_are_unmodified() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10104120];
        g.state.players[i].hand.clear();
        for src in [701, 702] {
            g.queue(i, 10244120, src, "fanfare");
            g.resolve(None).unwrap();
        }
        let op=Op::parse(&serde_json::json!({"kind":"add_card_to_deck","target":"own_leader","card_id":10104120})).unwrap();
        g.perform(i, &op, &[]);
        g.draw_for(i);
        g.draw_for(i);
        let mut prices = g.state.players[i]
            .hand
            .iter()
            .map(|&(id, entity)| g.cost(id, entity))
            .collect::<Vec<_>>();
        prices.sort();
        assert_eq!(prices, [3, 10]);
    }
    #[test]
    fn raio_transforms_spell_for_one_turn_and_discounts_only_followers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![90021120, 90004310, 10104120];
        g.state.players[i].hand = vec![(10104120, 712), (90004310, 713)];
        g.queue(i, 10334120, 702, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand[1], (90034310, 713));
        assert_eq!(g.cost(90034310, 713), 0);
        g.draw_for(i);
        g.draw_for(i);
        let hand = &g.state.players[i].hand;
        assert_eq!(g.cost(hand[2].0, hand[2].1), 7);
        assert_eq!(g.cost(hand[3].0, hand[3].1), 10);
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.cost(90034310, 713), repo.get(90034310).unwrap().cost);
    }
    #[test]
    fn dustdays_attack_reduces_life_then_combo_buffs_deck() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = 10714110;
        let src = g.summon(i, id).unwrap();
        g.boards[i][0].attack = 3;
        g.summon(1 - i, 90021120).unwrap();
        g.boards[1 - i][0].health = 8;
        g.played[i] = 2;
        g.queue(i, id, src, "fanfare");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 5);
        assert_eq!(g.played[i], 3);
        g.state.players[i].deck = vec![90021120];
        g.queue(i, id, src, "evolve");
        g.resolve(None).unwrap();
        g.emblem_timing(i, "turn_end").unwrap();
        g.draw_for(i);
        let &(card, entity) = g.state.players[i].hand.last().unwrap();
        assert_eq!(
            g.hand_stats(repo.get(card).unwrap(), entity),
            (Some(3), Some(3))
        );
    }
    #[test]
    fn granted_words_resummon_fresh_or_return_the_sword() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for sword in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            let old = g.summon(i, 90021120).unwrap();
            if sword {
                let src = g.summon(i, 10242210).unwrap();
                g.state.players[i].mana = 1;
                g.apply(i, Action::ActivateAmulet(src)).unwrap();
                g.apply(i, Action::Choose(0)).unwrap();
                assert_eq!(g.boards[i][0].attack, 3);
            } else {
                g.queue(i, 10953310, 710, "play");
                g.resolve(None).unwrap();
                g.resolve(Some(0)).unwrap();
            }
            g.boards[i][0].destroyed = true;
            g.collect();
            g.resolve(None).unwrap();
            assert_eq!(g.boards[i].len(), 1);
            assert_ne!(g.boards[i][0].entity_id, old);
            assert_eq!(
                g.boards[i][0].card_id,
                if sword { 10242210 } else { 90021120 }
            );
        }
    }
    #[test]
    fn artifact_grants_follow_card_out_of_hand() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(90071130, 711)];
        g.state.players[i].mana = 10;
        for (id, trigger) in [(10272310, "play"), (10273110, "evolve")] {
            g.queue(i, id, 700, trigger);
            g.resolve(None).unwrap();
            g.resolve(Some(0)).unwrap();
        }
        g.apply(i, Action::PlayCard(0)).unwrap();
        let u = &g.boards[i][0];
        assert!(u.ward && u.ready);
        let entity = u.entity_id;
        let op = Op::parse(&serde_json::json!({"kind":"destroy","target":"enemy_unit"})).unwrap();
        g.perform(1 - i, &op, &[entity]);
        g.collect();
        assert_eq!(g.boards[i].len(), 1);
        let before = g.state.players[i].deck.len();
        g.boards[i][0].health = 0;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck.len(), before - 1);
    }
    #[test]
    fn truth_copies_only_when_play_cost_differs() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for diff in [0, 1] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].mana = 10;
            g.state.players[i].hand = vec![(10333110, 711)];
            g.discounts.insert(711, diff);
            g.apply(i, Action::PlayCard(0)).unwrap();
            assert_eq!(g.boards[i].len(), if diff == 0 { 1 } else { 3 });
        }
    }
    #[test]
    fn crest_play_restriction_and_own_definition_return() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 11004110, 701, "super_evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i].len(), 1);
        g.state.players[i].hand = vec![(90021120, 711)];
        g.state.players[i].mana = 10;
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert!(g.boards[i][0].cannot_attack[i]);
        let old = g.boards[i][0].entity_id;
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 1);
        assert_ne!(g.boards[i][0].entity_id, old);
        assert!(!g.boards[i][0].cannot_attack[i]);
    }
    #[test]
    fn cutthroat_evolves_only_first_played_follower() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![90021120];
        g.queue(i, 10974110, 701, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i].len(), 1);
        g.state.players[i].hand = vec![(90021120, 711), (90021120, 712)];
        g.state.players[i].mana = 10;
        for first in [true, false] {
            g.apply(i, Action::PlayCard(0)).unwrap();
            assert_eq!(g.boards[i].last().unwrap().evolved, first);
        }
    }
    #[test]
    fn kukishiro_draw_checks_current_cost_and_owner() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].deck = vec![90021120, 10104120];
        g.queue(i, 10244120, 700, "fanfare");
        g.resolve(None).unwrap();
        g.queue(i, 10564120, 701, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        assert!(g.boards[1 - i].is_empty());
        g.state.players[i].deck = vec![10714110];
        g.draw_for(i);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i].len(), 1);
    }
    #[test]
    fn pascale_doubles_only_with_ten_sigils() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for count in [8, 9] {
            let mut g = structured(&repo);
            let i = g.active();
            g.summon(i, 90031210).unwrap();
            g.boards[i][0].earth_sigil_count = count;
            g.summon(i, 90021120).unwrap();
            g.queue(i, 10233310, 703, "play");
            g.resolve(None).unwrap();
            let before = g.state.players[i].deck.len();
            g.emblem_timing(i, "turn_end").unwrap();
            assert_eq!(g.state.players[i].deck.len(), before - 1);
            let unit = g.boards[i].last().unwrap();
            assert_eq!(unit.attack, if count == 9 { 4 } else { 2 });
            assert_eq!(unit.attack, unit.health);
        }
    }
    #[test]
    fn leader_area_listeners_bind_to_their_crest() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10264120, 700, "evolve");
        g.resolve(None).unwrap();
        g.queue(i, 10264120, 701, "last_words");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        let token = repo.get(90064110).unwrap();
        for u in &g.boards[i] {
            assert!(u.ward);
            assert_eq!(u.attack, token.attack.unwrap() + 1);
            assert_eq!(u.health, token.life.unwrap() + 2);
        }
        g.queue(i, 10414120, 702, "super_evolve");
        g.resolve(None).unwrap();
        g.state.players[i].hand = vec![(90021120, 711), (90021120, 712)];
        g.state.players[i].mana = 10;
        for first in [true, false] {
            g.apply(i, Action::PlayCard(0)).unwrap();
            assert_eq!(g.boards[i].last().unwrap().evolved, first);
        }
    }
    #[test]
    fn sword_companion_returns_only_once() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10321120).unwrap();
        for remaining in [1, 0] {
            g.boards[i][0].destroyed = true;
            g.collect();
            g.resolve(None).unwrap();
            assert_eq!(g.boards[i].len(), remaining);
        }
    }
    #[test]
    fn two_board_draw_reactions_precede_crest_summon() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].deck = vec![10714110, 10104120];
        g.summon(i, 10562120).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.queue(i, 10564120, 701, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i].len(), 1);
        let u = &g.boards[1 - i][0];
        assert_ne!(u.card_id, 90021120);
        assert_eq!(u.health, repo.get(u.card_id).unwrap().life.unwrap());
    }
    #[test]
    fn kuon_inherits_base_stats_of_three_fallen_shikigami() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10134110, 712)];
        g.state.players[i].mana = 10;
        g.apply(i, Action::PlayMode(0)).unwrap();
        let unit = g.boards[i].last().unwrap();
        assert_eq!(unit.card_id, 90034120);
        let defs = [90034110, 90031140, 90031130, 90034120].map(|id| repo.get(id).unwrap());
        assert_eq!(
            unit.attack,
            defs.iter().map(|c| c.attack.unwrap()).sum::<i64>()
        );
        assert_eq!(
            unit.health,
            defs.iter().map(|c| c.life.unwrap()).sum::<i64>()
        );
    }
    #[test]
    fn puppet_words_damage_and_velharia_banishes_all_namesakes() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10173130, 711, "fanfare");
        g.resolve(None).unwrap();
        g.queue(i, 10173130, 711, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 3);
        for u in &mut g.boards[i] {
            assert!(u.ward);
            u.destroyed = true;
        }
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 14);
        let src = g.summon(i, 10334110).unwrap();
        g.boards[i][0].super_evolved = true;
        g.boards[i][0].evolved = true;
        for _ in 0..2 {
            g.summon(1 - i, 90021120).unwrap();
        }
        g.queue(i, 10334110, src, "evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.banished[1 - i].len(), 2);
    }
    #[test]
    fn lymaga_curse_triggers_only_at_owners_end() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(1 - i, 90021120).unwrap();
        g.queue(i, 10214120, 711, "super_evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.state.players[1 - i].health, 20);
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert_eq!(g.state.players[1 - i].health, 19);
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn treasure_play_and_fusion_advance_crest_and_damage_enemies() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10324120, 701, "fanfare");
        g.resolve(None).unwrap();
        g.summon(i, 10323110).unwrap();
        g.emblems[i][0].countdown = Some(2);
        g.summon(1 - i, 90021120).unwrap();
        g.state.players[i].hand = vec![(90021320, 711)];
        g.state.players[i].mana = 10;
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.emblems[i][0].countdown, Some(1));
        assert!(g.boards[1 - i].is_empty());
        g.summon(1 - i, 90021120).unwrap();
        g.treasure_event(i, Event::TreasureFused);
        g.resolve(None).unwrap();
        assert!(g.emblems[i].is_empty());
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.state.players[i].hand.last().unwrap().0, 90024310);
    }
    #[test]
    fn ritter_modes_filter_royal_followers_before_leftmost() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for mode in 0..4 {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].health = 10;
            g.state.players[i].mana = 0;
            g.state.players[i].max_mana = 10;
            g.state.players[i].evolution_points = 0;
            for id in [90031110, 90021120, 90021120] {
                g.summon(i, id).unwrap();
            }
            g.queue(i, 10423310, 711, "play");
            g.resolve(None).unwrap();
            g.resolve(Some(mode)).unwrap();
            match mode {
                0 => {
                    assert_eq!(g.boards[i][1].granted_limit, 2);
                    assert_ne!(g.boards[i][2].granted_limit, 2);
                }
                1 => {
                    assert!(!g.boards[i][0].barrier);
                    assert!(g.boards[i][1].barrier && g.boards[i][2].barrier);
                }
                2 => {
                    assert_eq!(g.state.players[i].mana, 2);
                    assert_eq!(g.state.players[i].evolution_points, 1);
                }
                _ => assert_eq!(g.state.players[i].health, 16),
            }
        }
    }
    #[test]
    fn survival_triggers_each_hit_or_once_per_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10344110).unwrap();
        g.boards[i][0].health = 10;
        g.queue(i, 10344110, src, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 17);
        assert_eq!(g.boards[i][0].health, 4);
        let other = g.summon(i, 10344120).unwrap();
        g.queue(i, 10344120, other, "fanfare");
        g.resolve(None).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        let n = g.state.players[i].hand.len();
        for _ in 0..2 {
            g.boards[i][1].damage(1);
            g.collect();
            g.resolve(None).unwrap();
        }
        assert_eq!(g.state.players[i].hand.len(), n + 1);
        assert_eq!(g.boards[1 - i].len(), 1);
    }
    #[test]
    fn skullfane_counts_only_destroyed_amulets() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for _ in 0..2 {
            g.summon(i, 10863210).unwrap();
        }
        g.summon(1 - i, 90021120).unwrap();
        g.queue(i, 10163110, 700, "fanfare");
        g.resolve(None).unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.state.players[1 - i].health, 18);
    }
    #[test]
    fn omega_super_evolution_replays_random_fanfare() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10604110).unwrap();
        let a = g.boards[i][0].attack;
        g.state.players[i].max_mana = 10;
        g.state.players[i].mana = 0;
        g.queue(i, 10604110, src, "super_evolve");
        g.resolve(None).unwrap();
        assert!(
            g.boards[i][0].attack > a
                || g.state.players[i].mana > 0
                || g.state.players[1 - i].health < 20
        );
    }
    #[test]
    fn chloe_returns_and_veil_discounts_on_each_follower_departure() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].mana = 10;
        g.state.players[i].hand = vec![(10412110, 711), (90021120, 712), (10113130, 713)];
        let base = g.cost(10113130, 713);
        g.apply(i, Action::PlayMode(0)).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.boards[i][0].card_id, 90021120);
        assert_eq!(g.state.players[i].hand.last().unwrap().0, 10412110);
        assert_eq!(g.cost(10113130, 713), base - 1);
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.cost(10113130, 713), base - 2);
    }
    #[test]
    fn undead_crest_recognizes_granted_words_but_skips_without_them() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10954110, 700, "super_evolve");
        g.resolve(None).unwrap();
        let old = g.summon(i, 90021120).unwrap();
        g.summon(1 - i, 90021120).unwrap();
        g.emblem_timing(i, "turn_end").unwrap();
        assert_eq!(g.boards[1 - i].len(), 1);
        g.queue(i, 10953310, 701, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        g.emblem_timing(i, "turn_end").unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_ne!(g.boards[i][0].entity_id, old);
    }
    #[test]
    fn silence_precedes_damage_and_removes_printed_and_granted_words() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (card, event) in [
            (10861110, "evolve"),
            (10433110, "fanfare"),
            (10474120, "fanfare"),
        ] {
            let mut g = structured(&repo);
            let i = g.active();
            let n = if card == 10474120 { 2 } else { 1 };
            for _ in 0..n {
                let id = g.summon(1 - i, 10321120).unwrap();
                let u = g.boards[1 - i].last_mut().unwrap();
                u.barrier = true;
                u.health = 2;
                g.granted_words.insert(id, vec![GrantedWord::PuppetDamage]);
            }
            g.queue(i, card, 711, event);
            g.resolve(None).unwrap();
            for _ in 0..n {
                g.resolve(Some(0)).unwrap();
            }
            assert!(g.boards[1 - i].is_empty());
            assert_eq!(g.state.players[i].health, 20);
            g.deal_to_leader(1 - i, 2);
            assert_eq!(g.state.players[1 - i].health, if n == 2 { 17 } else { 18 });
        }
    }
    #[test]
    fn wheel_uses_three_different_modes_per_source() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10574110).unwrap();
        for n in 1..=4 {
            g.queue(i, 10574110, src, "turn_start");
            g.resolve(None).unwrap();
            assert_eq!(g.wheels[&src].len(), n.min(3));
        }
        assert_eq!(g.turn_discounts.values().copied().max(), Some(1));
    }
    #[test]
    fn milteo_destroys_six_others_and_evolves_played_followers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10554110).unwrap();
        for side in [i, 1 - i] {
            for _ in 0..3 {
                g.summon(side, 90021120).unwrap();
            }
        }
        g.queue(i, 10554110, src, "self_evolved");
        g.queue(i, 10554110, src, "self_super_evolved");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 1);
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.boards[i][0].entity_id, src);
        assert!(g.suppress_fanfare(i, 10304110));
        let fresh = g.summon(i, 10304110).unwrap();
        g.emblem_event(i, 10304110, fresh, "card_played");
        g.resolve(None).unwrap();
        assert!(g.boards[i][1].evolved);
    }
    #[test]
    fn great_manifest_deck_and_victory() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let src = g.summon(i, 10304110).unwrap();
        g.queue(i, 10304110, src, "evolve");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck.len(), 76);
        g.state.players[i].hand = vec![(90004320, 991), (90021120, 992)];
        g.emblem_timing(i, "turn_end").unwrap();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand.len(), 7);
        assert_eq!(g.state.players[i].hand[0].1, 991);
        g.state.players[i].deck.clear();
        g.draw_for(i);
        assert_eq!(g.winner(), Some(i));
    }
    #[test]
    fn congregant_copies_lose_one_health_each() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10313110).unwrap();
        g.resolve(None).unwrap();
        assert_eq!(
            g.boards[i].iter().map(|u| u.health).collect::<Vec<_>>(),
            [6, 5, 4, 3, 2]
        );
    }
    #[test]
    fn storm_survives_expiry_of_attack_lock() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10603110).unwrap();
        let u = &mut g.boards[i][0];
        u.storm = true;
        u.cannot_attack[i] = true;
        g.evolve_stats(i, id, false);
        g.apply(i, Action::EndTurn).unwrap();
        assert!(g.boards[i][0].ready && g.boards[i][0].face);
    }
    #[test]
    fn listener_spell_and_act() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for id in [10062120, 10461110, 10572120, 10161140] {
            g.summon(i, id).unwrap();
        }
        let atk = g.boards[i][3].attack;
        assert!(!g.boards[i][0].storm && !g.boards[i][1].drain);
        g.announce_act(1 - i, false);
        g.resolve(None).unwrap();
        assert!(!g.boards[i][0].storm);
        for _ in 0..2 {
            g.announce_act(i, false);
            g.resolve(None).unwrap();
        }
        assert_eq!(g.boards[i][3].attack, atk + 2);
        assert!(g.boards[i][0].storm && g.boards[i][0].face && g.boards[i][1].drain);
        for _ in 0..2 {
            g.spell_listeners(i);
            g.resolve(None).unwrap();
        }
        assert!(g.boards[i][2].evolved);
        assert_eq!(g.evolutions[i], 1);
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.boards[i][3].attack, atk);
    }
    #[test]
    fn listener_ceres_and_yuni() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for sup in [false, true] {
            let mut g = structured(&repo);
            let i = g.active();
            let id = g.summon(i, 10153110).unwrap();
            g.summon(i, 10402110).unwrap();
            g.summon(1 - i, 10402110).unwrap();
            if sup {
                g.evolve_stats(i, id, true);
            }
            g.state.players[i].health = 10;
            g.state.players[1 - i].health = 10;
            let u = &mut g.boards[i][0];
            u.wounds = 1;
            u.health -= 1;
            assert!(!u.barrier && u.bane);
            assert!(g.boards[i][1].aura);
            g.apply(i, Action::EndTurn).unwrap();
            assert_eq!(g.state.players[i].health, if sup { 15 } else { 13 });
            assert_eq!(g.state.players[1 - i].health, 10);
            assert_eq!(g.boards[i][0].wounds, 0);
            assert_eq!(g.boards[i][0].barrier, sup);
        }
    }
    #[test]
    fn silence_does_not_ready_an_opposing_evolved_follower() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(1 - i, 10062110).unwrap();
        g.evolve_stats(1 - i, id, false);
        g.queue(i, 10861110, 711, "evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert!(!g.boards[1 - i][0].ready);
        g.apply(i, Action::EndTurn).unwrap();
        assert!(g.boards[1 - i][0].ready);
    }
    #[test]
    fn last_words_draw_events_keep_deck_order() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.queue(i, 10564120, 701, "fanfare");
        g.resolve(None).unwrap();
        g.queue.in_last_words = true;
        g.queue.jobs.push_back(Job::EndLastWords);
        g.drawn_card(i, 10001120);
        g.drawn_card(i, 10001110);
        let actual = g
            .queue
            .jobs
            .iter()
            .filter_map(|j| {
                if let Job::DrawCrest(_, _, _, s) = j {
                    Some(s.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(actual.len(), 2);
        for (s, id) in actual.iter().zip([10001120, 10001110]) {
            assert!(s.ends_with(&format!("draw_cost_{}", repo.get(id).unwrap().cost)));
        }
    }
    #[test]
    fn burst_gauge_observation_is_per_card_and_capped() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10473310, 900), (10473310, 901), (90021120, 902)];
        g.burst_bonus.insert(900, 1);
        g.burst_bonus.insert(901, 18);
        let v = g.observation(i).unwrap();
        assert_eq!(v[59], f64::from(g.state.players[i].turns_started + 1) / 15.);
        assert_eq!(v[69], 1.);
        assert_eq!(v[79], 0.);
    }
    #[test]
    fn stone_break_needs_an_enemy_and_zero_attack_is_not_damage() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let ops = g.programs[&10472310].triggers["play"].clone();
        assert!(!g.valid_targets(i, 999, &ops));
        g.summon(1 - i, 10001120).unwrap();
        assert!(g.valid_targets(i, 999, &ops));
        let mut health = 20;
        let mut barriers = 0;
        assert_eq!(
            Battle::leader_hit(&mut health, &mut barriers, false, 1, 0),
            0
        );
        assert_eq!(
            Battle::leader_hit(&mut health, &mut barriers, false, 1, 1),
            2
        );
    }
    #[test]
    fn research_lab_uses_hand_cost_even_for_enhanced_play() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for inc in [0, 1] {
            let mut g = structured(&repo);
            let i = g.active();
            g.summon(i, 10332210).unwrap();
            g.state.players[i].mana = 8;
            g.state.players[i].hand = vec![(10001110, 700)];
            g.discounts.insert(700, -inc);
            g.apply(i, Action::PlayMode(0)).unwrap();
            assert_eq!(g.state.players[i].hand.len(), inc as usize);
        }
    }
    #[test]
    fn repeated_damage_lethal_precedes_last_words_draw() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[1 - i].health = 2;
        let n = g.state.players[1 - i].deck.len();
        g.summon(1 - i, 10001120).unwrap();
        let src = g.summon(i, 10344110).unwrap();
        g.queue(i, 10344110, src, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 0);
        assert_eq!(g.state.players[1 - i].deck.len(), n);
    }
    #[test]
    fn expiry_deaths_wait_until_attack_refresh() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10001120).unwrap();
        g.state.players[i].deck.clear();
        let deferred = g.queue.defer_deaths();
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert!(g.winner().is_none());
        g.queue.resume_deaths(deferred);
        g.resolve(None).unwrap();
        assert_eq!(g.winner(), Some(1 - i));
    }
    #[test]
    fn survival_lethal_stops_the_third_hit() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[1 - i].health = 2;
        let src = g.summon(i, 10344110).unwrap();
        let health = g.boards[i][0].health;
        g.queue(i, 10344110, src, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 0);
        assert_eq!(g.boards[i][0].health, health - 4);
    }
    #[test]
    fn raio_reduction_stops_at_zero_before_later_increases() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].deck = vec![10001120];
        g.queue(i, 10334120, 700, "fanfare");
        g.resolve(None).unwrap();
        g.draw_for(i);
        let (card, id) = g.state.players[i].hand[0];
        assert_eq!(g.cost(card, id), 0);
        for expected in [1, 2] {
            g.queue(i, 90034310, 701, "play");
            g.resolve(None).unwrap();
            assert_eq!(g.cost(card, id), expected);
        }
    }
    #[test]
    fn heavenspear_selects_only_unevolved_followers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let first = g.summon(i, 10001120).unwrap();
        g.evolve_stats(i, first, false);
        let op = &g.programs[&90014330].triggers["play"][0];
        assert!(g.candidates(i, 777, op).is_empty());
        let second = g.summon(i, 10001110).unwrap();
        let op = &g.programs[&90014330].triggers["play"][0];
        assert_eq!(g.candidates(i, 777, op), [second]);
        g.queue(i, 90014330, 777, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert!(g.boards[i][1].evolved);
    }
    #[test]
    fn generated_spells_and_omega_resolve() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 90064210).unwrap();
        g.state.players[i].hand.clear();
        g.queue(i, 90064320, 700, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.state.players[1 - i].health, 18);
        assert_eq!(g.state.players[i].hand[0].0, 90064320);
        g.summon(i, 10001110).unwrap();
        g.queue(i, 90034350, 701, "play");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.boards[i][0].granted_limit, 2);
        g.state.players[i].health = 11;
        g.summon(1 - i, 10001110).unwrap();
        let id = g.summon(i, 90074110).unwrap();
        g.queue(i, 90074110, id, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 16);
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn summoned_amulet_tokens_apply_printed_countdowns_and_words() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 15;
        g.summon(i, 90074210).unwrap();
        g.summon(i, 90064210).unwrap();
        g.summon(i, 90021210).unwrap();
        assert_eq!(
            g.boards[i].iter().map(|u| u.countdown).collect::<Vec<_>>(),
            [Some(1), Some(1), Some(7)]
        );
        assert!(g.boards[i][1].aura);
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 16);
        assert_eq!(g.boards[i].last().unwrap().card_id, 90074220);
        g.boards[i].last_mut().unwrap().destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[1 - i].health, 19);
        assert_eq!(g.boards[i].last().unwrap().card_id, 90074210);
    }
    #[test]
    fn agnes_excludes_defender_with_two_amulets() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for n in 1..=2 {
            let mut g = structured(&repo);
            let i = g.active();
            let src = g.summon(i, 10263110).unwrap();
            for _ in 0..n {
                g.summon(i, 10863210).unwrap();
            }
            let defender = g.summon(1 - i, 90021120).unwrap();
            g.summon(1 - i, 90021120).unwrap();
            g.queue.combat = Some((src, defender));
            g.queue(i, 10263110, src, "attack");
            g.resolve(None).unwrap();
            assert_eq!(g.boards[1 - i].len(), 3 - n);
            assert_eq!(g.boards[1 - i][0].entity_id, defender);
        }
    }
    #[test]
    fn ward_death_uses_granted_ward_and_skips_nonward() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.summon(i, 10162110).unwrap();
        let attack = g.boards[i][0].attack;
        for ward in [true, false, true] {
            g.summon(i, 90021120).unwrap();
            let u = g.boards[i].last_mut().unwrap();
            u.ward = ward;
            u.destroyed = true;
        }
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].attack, attack + 2);
    }
    #[test]
    fn destruction_counts_other_cards_including_amulets() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for n in 0..=2 {
            let mut g = structured(&repo);
            let i = g.active();
            let src = g.summon(i, 10373110).unwrap();
            for _ in 0..n {
                g.summon(i, 10863210).unwrap();
            }
            for _ in 0..3 {
                g.summon(1 - i, 90021120).unwrap();
            }
            g.queue(i, 10373110, src, "fanfare");
            g.resolve(None).unwrap();
            assert_eq!(g.boards[1 - i].len(), 3 - n);
            assert_eq!(g.boards[i].len(), 1);
            assert_eq!(g.boards[i][0].entity_id, src);
        }
    }
    #[test]
    fn chaos_flame_distributes_source_boost_count() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for _ in 0..2 {
            g.summon(1 - i, 90021120).unwrap();
        }
        g.queue(i, 10232310, 700, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 2);
        g.queue.source_boosts.insert(701, 3);
        g.queue(i, 10232310, 701, "play");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[1 - i].len(), 1);
        assert_eq!(g.boards[1 - i][0].health, 1);
    }
    #[test]
    fn apocalypse_replaces_deck_and_caps_health_at_one() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10104120, 700, "fanfare");
        g.resolve(None).unwrap();
        let mut ids = g.state.players[i].deck.clone();
        ids.sort_unstable();
        assert_eq!(
            ids,
            [
                90004110, 90004110, 90004110, 90004120, 90004120, 90004120, 90004130, 90004130,
                90004130, 90004310
            ]
        );
        g.queue(i, 90004310, 701, "play");
        g.resolve(None).unwrap();
        let p = &g.state.players[1 - i];
        assert_eq!((p.health, p.max_health), (1, 1));
    }
    #[test]
    fn grasshopper_selects_follower_at_combo_cost() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let card = 90021120;
        g.state.players[i].deck = vec![card, 90004310];
        g.played[i] = repo.get(card).unwrap().cost as usize + 1;
        g.queue(i, 10111140, 700, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck.len(), 2);
        g.played[i] -= 1;
        g.queue(i, 10111140, 701, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck, [90004310]);
    }
    #[test]
    fn idol_copies_only_opposing_banished_followers_on_own_turn() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = 11064120;
        let src = g.summon(i, id).unwrap();
        assert!(g.programs[&id].no_attack);
        g.board_banished(1 - i, 10863210, true);
        g.board_banished(i, 90021120, false);
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 1);
        let old = g.summon(1 - i, 90021120).unwrap();
        g.queue(i, id, src, "evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(0)).unwrap();
        assert_eq!(g.banished[1 - i], [(90021120, old)]);
        assert_eq!(g.boards[i][1].card_id, 90021120);
        assert_ne!(g.boards[i][1].entity_id, old);
    }
    #[test]
    fn amulet_cycle_counts_each_destroyed_amulet_and_wraps() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = 10964120;
        let src = g.summon(i, id).unwrap();
        g.state.players[i].health = 14;
        for _ in 0..3 {
            g.summon(i, 10863210).unwrap();
        }
        for _ in 0..2 {
            g.summon(1 - i, 90021120).unwrap();
        }
        g.queue(i, id, src, "evolve");
        g.resolve(None).unwrap();
        assert!(g.boards[1 - i].is_empty());
        assert_eq!(g.state.players[i].health, 16);
        assert_eq!(g.boards[i][1].card_id, 90061110);
        g.summon(1 - i, 90021120).unwrap();
        g.summon(i, 10863210).unwrap();
        g.boards[i].last_mut().unwrap().destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert!(g.boards[1 - i].is_empty());
    }
    #[test]
    fn dimension_stranger_counts_each_fusion_and_returns_once() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = 11074120;
        g.queue(i, id, 700, "last_words");
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i][0].countdown, Some(2));
        g.fusion_crests(i);
        g.resolve(None).unwrap();
        assert_eq!(g.emblems[i][0].countdown, Some(1));
        assert!(g.boards[i].is_empty());
        g.fusion_crests(i);
        g.resolve(None).unwrap();
        assert!(g.emblems[i].is_empty());
        assert_eq!(g.boards[i].len(), 1);
        assert_eq!(g.boards[i][0].card_id, id);
        let src = g.boards[i][0].entity_id;
        assert!(!g.boards[i][0].ready);
        g.queue(i, id, src, "any_fused");
        g.resolve(None).unwrap();
        assert!(g.boards[i][0].ready);
        assert!(!g.boards[i][0].face);
        g.queue(i, id, src, "super_evolve");
        g.resolve(None).unwrap();
        assert!(g.boards[i][0].face);
    }
    #[test]
    fn sisters_crest_grants_second_strike_only_against_a_follower() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for face in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            g.queue(i, 10864110, 700, "super_evolve");
            g.resolve(None).unwrap();
            let src = g.summon(i, 90021120).unwrap();
            let target = g.summon(1 - i, 90021120).unwrap();
            let u = &mut g.boards[i][0];
            u.super_evolved = true;
            u.evolved = true;
            u.ready = true;
            u.face = true;
            u.health = 6;
            g.apply(i, Action::Attack(src, (!face).then_some(target)))
                .unwrap();
            assert_eq!(g.boards[i][0].used, face);
            assert_eq!(g.legal().contains(&Action::Attack(src, None)), !face);
        }
    }
    #[test]
    fn shymm_crest_buffs_only_matching_attackers() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 10634110, 700, "super_evolve");
        g.resolve(None).unwrap();
        for card in [10631110, 90021120] {
            let id = g.summon(i, card).unwrap();
            let attack = g.boards[i].last().unwrap().attack;
            g.emblem_event(i, card, id, "attack_declared");
            g.resolve(None).unwrap();
            assert_eq!(
                g.boards[i].last().unwrap().attack,
                attack + i64::from(card == 10631110)
            );
        }
    }
    #[test]
    fn queued_heal_keeps_evolution_state_after_source_dies() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 8;
        let source = g.summon(i, 10742120).unwrap();
        g.boards[i][0].evolved = true;
        g.queue(i, 10742120, source, "turn_end");
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].health, 10);
    }
    #[test]
    fn ruin_counts_only_removed_cards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![90021120, 90074140, 10031310];
        g.summon(1 - i, 90074140).unwrap();
        g.queue(i, 10543110, 700, "super_evolve");
        g.resolve(None).unwrap();
        assert_eq!(
            g.banished[i].iter().map(|v| v.0).collect::<Vec<_>>(),
            [90021120, 10031310]
        );
        assert_eq!(g.state.players[i].deck, [90074140]);
        assert_eq!(g.boards[1 - i][0].health, 1);
    }
    #[test]
    fn priest_selects_one_amulet_in_hand() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10161210, 800), (10001110, 801), (10363210, 802)];
        g.queue(i, 10161110, 999, "evolve");
        g.resolve(None).unwrap();
        g.resolve(Some(1)).unwrap();
        assert_eq!(g.discounts.get(&802), Some(&1));
        assert!(!g.discounts.contains_key(&800));
    }
    #[test]
    fn william_uses_spellboost_count_before_leaving_hand() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10132130, 800), (10001110, 801)];
        g.state.players[i].mana = 10;
        let op=Op::parse(&serde_json::json!({"kind":"spellboost_hand","target":"own_hand","amount":1,"hand_filter":{"keyword":"魔力增幅"}})).unwrap();
        assert_eq!(g.candidates(i, 999, &op), [800]);
        g.summon(1 - i, 10001110).unwrap();
        g.boards[1 - i][0].health = 6;
        g.boost_in_hand(i, 800, 3);
        g.apply(i, Action::PlayCard(0)).unwrap();
        assert_eq!(g.boards[1 - i][0].health, 3);
    }

    #[test]
    fn bandnight_uses_discounted_cost_of_discard() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10144110, 800)];
        g.discounts.insert(800, 1);
        let cost = g.cost(10144110, 800);
        g.summon(1 - i, 10001110).unwrap();
        g.boards[1 - i][0].health = 12;
        g.queue(i, 10144110, 777, "fanfare");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert!(g.state.players[i].hand.is_empty());
        assert_eq!(g.boards[1 - i][0].health, 12 - cost);
    }

    #[test]
    fn skybound_art_replaces_base_damage_at_fifteen() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for (bonus, damage) in [(4, 3), (5, 6)] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].mana = 10;
            g.state.players[i].turns_started = 10;
            g.state.players[i].hand = vec![(10473310, 900)];
            for _ in 0..bonus {
                g.schedule_evolution_listeners(i);
            }
            g.apply(i, Action::PlayCard(0)).unwrap();
            assert_eq!(g.state.players[1 - i].health, 20 - damage);
        }
    }

    #[test]
    fn skybound_art_supersedes_mass_evolution() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for turn in [9, 10, 15] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].mana = 10;
            g.state.players[i].turns_started = turn;
            g.state.players[i].hand = vec![(10424120, 900)];
            let id = g.summon(i, 10001110).unwrap();
            g.evolve_stats(i, id, false);
            g.summon(i, 10001110).unwrap();
            g.apply(i, Action::PlayCard(0)).unwrap();
            assert!(!g.boards[i][0].super_evolved);
            for u in &g.boards[i][1..] {
                assert_eq!(u.evolved, turn >= 10);
                assert_eq!(u.super_evolved, turn >= 15);
            }
        }
    }

    #[test]
    fn belial_crest_expires_on_fourth_reduction() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue_play(i, 10454120, 800, "fanfare", 15);
        g.resolve(None).unwrap();
        for n in (0..4).rev() {
            g.queue(i, 10454120, 800, "super_evolve");
            g.resolve(None).unwrap();
            if n > 0 {
                assert_eq!(g.emblems[i][0].countdown, Some(n));
                assert_eq!(g.state.players[1 - i].health, 20);
            }
        }
        assert!(g.emblems[i].is_empty());
        assert_eq!(g.state.players[1 - i].health, 0);
    }

    #[test]
    fn lu_woh_reduces_storm_damage_and_restores_only_lost_attack() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let j = 1 - i;
        g.queue(j, 10474110, 777, "burst:10");
        g.resolve(None).unwrap();
        let unit = g.summon(i, 10001110).unwrap();
        let u = &mut g.boards[i][0];
        u.storm = true;
        u.ready = true;
        u.face = true;
        u.attack = 2;
        g.apply(i, Action::Attack(unit, None)).unwrap();
        assert_eq!(g.state.players[j].health, 20);
        assert_eq!(g.boards[i][0].attack, 0);
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.boards[i][0].attack, 2);
    }

    #[test]
    fn sandalphon_invokes_one_copy_and_heals_only_wounds() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].deck = vec![10404110, 10001110, 10404110];
        g.evolutions[i] = 5;
        g.invoke_start(i);
        assert_eq!(g.state.players[i].deck.len(), 3);
        g.evolutions[i] = 6;
        g.invoke_start(i);
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].deck, [10404110, 10001110]);
        assert_eq!(g.state.players[i].hand[0].0, 10404110);
        assert!(g.boards[i].is_empty());
        assert_eq!(g.emblems[i].len(), 1);
        g.summon(i, 10001110).unwrap();
        let u = &mut g.boards[i][0];
        u.health = 3;
        u.wounds = 1;
        g.emblem_timing(i, "turn_end").unwrap();
        assert_eq!(g.boards[i][0].health, 4);
        g.emblem_timing(i, "turn_end").unwrap();
        assert_eq!(g.boards[i][0].health, 4);
    }

    #[test]
    fn summon_from_deck_removes_one_per_name() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10001110, 10001110, 10001120, 10741310];
        scripted(
            &mut g,
            serde_json::json!({"kind":"summon_from_deck","target":"own_leader","amount":3,"card_type_filter":"随从","cost_max":10}),
        );
        assert_eq!(g.state.players[i].deck, [10001110, 10741310]);
        assert_eq!(g.boards[i].len(), 2);
    }

    #[test]
    fn effect_evolution_summons_before_pending_last_words_draw() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.state.players[i].deck = vec![10001110];
        g.summon(i, 10651110).unwrap();
        let source = g.summon(i, 10653110).unwrap();
        g.queue(i, 10653110, source, "fanfare");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        let bat = g.boards[i].iter().find(|u| u.card_id == 90051120).unwrap();
        assert!(bat.evolved);
        assert!(bat.entity_id < g.state.players[i].hand[0].1);
    }

    #[test]
    fn opponent_turn_destroys_hand_copies_not_originals() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10172320, 800), (90071140, 801), (90071150, 802)];
        g.state.players[i].mana = 10;
        for a in [
            Action::PlayCard(0),
            Action::Choose(0),
            Action::Choose(0),
            Action::EndTurn,
        ] {
            g.apply(i, a).unwrap();
        }
        assert_eq!(g.boards[i].len(), 2);
        g.apply(1 - i, Action::EndTurn).unwrap();
        assert!(g.boards[i].is_empty());
        assert!(
            g.state.players[i]
                .hand
                .starts_with(&[(90071140, 801), (90071150, 802)])
        );
    }

    #[test]
    fn tome_refunds_two_pp_for_own_crystallized_follower() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].max_mana = 10;
        g.state.players[i].mana = 10;
        g.play(i, repo.get(10661110).unwrap(), 811, true);
        g.resolve(None).unwrap();
        assert!(g.boards[i][0].amulet);
        g.state.players[i].mana = 0;
        let source = g.summon(i, 10663210).unwrap();
        g.queue(i, 10663210, source, "play");
        g.resolve(None).unwrap();
        g.apply(i, Action::Choose(0)).unwrap();
        assert_eq!(g.state.players[i].mana, 2);
        assert_eq!(g.destroyed_amulets[i], [10661110]);
    }
    #[test]
    fn selecting_an_own_amulet_remembers_it_after_destruction() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for own in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].max_mana = 10;
            g.state.players[i].mana = 0;
            let side = if own { i } else { 1 - i };
            g.summon(side, 10703210).unwrap();
            let source = g.summon(i, 10663210).unwrap();
            g.queue(i, 10663210, source, "play");
            g.resolve(None).unwrap();
            g.apply(i, Action::Choose(0)).unwrap();
            assert_eq!(g.state.players[i].mana, if own { 2 } else { 0 });
            assert_eq!(g.destroyed_amulets[side], [10703210]);
        }
    }
    #[test]
    fn summons_copy_current_source_stats() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let entity = g.summon(i, 11023110).unwrap();
        g.boards[i][0].attack = 7;
        g.boards[i][0].health = 8;
        g.queue(i, 11023110, entity, "fanfare");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 3);
        for u in &g.boards[i][1..] {
            assert_eq!((u.attack, u.health), (7, 8));
        }
    }

    #[test]
    fn evidence_changes_detective_and_copy_independently() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        for evidence in [true, false] {
            let mut g = structured(&repo);
            let i = g.active();
            g.state.players[i].hand = vec![(11024110, 800)];
            g.state.players[i].mana = 10;
            g.announce_act(i, evidence);
            g.apply(i, Action::PlayCard(0)).unwrap();
            let original = &g.boards[i][0];
            let copy = &g.boards[i][1];
            assert_eq!(
                (original.attack, original.health),
                if evidence { (7, 5) } else { (5, 6) }
            );
            assert_eq!((original.storm, original.drain), (evidence, !evidence));
            assert_eq!((copy.ward, copy.bane), (evidence, !evidence));
            assert!(!original.ward && !original.bane && !copy.storm && !copy.drain);
        }
    }

    #[test]
    fn expiring_crest_cannot_trigger_another_expired_crest() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        for (id, name) in [
            (10704110, "illamrita_designated_target"),
            (10724110, "gildaria_anathema_attunement"),
        ] {
            g.emblems[i].push(Emblem {
                source: id,
                emblem_id: name.into(),
                entity_id: id as u64,
                countdown: Some(1),
            });
        }
        g.emblem_timing(i, "turn_start").unwrap();
        assert_eq!(g.boards[i].len(), 1);
        assert_eq!(g.state.players[1 - i].health, 20);
    }

    #[test]
    fn final_act_does_not_consume_crest_when_deck_out_ends_game() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.queue(i, 11033310, 700, "play");
        g.resolve(None).unwrap();
        let id = g.emblems[i][0].entity_id;
        g.queue.emblem_activations.insert(id, 2);
        g.state.players[i].deck.clear();
        g.state.players[i].mana = 4;
        let evidence = g.summon(i, 90001210).unwrap();
        g.apply(i, Action::ActivateAmulet(evidence)).unwrap();
        assert!(g.winner().is_some());
        assert_eq!(g.emblems[i][0].entity_id, id);
    }

    #[test]
    fn healing_tracks_damage_and_caps_leader_recovery() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 14;
        let id = g.summon(i, 10342110).unwrap();
        g.boards[i][0].health = 5;
        g.boards[i][0].hit(2, false, false);
        for _ in 0..2 {
            g.queue(i, 10342110, id, "turn_end");
            g.resolve(None).unwrap();
        }
        assert_eq!(g.boards[i][0].health, 5);
        assert_eq!(g.state.players[i].health, 16);
    }

    #[test]
    fn super_evolution_reacts_in_both_hands() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand = vec![(10721110, 800), (10441120, 801)];
        g.state.players[1 - i].hand = vec![(10303110, 802)];
        let id = g.summon(i, 10434110).unwrap();
        g.evolve_stats(i, id, true);
        g.on_super_evolution(i, id, 10434110);
        assert_eq!(g.cost(10721110, 800), 3);
        g.resolve(None).unwrap();
        assert_eq!(g.cost(10721110, 800), 1);
        assert_eq!(g.cost(10441120, 801), 0);
        assert_eq!(g.hand_keywords[&802], ["疾驰"]);
    }

    #[test]
    fn damaged_filter_checks_before_clash() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let target = g.summon(1 - i, 10001110).unwrap();
        g.queue.combat = Some((800, target));
        let op=Op::parse(&serde_json::json!({"kind":"destroy","target":"attack_target","target_damaged_filter":true})).unwrap();
        assert!(g.candidates(i, 800, &op).is_empty());
        g.boards[1 - i][0].health = 3;
        g.boards[1 - i][0].hit(1, false, false);
        assert_eq!(g.candidates(i, 800, &op), [target]);
    }

    #[test]
    fn azvaldt_needs_every_printed_cost_and_resummons_distinct_names() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        let id = g.summon(i, 10903210).unwrap();
        g.destroyed_followers[i] = vec![10001110, 10001110, 10001120];
        g.played_costs[i] = 0b11111011;
        g.queue(i, 10903210, id, "turn_end");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i][0].card_id, 10903210);
        g.played_costs[i] = 255;
        g.queue(i, 10903210, id, "turn_end");
        g.resolve(None).unwrap();
        assert_eq!(g.boards[i].len(), 2);
        for u in &g.boards[i] {
            assert_eq!(u.attack, repo.get(u.card_id).unwrap().attack.unwrap() + 3);
        }
    }

    #[test]
    fn destroyed_crystallized_card_returns_as_an_amulet() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.destroyed_amulets[i].push(10663110);
        g.queue(i, 10162130, 800, "last_words");
        g.resolve(None).unwrap();
        assert!(g.boards[i][0].amulet);
        assert_eq!(g.boards[i][0].countdown, Some(3));
        assert_eq!(g.entries[i], 0);
    }

    #[test]
    fn tome_consumes_ten_faith_once() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].hand.clear();
        g.faiths[i].insert("ancient_tome".into(), (700, 9, 0));
        g.queue(i, 10664120, 800, "turn_end");
        g.resolve(None).unwrap();
        assert!(g.state.players[i].hand.is_empty());
        g.summon(i, 10703210).unwrap();
        g.boards[i][0].destroyed = true;
        g.collect();
        g.resolve(None).unwrap();
        g.queue(i, 10664120, 800, "turn_end");
        g.resolve(None).unwrap();
        assert_eq!(g.state.players[i].hand[0].0, 90064320);
        assert_eq!(g.faiths[i]["ancient_tome"].1, 0);
    }

    #[test]
    fn faith_is_placed_before_the_opening_hand_and_copies_do_not_stack() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let book = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let g = Battle::with_rules(
            &repo,
            0,
            [3, 6],
            [vec![10634120; 40], vec![10664120; 40]],
            true,
            &book,
        )
        .unwrap();
        assert_eq!(g.faiths[0]["eld_crystals"], (1, 0, 0));
        assert_eq!(g.faiths[1]["ancient_tome"], (2, 0, 0));
        assert_eq!(g.state.players[0].hand[0].1, 3);
    }
    #[test]
    fn crystal_distribution_preserves_the_total_and_faith() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].health = 5;
        g.faiths[i].insert("eld_crystals".into(), (700, 9, 0));
        g.queue(i, 90034330, 701, "play");
        g.resolve(None).unwrap();
        let u = &g.boards[i][0];
        let buff = u.attack - repo.get(10631110).unwrap().attack.unwrap();
        assert_eq!(g.faiths[i]["eld_crystals"].1, 10);
        assert_eq!(
            buff + i64::from(g.state.players[i].health - 5 + 20 - g.state.players[1 - i].health),
            10
        );
    }

    #[test]
    fn end_invocation_fills_vacated_amulet_slot_before_last_words() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut g = structured(&repo);
        let i = g.active();
        g.state.players[i].deck = vec![10904110, 10001110];
        g.played_costs[i] = 255;
        g.summon(i, 10903210).unwrap();
        for _ in 0..4 {
            g.summon(i, 10001110).unwrap();
        }
        g.destroyed_followers[i].push(10001120);
        g.apply(i, Action::EndTurn).unwrap();
        assert_eq!(g.state.players[i].deck, [10001110]);
        let last = g.boards[i].last().unwrap();
        assert_eq!(last.card_id, 10904110);
        assert_eq!(last.attack, repo.get(10904110).unwrap().attack.unwrap() + 3);
    }
}
