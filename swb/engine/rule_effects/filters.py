from __future__ import annotations

from dataclasses import dataclass
from swb.engine.abilities import normalize_keyword_name
from swb.engine.effects import (
    BoardFilter,
    DeckFilter,
    EffectKind,
    HandFilter,
    MAX_REPEAT_COUNT,
    TargetKind,
    ValueExpression,
)
from swb.engine.rule_effects.deck import DeckFields
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_expressions import _parse_expression
from swb.engine.rule_filters import _parse_hand_filter
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import (
    _GRAVEYARD_EFFECT_KINDS,
    _GRAVEYARD_TARGETS,
    _HAND_TARGETS,
    _check_target_conditions,
)


@dataclass(frozen=True, slots=True)
class FiltersFields:
    board_filter: BoardFilter | None
    deck_cost_max: int | None
    deck_cost_min: int | None
    deck_filter: DeckFilter | None
    deck_filter_cost_expr: ValueExpression | None
    distinct_card_names: bool
    graveyard_follower_only: bool
    hand_filter: HandFilter | None
    highest_base_cost_only: bool
    history_filter: HandFilter | None


def parse_filters(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    _allow_hand_self: bool,
    deck_fields: DeckFields,
    target_fields: TargetFields,
) -> FiltersFields:
    card_type_filter = deck_fields.card_type_filter
    deck_card_id = deck_fields.deck_card_id
    deck_card_name = deck_fields.deck_card_name
    deck_class_id = deck_fields.deck_class_id
    deck_class_name = deck_fields.deck_class_name
    deck_cost_max = deck_fields.deck_cost_max
    deck_cost_min = deck_fields.deck_cost_min
    deck_costs = deck_fields.deck_costs
    deck_life_max = deck_fields.deck_life_max
    deck_life_min = deck_fields.deck_life_min
    deck_tribe_id = deck_fields.deck_tribe_id
    deck_tribe_name = deck_fields.deck_tribe_name
    graveyard_card_type = deck_fields.graveyard_card_type
    graveyard_follower_only = deck_fields.graveyard_follower_only
    operation_board_filter = deck_fields.operation_board_filter
    raw_follower_only = deck_fields.raw_follower_only
    conditions = target_fields.conditions
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    raw_secondary = target_fields.raw_secondary
    target = target_fields.target
    if (
        kind in {EffectKind.REDUCE_COUNTDOWN, EffectKind.INCREASE_COUNTDOWN}
        and target in {TargetKind.RANDOM_OWN_BOARD, TargetKind.RANDOM_ENEMY_BOARD}
        and (
            operation_board_filter is None
            or operation_board_filter.card_type != "护符"
        )
    ):
        raise ValueError(
            f"{source_file}/target_card_type_filter card {card_id}: "
            f"{kind.value} with {target.value} requires "
            "target_card_type_filter='护符'"
        )

    _is_graveyard_kind = kind in _GRAVEYARD_EFFECT_KINDS
    _is_deck_filter_kind = kind in {
        EffectKind.DRAW_FILTERED,
        EffectKind.SUMMON_FROM_DECK,
        EffectKind.CHANGE_DECK_COST,
        EffectKind.BANISH_DECK_FILTERED,
        EffectKind.BUFF_DECK_CARDS,
        EffectKind.TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK,
        EffectKind.TRANSFORM_DECK_CARDS,
    }
    deck_filter: DeckFilter | None = None
    hand_filter: HandFilter | None = None
    board_filter: BoardFilter | None = None
    if "hand_filter" in raw:
        if target not in _HAND_TARGETS:
            raise ValueError(
                f"{source_file}/hand_filter card {card_id}: requires a hand "
                f"target, got {target.value!r}"
            )
        hand_filter = _parse_hand_filter(
            raw["hand_filter"],
            source_path=f"{source_file}/hand_filter",
            card_id=card_id,
        )
    history_filter: HandFilter | None = None
    if "history_filter" in raw:
        if kind not in {
            EffectKind.COPY_DESTROYED_FOLLOWERS_TO_HAND,
            EffectKind.SUMMON_DESTROYED_AMULETS,
        }:
            raise ValueError(
                f"{source_file}/history_filter card {card_id}: requires "
                "a destroyed-history operation"
            )
        history_filter = _parse_hand_filter(
            raw["history_filter"],
            source_path=f"{source_file}/history_filter",
            card_id=card_id,
        )
        required_history_type = (
            "随从"
            if kind is EffectKind.COPY_DESTROYED_FOLLOWERS_TO_HAND
            else "护符"
        )
        if history_filter.card_type not in {None, required_history_type}:
            raise ValueError(
                f"{source_file}/history_filter/card_type card {card_id}: "
                f"{kind.value} only supports {required_history_type}"
            )
    distinct_card_names = raw.get("distinct_card_names", False)
    if "distinct_card_names" in raw and (
        kind not in {
            EffectKind.COPY_DESTROYED_FOLLOWERS_TO_HAND,
            EffectKind.DRAW_FILTERED,
            EffectKind.SUMMON_DESTROYED_AMULETS,
        }
    ):
        raise ValueError(
            f"{source_file}/distinct_card_names card {card_id}: requires "
            "a destroyed-history operation or draw_filtered"
        )
    if not isinstance(distinct_card_names, bool):
        raise ValueError(
            f"{source_file}/distinct_card_names card {card_id}: must be boolean"
        )
    if kind is EffectKind.COPY_DESTROYED_FOLLOWERS_TO_HAND:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "copy_destroyed_followers_to_hand requires own_leader"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 1
            or raw_amount > MAX_REPEAT_COUNT
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "copy_destroyed_followers_to_hand requires an integer from "
                f"1 to {MAX_REPEAT_COUNT}"
            )
    highest_base_cost_only = raw.get("highest_base_cost_only", False)
    if (
        "highest_base_cost_only" in raw
        and kind is not EffectKind.SUMMON_DESTROYED_AMULETS
    ):
        raise ValueError(
            f"{source_file}/highest_base_cost_only card {card_id}: requires "
            "summon_destroyed_amulets"
        )
    if not isinstance(highest_base_cost_only, bool):
        raise ValueError(
            f"{source_file}/highest_base_cost_only card {card_id}: "
            "must be boolean"
        )
    if kind is EffectKind.SUMMON_DESTROYED_AMULETS:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "summon_destroyed_amulets requires own_leader"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 1
            or raw_amount > MAX_REPEAT_COUNT
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "summon_destroyed_amulets requires an integer from "
                f"1 to {MAX_REPEAT_COUNT}"
            )
        if history_filter is None or history_filter.card_type != "护符":
            raise ValueError(
                f"{source_file}/history_filter card {card_id}: "
                "summon_destroyed_amulets requires card_type='护符'"
            )
    if kind is EffectKind.BUFF_HAND_CARD:
        if target not in {
            TargetKind.SELF,
            TargetKind.OWN_HAND,
            TargetKind.RANDOM_OWN_HAND,
            TargetKind.RANDOM_ENEMY_HAND,
            TargetKind.ALL_OWN_HAND,
            TargetKind.ALL_ENEMY_HAND,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: buff_hand_card requires "
                "a hand target"
            )
        if target is TargetKind.SELF and not _allow_hand_self:
            raise ValueError(
                f"{source_file}/target card {card_id}: buff_hand_card target "
                "'self' is only valid inside a hand listener"
            )
        if (
            target not in {TargetKind.SELF, TargetKind.PREVIOUS_TARGET}
            and (hand_filter is None or hand_filter.card_type != "随从")
        ):
            raise ValueError(
                f"{source_file}/hand_filter card {card_id}: buff_hand_card "
                "requires card_type='随从'"
            )
    if (
        kind
        in {
            EffectKind.ADD_KEYWORD,
            EffectKind.GRANT_LAST_WORDS,
            EffectKind.GRANT_EFFECT_DESTROY_IMMUNITY,
            EffectKind.SUMMON_FROM_HAND,
        }
        and target is TargetKind.OWN_HAND
        and (hand_filter is None or hand_filter.card_type != "随从")
    ):
        raise ValueError(
            f"{source_file}/hand_filter card {card_id}: {kind.value} "
            "with own_hand requires card_type='随从'"
        )
    if kind is EffectKind.SUMMON_FROM_HAND and target is not TargetKind.OWN_HAND:
        raise ValueError(
            f"{source_file}/target card {card_id}: summon_from_hand requires "
            f"own_hand, got {target.value!r}"
        )
    if kind is EffectKind.DRAW_FILTERED and target not in (
        TargetKind.OWN_LEADER,
        TargetKind.ENEMY_LEADER,
    ):
        raise ValueError(
            f"{source_file} card {card_id}: draw_filtered requires own_leader "
            f"or enemy_leader target, got {target.value!r}"
        )
    if kind is EffectKind.SUMMON_FROM_DECK:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file} card {card_id}: summon_from_deck requires "
                f"own_leader target, got {target.value!r}"
            )
        if card_type_filter not in {"随从", "护符"}:
            raise ValueError(
                f"{source_file}/card_type_filter card {card_id}: "
                "summon_from_deck requires 随从 or 护符"
            )
    if kind is EffectKind.BUFF_DECK_CARDS:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: buff_deck_cards "
                "requires target 'own_leader'"
            )
        if card_type_filter != "随从":
            raise ValueError(
                f"{source_file}/card_type_filter card {card_id}: "
                "buff_deck_cards requires card_type_filter='随从'"
            )
        for field_name, value in (
            ("amount", raw_amount),
            ("secondary_amount", raw_secondary),
        ):
            if value is not None and (
                isinstance(value, bool) or not isinstance(value, int)
            ):
                raise ValueError(
                    f"{source_file}/{field_name} card {card_id}: "
                    "buff_deck_cards requires integer stat changes"
                )
        if not raw_amount and not raw_secondary:
            raise ValueError(
                f"{source_file} card {card_id}: buff_deck_cards requires at "
                "least one non-zero stat change"
            )
    if kind is EffectKind.TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK:
        if card_type_filter != "随从":
            raise ValueError(
                f"{source_file}/card_type_filter card {card_id}: "
                "transform_board_from_random_own_deck requires "
                "card_type_filter='随从'"
            )
    if kind is EffectKind.TRANSFORM_DECK_CARDS:
        if not any((
            card_type_filter is not None,
            deck_class_id is not None,
            deck_class_name is not None,
            deck_cost_min is not None,
            deck_cost_max is not None,
            bool(deck_costs),
            deck_card_id is not None,
            deck_card_name is not None,
            deck_tribe_id is not None,
            deck_tribe_name is not None,
            deck_life_min is not None,
            deck_life_max is not None,
        )):
            raise ValueError(
                f"{source_file} card {card_id}: transform_deck_cards "
                "requires at least one deck filter"
            )
    if _is_deck_filter_kind:
        if deck_cost_min is not None:
            deck_cost_min = _parse_non_negative_int(
                deck_cost_min,
                f"{source_file}/cost_min",
                card_id,
            )
        if deck_cost_max is not None:
            deck_cost_max = _parse_non_negative_int(
                deck_cost_max,
                f"{source_file}/cost_max",
                card_id,
            )
        if deck_cost_min is not None and deck_cost_max is not None and deck_cost_min > deck_cost_max:
            raise ValueError(
                f"{source_file} card {card_id}: cost_min ({deck_cost_min}) "
                f"must not exceed cost_max ({deck_cost_max})"
            )
        if not isinstance(raw.get("use_base_cost", False), bool):
            raise ValueError("use_base_cost requires a boolean")
        ability_filter = raw.get("deck_ability_filter")
        if ability_filter is not None:
            if kind is not EffectKind.DRAW_FILTERED or not isinstance(ability_filter, str):
                raise ValueError("deck_ability_filter requires draw_filtered and a keyword")
            ability_filter = normalize_keyword_name(ability_filter, strict=True)
        deck_filter = DeckFilter(
            use_base_cost=raw.get("use_base_cost", False),
            ability_filter=ability_filter,
            card_type=card_type_filter,
            class_id=deck_class_id,
            class_name=deck_class_name,
            cost_min=deck_cost_min,
            cost_max=deck_cost_max,
            costs=tuple(deck_costs),
            card_id=deck_card_id,
            card_name=deck_card_name,
            tribe_id=deck_tribe_id,
            tribe_name=deck_tribe_name,
            life_min=deck_life_min,
            life_max=deck_life_max,
        )
    raw_cost_equals = raw.get("cost_equals")
    deck_filter_cost_expr = None
    if "cost_equals" in raw:
        if kind is not EffectKind.DRAW_FILTERED:
            raise ValueError(
                f"{source_file}/cost_equals card {card_id}: is only valid "
                "for draw_filtered"
            )
        if not isinstance(raw_cost_equals, dict):
            raise ValueError(
                f"{source_file}/cost_equals card {card_id}: must be an "
                "expression object"
            )
        if deck_cost_min is not None or deck_cost_max is not None:
            raise ValueError(
                f"{source_file}/cost_equals card {card_id}: cannot be combined "
                "with cost_min or cost_max"
            )
        deck_filter_cost_expr = _parse_expression(
            raw_cost_equals,
            f"{source_file}/cost_equals",
            card_id,
        )
    if not _is_deck_filter_kind and any([
        raw.get("class_id_filter") is not None,
        raw.get("class_name_filter") is not None,
        raw.get("card_id_filter") is not None,
        raw.get("card_name_filter") is not None,
        raw.get("tribe_id_filter") is not None,
        raw.get("tribe_name_filter") is not None,
        raw.get("life_min_filter") is not None,
        raw.get("life_max_filter") is not None,
    ]):
        raise ValueError(
            f"{source_file} card {card_id}: deck filter fields "
            "are only valid with draw_filtered, summon_from_deck, "
            "change_deck_cost, banish_deck_filtered, buff_deck_cards, or "
            "deck-transform operations"
        )
    if _is_graveyard_kind:
        if target not in _GRAVEYARD_TARGETS:
            raise ValueError(
                f"{source_file} card {card_id}: {kind.value} requires a graveyard target, "
                f"got {target.value!r}"
            )
    board_filter_fields_present = operation_board_filter is not None
    if board_filter_fields_present:
        if target in _GRAVEYARD_TARGETS or target in (
            TargetKind.OWN_HAND,
            TargetKind.RANDOM_OWN_HAND,
            TargetKind.RANDOM_ENEMY_HAND,
            TargetKind.ALL_OWN_HAND,
            TargetKind.ALL_ENEMY_HAND,
            TargetKind.ALL_LEADERS,
            TargetKind.OWN_LEADER,
            TargetKind.ENEMY_LEADER,
            TargetKind.OWN_UNIT_OR_LEADER,
            TargetKind.ENEMY_UNIT_OR_LEADER,
            TargetKind.ANY_UNIT_OR_LEADER,
            TargetKind.SELF,
            TargetKind.PREVIOUS_TARGET,
        ):
            raise ValueError(
                f"{source_file} card {card_id}: target_*_filter fields require "
                f"a board target, got {target.value!r}"
            )
        board_filter = operation_board_filter
    elif not _is_graveyard_kind:
        has_graveyard_filter = any([
            raw.get("cost_max") is not None and not _is_deck_filter_kind,
            raw.get("cost_min") is not None and not _is_deck_filter_kind,
            raw.get("follower_only") is not None,
            raw.get("card_type_filter") is not None and not _is_deck_filter_kind,
        ])
        if has_graveyard_filter:
            raise ValueError(
                f"{source_file} card {card_id}: graveyard filter fields "
                f"(cost_max/cost_min/follower_only/card_type_filter) are only valid with graveyard effect kinds"
            )

    if kind is EffectKind.SUMMON_FROM_GRAVEYARD:
        graveyard_follower_only = True
        if graveyard_card_type is not None and graveyard_card_type != "随从":
            raise ValueError(
                f"{source_file}/card_type_filter card {card_id}: "
                f"SUMMON_FROM_GRAVEYARD only supports 随从, got {graveyard_card_type!r}"
            )
        if raw_follower_only is not None and raw_follower_only is not True:
            raise ValueError(
                f"{source_file}/follower_only card {card_id}: "
                f"SUMMON_FROM_GRAVEYARD requires follower_only=true or omit it"
            )

    if _is_graveyard_kind:
        invalid_conds = _check_target_conditions(conditions, f"{source_file} card {card_id}")
        if invalid_conds:
            raise ValueError(
                f"{source_file} card {card_id}: graveyard operations do not support "
                f"target-dependent conditions: {sorted(invalid_conds)}"
            )
    return FiltersFields(
        board_filter=board_filter,
        deck_cost_max=deck_cost_max,
        deck_cost_min=deck_cost_min,
        deck_filter=deck_filter,
        deck_filter_cost_expr=deck_filter_cost_expr,
        distinct_card_names=distinct_card_names,
        graveyard_follower_only=graveyard_follower_only,
        hand_filter=hand_filter,
        highest_base_cost_only=highest_base_cost_only,
        history_filter=history_filter,
    )
