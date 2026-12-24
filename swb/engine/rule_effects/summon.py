from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import EffectKind, EmptyDeckOutcome, TargetKind
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import (
    _BINDABLE_TARGETS,
    _COUNTDOWN_CHANGE_TARGETS,
    _EVOLVE_TARGETS,
    _FULL_TARGET_COUNT_TARGETS,
    _REQUIRES_TARGET_TARGETS,
    _SUCCESSFUL_DESTROY_BINDING_TARGETS,
    _TARGET_EXISTS_TARGETS,
)


@dataclass(frozen=True, slots=True)
class SummonFields:
    bind_successful_targets: bool
    condition_target_key: str | None
    emblem_id: str | None
    emblem_remove_mode: str
    empty_deck_outcome: EmptyDeckOutcome | None
    operation_card_ids: tuple[int, ...]
    requires_full_target_count: bool
    requires_target: bool
    shuffle: bool
    target_key: str | None


def parse_summon(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    target_fields: TargetFields,
) -> SummonFields:
    allow_duplicate_targets = target_fields.allow_duplicate_targets
    amount_expr = target_fields.amount_expr
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    operation_card_ids: tuple[int, ...] = ()
    shuffle = True
    if kind is EffectKind.REPLACE_DECK:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file}/target card {card_id}: replace_deck requires "
                "a leader target"
            )
        raw_card_ids = raw.get("card_ids")
        if not isinstance(raw_card_ids, list) or not raw_card_ids:
            raise ValueError(
                f"{source_file}/card_ids card {card_id}: replace_deck "
                "requires a non-empty list"
            )
        operation_card_ids = tuple(
            _parse_non_negative_int(
                value,
                f"{source_file}/card_ids[{index}]",
                card_id,
            )
            for index, value in enumerate(raw_card_ids)
        )
        if any(value <= 0 for value in operation_card_ids):
            raise ValueError(
                f"{source_file}/card_ids card {card_id}: card IDs must be positive"
            )
        shuffle = raw.get("shuffle", True)
        if not isinstance(shuffle, bool):
            raise ValueError(
                f"{source_file}/shuffle card {card_id}: must be boolean"
            )
    else:
        if "card_ids" in raw:
            raise ValueError(
                f"{source_file}/card_ids card {card_id}: card_ids is only "
                "valid for replace_deck"
            )
        if "shuffle" in raw:
            raise ValueError(
                f"{source_file}/shuffle card {card_id}: shuffle is only "
                "valid for replace_deck"
            )

    empty_deck_outcome = None
    if kind is EffectKind.SET_EMPTY_DECK_OUTCOME:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "set_empty_deck_outcome requires a leader target"
            )
        try:
            empty_deck_outcome = EmptyDeckOutcome(raw.get("outcome"))
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/outcome card {card_id}: must be one of "
                f"{sorted(outcome.value for outcome in EmptyDeckOutcome)}"
            ) from exc
    elif "outcome" in raw:
        raise ValueError(
            f"{source_file}/outcome card {card_id}: outcome is only valid "
            "for set_empty_deck_outcome"
        )

    emblem_id = raw.get("emblem_id")
    if kind in (
        EffectKind.GAIN_EMBLEM,
        EffectKind.ADD_EMBLEM,
        EffectKind.REMOVE_EMBLEM,
    ):
        if not isinstance(emblem_id, str) or not emblem_id:
            raise ValueError(
                f"{source_file}/emblem_id card {card_id}: "
                f"'{kind.value}' requires a non-empty emblem_id string"
            )
        if target not in {TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER}:
            raise ValueError(
                f"{source_file}/target card {card_id}: {kind.value} "
                "requires own_leader or enemy_leader"
            )
    elif kind is EffectKind.REMOVE_ALL_EMBLEMS:
        if emblem_id is not None:
            raise ValueError(
                f"{source_file}/emblem_id card {card_id}: "
                "remove_all_emblems does not accept an emblem filter"
            )
        if target is not TargetKind.ALL_LEADERS:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "remove_all_emblems requires all_leaders"
            )
    elif kind in {EffectKind.REDUCE_COUNTDOWN, EffectKind.INCREASE_COUNTDOWN}:
        if emblem_id is not None and (
            not isinstance(emblem_id, str) or not emblem_id
        ):
            raise ValueError(
                f"{source_file}/emblem_id card {card_id}: countdown filters "
                "require a non-empty emblem_id string"
            )
        if emblem_id is not None and target is not TargetKind.ALL_OWN_EMBLEMS:
            raise ValueError(
                f"{source_file}/emblem_id card {card_id}: countdown emblem "
                "filters require target all_own_emblems"
            )
    else:
        if emblem_id is not None:
            raise ValueError(
                f"{source_file}/emblem_id card {card_id}: "
                "emblem_id is only valid for emblem operations or keyed "
                "countdown changes"
            )
    emblem_remove_mode = raw.get("remove_mode", "first")
    if kind is EffectKind.REMOVE_EMBLEM:
        if emblem_remove_mode not in {"first", "all"}:
            raise ValueError(
                f"{source_file}/remove_mode card {card_id}: must be "
                f"'first' or 'all', got {emblem_remove_mode!r}"
            )
    elif "remove_mode" in raw:
        raise ValueError(
            f"{source_file}/remove_mode card {card_id}: remove_mode is only "
            f"valid for remove_emblem"
        )

    target_key = raw.get("target_key")
    if target_key is not None and not isinstance(target_key, str):
        raise ValueError(
            f"{source_file}/target_key card {card_id}: must be a string"
        )
    bind_successful_targets = raw.get("bind_successful_targets", False)
    if not isinstance(bind_successful_targets, bool):
        raise ValueError(
            f"{source_file}/bind_successful_targets card {card_id}: "
            "must be boolean"
        )
    if "bind_successful_targets" in raw and kind is not EffectKind.DESTROY:
        raise ValueError(
            f"{source_file}/bind_successful_targets card {card_id}: "
            "is only valid for destroy"
        )
    if bind_successful_targets:
        if not target_key:
            raise ValueError(
                f"{source_file}/bind_successful_targets card {card_id}: "
                "requires a non-empty target_key"
            )
        if target not in _SUCCESSFUL_DESTROY_BINDING_TARGETS:
            raise ValueError(
                f"{source_file}/bind_successful_targets card {card_id}: "
                "requires board-entity destroy targets"
            )
    if target is TargetKind.PREVIOUS_TARGET:
        if not target_key:
            raise ValueError(
                f"{source_file} card {card_id}: "
                f"PREVIOUS_TARGET requires a non-empty target_key"
            )
    if kind is EffectKind.SELECT_TARGETS:
        if not target_key:
            raise ValueError(
                f"{source_file}/target_key card {card_id}: "
                "select_targets requires a non-empty target_key"
            )
        if target not in _BINDABLE_TARGETS:
            raise ValueError(
                f"{source_file}/target card {card_id}: select_targets requires "
                "selected board-entity targets"
            )

    condition_target_key = raw.get("condition_target_key")
    if condition_target_key is not None and (
        not isinstance(condition_target_key, str) or not condition_target_key
    ):
        raise ValueError(
            f"{source_file}/condition_target_key card {card_id}: "
            "must be a non-empty string"
        )
    if condition_target_key is not None and kind is not EffectKind.CONDITIONAL:
        raise ValueError(
            f"{source_file}/condition_target_key card {card_id}: "
            "is only valid for conditional operations"
        )

    requires_target = raw.get("requires_target", False)
    if not isinstance(requires_target, bool):
        raise ValueError(
            f"{source_file}/requires_target card {card_id}: must be boolean"
        )
    if requires_target and target not in _REQUIRES_TARGET_TARGETS:
        raise ValueError(
            f"{source_file}/requires_target card {card_id}: requires_target "
            f"is only valid for targets with explicit candidate sets, "
            f"got {target.value!r}"
        )
    requires_full_target_count = raw.get(
        "requires_full_target_count",
        False,
    )
    if not isinstance(requires_full_target_count, bool):
        raise ValueError(
            f"{source_file}/requires_full_target_count card {card_id}: "
            "must be boolean"
        )
    if requires_full_target_count:
        if not requires_target:
            raise ValueError(
                f"{source_file}/requires_full_target_count card {card_id}: "
                "requires requires_target=true"
            )
        if target not in _FULL_TARGET_COUNT_TARGETS:
            raise ValueError(
                f"{source_file}/requires_full_target_count card {card_id}: "
                "requires a selected target"
            )
        if allow_duplicate_targets:
            raise ValueError(
                f"{source_file}/requires_full_target_count card {card_id}: "
                "cannot allow duplicate targets"
            )
    if kind is EffectKind.TARGET_EXISTS:
        if requires_target:
            raise ValueError(
                f"{source_file}/requires_target card {card_id}: "
                "target_exists defines its own no-target branch semantics"
            )
        if target not in _TARGET_EXISTS_TARGETS:
            raise ValueError(
                f"{source_file}/target card {card_id}: target_exists requires "
                f"a target with explicit candidate sets, got {target.value!r}"
            )
    if (
        kind in {EffectKind.EVOLVE_UNIT, EffectKind.SUPER_EVOLVE_UNIT}
        and target not in _EVOLVE_TARGETS
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: {kind.value} requires "
            f"a follower target, got {target.value!r}"
        )
    if kind in {EffectKind.REDUCE_COUNTDOWN, EffectKind.INCREASE_COUNTDOWN}:
        if target not in _COUNTDOWN_CHANGE_TARGETS:
            raise ValueError(
                f"{source_file}/target card {card_id}: {kind.value} requires "
                f"an amulet target, got {target.value!r}"
            )
        if raw_amount is None or (
            amount_expr is None
            and (
                isinstance(raw_amount, bool)
                or not isinstance(raw_amount, int)
                or raw_amount <= 0
            )
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: {kind.value} "
                "requires a positive integer or dynamic expression amount, "
                f"got {raw_amount!r}"
            )
    if kind is EffectKind.DISTRIBUTE_DAMAGE:
        if raw_amount is None or (
            amount_expr is None
            and (
                isinstance(raw_amount, bool)
                or not isinstance(raw_amount, int)
                or raw_amount < 0
            )
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: distribute_damage "
                "requires a non-negative integer or dynamic expression"
            )
    return SummonFields(
        bind_successful_targets=bind_successful_targets,
        condition_target_key=condition_target_key,
        emblem_id=emblem_id,
        emblem_remove_mode=emblem_remove_mode,
        empty_deck_outcome=empty_deck_outcome,
        operation_card_ids=operation_card_ids,
        requires_full_target_count=requires_full_target_count,
        requires_target=requires_target,
        shuffle=shuffle,
        target_key=target_key,
    )
