//! Deterministic opening with no registered rules. Full information snapshots
//! are for differential tests only. This does not implement RL observations,
//! faith, invocation, listeners, card plays, combat, or card-specific graveyard triggers.
pub mod battle;
use crate::{Repository, rng::Random, validate_deck};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Serialize)]
pub struct OpeningPlayer {
    class_id: i64,
    deck: Vec<i64>,
    hand: Vec<(i64, u64)>,
    mana: u8,
    max_mana: u8,
    turns_started: u8,
    extra_pp_available: bool,
    extra_pp_pending: bool,
    extra_pp_uses: u8,
    shadows: usize,
    graveyard: Vec<(i64, u64)>,
    max_health: i32,
    health: i32,
    evolution_points: u8,
    super_evolution_points: u8,
}
#[derive(Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Mulligan,
    Main,
    AwaitingChoice,
    Finished,
}
#[derive(Clone, Serialize)]
pub struct Opening {
    #[serde(skip)]
    rng: Random,
    first_player: usize,
    active_player: usize,
    winner: Option<usize>,
    turn: u32,
    phase: Phase,
    mulligan_completed: [bool; 2],
    next_entity_id: u64,
    players: [OpeningPlayer; 2],
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Command {
    Mulligan(u8),
    EndTurn,
    UseExtraPP,
}

impl Opening {
    pub fn new(
        repo: &Repository,
        seed: u64,
        classes: [i64; 2],
        decks: [Vec<i64>; 2],
        starting_player: Option<usize>,
        enable_mulligan: bool,
    ) -> Result<Self, String> {
        for (i, ids) in decks.iter().enumerate() {
            let cards = ids
                .iter()
                .map(|id| repo.get(*id).ok_or_else(|| format!("Unknown card {id}")))
                .collect::<Result<Vec<_>, _>>()?;
            validate_deck(&cards, classes[i], i)?;
        }
        if starting_player.is_some_and(|i| i > 1) {
            return Err("Invalid starting player".into());
        }
        Ok(Self::deal(
            seed,
            classes,
            decks,
            starting_player,
            enable_mulligan,
        ))
    }
    fn deal(
        seed: u64,
        classes: [i64; 2],
        mut decks: [Vec<i64>; 2],
        starting_player: Option<usize>,
        enable_mulligan: bool,
    ) -> Self {
        let mut rng = Random::new(seed);
        let first = starting_player.unwrap_or_else(|| rng.randbelow(2));
        for deck in &mut decks {
            rng.shuffle(deck)
        }
        let mut next_entity_id = 1;
        let players = std::array::from_fn(|i| {
            let mut deck = std::mem::take(&mut decks[i]);
            let hand = (0..4)
                .map(|_| {
                    let id = next_entity_id;
                    next_entity_id += 1;
                    (deck.pop().expect("validated 40-card deck"), id)
                })
                .collect();
            OpeningPlayer {
                class_id: classes[i],
                deck,
                hand,
                mana: 0,
                max_mana: 0,
                turns_started: 0,
                extra_pp_available: i != first,
                extra_pp_pending: false,
                max_health: 20,
                health: 20,
                extra_pp_uses: 0,
                shadows: 0,
                graveyard: vec![],
                evolution_points: 2,
                super_evolution_points: 2,
            }
        });
        let mut state = Self {
            rng,
            players,
            first_player: first,
            active_player: first,
            turn: 1,
            winner: None,
            phase: Phase::Mulligan,
            mulligan_completed: [!enable_mulligan; 2],
            next_entity_id,
        };
        if !enable_mulligan {
            state.start_turn()
        }
        state
    }
    pub fn active_player(&self) -> usize {
        self.active_player
    }
    pub fn legal_commands(&self) -> Vec<Command> {
        if self.phase == Phase::Mulligan {
            return (0..16).map(Command::Mulligan).collect();
        }
        if self.winner.is_some() {
            return vec![];
        }
        let mut commands = vec![Command::EndTurn];
        if self.players[self.active_player].extra_pp_available {
            commands.push(Command::UseExtraPP)
        }
        commands
    }
    pub fn apply(&mut self, player: usize, command: Command) -> Result<(), String> {
        if player != self.active_player {
            return Err("Inactive player".into());
        }
        if !self.legal_commands().contains(&command) {
            return Err("Illegal or unsupported opening command".into());
        }
        let p = &mut self.players[player];
        match command {
            Command::Mulligan(mask) => {
                let mut returned = vec![];
                for (i, card) in p.hand.iter_mut().enumerate() {
                    if mask & (1 << i) != 0 {
                        returned.push(card.0);
                        *card = (
                            p.deck.pop().expect("initial draw leaves 36 cards"),
                            self.next_entity_id,
                        );
                        self.next_entity_id += 1;
                    }
                }
                p.deck.extend(returned);
                self.rng.shuffle(&mut p.deck);
                self.mulligan_completed[player] = true;
                self.active_player = 1 - player;
                if self.mulligan_completed[self.active_player] {
                    self.start_turn()
                }
            }
            Command::UseExtraPP => {
                p.extra_pp_available = false;
                p.extra_pp_pending = true;
                p.mana += 1;
            }
            Command::EndTurn => {
                self.advance_turn(player);
                self.draw();
            }
        }
        Ok(())
    }
    fn advance_turn(&mut self, player: usize) {
        let p = &mut self.players[player];
        if p.extra_pp_pending {
            p.mana -= 1;
            p.extra_pp_available = true;
            p.extra_pp_pending = false;
        }
        self.turn += 1;
        self.active_player = 1 - player;

        self.prepare_turn();
    }
    fn start_turn(&mut self) {
        self.prepare_turn();
        self.draw();
    }
    fn prepare_turn(&mut self) {
        self.phase = Phase::Main;
        let p = &mut self.players[self.active_player];
        p.turns_started += 1;
        p.max_mana = (p.max_mana + 1).min(10);
        p.mana = p.max_mana;
        if self.active_player != self.first_player && p.turns_started == 6 && p.extra_pp_uses == 1 {
            p.extra_pp_available = true
        }
    }
    fn finish(&mut self, winner: usize) {
        self.winner = Some(winner);
        self.phase = Phase::Finished;
    }
    fn draw(&mut self) {
        let p = &mut self.players[self.active_player];
        let Some(id) = p.deck.pop() else {
            self.finish(1 - self.active_player);
            return;
        };
        let card = (id, self.next_entity_id);
        if p.hand.len() < 9 {
            p.hand.push(card)
        } else {
            p.shadows += 1;
            p.graveyard.push(card)
        }
        self.next_entity_id += 1;
    }
}

/// Fixed diagnostic sequence for comparing a seeded opening to GameEngine.
pub fn trace(
    repo: &Repository,
    seed: u64,
    classes: [i64; 2],
    decks: [Vec<i64>; 2],
) -> Result<Value, String> {
    let mut state = Opening::new(repo, seed, classes, decks, None, true)?;
    let mut frames = vec![json!(state)];
    for command in [
        Command::Mulligan(5),
        Command::Mulligan(0),
        Command::EndTurn,
        Command::UseExtraPP,
        Command::EndTurn,
    ] {
        state.apply(state.active_player(), command)?;
        frames.push(json!(state));
    }
    Ok(Value::Array(frames))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Opening {
        Opening::deal(
            7,
            [1, 1],
            [(1..=40).collect(), (101..=140).collect()],
            Some(0),
            true,
        )
    }
    #[test]
    fn all_subsets_preserve_unselected_entities() {
        for mask in 0..16 {
            let mut game = fixture();
            let original = game.players[0].hand.clone();
            game.apply(0, Command::Mulligan(mask)).unwrap();
            let p = &game.players[0];
            for (i, c) in p.hand.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    assert!(!original.iter().any(|v| v.0 == c.0));
                    assert!(c.1 > 8)
                } else {
                    assert_eq!(c, &original[i])
                }
            }
            assert_eq!(p.deck.len(), 36);
        }
    }
    #[test]
    fn reject_without_advancing_rng() {
        let mut game = fixture();
        let mut other = fixture();
        for (player, c) in [
            (0, Command::Mulligan(16)),
            (0, Command::EndTurn),
            (1, Command::Mulligan(0)),
        ] {
            assert!(game.apply(player, c).is_err());
            assert_eq!(json!(game), json!(other));
        }
        for state in [&mut game, &mut other] {
            state.apply(0, Command::Mulligan(15)).unwrap();
            state.apply(1, Command::Mulligan(3)).unwrap();
            assert!(state.apply(0, Command::UseExtraPP).is_err());
            state.apply(0, Command::EndTurn).unwrap();
            state.apply(1, Command::UseExtraPP).unwrap();
            assert_eq!(state.players[1].mana, 2);
            assert!(state.apply(1, Command::UseExtraPP).is_err());
            state.apply(1, Command::EndTurn).unwrap();
            assert!(state.players[1].extra_pp_available);
            assert_eq!(state.players[1].mana, 1);
        }
        assert_eq!(json!(game), json!(other));
    }
}
