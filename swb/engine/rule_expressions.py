from __future__ import annotations

from swb.engine.effects import ExprType, ValueExpression
from swb.engine.rule_filters import _parse_board_filter, _parse_hand_filter
from swb.engine.rule_numbers import _parse_optional_int


def _expression_contains_type(
    expression: ValueExpression | None,
    expression_type: ExprType,
) -> bool:
    return bool(
        expression is not None
        and (
            expression.type is expression_type
            or any(
                _expression_contains_type(child, expression_type)
                for child in expression.values
            )
        )
    )


def _parse_expression(raw: dict, source_path: str, card_id: int) -> ValueExpression:
    error_prefix = f"{source_path} card {card_id}"
    if not isinstance(raw, dict):
        raise ValueError(
            f"{error_prefix}: expression must be an object, "
            f"got {type(raw).__name__}"
        )
    try:
        t = ExprType(raw["type"])
    except (KeyError, ValueError) as e:
        raise ValueError(f"{error_prefix}: invalid expression type: {e}") from e

    sub_raws = raw.get("values", [])
    if not isinstance(sub_raws, list):
        raise ValueError(f"{error_prefix}: 'values' must be a list")
    sub = [
        _parse_expression(v, f"{source_path}/values[{i}]", card_id)
        for i, v in enumerate(sub_raws)
    ]

    binding_key = raw.get("binding_key")
    if t in {
        ExprType.BOUND_CARD_COST,
        ExprType.BOUND_CARD_ATTACK,
        ExprType.BOUND_TARGET_HEALTH,
        ExprType.BOUND_TARGET_COUNT,
    }:
        if not isinstance(binding_key, str) or not binding_key:
            raise ValueError(
                f"{source_path}/binding_key card {card_id}: "
                f"{t.value} requires a non-empty binding_key"
            )
    elif binding_key is not None:
        raise ValueError(
            f"{source_path}/binding_key card {card_id}: binding_key is only "
            "valid for a bound-target expression"
        )

    aggregate_types = {
        ExprType.CONTROLLER_DESTROYED_FOLLOWER_BASE_ATTACK_SUM_THIS_TURN,
        ExprType.CONTROLLER_DESTROYED_FOLLOWER_BASE_HEALTH_SUM_THIS_TURN,
        ExprType.CONTROLLER_ENTERED_FOLLOWER_DISTINCT_COUNT,
        ExprType.CONTROLLER_ENTERED_FOLLOWER_COUNT,
    }
    hand_filter_types = aggregate_types | {ExprType.CONTROLLER_HAND_COUNT}
    raw_filter = raw.get("filter")
    card_filter = None
    board_filter = None
    if raw_filter is not None:
        if t in {
            ExprType.CONTROLLER_BOARD_COUNT,
            ExprType.OPPONENT_BOARD_COUNT,
        }:
            if not isinstance(raw_filter, dict):
                raise ValueError(
                    f"{error_prefix}: board-count expression filter must be "
                    "an object"
                )
            allowed_filter_keys = {
                "card_type",
                "class_id",
                "class_name",
                "cost_min",
                "cost_max",
                "card_id",
                "card_name",
                "tribe_id",
                "tribe_name",
                "exclude_tribe_name",
                "keyword",
                "evolved",
                "super_evolved",
                "damaged",
            }
            unknown_filter_keys = set(raw_filter) - allowed_filter_keys
            if unknown_filter_keys:
                raise ValueError(
                    f"{source_path}/filter card {card_id}: unknown fields "
                    f"{sorted(unknown_filter_keys)}"
                )
            board_filter_payload = {
                {
                    "card_type": "card_type_filter",
                    "class_id": "class_id_filter",
                    "class_name": "class_name_filter",
                    "cost_min": "cost_min",
                    "cost_max": "cost_max",
                    "card_id": "card_id_filter",
                    "card_name": "card_name_filter",
                    "tribe_id": "tribe_id_filter",
                    "tribe_name": "tribe_name_filter",
                    "exclude_tribe_name": "exclude_tribe_name_filter",
                    "keyword": "keyword_filter",
                    "evolved": "evolved_filter",
                    "super_evolved": "super_evolved_filter",
                    "damaged": "damaged_filter",
                }[key]: value
                for key, value in raw_filter.items()
            }
            board_filter = _parse_board_filter(
                board_filter_payload,
                source_path=f"{source_path}/filter",
                card_id=card_id,
                allow_evolved=True,
            )
        elif t in hand_filter_types:
            card_filter = _parse_hand_filter(
                raw_filter,
                source_path=f"{source_path}/filter",
                card_id=card_id,
            )
        else:
            raise ValueError(
                f"{error_prefix}: 'filter' is only valid for board-count, "
                "hand-count, or follower-history aggregate expressions"
            )

    if t in (
        ExprType.ADD,
        ExprType.SUBTRACT,
        ExprType.MULTIPLY,
        ExprType.MIN,
        ExprType.MAX,
    ):
        if len(sub) < 1:
            raise ValueError(
                f"{error_prefix}: '{t.value}' requires at least one value"
            )
    elif t is ExprType.NEGATE and len(sub) != 1:
        raise ValueError(
            f"{error_prefix}: 'negate' requires exactly one value"
        )

    if t == ExprType.CONSTANT:
        if sub:
            raise ValueError(
                f"{error_prefix}: 'constant' must not have 'values'"
            )
    elif t in (ExprType.CONTROLLER_BOARD_COUNT, ExprType.OPPONENT_BOARD_COUNT,
               ExprType.CONTROLLER_HAND_COUNT, ExprType.CONTROLLER_EMBLEM_COUNT,
               ExprType.SOURCE_FUSION_DISTINCT_NAME_COUNT,
               ExprType.SOURCE_SPELLBOOST_COUNT,
               ExprType.SOURCE_COST,
               ExprType.BOUND_CARD_COST,
               ExprType.BOUND_CARD_ATTACK,
               ExprType.BOUND_TARGET_HEALTH,
               ExprType.BOUND_TARGET_COUNT,
               ExprType.SOURCE_ATTACK, ExprType.SOURCE_HEALTH,
               ExprType.SOURCE_MISSING_HEALTH,
               ExprType.TARGET_ATTACK, ExprType.TARGET_HEALTH,
               ExprType.CONTROLLER_SHADOWS, ExprType.OPPONENT_SHADOWS,
               ExprType.CONTROLLER_COOPERATION, ExprType.OPPONENT_COOPERATION,
               ExprType.CONTROLLER_OVERFLOW, ExprType.OPPONENT_OVERFLOW,
               ExprType.CONTROLLER_COMBO, ExprType.OPPONENT_COMBO,
               ExprType.CONTROLLER_EARTH_SIGILS, ExprType.OPPONENT_EARTH_SIGILS,
               ExprType.DISTRIBUTED_VALUE,
               *aggregate_types):
        if sub:
            raise ValueError(
                f"{error_prefix}: '{t.value}' must not have 'values'"
            )

    return ValueExpression(
        type=t,
        value=_parse_optional_int(raw.get("value"), f"{source_path}/value", card_id),
        values=sub,
        card_filter=card_filter,
        board_filter=board_filter,
        binding_key=binding_key,
    )
