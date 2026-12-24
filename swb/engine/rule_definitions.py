from __future__ import annotations

from swb.engine.abilities import RUNTIME_UNIT_KEYWORDS, normalize_keyword_name
from swb.engine.effects import (
    Condition,
    ConditionType,
    DeckFilter,
    EffectKind,
    EffectOperation,
    ExprType,
    ValueExpression,
)
from swb.engine.emblem import EmblemDefinition
from swb.engine.faith import FaithDefinition, FaithTrigger, FaithTriggerRule
from swb.engine.play_modes import PlayModeDefinition
from swb.engine.rule_conditions import _parse_condition
from swb.engine.rule_effects import _parse_operation
from swb.engine.rule_filters import _VALID_CARD_TYPES
from swb.engine.rule_listeners import _parse_event_card_filter
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import (
    _check_source_conditions,
    _check_target_conditions,
    _iter_nested_operations,
    _validate_target_keys,
)
from swb.engine.rule_types import (
    ActivationDefinition,
    CardPassive,
    CardRule,
    FusionDefinition,
    FusionTransformResult,
    InvocationDefinition,
    Trigger,
)
from swb.engine.union_burst import UnionBurstDefinition, UnionBurstKind


def _condition_reads_spellboost(condition: Condition) -> bool:
    return condition.type is ConditionType.SOURCE_SPELLBOOST_COUNT_AT_LEAST or any(
        map(_condition_reads_spellboost, condition.conditions)
    )


def _expr_reads_spellboost(expr: ValueExpression | None) -> bool:
    return expr is not None and (
        expr.type is ExprType.SOURCE_SPELLBOOST_COUNT
        or any(map(_expr_reads_spellboost, expr.values))
    )


def _reads_spellboost(operations: tuple[EffectOperation, ...]) -> bool:
    return any(
        any(map(_condition_reads_spellboost, op.conditions))
        or any(map(_expr_reads_spellboost, (
            op.amount_expr, op.secondary_expr, op.deck_filter_cost_expr, op.target_count_expr,
        )))
        for op in _iter_nested_operations(operations)
    )


def _validate_emblem_references(
    rules: list[CardRule],
    play_modes: dict[int, tuple[PlayModeDefinition, ...]],
    emblem_defs: dict[str, EmblemDefinition],
) -> None:
    references: list[tuple[int, str]] = []

    def collect(card_id: int, operations: tuple[EffectOperation, ...]) -> None:
        for operation in _iter_nested_operations(operations):
            if operation.kind in {
                EffectKind.GAIN_EMBLEM,
                EffectKind.ADD_EMBLEM,
                EffectKind.REMOVE_EMBLEM,
            } or (
                operation.kind in {
                    EffectKind.REDUCE_COUNTDOWN,
                    EffectKind.INCREASE_COUNTDOWN,
                }
                and operation.emblem_id is not None
            ):
                references.append((card_id, operation.emblem_id or ""))

    for rule in rules:
        collect(rule.card_id, rule.operations)
    for card_id, modes in play_modes.items():
        for mode in modes:
            collect(card_id, mode.operations)
    for definition in emblem_defs.values():
        collect(definition.source_card_id, definition.on_gain)
        for trigger in definition.triggers:
            collect(definition.source_card_id, trigger.operations)
        collect(definition.source_card_id, definition.on_expire)
        collect(definition.source_card_id, definition.last_words)

    for card_id, emblem_id in references:
        if emblem_id not in emblem_defs:
            raise ValueError(
                f"card {card_id}: unknown emblem_id {emblem_id!r}"
            )


def _validate_passives(passives: list[tuple[CardPassive, str]]) -> None:
    seen: dict[tuple[int, str, str | None], str] = {}
    for passive, source_path in passives:
        p = passive
        key = (
            p.card_id,
            p.kind,
            p.keyword if p.kind == "non_intrinsic_keyword" else None,
        )
        if key in seen:
            raise ValueError(
                f"{source_path}: duplicate passive {p.kind!r} for card "
                f"{p.card_id}; first defined at {seen[key]}"
            )
        seen[key] = source_path


def _parse_fusion_definition(raw: dict, source_path: str) -> FusionDefinition:
    if not isinstance(raw, dict):
        raise ValueError(f"{source_path}: fusion definition must be an object")
    unknown = set(raw) - {
        "card_id", "material_filter", "min_materials", "max_materials",
        "transform_results",
    }
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")
    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")

    raw_filter = raw.get("material_filter")
    if not isinstance(raw_filter, dict):
        raise ValueError(f"{source_path}/material_filter: must be an object")
    filter_unknown = set(raw_filter) - {
        "card_type", "class_id", "class_name", "cost_min", "cost_max",
        "card_id", "card_ids", "card_name", "tribe_id", "tribe_name",
    }
    if filter_unknown:
        raise ValueError(
            f"{source_path}/material_filter: unknown fields "
            f"{sorted(filter_unknown)}"
        )
    card_type = raw_filter.get("card_type")
    if card_type is not None and card_type not in _VALID_CARD_TYPES:
        raise ValueError(
            f"{source_path}/material_filter/card_type: must be one of "
            f"{sorted(_VALID_CARD_TYPES)}"
        )
    class_id = raw_filter.get("class_id")
    if class_id is not None:
        class_id = _parse_non_negative_int(
            class_id, f"{source_path}/material_filter/class_id", card_id
        )
    class_name = raw_filter.get("class_name")
    if class_name is not None and (not isinstance(class_name, str) or not class_name):
        raise ValueError(
            f"{source_path}/material_filter/class_name: must be a non-empty string"
        )
    cost_min = raw_filter.get("cost_min")
    if cost_min is not None:
        cost_min = _parse_non_negative_int(
            cost_min, f"{source_path}/material_filter/cost_min", card_id
        )
    cost_max = raw_filter.get("cost_max")
    if cost_max is not None:
        cost_max = _parse_non_negative_int(
            cost_max, f"{source_path}/material_filter/cost_max", card_id
        )
    if cost_min is not None and cost_max is not None and cost_min > cost_max:
        raise ValueError(
            f"{source_path}/material_filter: cost_min must not exceed cost_max"
        )
    filter_card_id = raw_filter.get("card_id")
    if filter_card_id is not None:
        filter_card_id = _parse_non_negative_int(
            filter_card_id, f"{source_path}/material_filter/card_id", card_id
        )
    raw_filter_card_ids = raw_filter.get("card_ids")
    filter_card_ids: tuple[int, ...] = ()
    if raw_filter_card_ids is not None:
        if not isinstance(raw_filter_card_ids, list) or not raw_filter_card_ids:
            raise ValueError(
                f"{source_path}/material_filter/card_ids: must be a non-empty list"
            )
        parsed_filter_card_ids = []
        for index, value in enumerate(raw_filter_card_ids):
            parsed = _parse_non_negative_int(
                value,
                f"{source_path}/material_filter/card_ids[{index}]",
                card_id,
            )
            if parsed <= 0:
                raise ValueError(
                    f"{source_path}/material_filter/card_ids[{index}]: "
                    "must be a positive integer"
                )
            parsed_filter_card_ids.append(parsed)
        if len(parsed_filter_card_ids) != len(set(parsed_filter_card_ids)):
            raise ValueError(
                f"{source_path}/material_filter/card_ids: must not contain duplicates"
            )
        filter_card_ids = tuple(parsed_filter_card_ids)
    if filter_card_id is not None and filter_card_ids:
        raise ValueError(
            f"{source_path}/material_filter: card_id and card_ids are mutually exclusive"
        )
    card_name = raw_filter.get("card_name")
    if card_name is not None and (not isinstance(card_name, str) or not card_name):
        raise ValueError(
            f"{source_path}/material_filter/card_name: must be a non-empty string"
        )
    tribe_id = raw_filter.get("tribe_id")
    if tribe_id is not None:
        tribe_id = _parse_non_negative_int(
            tribe_id, f"{source_path}/material_filter/tribe_id", card_id
        )
    tribe_name = raw_filter.get("tribe_name")
    if tribe_name is not None and (
        not isinstance(tribe_name, str) or not tribe_name
    ):
        raise ValueError(
            f"{source_path}/material_filter/tribe_name: must be a non-empty string"
        )

    min_materials = raw.get("min_materials", 1)
    min_materials = _parse_non_negative_int(
        min_materials, f"{source_path}/min_materials", card_id
    )
    if min_materials < 1:
        raise ValueError(f"{source_path}/min_materials: must be positive")
    max_materials = raw.get("max_materials")
    if max_materials is not None:
        max_materials = _parse_non_negative_int(
            max_materials, f"{source_path}/max_materials", card_id
        )
        if max_materials < min_materials:
            raise ValueError(
                f"{source_path}/max_materials: must be at least min_materials"
            )

    raw_results = raw.get("transform_results", [])
    if not isinstance(raw_results, list):
        raise ValueError(f"{source_path}/transform_results: must be a list")
    transform_results: list[FusionTransformResult] = []
    for index, raw_result in enumerate(raw_results):
        result_path = f"{source_path}/transform_results[{index}]"
        if not isinstance(raw_result, dict):
            raise ValueError(f"{result_path}: must be an object")
        result_unknown = set(raw_result) - {
            "card_id",
            "min_total_materials",
            "max_total_materials",
            "min_total_material_cost",
            "max_total_material_cost",
            "min_distinct_material_cards",
            "material_filter",
            "material_match",
            "preserve_fused_materials",
        }
        if result_unknown:
            raise ValueError(
                f"{result_path}: unknown fields {sorted(result_unknown)}"
            )
        result_card_id = raw_result.get("card_id")
        if (
            isinstance(result_card_id, bool)
            or not isinstance(result_card_id, int)
            or result_card_id <= 0
        ):
            raise ValueError(f"{result_path}/card_id: must be a positive integer")

        limits: dict[str, int | None] = {}
        for field_name in (
            "min_total_materials",
            "max_total_materials",
            "min_total_material_cost",
            "max_total_material_cost",
            "min_distinct_material_cards",
        ):
            value = raw_result.get(field_name)
            limits[field_name] = (
                None
                if value is None
                else _parse_non_negative_int(
                    value, f"{result_path}/{field_name}", card_id
                )
            )
        if (
            limits["min_total_materials"] is not None
            and limits["max_total_materials"] is not None
            and limits["min_total_materials"] > limits["max_total_materials"]
        ):
            raise ValueError(
                f"{result_path}: min_total_materials must not exceed maximum"
            )
        if (
            limits["min_total_material_cost"] is not None
            and limits["max_total_material_cost"] is not None
            and limits["min_total_material_cost"] > limits["max_total_material_cost"]
        ):
            raise ValueError(
                f"{result_path}: min_total_material_cost must not exceed maximum"
            )

        result_filter = None
        raw_result_filter = raw_result.get("material_filter")
        if raw_result_filter is not None:
            if not isinstance(raw_result_filter, dict):
                raise ValueError(f"{result_path}/material_filter: must be an object")
            parsed_result_filter = dict(raw_result_filter)
            filter_unknown = set(raw_result_filter) - {
                "card_type", "class_id", "class_name", "cost_min", "cost_max",
                "card_id", "card_ids", "card_name", "tribe_id", "tribe_name",
            }
            if filter_unknown:
                raise ValueError(
                    f"{result_path}/material_filter: unknown fields "
                    f"{sorted(filter_unknown)}"
                )
            result_card_type = raw_result_filter.get("card_type")
            if (
                result_card_type is not None
                and result_card_type not in _VALID_CARD_TYPES
            ):
                raise ValueError(
                    f"{result_path}/material_filter/card_type: must be one of "
                    f"{sorted(_VALID_CARD_TYPES)}"
                )
            for integer_field in (
                "class_id", "cost_min", "cost_max", "card_id", "tribe_id"
            ):
                value = parsed_result_filter.get(integer_field)
                if value is not None:
                    parsed_result_filter[integer_field] = _parse_non_negative_int(
                        value,
                        f"{result_path}/material_filter/{integer_field}",
                        card_id,
                    )
            for text_field in ("class_name", "card_name", "tribe_name"):
                value = parsed_result_filter.get(text_field)
                if value is not None and (
                    not isinstance(value, str) or not value
                ):
                    raise ValueError(
                        f"{result_path}/material_filter/{text_field}: "
                        "must be a non-empty string"
                    )
            raw_result_card_ids = parsed_result_filter.get("card_ids")
            result_card_ids: tuple[int, ...] = ()
            if raw_result_card_ids is not None:
                if not isinstance(raw_result_card_ids, list) or not raw_result_card_ids:
                    raise ValueError(
                        f"{result_path}/material_filter/card_ids: "
                        "must be a non-empty list"
                    )
                parsed_result_card_ids = []
                for card_id_index, value in enumerate(raw_result_card_ids):
                    parsed = _parse_non_negative_int(
                        value,
                        f"{result_path}/material_filter/card_ids[{card_id_index}]",
                        card_id,
                    )
                    if parsed <= 0:
                        raise ValueError(
                            f"{result_path}/material_filter/card_ids[{card_id_index}]: "
                            "must be a positive integer"
                        )
                    parsed_result_card_ids.append(parsed)
                if len(parsed_result_card_ids) != len(set(parsed_result_card_ids)):
                    raise ValueError(
                        f"{result_path}/material_filter/card_ids: "
                        "must not contain duplicates"
                    )
                result_card_ids = tuple(parsed_result_card_ids)
            if parsed_result_filter.get("card_id") is not None and result_card_ids:
                raise ValueError(
                    f"{result_path}/material_filter: card_id and card_ids are "
                    "mutually exclusive"
                )
            if (
                parsed_result_filter.get("cost_min") is not None
                and parsed_result_filter.get("cost_max") is not None
                and parsed_result_filter["cost_min"] > parsed_result_filter["cost_max"]
            ):
                raise ValueError(
                    f"{result_path}/material_filter: cost_min must not exceed cost_max"
                )
            result_filter = DeckFilter(
                card_type=result_card_type,
                class_id=parsed_result_filter.get("class_id"),
                class_name=parsed_result_filter.get("class_name"),
                cost_min=parsed_result_filter.get("cost_min"),
                cost_max=parsed_result_filter.get("cost_max"),
                card_id=parsed_result_filter.get("card_id"),
                card_ids=result_card_ids,
                card_name=parsed_result_filter.get("card_name"),
                tribe_id=parsed_result_filter.get("tribe_id"),
                tribe_name=parsed_result_filter.get("tribe_name"),
            )
        material_match = raw_result.get("material_match", "all")
        if material_match not in {"all", "any"}:
            raise ValueError(f"{result_path}/material_match: must be 'all' or 'any'")
        preserve_fused_materials = raw_result.get(
            "preserve_fused_materials", True
        )
        if not isinstance(preserve_fused_materials, bool):
            raise ValueError(
                f"{result_path}/preserve_fused_materials: must be boolean"
            )
        transform_results.append(FusionTransformResult(
            card_id=result_card_id,
            min_total_materials=limits["min_total_materials"],
            max_total_materials=limits["max_total_materials"],
            min_total_material_cost=limits["min_total_material_cost"],
            max_total_material_cost=limits["max_total_material_cost"],
            min_distinct_material_cards=limits["min_distinct_material_cards"],
            material_filter=result_filter,
            material_match=material_match,
            preserve_fused_materials=preserve_fused_materials,
        ))

    return FusionDefinition(
        card_id=card_id,
        material_filter=DeckFilter(
            card_type=card_type,
            class_id=class_id,
            class_name=class_name,
            cost_min=cost_min,
            cost_max=cost_max,
            card_id=filter_card_id,
            card_ids=filter_card_ids,
            card_name=card_name,
            tribe_id=tribe_id,
            tribe_name=tribe_name,
        ),
        min_materials=min_materials,
        max_materials=max_materials,
        transform_results=tuple(transform_results),
    )


def _parse_invocation_definition(
    raw: dict,
    source_path: str,
) -> InvocationDefinition:
    if not isinstance(raw, dict):
        raise ValueError(f"{source_path}: invocation definition must be an object")
    unknown = set(raw) - {"card_id", "trigger", "conditions"}
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")

    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")

    trigger_raw = raw.get("trigger", Trigger.TURN_START.value)
    try:
        trigger = Trigger(trigger_raw)
    except (TypeError, ValueError) as exc:
        raise ValueError(
            f"{source_path}/trigger: invalid trigger {trigger_raw!r}"
        ) from exc
    if trigger not in {Trigger.TURN_START, Trigger.TURN_END}:
        raise ValueError(
            f"{source_path}/trigger: invocation requires turn_start or turn_end"
        )

    raw_conditions = raw.get("conditions", [])
    if not isinstance(raw_conditions, list):
        raise ValueError(f"{source_path}/conditions: must be a list")
    conditions = tuple(
        _parse_condition(
            condition,
            f"{source_path}/conditions[{index}]",
            card_id,
        )
        for index, condition in enumerate(raw_conditions)
    )
    invalid = _check_target_conditions(conditions, source_path)
    invalid.update(_check_source_conditions(conditions))
    if invalid:
        raise ValueError(
            f"{source_path}/conditions: deck invocation conditions cannot "
            f"depend on a source or selected target: {sorted(invalid)}"
        )
    return InvocationDefinition(
        card_id=card_id,
        trigger=trigger,
        conditions=conditions,
    )


def _parse_activation_definition(
    raw: dict,
    source_path: str,
) -> ActivationDefinition:
    if not isinstance(raw, dict):
        raise ValueError(f"{source_path}: activation definition must be an object")
    unknown = set(raw) - {"card_id", "cost"}
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")

    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")
    cost = _parse_non_negative_int(
        raw.get("cost", 0),
        f"{source_path}/cost",
        card_id,
    )
    return ActivationDefinition(card_id=card_id, cost=cost)


def _parse_faith_definition(
    raw: dict,
    source_path: str,
) -> FaithDefinition:
    if not isinstance(raw, dict):
        raise ValueError(f"{source_path}: faith definition must be an object")
    unknown = set(raw) - {
        "id",
        "source_card_id",
        "initial_value",
        "triggers",
        "coverage",
        "implemented_text",
        "unsupported_text",
        "notes",
    }
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")

    faith_id = raw.get("id")
    if not isinstance(faith_id, str) or not faith_id:
        raise ValueError(f"{source_path}/id: must be a non-empty string")
    source_card_id = raw.get("source_card_id")
    if (
        isinstance(source_card_id, bool)
        or not isinstance(source_card_id, int)
        or source_card_id <= 0
    ):
        raise ValueError(
            f"{source_path}/source_card_id: must be a positive integer"
        )
    initial_value = _parse_non_negative_int(
        raw.get("initial_value", 0),
        f"{source_path}/initial_value",
        source_card_id,
    )

    raw_triggers = raw.get("triggers")
    if not isinstance(raw_triggers, list) or not raw_triggers:
        raise ValueError(f"{source_path}/triggers: must be a non-empty list")
    triggers: list[FaithTriggerRule] = []
    seen_triggers: set[FaithTrigger] = set()
    for index, raw_trigger in enumerate(raw_triggers):
        trigger_path = f"{source_path}/triggers[{index}]"
        if not isinstance(raw_trigger, dict):
            raise ValueError(f"{trigger_path}: must be an object")
        trigger_unknown = set(raw_trigger) - {
            "trigger",
            "amount",
            "event_filter",
        }
        if trigger_unknown:
            raise ValueError(
                f"{trigger_path}: unknown fields {sorted(trigger_unknown)}"
            )
        try:
            trigger = FaithTrigger(raw_trigger.get("trigger"))
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{trigger_path}/trigger: invalid faith trigger "
                f"{raw_trigger.get('trigger')!r}"
            ) from exc
        if trigger in seen_triggers:
            raise ValueError(
                f"{trigger_path}/trigger: duplicate trigger {trigger.value!r}"
            )
        seen_triggers.add(trigger)
        amount = _parse_non_negative_int(
            raw_trigger.get("amount", 1),
            f"{trigger_path}/amount",
            source_card_id,
        )
        if amount <= 0:
            raise ValueError(f"{trigger_path}/amount: must be positive")
        event_filter = _parse_event_card_filter(
            raw_trigger.get("event_filter"),
            trigger_path,
            source_card_id,
        )
        if event_filter is not None and trigger is not FaithTrigger.FOLLOWER_SUMMONED:
            raise ValueError(
                f"{trigger_path}/event_filter: is currently only valid for "
                "follower_summoned Faith triggers"
            )
        if event_filter is not None and (
            event_filter.enhanced is not None
            or event_filter.cost_changed is not None
        ):
            raise ValueError(
                f"{trigger_path}/event_filter: enhanced and cost_changed are "
                "only valid for card_played"
            )
        triggers.append(FaithTriggerRule(
            trigger=trigger,
            amount=amount,
            event_filter=event_filter,
        ))

    return FaithDefinition(
        faith_id=faith_id,
        source_card_id=source_card_id,
        initial_value=initial_value,
        triggers=tuple(triggers),
    )


def _parse_union_burst_definition(
    raw: dict,
    source_path: str,
) -> UnionBurstDefinition:
    if not isinstance(raw, dict):
        raise ValueError(
            f"{source_path}: union burst definition must be an object"
        )
    unknown = set(raw) - {
        "card_id",
        "kind",
        "operations",
        "replace_base_operations",
        "replace_lower_bursts",
        "coverage",
        "implemented_text",
        "unsupported_text",
        "notes",
    }
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")
    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")
    try:
        kind = UnionBurstKind(raw.get("kind"))
    except (TypeError, ValueError) as exc:
        raise ValueError(
            f"{source_path}/kind: invalid union burst kind {raw.get('kind')!r}"
        ) from exc
    raw_operations = raw.get("operations")
    if not isinstance(raw_operations, list) or not raw_operations:
        raise ValueError(f"{source_path}/operations: must be a non-empty list")
    operations = tuple(
        _parse_operation(
            operation,
            f"{source_path}/operations[{index}]",
            card_id,
        )
        for index, operation in enumerate(raw_operations)
    )
    _validate_target_keys(operations, source_path)
    replace_base_operations = raw.get("replace_base_operations", False)
    if not isinstance(replace_base_operations, bool):
        raise ValueError(
            f"{source_path}/replace_base_operations: must be a boolean"
        )
    replace_lower_bursts = raw.get("replace_lower_bursts", False)
    if not isinstance(replace_lower_bursts, bool):
        raise ValueError(
            f"{source_path}/replace_lower_bursts: must be a boolean"
        )
    return UnionBurstDefinition(
        card_id=card_id,
        kind=kind,
        operations=operations,
        replace_base_operations=replace_base_operations,
        replace_lower_bursts=replace_lower_bursts,
    )


def _parse_passive(raw: dict, source_file: str) -> CardPassive:
    if not isinstance(raw, dict):
        raise ValueError(f"{source_file}: passive must be an object")
    card_id = raw.get("card_id")
    if card_id is None:
        raise ValueError(f"{source_file}: passive requires card_id")
    if not isinstance(card_id, int) or isinstance(card_id, bool) or card_id <= 0:
        raise ValueError(
            f"{source_file}/card_id: must be a positive integer, got {card_id!r}"
        )
    kind = raw.get("kind")
    if kind not in (
        "spellboost_cost_reduction",
        "cannot_be_played",
        "banish_on_leave",
        "cannot_be_destroyed_by_effects",
        "non_intrinsic_keyword",
        "attacks_per_turn",
        "forces_enemy_ability_target",
        "ignores_ward",
        "incoming_damage_replacement",
    ):
        raise ValueError(f"{source_file} card {card_id}: unknown passive kind {kind!r}")
    keyword = raw.get("keyword")
    threshold = raw.get("threshold")
    if kind != "incoming_damage_replacement" and threshold is not None:
        raise ValueError(
            f"{source_file} card {card_id}/threshold: only valid for "
            "'incoming_damage_replacement'"
        )
    if kind == "non_intrinsic_keyword":
        if not isinstance(keyword, str) or not keyword:
            raise ValueError(
                f"{source_file} card {card_id}/keyword: required for {kind!r}"
            )
        try:
            keyword = normalize_keyword_name(keyword, strict=True)
        except ValueError as exc:
            raise ValueError(
                f"{source_file} card {card_id}/keyword: {exc}"
            ) from exc
        if keyword not in RUNTIME_UNIT_KEYWORDS:
            raise ValueError(
                f"{source_file} card {card_id}/keyword: {keyword!r} is not a "
                "runtime follower keyword"
            )
        amount = raw.get("amount", 0)
        if isinstance(amount, bool) or not isinstance(amount, int) or amount != 0:
            raise ValueError(
                f"{source_file} card {card_id}/amount: must be 0 or omitted "
                f"for {kind!r}"
            )
        return CardPassive(
            card_id=int(card_id),
            kind=kind,
            amount=0,
            keyword=keyword,
        )
    if keyword is not None:
        raise ValueError(
            f"{source_file} card {card_id}/keyword: only valid for "
            "'non_intrinsic_keyword'"
        )
    if kind == "incoming_damage_replacement":
        amount = raw.get("amount")
        if (
            isinstance(threshold, bool)
            or not isinstance(threshold, int)
            or threshold <= 0
        ):
            raise ValueError(
                f"{source_file} card {card_id}/threshold: "
                "incoming_damage_replacement requires a positive integer"
            )
        if (
            isinstance(amount, bool)
            or not isinstance(amount, int)
            or amount < 0
        ):
            raise ValueError(
                f"{source_file} card {card_id}/amount: "
                "incoming_damage_replacement requires a non-negative integer"
            )
        if amount >= threshold:
            raise ValueError(
                f"{source_file} card {card_id}: incoming damage replacement "
                "amount must be lower than its threshold"
            )
        return CardPassive(
            card_id=int(card_id),
            kind=kind,
            amount=amount,
            threshold=threshold,
        )
    if kind in {
        "cannot_be_played",
        "banish_on_leave",
        "cannot_be_destroyed_by_effects",
        "forces_enemy_ability_target",
        "ignores_ward",
    }:
        amount = raw.get("amount")
        if amount is None:
            return CardPassive(card_id=int(card_id), kind=kind, amount=0)
        if isinstance(amount, bool) or not isinstance(amount, int):
            raise ValueError(
                f"{source_file} card {card_id}/amount: must be 0 or omitted for {kind!r}"
            )
        if amount != 0:
            raise ValueError(
                f"{source_file} card {card_id}/amount: must be 0 or omitted for {kind!r}"
            )
        return CardPassive(card_id=int(card_id), kind=kind, amount=0)
    amount = raw.get("amount")
    if amount is None:
        raise ValueError(f"{source_file} card {card_id}/amount: required for {kind!r}")
    if isinstance(amount, bool):
        raise ValueError(
            f"{source_file} card {card_id}/amount: must be an integer, got bool"
        )
    if not isinstance(amount, int):
        raise ValueError(
            f"{source_file} card {card_id}/amount: must be an integer, got {type(amount).__name__}"
        )
    if amount < 0:
        raise ValueError(
            f"{source_file} card {card_id}/amount: must be non-negative, got {amount}"
        )
    if kind == "attacks_per_turn" and amount < 1:
        raise ValueError(
            f"{source_file} card {card_id}/amount: attacks_per_turn must be positive"
        )
    return CardPassive(card_id=int(card_id), kind=kind, amount=amount)


def _parse_intrinsic_keyword_definition(
    raw: dict,
    source_path: str,
) -> tuple[int, tuple[str, ...]]:
    if not isinstance(raw, dict):
        raise ValueError(
            f"{source_path}: intrinsic keyword definition must be an object"
        )
    unknown = set(raw) - {"card_id", "keywords", "notes"}
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")
    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")
    raw_keywords = raw.get("keywords")
    if not isinstance(raw_keywords, list) or not raw_keywords:
        raise ValueError(f"{source_path}/keywords: must be a non-empty list")
    keywords: list[str] = []
    for index, keyword in enumerate(raw_keywords):
        if not isinstance(keyword, str) or not keyword:
            raise ValueError(
                f"{source_path}/keywords[{index}]: must be a non-empty string"
            )
        try:
            canonical = normalize_keyword_name(keyword, strict=True)
        except ValueError as exc:
            raise ValueError(
                f"{source_path}/keywords[{index}]: {exc}"
            ) from exc
        if canonical not in RUNTIME_UNIT_KEYWORDS:
            raise ValueError(
                f"{source_path}/keywords[{index}]: {canonical!r} is not a "
                "runtime follower keyword"
            )
        if canonical in keywords:
            raise ValueError(
                f"{source_path}/keywords[{index}]: duplicate keyword "
                f"{canonical!r}"
            )
        keywords.append(canonical)
    notes = raw.get("notes")
    if notes is not None and (not isinstance(notes, str) or not notes):
        raise ValueError(f"{source_path}/notes: must be a non-empty string")
    return card_id, tuple(keywords)


def _parse_vanilla_card_definition(
    raw: dict,
    source_path: str,
) -> int:
    if not isinstance(raw, dict):
        raise ValueError(
            f"{source_path}: vanilla card definition must be an object"
        )
    unknown = set(raw) - {"card_id", "notes"}
    if unknown:
        raise ValueError(f"{source_path}: unknown fields {sorted(unknown)}")
    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")
    notes = raw.get("notes")
    if not isinstance(notes, str) or not notes.strip():
        raise ValueError(f"{source_path}/notes: must be a non-empty string")
    return card_id
