from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
from swb.engine.effects import Condition, DeckFilter, EffectOperation


class Trigger(str, Enum):
    PLAY = "play"
    FANFARE = "fanfare"
    LAST_WORDS = "last_words"
    EVOLVE = "evolve"
    SUPER_EVOLVE = "super_evolve"
    SELF_EVOLVED = "self_evolved"
    SELF_SUPER_EVOLVED = "self_super_evolved"
    ATTACK = "attack"
    CLASH = "clash"
    TURN_START = "turn_start"
    TURN_END = "turn_end"
    COUNTDOWN_EXPIRED = "countdown_expired"
    INVOKE = "invoke"
    ACTIVATE = "activate"
    DISCARDED = "discarded"
    BANISHED_FROM_BOARD = "banished_from_board"


@dataclass(frozen=True)
class CardRule:
    card_id: int
    trigger: Trigger
    operations: tuple[EffectOperation, ...]
    countdown: int | None = None


@dataclass(frozen=True)
class CardPassive:
    card_id: int
    kind: str
    amount: int
    keyword: str | None = None
    threshold: int | None = None


@dataclass(frozen=True)
class FusionTransformResult:
    card_id: int
    min_total_materials: int | None = None
    max_total_materials: int | None = None
    min_total_material_cost: int | None = None
    max_total_material_cost: int | None = None
    min_distinct_material_cards: int | None = None
    material_filter: DeckFilter | None = None
    material_match: str = "all"
    preserve_fused_materials: bool = True


@dataclass(frozen=True)
class FusionDefinition:
    card_id: int
    material_filter: DeckFilter
    min_materials: int = 1
    max_materials: int | None = None
    transform_results: tuple[FusionTransformResult, ...] = ()


@dataclass(frozen=True)
class InvocationDefinition:
    card_id: int
    trigger: Trigger
    conditions: tuple[Condition, ...] = ()


@dataclass(frozen=True)
class ActivationDefinition:
    card_id: int
    cost: int = 0
