from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import (
    CandidateExtreme,
    Condition,
    EffectKind,
    ExprType,
    TargetKind,
    ValueExpression,
)
from swb.engine.rule_conditions import _parse_condition
from swb.engine.rule_expressions import _expression_contains_type, _parse_expression
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import (
    _BOARD_EXTREME_TARGETS,
    _EVENT_SOURCE_TARGET_EFFECTS,
    _MULTI_TARGET_TARGETS,
    _SOURCE_EXCLUDABLE_TARGETS,
    _check_target_conditions,
    _expression_binding_keys,
    _expression_depends_on_target,
    _reject_unsupported_preselected_target_fields,
)


@dataclass(frozen=True, slots=True)
class TargetFields:
    allow_duplicate_targets: bool
    amount_expr: ValueExpression | None
    candidate_extreme: CandidateExtreme | None
    conditions: tuple[Condition, ...]
    error_prefix: str
    exclude_attack_target: bool
    exclude_source: bool
    include_leader: bool
    kind: EffectKind
    raw_amount: int | None
    raw_secondary: int | None
    secondary_expr: ValueExpression | None
    target: TargetKind
    target_count: int
    target_count_expr: ValueExpression | None


def parse_target(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    _depth: int,
    _allow_event_source: bool,
    _allow_distributed_value: bool,
) -> TargetFields:
    if _depth > 16:
        raise ValueError(f"{source_file} card {card_id}: nested effect depth exceeds maximum of 16")
    error_prefix = f"{source_file} card {card_id}"
    if not isinstance(raw, dict):
        raise ValueError(
            f"{error_prefix}: operation must be an object, "
            f"got {type(raw).__name__}"
        )
    _reject_unsupported_preselected_target_fields(raw, source_file, card_id)
    try:
        kind = EffectKind(raw["kind"])
        raw_target = raw.get("target", "own_leader" if kind in (
            EffectKind.CONSUME_EVIDENCE,
        EffectKind.ADD_EARTH_SIGILS,
            EffectKind.EARTH_RITE,
            EffectKind.CONSUME_FAITH,
            EffectKind.GRANT_FAITH_ABILITY,
            EffectKind.GRANT_FAITH_MODE_SELECTION_BONUS,
            EffectKind.BUFF_DECK_CARDS,
            EffectKind.NECROMANCY,
            EffectKind.REANIMATE,
            EffectKind.CONDITIONAL,
            EffectKind.CHOOSE_ONE,
            EffectKind.OPTIONAL,
            EffectKind.REPEAT,
            EffectKind.RANDOM_CHOICE,
            EffectKind.RANDOM_DISTRIBUTE,
        ) else None)
        if raw_target is None:
            raise KeyError("target")
        target = TargetKind(raw_target)
    except (KeyError, ValueError) as e:
        raise ValueError(f"{error_prefix}: invalid kind/target: {e}") from e
    if "history_key" in raw and kind is not EffectKind.RANDOM_CHOICE:
        raise ValueError(
            f"{source_file}/history_key card {card_id}: is only valid for "
            "random_choice"
        )
    if target is TargetKind.EVENT_SOURCE:
        if not _allow_event_source:
            raise ValueError(
                f"{source_file}/target card {card_id}: event_source is only "
                "valid inside a card listener"
            )
        if kind not in _EVENT_SOURCE_TARGET_EFFECTS:
            raise ValueError(
                f"{source_file}/target card {card_id}: {kind.value!r} cannot "
                "target event_source"
            )
    if target is TargetKind.ATTACK_TARGET and kind not in _EVENT_SOURCE_TARGET_EFFECTS:
        raise ValueError(
            f"{source_file}/target card {card_id}: {kind.value!r} cannot "
            "target attack_target"
        )
    if (
        target is TargetKind.EMBLEM_SELF
        and kind not in {
            EffectKind.REDUCE_COUNTDOWN,
            EffectKind.INCREASE_COUNTDOWN,
        }
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: emblem_self is only valid "
            "for countdown changes"
        )
    if (
        target is TargetKind.ALL_OWN_EMBLEMS
        and kind not in {
            EffectKind.REDUCE_COUNTDOWN,
            EffectKind.INCREASE_COUNTDOWN,
        }
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: all_own_emblems is only "
            "valid for countdown changes"
        )
    if (
        target is TargetKind.ALL_OWN_EMBLEMS
        and kind is EffectKind.REDUCE_COUNTDOWN
        and not isinstance(raw.get("emblem_id"), str)
    ):
        raise ValueError(
            f"{source_file}/emblem_id card {card_id}: reducing "
            "all_own_emblems requires a specific emblem_id"
        )
    if (
        target in {
            TargetKind.RANDOM_ENEMY_UNIT_OR_LEADER,
            TargetKind.RANDOM_ANY_UNIT_OR_LEADER,
        }
        and kind is not EffectKind.DAMAGE_UNIT
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: "
            f"{target.value} currently requires damage_unit"
        )

    raw_candidate_extreme = raw.get("candidate_extreme")
    candidate_extreme = None
    if raw_candidate_extreme is not None:
        try:
            candidate_extreme = CandidateExtreme(raw_candidate_extreme)
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/candidate_extreme card {card_id}: invalid "
                f"candidate extreme {raw_candidate_extreme!r}"
            ) from exc
        if target not in _BOARD_EXTREME_TARGETS and target is not TargetKind.ALL_LEADERS:
            raise ValueError(
                f"{source_file}/candidate_extreme card {card_id}: requires "
                "a board candidate target or all_leaders"
            )
        if target is TargetKind.ALL_LEADERS and candidate_extreme not in {
            CandidateExtreme.HIGHEST_HEALTH,
            CandidateExtreme.LOWEST_HEALTH,
        }:
            raise ValueError(
                f"{source_file}/candidate_extreme card {card_id}: leader "
                "candidates only support health extremes"
            )
    if target is TargetKind.ALL_LEADERS and kind not in {
        EffectKind.DAMAGE_LEADER,
        EffectKind.HEAL_LEADER,
        EffectKind.REMOVE_ALL_EMBLEMS,
    }:
        raise ValueError(
            f"{source_file}/target card {card_id}: all_leaders requires "
            "a leader-wide effect"
        )
    if (
        target is TargetKind.ALL_ENEMY_UNITS_AND_LEADER
        and kind is not EffectKind.DAMAGE_UNIT
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: "
            "all_enemy_units_and_leader requires damage_unit"
        )
    if kind is EffectKind.REDRAW_HAND:
        unknown_redraw_keys = set(raw) - {"kind", "target", "conditions"}
        if unknown_redraw_keys:
            raise ValueError(
                f"{error_prefix}: redraw_hand has unknown fields "
                f"{sorted(unknown_redraw_keys)}"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: redraw_hand requires "
                "own_leader"
            )
    if (
        kind is EffectKind.BANISH_DECK_FILTERED
        and target is not TargetKind.OWN_LEADER
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: banish_deck_filtered "
            "requires own_leader"
        )

    include_leader = raw.get("include_leader", False)
    if not isinstance(include_leader, bool):
        raise ValueError(
            f"{source_file}/include_leader card {card_id}: must be boolean"
        )
    if kind is EffectKind.DISTRIBUTE_DAMAGE:
        if target is not TargetKind.ALL_ENEMY_UNITS:
            raise ValueError(
                f"{source_file}/target card {card_id}: distribute_damage "
                "requires all_enemy_units"
            )
        if any(
            value is not None
            for value in (
                raw.get("candidate_extreme"),
                raw.get("target_count"),
                raw.get("target_count_expr"),
            )
        ) or raw.get("exclude_source", False) or raw.get("board_filter") is not None:
            raise ValueError(
                f"{source_file} card {card_id}: distribute_damage uses the "
                "complete ordered enemy-follower set"
            )
    elif "include_leader" in raw:
        raise ValueError(
            f"{source_file}/include_leader card {card_id}: is only valid for "
            "distribute_damage"
        )

    conditions = ()
    raw_conds = raw.get("conditions")
    if raw_conds is not None:
        if not isinstance(raw_conds, list):
            raise ValueError(
                f"{error_prefix}: 'conditions' must be a list, "
                f"got {type(raw_conds).__name__}"
            )
        conditions = tuple(
            _parse_condition(c, f"{source_file}/conditions[{i}]", card_id)
            for i, c in enumerate(raw_conds)
        )
    if target in {
        TargetKind.RANDOM_ENEMY_UNIT_OR_LEADER,
        TargetKind.RANDOM_ANY_UNIT_OR_LEADER,
    }:
        invalid_target_conditions = _check_target_conditions(
            conditions,
            f"{source_file} card {card_id}",
        )
        if invalid_target_conditions:
            raise ValueError(
                f"{error_prefix}/conditions: random unit-or-leader "
                "damage does not support target-dependent conditions: "
                f"{sorted(invalid_target_conditions)}"
            )
    if kind is EffectKind.DISTRIBUTE_DAMAGE:
        invalid_target_conditions = _check_target_conditions(
            conditions,
            f"{source_file} card {card_id}",
        )
        if invalid_target_conditions:
            raise ValueError(
                f"{error_prefix}/conditions: distribute_damage does not "
                "support per-target conditions: "
                f"{sorted(invalid_target_conditions)}"
            )

    amount_expr = None
    raw_amount = raw.get("amount")
    if kind is EffectKind.SET_STATS and raw_amount is None:
        raw_amount = raw.get("attack")
    if isinstance(raw_amount, dict):
        amount_expr = _parse_expression(raw_amount, f"{source_file}/amount", card_id)

    secondary_expr = None
    raw_secondary = raw.get("secondary_amount")
    if kind is EffectKind.SET_STATS and raw_secondary is None:
        raw_secondary = raw.get("health")
    if isinstance(raw_secondary, dict):
        secondary_expr = _parse_expression(raw_secondary, f"{source_file}/secondary_amount", card_id)
    if not _allow_distributed_value and any(
        _expression_contains_type(expression, ExprType.DISTRIBUTED_VALUE)
        for expression in (amount_expr, secondary_expr)
    ):
        raise ValueError(
            f"{error_prefix}: distributed_value expressions are only valid "
            "inside random_distribute buckets"
        )

    raw_target_count = raw.get("target_count")
    raw_target_count_expr = raw.get("target_count_expr")
    if raw_target_count is not None and raw_target_count_expr is not None:
        raise ValueError(
            f"{error_prefix}: target_count and target_count_expr are mutually exclusive"
        )
    if raw_target_count is None:
        target_count = 1
    else:
        target_count = _parse_non_negative_int(
            raw_target_count,
            f"{source_file}/target_count",
            card_id,
        )
        if target_count < 1:
            raise ValueError(
                f"{source_file}/target_count card {card_id}: must be positive"
            )
    target_count_expr = None
    if raw_target_count_expr is not None:
        if not isinstance(raw_target_count_expr, dict):
            raise ValueError(
                f"{source_file}/target_count_expr card {card_id}: must be an expression object"
            )
        target_count_expr = _parse_expression(
            raw_target_count_expr,
            f"{source_file}/target_count_expr",
            card_id,
        )
        if _expression_binding_keys(target_count_expr):
            raise ValueError(
                f"{source_file}/target_count_expr card {card_id}: "
                "bound-card expressions are not supported for target counts"
            )
        if _expression_depends_on_target(target_count_expr):
            raise ValueError(
                f"{source_file}/target_count_expr card {card_id}: "
                "cannot depend on a target selected by the same operation"
            )

    duplicate_fields = [
        field
        for field in ("allow_duplicate_targets", "allow_duplicates")
        if field in raw
    ]
    duplicate_values: list[bool] = []
    for field in duplicate_fields:
        value = raw[field]
        if not isinstance(value, bool):
            raise ValueError(
                f"{source_file}/{field} card {card_id}: must be boolean"
            )
        duplicate_values.append(value)
    if len(set(duplicate_values)) > 1:
        raise ValueError(
            f"{error_prefix}: allow_duplicate_targets and allow_duplicates conflict"
        )
    allow_duplicate_targets = duplicate_values[0] if duplicate_values else False
    exclude_source = raw.get("exclude_source", False)
    if not isinstance(exclude_source, bool):
        raise ValueError(
            f"{source_file}/exclude_source card {card_id}: must be boolean"
        )
    if exclude_source and target not in _SOURCE_EXCLUDABLE_TARGETS:
        raise ValueError(
            f"{source_file}/exclude_source card {card_id}: requires a "
            "selected, random, or all board-entity target"
        )
    exclude_attack_target = raw.get("exclude_attack_target", False)
    if not isinstance(exclude_attack_target, bool):
        raise ValueError(
            f"{source_file}/exclude_attack_target card {card_id}: must be boolean"
        )
    if (
        exclude_attack_target
        and target is not TargetKind.RANDOM_ENEMY_UNIT
    ):
        raise ValueError(
            f"{source_file}/exclude_attack_target card {card_id}: requires "
            "target 'random_enemy_unit'"
        )
    has_multi_target_fields = (
        raw_target_count is not None
        or raw_target_count_expr is not None
        or bool(duplicate_fields)
    )
    if has_multi_target_fields and target not in _MULTI_TARGET_TARGETS:
        raise ValueError(
            f"{error_prefix}: multi-target fields require a selected or "
            "random board target (selected own_hand is also supported), "
            f"got {target.value!r}"
        )

    if kind is EffectKind.SET_STATS:
        if raw_amount is None and raw_secondary is None:
            raise ValueError(
                f"{source_file} card {card_id}: "
                f"SET_STATS requires at least one of 'attack'/'amount' or 'health'/'secondary_amount'"
            )

    if kind is EffectKind.SUMMON_FROM_DECK:
        if (
            not isinstance(raw_amount, int)
            or isinstance(raw_amount, bool)
            or raw_amount < 1
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: summon_from_deck "
                "requires a positive integer amount"
            )
    return TargetFields(
        allow_duplicate_targets=allow_duplicate_targets,
        amount_expr=amount_expr,
        candidate_extreme=candidate_extreme,
        conditions=conditions,
        error_prefix=error_prefix,
        exclude_attack_target=exclude_attack_target,
        exclude_source=exclude_source,
        include_leader=include_leader,
        kind=kind,
        raw_amount=raw_amount,
        raw_secondary=raw_secondary,
        secondary_expr=secondary_expr,
        target=target,
        target_count=target_count,
        target_count_expr=target_count_expr,
    )
