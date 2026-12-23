from __future__ import annotations

from enum import Enum
from swb.engine.effects import (
    BoundTargetSnapshot,
    Condition,
    ConditionType,
    EffectKind,
    EffectOperation,
    ExprType,
    ModifierDuration,
    ValueExpression,
)


class DamageType(str, Enum):
    COMBAT = "combat"
    EFFECT = "effect"
    LEADER = "leader"
    ABILITY = "ability"


class IllegalCommand(ValueError):
    pass


MAX_RESOLUTION_STEPS = 20_000
EARTH_SIGIL_TOKEN_CARD_ID = 90031210


def _leader_target_id(player_index: int) -> int:
    return -1 - player_index


def _is_leader_target_id(target_id: int | None) -> bool:
    return target_id is not None and target_id < 0


def _leader_index_from_target_id(target_id: int) -> int:
    return -1 - target_id

_DURATION_EXPANSION: dict[ModifierDuration, tuple[str, ...]] = {
    ModifierDuration.UNTIL_END_OF_TURN: (
        "until_end_of_turn",
        "until_end_of_controller_turn",
        "until_end_of_opponent_turn",
    ),
    ModifierDuration.UNTIL_START_OF_NEXT_TURN: (
        "until_start_of_next_turn",
        "until_start_of_controller_next_turn",
    ),
}

_SOURCE_REQUIRED_SELF_TARGET_EFFECTS = frozenset({
    EffectKind.DAMAGE_UNIT,
    EffectKind.HEAL_UNIT,
    EffectKind.HEAL_UNIT_AND_LEADER,
    EffectKind.BUFF_UNIT,
    EffectKind.DESTROY,
    EffectKind.BANISH,
    EffectKind.RETURN_TO_HAND,
    EffectKind.RETURN_TO_DECK,
    EffectKind.REDUCE_COUNTDOWN,
    EffectKind.INCREASE_COUNTDOWN,
    EffectKind.ADD_KEYWORD,
    EffectKind.ADD_RANDOM_KEYWORDS,
    EffectKind.REMOVE_KEYWORD,
    EffectKind.REMOVE_ALL_ABILITIES,
    EffectKind.REMOVE_LAST_WORDS,
    EffectKind.GRANT_ATTACKS_PER_TURN,
    EffectKind.GRANT_TURN_END_ABILITY,
    EffectKind.GRANT_TURN_END_BANISH,
    EffectKind.SUMMON_EXACT_COPY,
    EffectKind.TRANSFORM,
    EffectKind.SET_STATS,
    EffectKind.ADD_ATTACK_RESTRICTION,
    EffectKind.REMOVE_ATTACK_RESTRICTION,
    EffectKind.ADD_TARGETING_RESTRICTION,
    EffectKind.REMOVE_TARGETING_RESTRICTION,
    EffectKind.REPLAY_SOURCE_FANFARE,
})

_EVENT_SOURCE_BOARD_EFFECTS = _SOURCE_REQUIRED_SELF_TARGET_EFFECTS | frozenset({
    EffectKind.EVOLVE_UNIT,
    EffectKind.SUPER_EVOLVE_UNIT,
})

_OUTPUT_BINDING_EFFECTS = frozenset({
    EffectKind.SUMMON,
    EffectKind.SUMMON_EXACT_COPY,
    EffectKind.SUMMON_HAND_COPY,
    EffectKind.SUMMON_FROM_DECK,
    EffectKind.SUMMON_DESTROYED_AMULETS,
    EffectKind.DRAW,
    EffectKind.DRAW_FILTERED,
    EffectKind.REANIMATE,
    EffectKind.ADD_CARD,
    EffectKind.COPY_RANDOM_ENEMY_DECK_TO_HAND,
})


def _operation_produces_output_binding(
    operation: EffectOperation,
) -> bool:
    return (
        operation.kind in _OUTPUT_BINDING_EFFECTS
        or (
            operation.kind is EffectKind.DESTROY
            and operation.bind_successful_targets
        )
    )


_SOURCE_CONDITION_TYPES = frozenset({
    ConditionType.SOURCE_EVOLVED,
    ConditionType.SOURCE_HAS_KEYWORD,
    ConditionType.SOURCE_CARD_TYPE_IS,
})

_SOURCE_EXPRESSION_TYPES = frozenset({
    ExprType.SOURCE_ATTACK,
    ExprType.SOURCE_HEALTH,
    ExprType.SOURCE_MISSING_HEALTH,
})


def _condition_depends_on_source(condition: Condition) -> bool:
    return (
        condition.type in _SOURCE_CONDITION_TYPES
        or any(
            _condition_depends_on_source(child)
            for child in condition.conditions
        )
    )


def _expression_depends_on_source(
    expression: ValueExpression | None,
) -> bool:
    if expression is None:
        return False
    return (
        expression.type in _SOURCE_EXPRESSION_TYPES
        or any(
            _expression_depends_on_source(child)
            for child in expression.values
        )
    )


def _expression_binding_keys(
    expression: ValueExpression | None,
) -> set[str]:
    if expression is None:
        return set()
    keys = (
        {expression.binding_key}
        if expression.type in {
            ExprType.BOUND_CARD_COST,
            ExprType.BOUND_TARGET_HEALTH,
            ExprType.BOUND_TARGET_COUNT,
        }
        and expression.binding_key is not None
        else set()
    )
    for child in expression.values:
        keys.update(_expression_binding_keys(child))
    return keys


def _expression_bindings_available(
    expression: ValueExpression | None,
    bindings: dict[str, tuple[BoundTargetSnapshot, ...]],
) -> bool:
    if expression is None:
        return True
    if expression.type is ExprType.BOUND_TARGET_COUNT:
        if expression.binding_key not in bindings:
            return False
    elif expression.type in {
        ExprType.BOUND_CARD_COST,
        ExprType.BOUND_TARGET_HEALTH,
    }:
        if len(bindings.get(expression.binding_key or "", ())) != 1:
            return False
    return all(
        _expression_bindings_available(child, bindings)
        for child in expression.values
    )


def _expire_duration_values(duration: ModifierDuration) -> tuple[str, ...]:
    return _DURATION_EXPANSION.get(duration, (duration.value,))


def _expires_for_player(
    duration: ModifierDuration,
    controller: int,
    active_player: int | None = None,
) -> int | None:
    if duration == ModifierDuration.PERMANENT:
        return None
    if duration == ModifierDuration.UNTIL_END_OF_TURN:
        return controller if active_player is None else active_player
    if duration == ModifierDuration.UNTIL_START_OF_NEXT_TURN:
        return controller
    if duration in (ModifierDuration.UNTIL_END_OF_CONTROLLER_TURN, ModifierDuration.UNTIL_START_OF_CONTROLLER_NEXT_TURN):
        return controller
    if duration == ModifierDuration.UNTIL_END_OF_OPPONENT_TURN:
        return 1 - controller
    return controller
