from __future__ import annotations

from swb.engine.abilities import normalize_keyword_name
from swb.engine.effects import BoardFilter, HandFilter
from swb.engine.rule_numbers import _parse_non_negative_int


_VALID_CARD_TYPES = frozenset({"随从", "法术", "护符"})


def _parse_board_filter(
    raw: dict,
    *,
    source_path: str,
    card_id: int,
    prefix: str = "",
    allow_evolved: bool = False,
) -> BoardFilter | None:
    card_type_key = f"{prefix}card_type_filter"
    class_id_key = f"{prefix}class_id_filter"
    class_name_key = f"{prefix}class_name_filter"
    cost_min_key = f"{prefix}cost_min"
    cost_max_key = f"{prefix}cost_max"
    card_id_key = f"{prefix}card_id_filter"
    card_name_key = f"{prefix}card_name_filter"
    tribe_id_key = f"{prefix}tribe_id_filter"
    tribe_name_key = f"{prefix}tribe_name_filter"
    exclude_tribe_name_key = f"{prefix}exclude_tribe_name_filter"
    keyword_key = f"{prefix}keyword_filter"
    evolved_key = f"{prefix}evolved_filter"
    super_evolved_key = f"{prefix}super_evolved_filter"
    damaged_key = f"{prefix}damaged_filter"
    attacked_this_turn_key = f"{prefix}attacked_this_turn_filter"

    card_type = raw.get(card_type_key)
    if card_type is not None:
        if not isinstance(card_type, str):
            raise ValueError(
                f"{source_path}/{card_type_key} card {card_id}: must be a string"
            )
        if card_type not in _VALID_CARD_TYPES:
            raise ValueError(
                f"{source_path}/{card_type_key} card {card_id}: "
                f"unknown card type {card_type!r}; valid: {sorted(_VALID_CARD_TYPES)}"
            )

    class_id = raw.get(class_id_key)
    if class_id is not None:
        class_id = _parse_non_negative_int(
            class_id, f"{source_path}/{class_id_key}", card_id
        )
    class_name = raw.get(class_name_key)
    if class_name is not None and not isinstance(class_name, str):
        raise ValueError(
            f"{source_path}/{class_name_key} card {card_id}: must be a string"
        )

    cost_min = raw.get(cost_min_key)
    if cost_min is not None:
        cost_min = _parse_non_negative_int(cost_min, f"{source_path}/{cost_min_key}", card_id)
    cost_max = raw.get(cost_max_key)
    if cost_max is not None:
        cost_max = _parse_non_negative_int(cost_max, f"{source_path}/{cost_max_key}", card_id)
    if cost_min is not None and cost_max is not None and cost_min > cost_max:
        raise ValueError(
            f"{source_path} card {card_id}: {cost_min_key} ({cost_min}) "
            f"must not exceed {cost_max_key} ({cost_max})"
        )

    filter_card_id = raw.get(card_id_key)
    if filter_card_id is not None:
        filter_card_id = _parse_non_negative_int(
            filter_card_id,
            f"{source_path}/{card_id_key}",
            card_id,
        )

    card_name = raw.get(card_name_key)
    if card_name is not None and not isinstance(card_name, str):
        raise ValueError(
            f"{source_path}/{card_name_key} card {card_id}: must be a string"
        )

    tribe_id = raw.get(tribe_id_key)
    if tribe_id is not None:
        tribe_id = _parse_non_negative_int(
            tribe_id, f"{source_path}/{tribe_id_key}", card_id
        )
    tribe_name = raw.get(tribe_name_key)
    if tribe_name is not None and not isinstance(tribe_name, str):
        raise ValueError(
            f"{source_path}/{tribe_name_key} card {card_id}: must be a string"
        )
    exclude_tribe_name = raw.get(exclude_tribe_name_key)
    if exclude_tribe_name is not None and (
        not isinstance(exclude_tribe_name, str) or not exclude_tribe_name
    ):
        raise ValueError(
            f"{source_path}/{exclude_tribe_name_key} card {card_id}: "
            "must be a non-empty string"
        )

    keyword = raw.get(keyword_key)
    if keyword is not None:
        if not isinstance(keyword, str) or not keyword:
            raise ValueError(
                f"{source_path}/{keyword_key} card {card_id}: must be a non-empty string"
            )
        try:
            keyword = normalize_keyword_name(keyword, strict=True)
        except ValueError as exc:
            raise ValueError(
                f"{source_path}/{keyword_key} card {card_id}: {exc}"
            ) from exc

    evolved = raw.get(evolved_key)
    if evolved is not None:
        if not allow_evolved:
            raise ValueError(
                f"{source_path}/{evolved_key} card {card_id}: evolved filter is not valid here"
            )
        if not isinstance(evolved, bool):
            raise ValueError(
                f"{source_path}/{evolved_key} card {card_id}: must be boolean"
            )

    super_evolved = raw.get(super_evolved_key)
    if super_evolved is not None:
        if not allow_evolved:
            raise ValueError(
                f"{source_path}/{super_evolved_key} card {card_id}: "
                "super-evolved filter is not valid here"
            )
        if not isinstance(super_evolved, bool):
            raise ValueError(
                f"{source_path}/{super_evolved_key} card {card_id}: must be boolean"
            )

    damaged = raw.get(damaged_key)
    if damaged is not None:
        if not allow_evolved:
            raise ValueError(
                f"{source_path}/{damaged_key} card {card_id}: "
                "damaged filter is not valid here"
            )
        if not isinstance(damaged, bool):
            raise ValueError(
                f"{source_path}/{damaged_key} card {card_id}: must be boolean"
            )

    attacked_this_turn = raw.get(attacked_this_turn_key)
    if attacked_this_turn is not None:
        if not allow_evolved:
            raise ValueError(
                f"{source_path}/{attacked_this_turn_key} card {card_id}: "
                "attacked-this-turn filter is not valid here"
            )
        if not isinstance(attacked_this_turn, bool):
            raise ValueError(
                f"{source_path}/{attacked_this_turn_key} card {card_id}: "
                "must be boolean"
            )

    if evolved is False and super_evolved is True:
        raise ValueError(
            f"{source_path} card {card_id}: super_evolved=true conflicts "
            "with evolved=false"
        )

    if not any(
        v is not None
        for v in (
            card_type,
            class_id,
            class_name,
            cost_min,
            cost_max,
            filter_card_id,
            card_name,
            tribe_id,
            tribe_name,
            exclude_tribe_name,
            keyword,
            evolved,
            super_evolved,
            damaged,
            attacked_this_turn,
        )
    ):
        return None
    return BoardFilter(
        card_type=card_type,
        class_id=class_id,
        class_name=class_name,
        cost_min=cost_min,
        cost_max=cost_max,
        card_id=filter_card_id,
        card_name=card_name,
        tribe_id=tribe_id,
        tribe_name=tribe_name,
        exclude_tribe_name=exclude_tribe_name,
        keyword=keyword,
        evolved=evolved,
        super_evolved=super_evolved,
        damaged=damaged,
        attacked_this_turn=attacked_this_turn,
    )


def _parse_hand_filter(
    raw: object,
    *,
    source_path: str,
    card_id: int,
) -> HandFilter:
    if not isinstance(raw, dict):
        raise ValueError(
            f"{source_path} card {card_id}: hand_filter must be an object"
        )
    allowed = {
        "card_type",
        "class_id",
        "class_name",
        "cost_min",
        "cost_max",
        "card_id",
        "exclude_card_ids",
        "card_name",
        "tribe_id",
        "tribe_name",
        "keyword",
    }
    unknown = sorted(set(raw) - allowed)
    if unknown:
        raise ValueError(
            f"{source_path} card {card_id}: hand_filter has unknown fields {unknown}"
        )

    card_type = raw.get("card_type")
    if card_type is not None:
        if not isinstance(card_type, str):
            raise ValueError(
                f"{source_path}/card_type card {card_id}: must be a string"
            )
        if card_type not in _VALID_CARD_TYPES:
            raise ValueError(
                f"{source_path}/card_type card {card_id}: unknown card type "
                f"{card_type!r}; valid: {sorted(_VALID_CARD_TYPES)}"
            )

    class_id = raw.get("class_id")
    if class_id is not None:
        class_id = _parse_non_negative_int(
            class_id, f"{source_path}/class_id", card_id
        )
    class_name = raw.get("class_name")
    if class_name is not None and not isinstance(class_name, str):
        raise ValueError(
            f"{source_path}/class_name card {card_id}: must be a string"
        )

    cost_min = raw.get("cost_min")
    if cost_min is not None:
        cost_min = _parse_non_negative_int(
            cost_min, f"{source_path}/cost_min", card_id
        )
    cost_max = raw.get("cost_max")
    if cost_max is not None:
        cost_max = _parse_non_negative_int(
            cost_max, f"{source_path}/cost_max", card_id
        )
    if cost_min is not None and cost_max is not None and cost_min > cost_max:
        raise ValueError(
            f"{source_path} card {card_id}: cost_min ({cost_min}) must not "
            f"exceed cost_max ({cost_max})"
        )

    filter_card_id = raw.get("card_id")
    if filter_card_id is not None:
        filter_card_id = _parse_non_negative_int(
            filter_card_id, f"{source_path}/card_id", card_id
        )
    raw_exclude_card_ids = raw.get("exclude_card_ids", [])
    if not isinstance(raw_exclude_card_ids, list):
        raise ValueError(
            f"{source_path}/exclude_card_ids card {card_id}: must be a list"
        )
    exclude_card_ids = tuple(
        _parse_non_negative_int(
            value,
            f"{source_path}/exclude_card_ids[{index}]",
            card_id,
        )
        for index, value in enumerate(raw_exclude_card_ids)
    )
    if any(value <= 0 for value in exclude_card_ids):
        raise ValueError(
            f"{source_path}/exclude_card_ids card {card_id}: card IDs must be positive"
        )
    if len(exclude_card_ids) != len(set(exclude_card_ids)):
        raise ValueError(
            f"{source_path}/exclude_card_ids card {card_id}: "
            "must not contain duplicates"
        )
    card_name = raw.get("card_name")
    if card_name is not None and not isinstance(card_name, str):
        raise ValueError(
            f"{source_path}/card_name card {card_id}: must be a string"
        )

    tribe_id = raw.get("tribe_id")
    if tribe_id is not None:
        tribe_id = _parse_non_negative_int(
            tribe_id, f"{source_path}/tribe_id", card_id
        )
    tribe_name = raw.get("tribe_name")
    if tribe_name is not None and not isinstance(tribe_name, str):
        raise ValueError(
            f"{source_path}/tribe_name card {card_id}: must be a string"
        )

    keyword = raw.get("keyword")
    if keyword is not None:
        if not isinstance(keyword, str):
            raise ValueError(
                f"{source_path}/keyword card {card_id}: must be a string"
            )
        try:
            keyword = normalize_keyword_name(keyword, strict=True)
        except ValueError as exc:
            raise ValueError(
                f"{source_path}/keyword card {card_id}: "
                f"unknown ability keyword {keyword!r}"
            ) from exc

    return HandFilter(
        card_type=card_type,
        class_id=class_id,
        class_name=class_name,
        cost_min=cost_min,
        cost_max=cost_max,
        card_id=filter_card_id,
        exclude_card_ids=exclude_card_ids,
        card_name=card_name,
        tribe_id=tribe_id,
        tribe_name=tribe_name,
        keyword=keyword,
    )
