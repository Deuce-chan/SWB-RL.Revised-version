//! Native two-seat RL APIs. `AecEnv` accepts one action from the selected seat;
//! `GymEnv` advances a separate opponent policy until the learner acts again.
//! The public frame always contains the seat's 304-feature Rust observation.
//! With `four-l`, the acting seat can also request the native V4.1 row with
//! event history. Non-acting or finished seats have no V4.1 decision row.
//! This API does not implement the legacy Python V3/V4 dictionary encodings.
//!
//! ```
//! use swb::native_env::{AecEnv, GymEnv, Opponent, Settings};
//! use swb::{Repository, rulebook::RuleBook};
//! # fn play(repo: &Repository, rules: &RuleBook, decks: [Vec<i64>; 2]) -> Result<(), String> {
//! let base = AecEnv::new(repo, rules, [2, 2], decks, Settings::default())?;
//! let mut gym = GymEnv::new(base.clone(), 1, Opponent::RandomLegal)?;
//! let mut frame = gym.reset(7)?;
//! while !frame.terminated && !frame.truncated {
//!     let action = frame.legal_actions().next().ok_or("missing live action")?;
//!     frame = gym.step(action)?;
//! }
//! let mut duel = base;
//! duel.reset(7)?;
//! while let Some(seat) = duel.agent_selection() {
//!     let frame = duel.last()?;
//!     duel.step(seat, frame.legal_actions().next())?;
//! }
//! # Ok(()) }
//! ```

use crate::{
    Repository,
    opening::battle::{
        Battle, OpeningOptions,
        rl::{ACTION_SIZE, Environment},
    },
    rng::Random,
    rulebook::{RuleBook, compiler::Program},
};
use std::{collections::BTreeMap, sync::Arc};

#[cfg(feature = "four-l")]
use crate::opening::battle::PublicLog;
#[cfg(feature = "four-l")]
use std::collections::HashMap;

/// Official opening and the Python adapters' default termination limits.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub starting_player: Option<usize>,
    pub mulligan: bool,
    pub max_turns: Option<u32>,
    pub max_steps: Option<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            starting_player: None,
            mulligan: true,
            max_turns: Some(200),
            max_steps: Some(2000),
        }
    }
}

impl Settings {
    pub fn legacy() -> Self {
        Self {
            starting_player: Some(0),
            mulligan: false,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub player: usize,
    pub observation: Vec<f64>,
    pub action_mask: [u8; ACTION_SIZE],
    pub steps: usize,
    pub turn: u32,
    pub first_player: usize,
    pub mulligan_completed: [bool; 2],
    pub awaiting_choice: bool,
    pub decision_player: Option<usize>,
    pub reward: f64,
    pub winner: Option<usize>,
    pub terminated: bool,
    pub truncated: bool,
    #[cfg(feature = "four-l")]
    pub four_l: Option<Vec<f32>>,
}

impl Frame {
    pub fn legal_actions(&self) -> impl Iterator<Item = usize> + '_ {
        self.action_mask
            .iter()
            .enumerate()
            .filter_map(|(i, &allowed)| (allowed != 0).then_some(i))
    }

    pub fn sample(&self, rng: &mut Random) -> Option<usize> {
        let n = self.legal_actions().count();
        if n == 0 {
            return None;
        }
        self.legal_actions().nth(rng.randbelow(n))
    }
}

struct Setup<'a> {
    repo: &'a Repository,
    rules: &'a RuleBook,
    programs: Arc<BTreeMap<i64, Program>>,
    classes: [i64; 2],
    decks: [Vec<i64>; 2],
    settings: Settings,
}

/// Keep a reusable setup and fork independent episodes with clone + reset.
/// Observing either seat never yields its opponent's action mask or private cards.
#[derive(Clone)]
pub struct AecEnv<'a> {
    setup: Arc<Setup<'a>>,
    env: Option<Environment<'a>>,
    selected: Option<usize>,
    present: [bool; 2],
    #[cfg(feature = "four-l")]
    vocab: Option<Arc<HashMap<i64, u32>>>,
    #[cfg(feature = "four-l")]
    log: Option<PublicLog>,
}

impl<'a> AecEnv<'a> {
    pub fn new(
        repo: &'a Repository,
        rules: &'a RuleBook,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        settings: Settings,
    ) -> Result<Self, String> {
        if settings.starting_player.is_some_and(|i| i > 1) {
            return Err("invalid starting player".into());
        }
        if settings.max_steps == Some(0) || settings.max_turns == Some(0) {
            return Err("positive limits required".into());
        }
        let programs = Arc::new(rules.compile(repo));
        Ok(Self {
            setup: Arc::new(Setup {
                repo,
                rules,
                programs,
                classes,
                decks,
                settings,
            }),
            env: None,
            selected: None,
            present: [false; 2],
            #[cfg(feature = "four-l")]
            vocab: None,
            #[cfg(feature = "four-l")]
            log: None,
        })
    }

    /// Use the model's exact ID-to-index mapping. Index 0 is reserved for padding.
    #[cfg(feature = "four-l")]
    pub fn with_four_l(mut self, vocabulary: HashMap<i64, u32>) -> Result<Self, String> {
        if self.env.is_some() {
            return Err("enable four-l before the first reset".into());
        }
        if vocabulary.is_empty()
            || vocabulary.values().any(|&id| id == 0)
            || self
                .setup
                .decks
                .iter()
                .flatten()
                .any(|id| !vocabulary.contains_key(id))
        {
            return Err("invalid or incomplete model vocabulary".into());
        }
        self.vocab = Some(Arc::new(vocabulary));
        Ok(self)
    }

    pub fn reset(&mut self, seed: u64) -> Result<(), String> {
        let setup = &self.setup;
        let cfg = setup.settings;
        let game = Battle::with_seat(
            setup.repo,
            seed,
            setup.classes,
            setup.decks.clone(),
            OpeningOptions {
                mulligan: cfg.mulligan,
                first: cfg.starting_player,
            },
            setup.rules,
            setup.programs.clone(),
        )?;
        let first = game.active();
        self.env = Some(Environment::new(game, cfg.max_turns, cfg.max_steps)?);
        self.present = [true; 2];
        self.selected = Some(first);
        #[cfg(feature = "four-l")]
        {
            self.log = self.vocab.as_ref().map(|_| PublicLog::default());
        }
        Ok(())
    }

    /// At the end each seat must acknowledge its final frame with step(player, None).
    pub fn agent_selection(&self) -> Option<usize> {
        self.selected
    }

    pub fn last(&self) -> Result<Frame, String> {
        self.observe(
            self.selected
                .ok_or("call reset before requesting a decision")?,
        )
    }

    pub fn observe(&self, player: usize) -> Result<Frame, String> {
        if !self.present.get(player).copied().unwrap_or(false) {
            return Err("invalid or inactive seat".into());
        }
        let env = self.env.as_ref().ok_or("call reset first")?;
        let g = env.game();
        let winner = g.winner();
        let truncated = env.truncated();
        let decision_player = (winner.is_none() && !truncated).then_some(g.active());
        let acting = decision_player == Some(player);
        let action_mask = if acting {
            g.checked_mask()?
        } else {
            [0; ACTION_SIZE]
        };
        let (turn, first_player, mulligan_completed, awaiting_choice) = env.public_status();
        let mut observation = g.observation(player)?;
        if g.mulligan_pending() {
            // Faith is derived from the starting deck. Hide it until both seats commit.
            observation[288..292].fill(0.);
        }
        #[cfg(feature = "four-l")]
        let four_l = match (&self.vocab, &self.log) {
            (Some(vocab), Some(log)) if acting => {
                let mut row = vec![0.; 17047];
                g.extended(vocab, &self.setup.decks[player], &mut row);
                log.encode(g, vocab, &mut row);
                Some(row)
            }
            _ => None,
        };
        Ok(Frame {
            player,
            observation,
            action_mask,
            steps: env.steps(),
            turn,
            first_player,
            mulligan_completed,
            awaiting_choice,
            decision_player,
            reward: winner.map_or(0., |seat| if seat == player { 1. } else { -1. }),
            winner,
            terminated: winner.is_some(),
            truncated,
            #[cfg(feature = "four-l")]
            four_l,
        })
    }

    pub fn step(&mut self, player: usize, action: Option<usize>) -> Result<(), String> {
        if self.selected != Some(player) {
            return Err("seat does not own this decision".into());
        }
        let env = self.env.as_mut().ok_or("call reset first")?;
        if env.truncated() || env.game().winner().is_some() {
            if action.is_some() {
                return Err("finished seat must acknowledge with None".into());
            }
            self.present[player] = false;
            self.selected = self.present[1 - player].then_some(1 - player);
            return Ok(());
        }

        let id = action.ok_or("a live seat must provide an action")?;
        if id >= ACTION_SIZE {
            return Err(format!("action {id} is outside the action space"));
        }
        if env.game().checked_mask()?[id] == 0 {
            return Err(format!("illegal masked action {id}"));
        }
        #[cfg(feature = "four-l")]
        if let Some(log) = self.log.as_mut() {
            env.step_logged(log, id)?;
        } else {
            env.step(id)?;
        }
        #[cfg(not(feature = "four-l"))]
        env.step(id)?;
        if !env.truncated() && env.game().winner().is_none() {
            self.selected = Some(env.game().active());
        }
        Ok(())
    }
}

pub enum Opponent<'a> {
    RandomLegal,
    FirstLegal,
    /// The callback only receives its own perspective.
    Policy(Box<dyn FnMut(&Frame) -> usize + 'a>),
}

/// The opponent's RNG is independent of both match and learner RNG.
pub struct GymEnv<'a> {
    game: AecEnv<'a>,
    learner: usize,
    opponent: Opponent<'a>,
    rng: Random,
}

impl<'a> GymEnv<'a> {
    pub fn new(game: AecEnv<'a>, learner: usize, opponent: Opponent<'a>) -> Result<Self, String> {
        if learner > 1 {
            return Err("learner must be seat 0 or 1".into());
        }
        if game.env.is_some() {
            return Err("construct the single-player adapter before reset".into());
        }
        Ok(Self {
            game,
            learner,
            opponent,
            rng: Random::new(0),
        })
    }

    pub fn reset(&mut self, seed: u64) -> Result<Frame, String> {
        self.game.reset(seed)?;
        self.rng = Random::new(seed);
        self.advance()
    }

    pub fn step(&mut self, action: usize) -> Result<Frame, String> {
        let env = self.game.env.as_ref().ok_or("call reset first")?;
        if env.truncated() || env.game().winner().is_some() {
            return Err("finished episode, call reset".into());
        }
        // A custom policy can reject the move after the learner acts. In that
        // case roll back the match, including its RNG and public event log.
        let backup = matches!(self.opponent, Opponent::Policy(_)).then(|| self.game.clone());
        self.game.step(self.learner, Some(action))?;
        match self.advance() {
            Err(e) => {
                if let Some(previous) = backup {
                    self.game = previous;
                }
                Err(e)
            }
            ok => ok,
        }
    }

    fn advance(&mut self) -> Result<Frame, String> {
        loop {
            let env = self.game.env.as_ref().ok_or("call reset first")?;
            if env.truncated()
                || env.game().winner().is_some()
                || env.game().active() == self.learner
            {
                return self.game.observe(self.learner);
            }
            let frame = self.game.last()?;
            let action = match &mut self.opponent {
                Opponent::FirstLegal => frame.legal_actions().next(),
                Opponent::RandomLegal => frame.sample(&mut self.rng),
                Opponent::Policy(f) => Some(f(&frame)),
            }
            .ok_or("opponent has no legal action")?;
            if frame.action_mask.get(action) != Some(&1) {
                return Err("opponent selected an illegal action".into());
            }
            self.game.step(frame.player, Some(action))?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture<'a>(repo: &'a Repository, rules: &'a RuleBook, settings: Settings) -> AecEnv<'a> {
        let ids: Vec<_> = repo
            .training_pool(Some(2), None)
            .into_iter()
            .cycle()
            .take(40)
            .map(|c| c.card_id)
            .collect();
        AecEnv::new(repo, rules, [2, 2], [ids.clone(), ids], settings).unwrap()
    }

    #[test]
    fn official_reset_and_decision_seats_are_reproducible() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::default();
        let mut env = fixture(&repo, &rules, Settings::default());
        assert!(env.last().is_err());
        env.reset(33).unwrap();
        let first = env.last().unwrap();
        assert_eq!(first.player, first.first_player);
        assert_eq!(first.mulligan_completed, [false; 2]);
        assert_eq!(first.observation.len(), 304);
        assert_eq!(
            first.legal_actions().collect::<Vec<_>>(),
            (45..61).collect::<Vec<_>>()
        );
        let other = 1 - first.player;
        let passive = env.observe(other).unwrap();
        assert_eq!(passive.action_mask, [0; ACTION_SIZE]);
        assert_eq!(passive.sample(&mut Random::new(1)), None);
        for (seat, action) in [
            (other, Some(45)),
            (first.player, None),
            (first.player, Some(0)),
            (first.player, Some(112)),
        ] {
            assert!(env.step(seat, action).is_err());
            assert_eq!(env.last().unwrap(), first);
        }
        env.step(first.player, Some(48)).unwrap();
        assert_eq!(env.agent_selection(), Some(other));
        assert!(env.last().unwrap().mulligan_completed[first.player]);
        env.step(other, Some(45)).unwrap();
        assert_eq!(env.agent_selection(), Some(first.player));
        assert_eq!(env.last().unwrap().mulligan_completed, [true; 2]);
        env.step(first.player, Some(0)).unwrap();
        assert_eq!(env.agent_selection(), Some(other));
        env.reset(33).unwrap();
        assert_eq!(env.last().unwrap(), first);
    }

    #[test]
    fn opponent_hand_and_deck_faith_are_hidden_during_mulligan() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let build = |enemy| {
            let env = AecEnv::new(
                &repo,
                &rules,
                [3, 6],
                [vec![10001110; 40], vec![enemy; 40]],
                Settings {
                    starting_player: Some(0),
                    ..Settings::default()
                },
            )
            .unwrap();
            #[cfg(feature = "four-l")]
            let env = env.with_four_l(VOCAB.iter().copied().collect()).unwrap();
            env
        };
        let mut without = build(10001110);
        let mut with = build(10664120);
        without.reset(112).unwrap();
        with.reset(112).unwrap();
        assert_eq!(without.observe(0).unwrap(), with.observe(0).unwrap());
        assert_ne!(without.observe(1).unwrap(), with.observe(1).unwrap());
        for seat in 0..2 {
            without.step(seat, Some(45)).unwrap();
            with.step(seat, Some(45)).unwrap();
            assert_eq!(
                without.observe(0).unwrap() == with.observe(0).unwrap(),
                seat == 0
            );
        }
    }

    #[test]
    fn depleting_a_deck_is_terminal_and_both_seats_receive_reward() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::default();
        let mut env = fixture(&repo, &rules, Settings::legacy());
        env.reset(3).unwrap();
        while !env.last().unwrap().terminated {
            let actor = env.agent_selection().unwrap();
            env.step(actor, Some(0)).unwrap();
            assert!(!env.last().unwrap().truncated);
        }
        let final_frame = env.last().unwrap();
        let winner = final_frame.winner.unwrap();
        assert_eq!(env.observe(winner).unwrap().reward, 1.);
        assert_eq!(env.observe(1 - winner).unwrap().reward, -1.);
        assert_eq!(final_frame.action_mask, [0; ACTION_SIZE]);
        assert_eq!(final_frame.decision_player, None);
        assert!(env.step(final_frame.player, Some(0)).is_err());
        env.step(final_frame.player, None).unwrap();
        assert_eq!(env.agent_selection(), Some(1 - final_frame.player));
        assert!(env.observe(final_frame.player).is_err());
        env.step(1 - final_frame.player, None).unwrap();
        assert_eq!(env.agent_selection(), None);
        assert!(env.last().is_err());
    }

    #[test]
    fn truncation_and_single_agent_guards() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::default();
        for settings in [
            Settings {
                max_steps: Some(1),
                ..Settings::legacy()
            },
            Settings {
                max_turns: Some(1),
                ..Settings::legacy()
            },
        ] {
            let base = fixture(&repo, &rules, settings);
            let mut gym = GymEnv::new(base.clone(), 0, Opponent::FirstLegal).unwrap();
            assert!(gym.step(0).is_err());
            let initial = gym.reset(4).unwrap();
            assert_eq!(initial.steps, 0);
            assert!(gym.step(usize::MAX).is_err());
            assert!(gym.step(45).is_err());
            let result = gym.step(0).unwrap();
            assert!(result.truncated && !result.terminated);
            assert_eq!(result.reward, 0.);
            assert_eq!(result.winner, None);
            assert_eq!(result.steps, 1);
            assert_eq!(result.action_mask, [0; ACTION_SIZE]);
            assert!(gym.step(0).is_err());
            // Reset can itself hit the limit before the learner ever acts.
            let mut second = GymEnv::new(base, 1, Opponent::FirstLegal).unwrap();
            assert_eq!(second.reset(4).unwrap().truncated, result.truncated);
            assert!(second.step(0).is_err());
        }
    }

    #[test]
    fn custom_opponent_errors_do_not_commit_a_partial_step() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::default();
        let base = fixture(&repo, &rules, Settings::legacy());
        assert!(GymEnv::new(base.clone(), 2, Opponent::RandomLegal).is_err());
        let mut bad = GymEnv::new(base.clone(), 1, Opponent::Policy(Box::new(|_| 112))).unwrap();
        assert!(
            bad.reset(3)
                .unwrap_err()
                .contains("opponent selected an illegal")
        );
        let mut gym = GymEnv::new(
            base,
            0,
            Opponent::Policy(Box::new(|view| {
                assert_eq!(view.player, 1);
                45
            })),
        )
        .unwrap();
        let before = gym.reset(3).unwrap();
        assert!(gym.step(0).is_err());
        assert_eq!(gym.game.last().unwrap(), before);
    }

    #[test]
    fn gym_matches_manual_opponent_for_both_seats_and_reseeds() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::default();
        let base = fixture(&repo, &rules, Settings::default());
        for learner in 0..2 {
            let mut gym = GymEnv::new(base.clone(), learner, Opponent::RandomLegal).unwrap();
            let mut manual = base.clone();
            for seed in [7, 115, 7] {
                let mut policy = Random::new(seed);
                let mut actions = Random::new(seed + 1);
                manual.reset(seed).unwrap();
                let mut frame = gym.reset(seed).unwrap();
                loop {
                    while manual.last().unwrap().decision_player == Some(1 - learner) {
                        let actions: Vec<_> = manual.last().unwrap().legal_actions().collect();
                        let action = *policy.choice(&actions).unwrap();
                        manual.step(1 - learner, Some(action)).unwrap();
                    }
                    assert_eq!(frame, manual.observe(learner).unwrap());
                    if frame.terminated || frame.truncated {
                        break;
                    }
                    let action = frame.sample(&mut actions).unwrap();
                    manual.step(learner, Some(action)).unwrap();
                    frame = gym.step(action).unwrap();
                }
            }
        }
    }

    #[cfg(feature = "four-l")]
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/four_l/native/tables.rs"
    ));

    #[cfg(feature = "four-l")]
    #[test]
    fn active_four_l_matches_the_native_runner_including_history() {
        assert_eq!(IMAGE_HASH.len(), 64);
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let rules = RuleBook::load(std::path::Path::new("../data/rules")).unwrap();
        let vocab: HashMap<_, _> = VOCAB.iter().copied().collect();
        let classes = [DECKS[0].0, DECKS[1].0];
        let decks = [DECKS[0].1.to_vec(), DECKS[1].1.to_vec()];
        let mut env = AecEnv::new(
            &repo,
            &rules,
            classes,
            decks.clone(),
            Settings {
                starting_player: Some(1),
                ..Settings::default()
            },
        )
        .unwrap()
        .with_four_l(vocab.clone())
        .unwrap();
        let mut reference =
            Battle::with_first(&repo, 410000009, classes, decks.clone(), true, &rules, 1).unwrap();
        let mut log = PublicLog::default();
        let mut rng = Random::new(99);
        env.reset(410000009).unwrap();
        let first = env.last().unwrap();
        for step in 0..100 {
            let frame = env.last().unwrap();
            assert_eq!(frame.steps, step);
            assert_eq!(reference.winner(), frame.winner);
            if frame.terminated {
                break;
            }
            let side = reference.active();
            assert_eq!(frame.player, side);
            assert!(env.observe(1 - side).unwrap().four_l.is_none());
            let mut row = vec![0.; 17047];
            reference.extended(&vocab, &decks[side], &mut row);
            log.encode(&reference, &vocab, &mut row);
            assert!(
                frame
                    .four_l
                    .as_ref()
                    .unwrap()
                    .iter()
                    .zip(&row)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            assert_eq!(frame.action_mask, reference.checked_mask().unwrap());
            let id = frame.sample(&mut rng).unwrap();
            log.advance(&mut reference, id).unwrap();
            env.step(side, Some(id)).unwrap();
        }
        env.reset(410000009).unwrap();
        assert_eq!(first, env.last().unwrap());
    }
}
