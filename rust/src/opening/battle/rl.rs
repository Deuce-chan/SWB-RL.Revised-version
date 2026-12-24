//! V1 observations and stable action slots for basic and structured matches.
use super::*;
use std::sync::Arc;
const ATTACK: usize = 10;
const EVOLVE: usize = 40;
const CHOICE: usize = 45;
const SUPER: usize = CHOICE + 16 + 18 + 9 * 3;
pub const ACTION_SIZE: usize = SUPER + 6;
pub const OBS_SIZE: usize = 304;
const GLOBAL_SCALES: [f64; 24] = [
    20., 20., 10., 10., 40., 40., 9., 9., 200., 2., 2., 200., 200., 1., 1., 1., 20., 20., 10., 10.,
    10., 10., 10., 10.,
];

/// One-based vocabulary shared by the learner and replay diagnostics.
pub fn vocabulary(repo: &Repository) -> Result<std::collections::BTreeMap<i64, u16>, String> {
    let mut vocab = std::collections::BTreeMap::new();
    for id in repo.card_ids() {
        vocab.insert(id, 0u16);
    }
    for (index, token) in vocab.values_mut().enumerate() {
        *token = u16::try_from(index + 1).map_err(|_| "SWB2 vocabulary too large")?;
    }
    Ok(vocab)
}

pub const SWB2_BYTES: usize = 4 + ACTION_SIZE + 4 * (OBS_SIZE + 99);

impl Battle<'_> {
    /// Append the exact wire row used by the V1 learner.
    pub(super) fn write_swb2(
        &self,
        buf: &mut Vec<u8>,
        obs: &[f64],
        vocab: &std::collections::BTreeMap<i64, u16>,
        status: u8,
        actions: &mut Vec<(usize, Action)>,
    ) -> Result<(), String> {
        actions.clear();
        let start = buf.len();
        if status != 0 {
            buf.resize(start + SWB2_BYTES, 0);
            buf[start + 1] = status;
            return Ok(());
        }
        let seat = self.active();
        if obs.len() != OBS_SIZE {
            return Err("V1 shape mismatch".into());
        }
        buf.extend([seat as u8, 0, 0, 0]);
        let mask = self
            .collect_slots(true, |id, a| actions.push((id, a)))?
            .bytes();
        buf.extend(mask);
        // Fixed bounds and independent casts allow LLVM to vectorize the conversion.
        let mut values = [[0u8; 4]; OBS_SIZE];
        for (out, x) in values.iter_mut().zip(obs) {
            *out = (*x as f32).to_le_bytes();
        }
        buf.extend_from_slice(values.as_flattened());
        for token in self.v1_identity(vocab) {
            buf.extend_from_slice(&token.to_le_bytes());
        }
        Ok(())
    }
}

/// Four independent matches per tile. The CPU worker owns the scratch space.
pub struct ObservationTile {
    rows: [Vec<f64>; 4],
}
impl Default for ObservationTile {
    fn default() -> Self {
        Self {
            rows: std::array::from_fn(|_| Vec::with_capacity(OBS_SIZE)),
        }
    }
}
impl ObservationTile {
    pub fn active_rows(&mut self, games: [Option<&Battle<'_>>; 4]) -> &[Vec<f64>; 4] {
        let mut columns = [[0.; 4]; 24];
        for (lane, game) in games.into_iter().enumerate() {
            if let Some(game) = game {
                let raw = game.fill_observation(game.active(), &mut self.rows[lane]);
                for (column, value) in columns.iter_mut().zip(raw) {
                    column[lane] = value;
                }
            } else {
                self.rows[lane].clear();
            }
        }
        if games.iter().all(Option::is_none) {
            return &self.rows;
        }
        normalize_columns(&mut columns);
        for (lane, row) in self.rows.iter_mut().enumerate() {
            for (to, col) in row.iter_mut().zip(&columns) {
                *to = col[lane];
            }
        }
        &self.rows
    }
}
fn normalize_columns(cols: &mut [[f64; 4]; 24]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        return unsafe { divide_columns(cols) };
    }
    for (column, d) in cols.iter_mut().zip(GLOBAL_SCALES) {
        for n in column {
            *n /= d;
        }
    }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn divide_columns(cols: &mut [[f64; 4]; 24]) {
    use std::arch::x86_64::*;
    for (column, d) in cols.iter_mut().zip(GLOBAL_SCALES) {
        // Every array is exactly four f64 values; divide before narrowing to FP32.
        unsafe {
            let x = _mm256_loadu_pd(column.as_ptr());
            _mm256_storeu_pd(column.as_mut_ptr(), _mm256_div_pd(x, _mm256_set1_pd(d)));
        }
    }
}
fn bit(v: bool) -> f64 {
    u8::from(v) as f64
}

// Keep the original f64 divisions (including negative attack and zero).
#[inline]
fn card_features(input: [f64; 4]) -> [f64; 4] {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        return unsafe { card_features_avx(input) };
    }
    [
        input[0] / 10.,
        input[1] / 20.,
        input[2] / 20.,
        input[3] / 9.,
    ]
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn card_features_avx(mut input: [f64; 4]) -> [f64; 4] {
    use std::arch::x86_64::*;
    // The input and output are one complete four-value vector.
    unsafe {
        let x = _mm256_loadu_pd(input.as_ptr());
        _mm256_storeu_pd(
            input.as_mut_ptr(),
            _mm256_div_pd(x, _mm256_setr_pd(10., 20., 20., 9.)),
        );
    }
    input
}
#[test]
fn exact_feature_division() {
    for i in -100..256 {
        let x = i as f64;
        assert_eq!(
            card_features([x; 4]).map(f64::to_bits),
            [x / 10., x / 20., x / 20., x / 9.].map(f64::to_bits)
        );
    }
}
impl Battle<'_> {
    pub(super) fn slot(&self, a: Action) -> usize {
        self.encode_slot(a, false)
    }
    fn encode_slot(&self, a: Action, swb2: bool) -> usize {
        let i = self.active();
        let index = |side: usize, id: u64| {
            self.boards[side]
                .iter()
                .position(|u| u.entity_id == id)
                .expect("legal entity")
        };
        match a {
            Action::EndTurn => 0,
            Action::UseExtraPp => SUPER + 5,
            Action::GravePage(next) => 61 + usize::from(next),
            Action::Choose(k) if self.queue.grave_page.is_some() => 63 + k as usize,
            Action::Choose(k) => CHOICE + k as usize,
            Action::BeginFusion(id) => {
                let hand = &self.state.players[i].hand;
                let k = hand.iter().position(|h| h.1 == id).unwrap();
                // SWB2 always uses the second special-action slot. Published policies
                // retain their first slot on cards with no alternate play mode.
                let split = swb2 || !self.programs[&hand[k].0].enhancements.is_empty();
                CHOICE + 16 + 18 + k * 3 + usize::from(split)
            }
            Action::PlayMode(k) => CHOICE + 16 + 18 + k * 3,
            Action::PlayCard(k) => 1 + k,
            Action::ActivateAmulet(id) | Action::Evolve(id) => EVOLVE + index(i, id),
            Action::SuperEvolve(id) => SUPER + index(i, id),
            Action::Attack(id, t) => {
                ATTACK + index(i, id) * 6 + t.map_or(0, |x| 1 + index(1 - i, x))
            }
        }
    }
    fn slots(&self, swb2: bool) -> Result<slots::Slots, String> {
        self.collect_slots(swb2, |_, _| {})
    }
    fn collect_slots(
        &self,
        swb2: bool,
        mut record: impl FnMut(usize, Action),
    ) -> Result<slots::Slots, String> {
        let mut bits = slots::Slots::default();
        let mut valid = true;
        self.visit_legal(|a| {
            let id = self.encode_slot(a, swb2);
            valid &= bits.insert(id);
            record(id, a);
        });
        if !valid {
            return Err("action mask collision".into());
        }
        if bits.len() == 0 {
            return Err("no legal action".into());
        }
        Ok(bits)
    }
    pub fn checked_mask(&self) -> Result<[u8; ACTION_SIZE], String> {
        Ok(self.slots(false)?.bytes())
    }
    pub fn v1_mask(&self) -> Result<[u8; ACTION_SIZE], String> {
        Ok(self.slots(true)?.bytes())
    }
    pub fn mask(&self) -> Vec<bool> {
        let mut set = slots::Slots::default();
        self.visit_legal(|a| {
            set.insert(self.slot(a));
        });
        set.bytes().into_iter().map(|v| v != 0).collect()
    }
    pub fn step(&mut self, id: usize) -> Result<f64, String> {
        self.step_encoded(id, false)
    }
    fn step_encoded(&mut self, id: usize, swb2: bool) -> Result<f64, String> {
        let p = self.active();
        let mut selected = None;
        self.visit_legal(|a| {
            if selected.is_none() && self.encode_slot(a, swb2) == id {
                selected = Some(a)
            }
        });
        let action = selected.ok_or_else(|| format!("Illegal action: {id}"))?;
        self.apply_legal(p, action)?;
        Ok(self.winner().map_or(0., |x| if x == p { 1. } else { -1. }))
    }
    pub fn observation(&self, i: usize) -> Result<Vec<f64>, String> {
        if i > 1 {
            return Err("invalid perspective".into());
        }
        let mut v = Vec::with_capacity(OBS_SIZE);
        let raw = self.fill_observation(i, &mut v);
        for (dst, (value, scale)) in v.iter_mut().zip(raw.into_iter().zip(GLOBAL_SCALES)) {
            *dst = value / scale;
        }
        Ok(v)
    }
    fn fill_observation(&self, i: usize, v: &mut Vec<f64>) -> [f64; 24] {
        v.clear();
        v.resize(24, 0.);
        let j = 1 - i;
        let s = &self.state;
        let a = &s.players[i];
        let b = &s.players[j];
        let pending = matches!(s.phase, Phase::Mulligan | Phase::AwaitingChoice);
        let raw = [
            a.health as f64,
            b.health as f64,
            a.mana as f64,
            a.max_mana as f64,
            a.deck.len() as f64,
            b.deck.len() as f64,
            a.hand.len() as f64,
            b.hand.len() as f64,
            s.turn as f64,
            a.evolution_points as f64,
            b.evolution_points as f64,
            a.turns_started as f64,
            b.turns_started as f64,
            bit(self.evolved[i]),
            bit(self.evolved[j]),
            bit(pending),
            a.shadows as f64,
            b.shadows as f64,
            self.entries[i] as f64,
            self.entries[j] as f64,
            self.played[i] as f64,
            self.played[j] as f64,
            self.attacks[i] as f64,
            self.attacks[j] as f64,
        ];
        v.extend([0.; 2]);
        let times = [i, j].map(|k| self.emblems[k].iter().filter_map(|e| e.countdown).min());
        v.extend([i, j].map(|k| self.emblems[k].len() as f64 / 10.));
        v.extend(times.map(|n| bit(n.is_some())));
        v.extend(times.map(|n| f64::from(n.unwrap_or_default()) / 10.));
        for p in [a, b] {
            v.extend((1..=7).map(|id| bit(id == p.class_id)))
        }
        v.extend([
            a.super_evolution_points as f64 / 2.,
            b.super_evolution_points as f64 / 2.,
            bit(self.sup[i]),
            bit(self.sup[j]),
            bit(a.max_mana >= 7),
            bit(b.max_mana >= 7),
        ]);
        for &(id, entity) in &a.hand {
            let c = self.repo.get(id).unwrap();
            let program = &self.programs[&id];
            let (attack, health) = self.hand_stats(c, entity);
            let [cost, attack, health, fusions] = card_features([
                self.adjusted_cost(c.cost, program.boost_reduction, entity) as f64,
                attack.unwrap_or(0) as f64,
                health.unwrap_or(0) as f64,
                self.fused.get(&entity).map_or(0, Vec::len) as f64,
            ]);
            v.extend([
                1.,
                cost,
                attack,
                health,
                bit(c.card_type == "随从"),
                bit(c.card_type == "护符"),
                bit(c.card_type == "法术"),
                if program.bursts.is_empty() {
                    0.
                } else {
                    f64::from(
                        (u32::from(a.turns_started)
                            + self.burst_bonus.get(&entity).copied().unwrap_or_default())
                        .min(15),
                    ) / 15.
                },
                fusions,
                bit(self.fusion_used.get(&entity) == Some(&self.state.turn)),
            ])
        }
        v.resize(142, 0.);
        for k in [i, j] {
            let end = v.len() + 70;
            for u in &self.boards[k] {
                if u.amulet {
                    let countdown = u.countdown.unwrap_or(0);
                    v.extend([
                        1.,
                        0.,
                        f64::from(countdown) / 10.,
                        0.,
                        0.,
                        0.,
                        0.,
                        0.,
                        1.,
                        0.,
                        bit(u.activated_turn == Some(self.state.turn)),
                        0.,
                        0.,
                        bit(u.aura),
                    ]);
                    continue;
                }
                let storm = u.storm;
                let [_, attack, health, fusions] = card_features([
                    0.,
                    u.attack as f64,
                    u.health as f64,
                    self.fused.get(&u.entity_id).map_or(0, Vec::len) as f64,
                ]);
                v.extend([
                    1.,
                    attack,
                    health,
                    bit(u.ready && !u.used),
                    bit(u.ward),
                    bit(storm),
                    bit(u.evolved),
                    bit(u.ready && !u.face),
                    bit(u.super_evolved),
                    bit(u.barrier),
                    bit(u.ambush),
                    fusions,
                    bit(u.intimidate),
                    bit(u.aura),
                ])
            }
            v.resize(end, 0.);
        }
        for p in [i, j] {
            v.push(self.evolutions[p] as f64 / 10.)
        }
        let count = if s.phase == Phase::AwaitingChoice {
            self.queue.required as f64
        } else {
            bit(pending)
        };
        v.extend([
            count / 16.,
            if count > 0. {
                self.queue.selected.len() as f64 / count
            } else {
                0.
            },
        ]);
        v.extend([i, j].map(|side| {
            self.boards[side]
                .iter()
                .map(|u| u.earth_sigil_count)
                .sum::<u32>() as f64
                / 20.
        }));
        v.extend([i, j].map(|side| self.faiths[side].len() as f64 / 5.));
        v.extend(
            [i, j].map(|side| self.faiths[side].values().map(|f| f.1).sum::<i64>() as f64 / 50.),
        );
        v.extend([
            self.artifacts[i].len() as f64 / 40.,
            self.artifacts[j].len() as f64 / 40.,
        ]);
        v.extend([
            bit(i == s.first_player),
            bit(s.phase == Phase::Mulligan),
            bit(s.mulligan_completed[i]),
            bit(s.mulligan_completed[j]),
            bit(a.extra_pp_available),
            bit(b.extra_pp_available),
            a.extra_pp_uses as f64 / 2.,
            b.extra_pp_uses as f64 / 2.,
            bit(self.extra_turn == Some((i, s.turn))),
            bit(self.extra_turn == Some((j, s.turn))),
        ]);
        debug_assert_eq!(v.len(), OBS_SIZE);
        raw
    }
}
#[derive(serde::Deserialize, Default, Clone, Copy, Debug, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Policy {
    #[default]
    Random,
    Curve,
}
impl Battle<'_> {
    pub fn baseline(&self, rng: &mut Random, policy: Policy, keep: u32) -> Result<usize, String> {
        let mask = self.slots(false)?;
        if matches!(policy, Policy::Curve) && self.state.phase == Phase::Mulligan {
            let mut bits = 0;
            for (i, (id, _)) in self.state.players[self.active()].hand.iter().enumerate() {
                if self.repo.get(*id).unwrap().cost > i64::from(keep) {
                    bits |= 1 << i;
                }
            }
            let id = CHOICE + bits;
            return mask
                .has(id)
                .then_some(id)
                .ok_or_else(|| "illegal curve action".into());
        }
        Ok(mask.nth(rng.randbelow(mask.len())))
    }
}

#[derive(Clone)]
pub struct Environment<'a> {
    game: Arc<Battle<'a>>,
    steps: usize,
    version: u64,
    limit_turns: Option<u32>,
    limit_steps: Option<usize>,
    // Reuse exactly the legal commands that were sent to the current V1 learner.
    // Snapshots never contain this derived data.
    prepared: Vec<(usize, Action)>,
}
#[derive(Clone)]
pub struct Snapshot<'a> {
    game: Arc<Battle<'a>>,
    steps: usize,
    version: u64,
}
impl<'a> Environment<'a> {
    pub fn new(game: Battle<'a>, turns: Option<u32>, steps: Option<usize>) -> Result<Self, String> {
        if turns == Some(0) || steps == Some(0) {
            return Err("positive limits required".into());
        }
        Ok(Self {
            game: Arc::new(game),
            steps: 0,
            version: 0,
            limit_turns: turns,
            limit_steps: steps,
            prepared: Vec::new(),
        })
    }
    pub fn game(&self) -> &Battle<'a> {
        &self.game
    }
    pub(crate) fn public_status(&self) -> (u32, usize, [bool; 2], bool) {
        let state = &self.game.state;
        (
            state.turn,
            state.first_player,
            state.mulligan_completed,
            state.phase == Phase::AwaitingChoice,
        )
    }
    #[cfg(feature = "four-l")]
    pub(crate) fn step_logged(&mut self, log: &mut PublicLog, id: usize) -> Result<(), String> {
        if self.truncated() {
            return Err("episode truncated".into());
        }
        // PublicLog owns the transition. Do not execute a second battle step.
        self.prepared.clear();
        log.advance(Arc::make_mut(&mut self.game), id)?;
        self.steps += 1;
        self.version += 1;
        Ok(())
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn steps(&self) -> usize {
        self.steps
    }
    pub fn truncated(&self) -> bool {
        self.game.winner().is_none()
            && (self.limit_turns.is_some_and(|n| self.game.state.turn > n)
                || self.limit_steps.is_some_and(|n| self.steps >= n))
    }
    pub fn snapshot(&self) -> Snapshot<'a> {
        Snapshot {
            game: self.game.clone(),
            steps: self.steps,
            version: self.version,
        }
    }
    pub fn restore(&mut self, snapshot: &Snapshot<'a>) {
        self.prepared.clear();
        self.game = snapshot.game.clone();
        self.steps = snapshot.steps;
        self.version = self.version.max(snapshot.version) + 1;
    }
    pub fn step(&mut self, id: usize) -> Result<f64, String> {
        self.step_encoded(id, false)
    }
    pub fn emit_v1(
        &mut self,
        buf: &mut Vec<u8>,
        obs: &[f64],
        vocab: &std::collections::BTreeMap<i64, u16>,
    ) -> Result<(), String> {
        let status = self
            .game
            .winner()
            .map_or_else(|| if self.truncated() { 3 } else { 0 }, |w| 1 + w as u8);
        let result = self
            .game
            .write_swb2(buf, obs, vocab, status, &mut self.prepared);
        if result.is_err() {
            self.prepared.clear();
        }
        result
    }
    pub fn step_v1(&mut self, id: usize) -> Result<f64, String> {
        self.step_encoded(id, true)
    }
    fn step_encoded(&mut self, id: usize, swb2: bool) -> Result<f64, String> {
        if self.truncated() {
            return Err("episode truncated".into());
        }
        // Fork only when another environment or a saved checkpoint still owns this state.
        let reward = if swb2 && !self.prepared.is_empty() {
            let action = self
                .prepared
                .iter()
                .find(|(slot, _)| *slot == id)
                .map(|(_, action)| *action)
                .ok_or_else(|| format!("Illegal action: {id}"))?;
            self.prepared.clear();
            let game = Arc::make_mut(&mut self.game);
            let p = game.active();
            game.apply_legal(p, action)?;
            game.winner().map_or(0., |x| if x == p { 1. } else { -1. })
        } else {
            self.prepared.clear();
            Arc::make_mut(&mut self.game).step_encoded(id, swb2)?
        };
        self.steps += 1;
        self.version += 1;
        Ok(reward)
    }
}

#[test]
fn simultaneous_fusion_and_mode_have_independent_slots() {
    let repo = crate::Repository::open("../data/cards.sqlite3").unwrap();
    let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
    let mut g = Battle::with_rules(
        &repo,
        17,
        [3, 3],
        [vec![10934110; 40], vec![10934110; 40]],
        false,
        &rules,
    )
    .unwrap();
    let i = g.active();
    g.state.players[i].hand = vec![(10702110, 801), (10934110, 800), (10702110, 802)];
    g.state.players[i].mana = 2;
    let fusion = Action::BeginFusion(800);
    let mode = Action::PlayMode(1);
    assert!(g.legal().contains(&fusion));
    assert_eq!(g.slot(fusion), 82);
    assert_eq!(g.v1_mask().unwrap()[82..84], [0, 1]);
    let p = Arc::make_mut(&mut g.programs).get_mut(&10934110).unwrap();
    p.enhancements.insert(1, "probe".into());
    p.triggers.insert("mode:probe".into(), vec![]);
    assert!(g.legal().contains(&mode) && g.legal().contains(&fusion));
    assert_eq!(g.checked_mask().unwrap()[82..84], [1, 1]);
    assert_eq!(g.v1_mask().unwrap()[82..84], [1, 1]);
    let mut choice = g.clone();
    choice.step_encoded(83, true).unwrap();
    assert_eq!(choice.fusion_target, Some(800));
    g.step_encoded(82, true).unwrap();
    assert!(g.fusion_target.is_none());
    assert!(!g.state.players[i].hand.iter().any(|c| c.1 == 800));
}

#[test]
fn prepared_commands_are_local_to_a_decision() {
    let repo = Repository::open("../data/cards.sqlite3").unwrap();
    let rules = crate::rulebook::RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
    let game = Battle::with_rules(
        &repo,
        17,
        [3, 3],
        [vec![10934110; 40], vec![10934110; 40]],
        true,
        &rules,
    )
    .unwrap();
    let vocab = vocabulary(&repo).unwrap();
    let mut env = Environment::new(game, None, None).unwrap();
    let initial = env.snapshot();
    let mut plain = env.clone();
    for _ in 0..8 {
        let obs = env.game().observation(env.game().active()).unwrap();
        let mut bytes = Vec::new();
        env.emit_v1(&mut bytes, &obs, &vocab).unwrap();
        assert_eq!(bytes.len(), SWB2_BYTES);
        assert_eq!(bytes[4..116], plain.game().v1_mask().unwrap());
        assert!(env.step_v1(ACTION_SIZE).is_err());
        assert_eq!(env.steps(), plain.steps());
        let action = bytes[4..116].iter().position(|&b| b == 1).unwrap();
        assert_eq!(env.step_v1(action), plain.step_v1(action));
        assert!(env.prepared.is_empty());
        assert_eq!(
            serde_json::to_value(env.game()).unwrap(),
            serde_json::to_value(plain.game()).unwrap()
        );
    }
    let obs = env.game().observation(env.game().active()).unwrap();
    env.emit_v1(&mut Vec::new(), &obs, &vocab).unwrap();
    env.restore(&initial);
    assert!(env.prepared.is_empty());
    assert!(env.step_v1(0).is_err());
    assert!(env.step_v1(45).is_ok());
}
