from __future__ import annotations

from swb.engine.abilities import normalize_keyword_name
from swb.engine.effects import Condition, ConditionType
from swb.engine.rule_filters import _VALID_CARD_TYPES, _parse_board_filter, _parse_hand_filter
from swb.engine.rule_numbers import _parse_non_negative_int, _parse_optional_int


def _parse_condition(raw: dict, source_path: str, card_id: int) -> Condition:
    error_prefix = f"{source_path} card {card_id}"
    if not isinstance(raw, dict):
        raise ValueError(
            f"{error_prefix}: condition must be an object, "
            f"got {type(raw).__name__}"
        )
    try:
        t = ConditionType(raw["type"])
    except (KeyError, ValueError) as e:
        raise ValueError(f"{error_prefix}: invalid condition type: {e}") from e

    sub_raws = raw.get("conditions", [])
    if not isinstance(sub_raws, list):
        raise ValueError(f"{error_prefix}: 'conditions' must be a list")
    sub = [
        _parse_condition(c, f"{source_path}/conditions[{i}]", card_id)
        for i, c in enumerate(sub_raws)
    ]

    if t in (ConditionType.ALL, ConditionType.ANY) and not sub:
        raise ValueError(
            f"{error_prefix}: '{t.value}' requires at least one sub-condition"
        )
    if t == ConditionType.NOT and len(sub) != 1:
        raise ValueError(
            f"{error_prefix}: 'not' requires exactly one sub-condition"
        )

    cooperation_threshold_types = (
        ConditionType.CONTROLLER_COOPERATION_AT_LEAST,
        ConditionType.CONTROLLER_MAX_MANA_AT_LEAST,
        ConditionType.OPPONENT_MAX_MANA_AT_LEAST,
        ConditionType.OPPONENT_COOPERATION_AT_LEAST,
        ConditionType.CONTROLLER_COMBO_AT_LEAST,
        ConditionType.OPPONENT_COMBO_AT_LEAST,
        ConditionType.CONTROLLER_FOLLOWER_ATTACKS_THIS_TURN_AT_MOST,
        ConditionType.CONTROLLER_EARTH_SIGILS_AT_LEAST,
        ConditionType.OPPONENT_EARTH_SIGILS_AT_LEAST,
        ConditionType.CONTROLLER_EVOLUTIONS_THIS_MATCH_AT_LEAST,
        ConditionType.OPPONENT_EVOLUTIONS_THIS_MATCH_AT_LEAST,
        ConditionType.SOURCE_FUSION_COUNT_AT_LEAST,
        ConditionType.SOURCE_SPELLBOOST_COUNT_AT_LEAST,
        ConditionType.SOURCE_COST_EQUALS,
        ConditionType.SOURCE_HEALTH_AT_MOST,
        ConditionType.SOURCE_HEALTH_AT_LEAST,
        ConditionType.CONTROLLER_HAND_COUNT_AT_LEAST,
        ConditionType.CONTROLLER_HAND_TOP_BASE_COST_SUM_GREATER_THAN_OPPONENT,
        ConditionType.CONTROLLER_HAND_SAME_CURRENT_COST_COUNT_AT_LEAST,
        ConditionType.CONTROLLER_ENTERED_FOLLOWER_DISTINCT_COUNT_AT_LEAST,
        ConditionType.CONTROLLER_ENTERED_FOLLOWER_COUNT_AT_LEAST,
        ConditionType.AVAILABLE_MANA_AT_LEAST,
        ConditionType.PLAYED_COST_RANGE,
        ConditionType.LISTENER_ACTIVATION_COUNT_EQUALS,
    )
    if t in cooperation_threshold_types:
        if "value" not in raw:
            raise ValueError(
                f"{source_path}/value card {card_id}: required for {t.value!r}"
            )
        value = _parse_non_negative_int(
            raw["value"], f"{source_path}/value", card_id
        )
    else:
        value = _parse_optional_int(
            raw.get("value"), f"{source_path}/value", card_id
        )
    if (
        t
        == ConditionType.CONTROLLER_HAND_TOP_BASE_COST_SUM_GREATER_THAN_OPPONENT
        and value < 1
    ):
        raise ValueError(
            f"{source_path}/value card {card_id}: {t.value!r} requires a "
            "positive integer"
        )
    if t == ConditionType.LISTENER_ACTIVATION_COUNT_EQUALS and value < 1:
        raise ValueError(
            f"{source_path}/value card {card_id}: {t.value!r} requires a "
            "positive integer"
        )
    if (
        t == ConditionType.BOARD_HAS_OTHER_CARD_WITH_EVENT_SOURCE_BASE_COST
        and "value" in raw
    ):
        raise ValueError(
            f"{source_path}/value card {card_id}: {t.value!r} does not accept "
            "a value"
        )

    keyword = raw.get("keyword")
    if t in (ConditionType.SOURCE_HAS_KEYWORD, ConditionType.TARGET_HAS_KEYWORD):
        if not isinstance(keyword, str) or not keyword:
            raise ValueError(f"{source_path}/keyword card {card_id}: keyword required")
        try:
            keyword = normalize_keyword_name(keyword, strict=True)
        except ValueError as exc:
            raise ValueError(
                f"{source_path}/keyword card {card_id}: {exc}"
            ) from exc

    card_type = raw.get("card_type")
    if t in {
        ConditionType.SOURCE_CARD_TYPE_IS,
        ConditionType.TARGET_CARD_TYPE_IS,
    }:
        if not isinstance(card_type, str) or not card_type:
            raise ValueError(
                f"{source_path}/card_type card {card_id}: card_type required"
            )
        if card_type not in _VALID_CARD_TYPES:
            raise ValueError(
                f"{source_path}/card_type card {card_id}: unknown card type "
                f"{card_type!r}; valid: {sorted(_VALID_CARD_TYPES)}"
            )
    elif card_type is not None:
        raise ValueError(
            f"{source_path}/card_type card {card_id}: card_type is only valid "
            "for source_card_type_is or target_card_type_is"
        )

    board_filter = None
    if t in (ConditionType.CONTROLLER_BOARD_HAS, ConditionType.OPPONENT_BOARD_HAS):
        board_filter = _parse_board_filter(
            raw,
            source_path=source_path,
            card_id=card_id,
            allow_evolved=True,
        )

    raw_filter = raw.get("filter")
    card_filter = None
    if raw_filter is not None:
        if t not in {
            ConditionType.CONTROLLER_HAND_COUNT_AT_LEAST,
            ConditionType.CONTROLLER_ENTERED_FOLLOWER_DISTINCT_COUNT_AT_LEAST,
            ConditionType.CONTROLLER_ENTERED_FOLLOWER_COUNT_AT_LEAST,
        }:
            raise ValueError(
                f"{error_prefix}: 'filter' is only valid for controller-hand "
                "count, entered-follower distinct-count, or entered-follower "
                "count conditions"
            )
        card_filter = _parse_hand_filter(
            raw_filter,
            source_path=f"{source_path}/filter",
            card_id=card_id,
        )

    return Condition(
        type=t,
        value=value,
        keyword=keyword,
        card_type=card_type,
        board_filter=board_filter,
        card_filter=card_filter,
        conditions=sub,
    )
