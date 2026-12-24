from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import BoardFilter, EffectKind
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_filters import _VALID_CARD_TYPES, _parse_board_filter
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import _GRAVEYARD_EFFECT_KINDS


@dataclass(frozen=True, slots=True)
class DeckFields:
    card_type_filter: str | None
    deck_card_id: int | None
    deck_card_name: str | None
    deck_class_id: int | None
    deck_class_name: str | None
    deck_cost_max: int | None
    deck_cost_min: int | None
    deck_costs: list[int]
    deck_life_max: int | None
    deck_life_min: int | None
    deck_tribe_id: int | None
    deck_tribe_name: str | None
    graveyard_card_type: str | None
    graveyard_cost_max: int | None
    graveyard_cost_min: int | None
    graveyard_follower_only: bool
    operation_board_filter: BoardFilter | None
    raw_follower_only: bool | None


def parse_deck(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    target_fields: TargetFields,
) -> DeckFields:
    kind = target_fields.kind
    raw_cost_max = raw.get("cost_max")
    raw_cost_min = raw.get("cost_min")
    graveyard_cost_max = raw_cost_max if kind in _GRAVEYARD_EFFECT_KINDS else None
    if graveyard_cost_max is not None:
        graveyard_cost_max = _parse_non_negative_int(graveyard_cost_max, f"{source_file}/cost_max", card_id)
    graveyard_cost_min = raw_cost_min if kind in _GRAVEYARD_EFFECT_KINDS else None
    if graveyard_cost_min is not None:
        graveyard_cost_min = _parse_non_negative_int(graveyard_cost_min, f"{source_file}/cost_min", card_id)
    if graveyard_cost_min is not None and graveyard_cost_max is not None and graveyard_cost_min > graveyard_cost_max:
        raise ValueError(
            f"{source_file} card {card_id}: cost_min ({graveyard_cost_min}) "
            f"must not exceed cost_max ({graveyard_cost_max})"
        )
    raw_follower_only = raw.get("follower_only")
    if raw_follower_only is not None and not isinstance(raw_follower_only, bool):
        raise ValueError(
            f"{source_file}/follower_only card {card_id}: must be boolean, "
            f"got {type(raw_follower_only).__name__}"
        )
    graveyard_follower_only = bool(raw_follower_only) if raw_follower_only is not None else False
    card_type_filter = raw.get("card_type_filter")
    if "deck_filter" in raw:
        nested = raw["deck_filter"]
        if (
            kind is not EffectKind.DRAW_FILTERED
            or "card_type_filter" in raw
            or not isinstance(nested, dict)
            or set(nested) != {"card_type"}
            or not isinstance(nested["card_type"], str)
        ):
            raise ValueError(
                f"{source_file}/deck_filter card {card_id}: expected only "
                "card_type on draw_filtered without card_type_filter"
            )
        card_type_filter = nested["card_type"]
    if card_type_filter is not None:
        if not isinstance(card_type_filter, str):
            raise ValueError(f"{source_file}/card_type_filter card {card_id}: must be a string")
        if card_type_filter not in _VALID_CARD_TYPES:
            raise ValueError(
                f"{source_file}/card_type_filter card {card_id}: "
                f"unknown card type {card_type_filter!r}; valid: {sorted(_VALID_CARD_TYPES)}"
            )
    graveyard_card_type = card_type_filter if kind in _GRAVEYARD_EFFECT_KINDS else None
    deck_class_id = raw.get("class_id_filter")
    if deck_class_id is not None:
        deck_class_id = _parse_non_negative_int(
            deck_class_id,
            f"{source_file}/class_id_filter",
            card_id,
        )
    deck_class_name = raw.get("class_name_filter")
    if deck_class_name is not None and not isinstance(deck_class_name, str):
        raise ValueError(
            f"{source_file}/class_name_filter card {card_id}: must be a string"
        )
    deck_cost_min = (
        raw_cost_min
        if kind in {EffectKind.DRAW_FILTERED, EffectKind.SUMMON_FROM_DECK}
        else None
    )
    deck_cost_max = (
        raw_cost_max
        if kind in {EffectKind.DRAW_FILTERED, EffectKind.SUMMON_FROM_DECK}
        else None
    )
    raw_deck_costs = raw.get("costs", [])
    if "costs" in raw and kind is not EffectKind.BANISH_DECK_FILTERED:
        raise ValueError(
            f"{source_file}/costs card {card_id}: is only valid for "
            "banish_deck_filtered"
        )
    if not isinstance(raw_deck_costs, list):
        raise ValueError(
            f"{source_file}/costs card {card_id}: must be a list"
        )
    deck_costs: list[int] = []
    for cost_index, raw_deck_cost in enumerate(raw_deck_costs):
        deck_cost = _parse_non_negative_int(
            raw_deck_cost,
            f"{source_file}/costs[{cost_index}]",
            card_id,
        )
        if deck_cost in deck_costs:
            raise ValueError(
                f"{source_file}/costs[{cost_index}] card {card_id}: "
                f"duplicate cost {deck_cost}"
            )
        deck_costs.append(deck_cost)
    if kind is EffectKind.BANISH_DECK_FILTERED and not deck_costs:
        raise ValueError(
            f"{source_file}/costs card {card_id}: "
            "banish_deck_filtered requires a non-empty cost list"
        )
    deck_card_id = raw.get("card_id_filter")
    if "deck_card_id_filter" in raw:
        if kind is not EffectKind.DRAW_FILTERED or "card_id_filter" in raw:
            raise ValueError(
                f"{source_file}/deck_card_id_filter card {card_id}: "
                "requires draw_filtered without card_id_filter"
            )
        deck_card_id = _parse_non_negative_int(
            raw["deck_card_id_filter"],
            f"{source_file}/deck_card_id_filter",
            card_id,
        )
    elif deck_card_id is not None:
        deck_card_id = _parse_non_negative_int(
            deck_card_id,
            f"{source_file}/card_id_filter",
            card_id,
        )
    deck_card_name = raw.get("card_name_filter")
    if deck_card_name is not None and not isinstance(deck_card_name, str):
        raise ValueError(
            f"{source_file}/card_name_filter card {card_id}: must be a string"
        )
    deck_tribe_id = raw.get("tribe_id_filter")
    if deck_tribe_id is not None:
        deck_tribe_id = _parse_non_negative_int(
            deck_tribe_id,
            f"{source_file}/tribe_id_filter",
            card_id,
        )
    deck_tribe_name = raw.get("tribe_name_filter")
    if deck_tribe_name is not None and not isinstance(deck_tribe_name, str):
        raise ValueError(
            f"{source_file}/tribe_name_filter card {card_id}: must be a string"
        )
    deck_life_min = raw.get("life_min_filter")
    if deck_life_min is not None:
        deck_life_min = _parse_non_negative_int(
            deck_life_min,
            f"{source_file}/life_min_filter",
            card_id,
        )
    deck_life_max = raw.get("life_max_filter")
    if deck_life_max is not None:
        deck_life_max = _parse_non_negative_int(
            deck_life_max,
            f"{source_file}/life_max_filter",
            card_id,
        )
    if (
        deck_life_min is not None
        and deck_life_max is not None
        and deck_life_min > deck_life_max
    ):
        raise ValueError(
            f"{source_file} card {card_id}: life_min_filter "
            f"({deck_life_min}) must not exceed life_max_filter "
            f"({deck_life_max})"
        )
    operation_board_filter = _parse_board_filter(
        raw,
        source_path=source_file,
        card_id=card_id,
        prefix="target_",
        allow_evolved=True,
    )
    if (
        kind is EffectKind.DISTRIBUTE_DAMAGE
        and operation_board_filter is not None
    ):
        raise ValueError(
            f"{source_file} card {card_id}: distribute_damage does not "
            "support target_*_filter fields"
        )
    return DeckFields(
        card_type_filter=card_type_filter,
        deck_card_id=deck_card_id,
        deck_card_name=deck_card_name,
        deck_class_id=deck_class_id,
        deck_class_name=deck_class_name,
        deck_cost_max=deck_cost_max,
        deck_cost_min=deck_cost_min,
        deck_costs=deck_costs,
        deck_life_max=deck_life_max,
        deck_life_min=deck_life_min,
        deck_tribe_id=deck_tribe_id,
        deck_tribe_name=deck_tribe_name,
        graveyard_card_type=graveyard_card_type,
        graveyard_cost_max=graveyard_cost_max,
        graveyard_cost_min=graveyard_cost_min,
        graveyard_follower_only=graveyard_follower_only,
        operation_board_filter=operation_board_filter,
        raw_follower_only=raw_follower_only,
    )
