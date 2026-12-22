//! Common board triggers compiled once per program.
use crate::rulebook::compiler::Program;

#[derive(Clone, Copy)]
pub(crate) enum Event {
    Draw,
    Heal,
    Evolve,
    Fusion,
    Act,
    Start,
    Ended,
    Spell,
    Summoned,
    OpponentSummon,
    WardDestroyed,
    AmuletCycle,
    OpponentEnd,
    End,
    Sequence,
    AmuletFused,
    TreasurePlayed,
    TreasureFused,
    EnemyLife,
    Destroyed,
    ChangedCost,
}
impl Event {
    pub(crate) const ALL: [Self; 21] = [
        Self::Draw,
        Self::Heal,
        Self::Evolve,
        Self::Fusion,
        Self::Act,
        Self::Start,
        Self::Ended,
        Self::Spell,
        Self::Summoned,
        Self::OpponentSummon,
        Self::WardDestroyed,
        Self::AmuletCycle,
        Self::OpponentEnd,
        Self::End,
        Self::Sequence,
        Self::AmuletFused,
        Self::TreasurePlayed,
        Self::TreasureFused,
        Self::EnemyLife,
        Self::Destroyed,
        Self::ChangedCost,
    ];
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Draw => "card_drawn",
            Self::Heal => "leader_healed",
            Self::Evolve => "ally_evolved",
            Self::Fusion => "any_fused",
            Self::Act => "amulet_activated",
            Self::Start => "turn_start",
            Self::Ended => "turn_ended",
            Self::Spell => "spell_played",
            Self::Summoned => "other_summoned",
            Self::OpponentSummon => "opponent_summoned",
            Self::WardDestroyed => "ward_destroyed",
            Self::AmuletCycle => "amulet_cycle:0",
            Self::OpponentEnd => "opponent_turn_end",
            Self::End => "turn_end",
            Self::Sequence => "end_sequence",
            Self::AmuletFused => "amulet_fused",
            Self::TreasurePlayed => "treasure_card_played",
            Self::TreasureFused => "treasure_card_fused",
            Self::EnemyLife => "enemy_life_reduced",
            Self::Destroyed => "destroyed:",
            Self::ChangedCost => "changed_cost_follower",
        }
    }
    pub(crate) fn flag(self) -> u32 {
        1 << self as u32
    }
}
pub(crate) fn flags(program: &Program) -> u32 {
    Event::ALL
        .iter()
        .filter(|e| match e {
            Event::Destroyed => program.triggers.keys().any(|k| k.starts_with(e.name())),
            _ => program.triggers.contains_key(e.name()),
        })
        .fold(0, |v, e| v | e.flag())
}
