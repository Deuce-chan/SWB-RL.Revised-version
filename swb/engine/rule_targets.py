from __future__ import annotations

from swb.engine.effects import (
    Condition,
    ConditionType,
    EffectKind,
    EffectOperation,
    ExprType,
    TargetKind,
    ValueExpression,
)


_GRAVEYARD_EFFECT_KINDS = frozenset({
    EffectKind.RETURN_FROM_GRAVEYARD_TO_HAND,
    EffectKind.SUMMON_FROM_GRAVEYARD,
    EffectKind.BANISH_FROM_GRAVEYARD,
})


_GRAVEYARD_TARGETS = frozenset({
    TargetKind.OWN_GRAVEYARD_CARD,
    TargetKind.RANDOM_OWN_GRAVEYARD_CARD,
    TargetKind.ALL_OWN_GRAVEYARD_CARDS,
})


_HAND_TARGETS = frozenset({
    TargetKind.OWN_HAND,
    TargetKind.RANDOM_OWN_HAND,
    TargetKind.RANDOM_ENEMY_HAND,
    TargetKind.ALL_OWN_HAND,
    TargetKind.ALL_ENEMY_HAND,
})


_ALL_TARGETS = frozenset({
    TargetKind.ALL_OWN_UNITS,
    TargetKind.ALL_ENEMY_UNITS,
    TargetKind.ALL_ENEMY_UNITS_AND_LEADER,
    TargetKind.ALL_UNITS,
    TargetKind.ALL_OWN_BOARD,
    TargetKind.ALL_ENEMY_BOARD,
    TargetKind.ALL_BOARD,
    TargetKind.ALL_OWN_AMULETS,
    TargetKind.ALL_ENEMY_AMULETS,
    TargetKind.ALL_OWN_EMBLEMS,
    TargetKind.ALL_OWN_HAND,
    TargetKind.ALL_ENEMY_HAND,
    TargetKind.ALL_OWN_GRAVEYARD_CARDS,
    TargetKind.ALL_LEADERS,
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


_BOARD_EXTREME_TARGETS = frozenset({
    TargetKind.OWN_UNIT,
    TargetKind.ENEMY_UNIT,
    TargetKind.ANY_UNIT,
    TargetKind.OWN_AMULET,
    TargetKind.ENEMY_AMULET,
    TargetKind.ANY_AMULET,
    TargetKind.OWN_BOARD,
    TargetKind.ENEMY_BOARD,
    TargetKind.ANY_BOARD,
    TargetKind.RANDOM_OWN_UNIT,
    TargetKind.RANDOM_ENEMY_UNIT,
    TargetKind.RANDOM_ANY_UNIT,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
    TargetKind.ALL_OWN_UNITS,
    TargetKind.ALL_ENEMY_UNITS,
    TargetKind.ALL_UNITS,
    TargetKind.ALL_OWN_BOARD,
    TargetKind.ALL_ENEMY_BOARD,
    TargetKind.ALL_BOARD,
    TargetKind.ALL_OWN_AMULETS,
    TargetKind.ALL_ENEMY_AMULETS,
})


_TARGET_DEPENDENT_CONDITIONS = frozenset({
    ConditionType.TARGET_ATTACK_AT_MOST,
    ConditionType.TARGET_ATTACK_AT_LEAST,
    ConditionType.TARGET_HEALTH_AT_MOST,
    ConditionType.TARGET_HEALTH_AT_LEAST,
    ConditionType.TARGET_HAS_KEYWORD,
})


_SOURCE_DEPENDENT_CONDITIONS = frozenset({
    ConditionType.SOURCE_EVOLVED,
    ConditionType.SOURCE_SUPER_EVOLVED,
    ConditionType.SOURCE_HEALTH_AT_MOST,
    ConditionType.SOURCE_HEALTH_AT_LEAST,
    ConditionType.SOURCE_HAS_KEYWORD,
    ConditionType.SOURCE_CARD_TYPE_IS,
    ConditionType.SOURCE_FUSION_COUNT_AT_LEAST,
    ConditionType.SOURCE_SPELLBOOST_COUNT_AT_LEAST,
})


_UNSUPPORTED_PRESELECTED_TARGET_FIELDS = frozenset({
    "targets",
    "target_ids",
    "duplicate_targets",
})


def _reject_unsupported_preselected_target_fields(
    raw: dict,
    source_file: str,
    card_id: int,
) -> None:
    fields = sorted(set(raw) & _UNSUPPORTED_PRESELECTED_TARGET_FIELDS)
    if fields:
        raise ValueError(
            f"{source_file} card {card_id}: preselected multi-target payloads "
            f"are unsupported; fields {fields} cannot replace command-level "
            f"target selection"
        )


def _expression_depends_on_target(expression: ValueExpression) -> bool:
    return (
        expression.type in {ExprType.TARGET_ATTACK, ExprType.TARGET_HEALTH}
        or any(_expression_depends_on_target(value) for value in expression.values)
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
            ExprType.BOUND_CARD_ATTACK,
            ExprType.BOUND_TARGET_HEALTH,
            ExprType.BOUND_TARGET_COUNT,
        }
        and expression.binding_key is not None
        else set()
    )
    for value in expression.values:
        keys.update(_expression_binding_keys(value))
    return keys


def _expression_binding_requires_single(
    expression: ValueExpression | None,
    binding_key: str,
) -> bool:
    if expression is None:
        return False
    if (
        expression.binding_key == binding_key
        and expression.type
        in {
            ExprType.BOUND_CARD_COST,
            ExprType.BOUND_CARD_ATTACK,
            ExprType.BOUND_TARGET_HEALTH,
        }
    ):
        return True
    return any(
        _expression_binding_requires_single(value, binding_key)
        for value in expression.values
    )


def _check_target_conditions(conditions: tuple[Condition, ...], source: str) -> set[str]:
    invalid: set[str] = set()
    for cond in conditions:
        if cond.type in _TARGET_DEPENDENT_CONDITIONS:
            invalid.add(cond.type.value)
        invalid.update(_check_target_conditions(cond.conditions, source))
    return invalid


def _check_source_conditions(conditions: tuple[Condition, ...]) -> set[str]:
    invalid: set[str] = set()
    for condition in conditions:
        if condition.type in _SOURCE_DEPENDENT_CONDITIONS:
            invalid.add(condition.type.value)
        invalid.update(_check_source_conditions(tuple(condition.conditions)))
    return invalid


def _iter_nested_operations(
    operations: tuple[EffectOperation, ...],
):
    for operation in operations:
        yield operation
        if operation.necromancy_operations:
            yield from _iter_nested_operations(operation.necromancy_operations)
        if operation.earth_rite_operations:
            yield from _iter_nested_operations(operation.earth_rite_operations)
        if operation.faith_operations:
            yield from _iter_nested_operations(operation.faith_operations)
        if operation.granted_operations:
            yield from _iter_nested_operations(operation.granted_operations)
        if operation.then_operations:
            yield from _iter_nested_operations(operation.then_operations)
        if operation.else_operations:
            yield from _iter_nested_operations(operation.else_operations)
        if operation.optional_operations:
            yield from _iter_nested_operations(operation.optional_operations)
        if operation.repeat_operations:
            yield from _iter_nested_operations(operation.repeat_operations)
        for option in operation.random_choice_options:
            yield from _iter_nested_operations(option.operations)
        for bucket in operation.random_distribution_operations:
            yield from _iter_nested_operations(bucket)
        for option in operation.choose_one_options:
            yield from _iter_nested_operations(option.operations)


_BINDABLE_TARGETS = frozenset({
    TargetKind.OWN_UNIT,
    TargetKind.ENEMY_UNIT,
    TargetKind.ANY_UNIT,
    TargetKind.OWN_AMULET,
    TargetKind.ENEMY_AMULET,
    TargetKind.ANY_AMULET,
    TargetKind.OWN_BOARD,
    TargetKind.ENEMY_BOARD,
    TargetKind.ANY_BOARD,
    TargetKind.RANDOM_OWN_UNIT,
    TargetKind.RANDOM_ENEMY_UNIT,
    TargetKind.RANDOM_ANY_UNIT,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
    TargetKind.OWN_HAND,
})


_SUCCESSFUL_DESTROY_BINDING_TARGETS = (
    _BINDABLE_TARGETS - {TargetKind.OWN_HAND}
) | frozenset({
    TargetKind.SELF,
    TargetKind.ALL_OWN_UNITS,
    TargetKind.ALL_ENEMY_UNITS,
    TargetKind.ALL_UNITS,
    TargetKind.ALL_OWN_BOARD,
    TargetKind.ALL_ENEMY_BOARD,
    TargetKind.ALL_BOARD,
    TargetKind.ALL_OWN_AMULETS,
    TargetKind.ALL_ENEMY_AMULETS,
})


_REQUIRES_TARGET_TARGETS = frozenset({
    TargetKind.OWN_UNIT,
    TargetKind.ENEMY_UNIT,
    TargetKind.ANY_UNIT,
    TargetKind.OWN_AMULET,
    TargetKind.ENEMY_AMULET,
    TargetKind.ANY_AMULET,
    TargetKind.OWN_BOARD,
    TargetKind.ENEMY_BOARD,
    TargetKind.ANY_BOARD,
    TargetKind.OWN_HAND,
    TargetKind.OWN_GRAVEYARD_CARD,
    TargetKind.RANDOM_OWN_UNIT,
    TargetKind.RANDOM_ENEMY_UNIT,
    TargetKind.RANDOM_ANY_UNIT,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
    TargetKind.RANDOM_OWN_HAND,
    TargetKind.RANDOM_ENEMY_HAND,
    TargetKind.RANDOM_OWN_GRAVEYARD_CARD,
    TargetKind.ALL_OWN_UNITS,
    TargetKind.ALL_ENEMY_UNITS,
    TargetKind.ALL_UNITS,
    TargetKind.ALL_OWN_BOARD,
    TargetKind.ALL_ENEMY_BOARD,
    TargetKind.ALL_BOARD,
    TargetKind.ALL_OWN_AMULETS,
    TargetKind.ALL_ENEMY_AMULETS,
    TargetKind.ALL_OWN_EMBLEMS,
    TargetKind.ALL_OWN_HAND,
    TargetKind.ALL_ENEMY_HAND,
    TargetKind.ALL_OWN_GRAVEYARD_CARDS,
})


_TARGET_EXISTS_TARGETS = _REQUIRES_TARGET_TARGETS | frozenset({
    TargetKind.OWN_UNIT_OR_LEADER,
    TargetKind.ENEMY_UNIT_OR_LEADER,
    TargetKind.ANY_UNIT_OR_LEADER,
})


_MULTI_TARGET_TARGETS = frozenset({
    TargetKind.OWN_UNIT,
    TargetKind.ENEMY_UNIT,
    TargetKind.ANY_UNIT,
    TargetKind.OWN_UNIT_OR_LEADER,
    TargetKind.ENEMY_UNIT_OR_LEADER,
    TargetKind.ANY_UNIT_OR_LEADER,
    TargetKind.OWN_AMULET,
    TargetKind.ENEMY_AMULET,
    TargetKind.ANY_AMULET,
    TargetKind.OWN_BOARD,
    TargetKind.ENEMY_BOARD,
    TargetKind.ANY_BOARD,
    TargetKind.OWN_HAND,
    TargetKind.OWN_GRAVEYARD_CARD,
    TargetKind.RANDOM_OWN_UNIT,
    TargetKind.RANDOM_ENEMY_UNIT,
    TargetKind.RANDOM_ANY_UNIT,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
})


_FULL_TARGET_COUNT_TARGETS = frozenset({
    TargetKind.OWN_UNIT,
    TargetKind.ENEMY_UNIT,
    TargetKind.ANY_UNIT,
    TargetKind.OWN_UNIT_OR_LEADER,
    TargetKind.ENEMY_UNIT_OR_LEADER,
    TargetKind.ANY_UNIT_OR_LEADER,
    TargetKind.OWN_AMULET,
    TargetKind.ENEMY_AMULET,
    TargetKind.ANY_AMULET,
    TargetKind.OWN_BOARD,
    TargetKind.ENEMY_BOARD,
    TargetKind.ANY_BOARD,
    TargetKind.OWN_HAND,
    TargetKind.OWN_GRAVEYARD_CARD,
})


_SOURCE_EXCLUDABLE_TARGETS = _MULTI_TARGET_TARGETS | frozenset({
    TargetKind.RANDOM_OWN_UNIT,
    TargetKind.RANDOM_ENEMY_UNIT,
    TargetKind.RANDOM_ANY_UNIT,
    TargetKind.RANDOM_ANY_UNIT_OR_LEADER,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
    TargetKind.ALL_OWN_UNITS,
    TargetKind.ALL_ENEMY_UNITS,
    TargetKind.ALL_UNITS,
    TargetKind.ALL_OWN_BOARD,
    TargetKind.ALL_ENEMY_BOARD,
    TargetKind.ALL_BOARD,
    TargetKind.ALL_OWN_AMULETS,
    TargetKind.ALL_ENEMY_AMULETS,
})


_EVOLVE_TARGETS = frozenset({
    TargetKind.SELF,
    TargetKind.EVENT_SOURCE,
    TargetKind.OWN_UNIT,
    TargetKind.ENEMY_UNIT,
    TargetKind.ANY_UNIT,
    TargetKind.OWN_BOARD,
    TargetKind.ENEMY_BOARD,
    TargetKind.ANY_BOARD,
    TargetKind.RANDOM_OWN_UNIT,
    TargetKind.RANDOM_ENEMY_UNIT,
    TargetKind.RANDOM_ANY_UNIT,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
    TargetKind.ALL_OWN_UNITS,
    TargetKind.ALL_ENEMY_UNITS,
    TargetKind.ALL_UNITS,
    TargetKind.ALL_OWN_BOARD,
    TargetKind.ALL_ENEMY_BOARD,
    TargetKind.ALL_BOARD,
    TargetKind.PREVIOUS_TARGET,
})


_COUNTDOWN_CHANGE_TARGETS = frozenset({
    TargetKind.SELF,
    TargetKind.EMBLEM_SELF,
    TargetKind.EVENT_SOURCE,
    TargetKind.OWN_AMULET,
    TargetKind.ENEMY_AMULET,
    TargetKind.ANY_AMULET,
    TargetKind.RANDOM_OWN_BOARD,
    TargetKind.RANDOM_ENEMY_BOARD,
    TargetKind.ALL_OWN_AMULETS,
    TargetKind.ALL_ENEMY_AMULETS,
    TargetKind.ALL_OWN_EMBLEMS,
    TargetKind.PREVIOUS_TARGET,
})


_EVENT_SOURCE_TARGET_EFFECTS = frozenset({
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
    EffectKind.GRANT_LAST_WORDS,
    EffectKind.GRANT_EFFECT_DESTROY_IMMUNITY,
    EffectKind.REMOVE_KEYWORD,
    EffectKind.REMOVE_ALL_ABILITIES,
    EffectKind.REMOVE_LAST_WORDS,
    EffectKind.GRANT_ATTACKS_PER_TURN,
    EffectKind.GRANT_TURN_END_ABILITY,
    EffectKind.GRANT_TURN_END_BANISH,
    EffectKind.TRANSFORM,
    EffectKind.SET_STATS,
    EffectKind.EVOLVE_UNIT,
    EffectKind.SUPER_EVOLVE_UNIT,
    EffectKind.ADD_ATTACK_RESTRICTION,
    EffectKind.REMOVE_ATTACK_RESTRICTION,
    EffectKind.ADD_TARGETING_RESTRICTION,
    EffectKind.REMOVE_TARGETING_RESTRICTION,
})


def _operations_use_target(
    operations: tuple[EffectOperation, ...],
    target: TargetKind,
) -> bool:
    for operation in operations:
        if operation.target is target:
            return True
        nested = (
            operation.earth_rite_operations
            + operation.necromancy_operations
            + operation.faith_operations
            + operation.granted_operations
            + operation.then_operations
            + operation.else_operations
            + operation.optional_operations
            + operation.repeat_operations
            + tuple(
                child
                for option in operation.random_choice_options
                for child in option.operations
            )
            + tuple(
                child
                for bucket in operation.random_distribution_operations
                for child in bucket
            )
            + tuple(
                child
                for option in operation.choose_one_options
                for child in option.operations
            )
        )
        if _operations_use_target(nested, target):
            return True
    return False


def _validate_target_keys(
    operations: tuple[EffectOperation, ...],
    source: str,
    *,
    initial_bindings: dict[str, EffectOperation] | None = None,
    allow_undefined_external_bindings: bool = False,
) -> None:
    binding_operations = dict(initial_bindings or {})
    defined: set[str] = set(binding_operations)
    for i, op in enumerate(operations):
        for expression_name, expression in (
            ("amount", op.amount_expr),
            ("secondary_amount", op.secondary_expr),
            ("cost_equals", op.deck_filter_cost_expr),
        ):
            for binding_key in _expression_binding_keys(expression):
                if binding_key not in defined:
                    if allow_undefined_external_bindings:
                        continue
                    raise ValueError(
                        f"{source}/operations[{i}]/{expression_name}: "
                        f"binding_key {binding_key!r} was not defined by a "
                        "previous operation"
                    )
                binding_operation = binding_operations[binding_key]
                output_binding_is_single = (
                    binding_operation.kind
                    in {EffectKind.SUMMON, EffectKind.SUMMON_EXACT_COPY}
                    or (
                        binding_operation.kind is EffectKind.DESTROY
                        and binding_operation.bind_successful_targets
                        and binding_operation.target not in _ALL_TARGETS
                        and binding_operation.target_count == 1
                        and binding_operation.target_count_expr is None
                    )
                    or binding_operation.kind is EffectKind.REANIMATE
                    or binding_operation.kind is EffectKind.ADD_CARD
                    or (
                        binding_operation.kind is EffectKind.SUMMON_HAND_COPY
                        and binding_operation.target_count == 1
                        and binding_operation.target_count_expr is None
                    )
                    or (
                        binding_operation.kind
                        in {
                            EffectKind.SUMMON_FROM_DECK,
                            EffectKind.DRAW,
                            EffectKind.DRAW_FILTERED,
                        }
                        and binding_operation.amount == 1
                    )
                )
                selected_binding_is_single = (
                    not _operation_produces_output_binding(binding_operation)
                    and binding_operation.target_count == 1
                    and binding_operation.target_count_expr is None
                )
                if (
                    _expression_binding_requires_single(
                        expression,
                        binding_key,
                    )
                    and not (
                        output_binding_is_single
                        or selected_binding_is_single
                    )
                ):
                    raise ValueError(
                        f"{source}/operations[{i}]/{expression_name}: "
                        "bound-card expressions require a binding that "
                        "produces or selects exactly one card"
                    )
        if op.exclude_bound_key and op.exclude_bound_key not in defined:
            raise ValueError(f"{source}: unknown excluded binding {op.exclude_bound_key}")
        if op.condition_target_key:
            if op.kind is not EffectKind.CONDITIONAL:
                raise ValueError(
                    f"{source}/operations[{i}]: condition_target_key is only "
                    "valid for conditional operations"
                )
            condition_binding_defined = op.condition_target_key in defined
            if not condition_binding_defined:
                if allow_undefined_external_bindings:
                    binding_operation = None
                else:
                    raise ValueError(
                        f"{source}/operations[{i}]: condition_target_key "
                        f"{op.condition_target_key!r} was not defined by a previous operation"
                    )
            else:
                binding_operation = binding_operations[op.condition_target_key]
            if binding_operation is not None:
                output_binding_is_single = (
                    binding_operation.kind
                    in {EffectKind.SUMMON, EffectKind.SUMMON_EXACT_COPY}
                    or (
                        binding_operation.kind is EffectKind.DESTROY
                        and binding_operation.bind_successful_targets
                        and binding_operation.target not in _ALL_TARGETS
                        and binding_operation.target_count == 1
                        and binding_operation.target_count_expr is None
                    )
                    or binding_operation.kind is EffectKind.REANIMATE
                    or binding_operation.kind is EffectKind.ADD_CARD
                    or (
                        binding_operation.kind is EffectKind.SUMMON_HAND_COPY
                        and binding_operation.target_count == 1
                        and binding_operation.target_count_expr is None
                    )
                    or (
                        binding_operation.kind
                        in {
                            EffectKind.SUMMON_FROM_DECK,
                            EffectKind.DRAW,
                            EffectKind.DRAW_FILTERED,
                        }
                        and binding_operation.amount == 1
                    )
                )
                selected_binding_is_single = (
                    not _operation_produces_output_binding(binding_operation)
                    and binding_operation.target_count == 1
                    and binding_operation.target_count_expr is None
                )
                if not (output_binding_is_single or selected_binding_is_single):
                    raise ValueError(
                        f"{source}/operations[{i}]: condition_target_key requires "
                        "a binding that selects exactly one target"
                    )
        if op.target is TargetKind.PREVIOUS_TARGET:
            if not op.target_key:
                raise ValueError(
                    f"{source}/operations[{i}]: PREVIOUS_TARGET requires target_key"
                )
            if op.target_key not in defined:
                if not allow_undefined_external_bindings:
                    raise ValueError(
                        f"{source}/operations[{i}]: target_key "
                        f"{op.target_key!r} was not defined by a previous operation"
                    )
        elif op.target_key:
            if (
                not _operation_produces_output_binding(op)
                and op.target not in _BINDABLE_TARGETS
            ):
                raise ValueError(
                    f"{source}/operations[{i}]: target {op.target.value!r} "
                    f"cannot define target_key {op.target_key!r}; "
                    "target_key requires selected board-entity or hand-card "
                    "targets, or "
                    "a supported output-producing operation"
                )
            if op.target_key in defined:
                raise ValueError(
                    f"{source}/operations[{i}]: duplicate target_key "
                    f"{op.target_key!r}"
                )
            defined.add(op.target_key)
            binding_operations[op.target_key] = op
        if op.necromancy_operations:
            _validate_target_keys(
                op.necromancy_operations,
                f"{source}/operations[{i}]/necromancy",
            )
        if op.earth_rite_operations:
            _validate_target_keys(
                op.earth_rite_operations,
                f"{source}/operations[{i}]/earth_rite",
                initial_bindings=binding_operations,
            )
        if op.faith_operations:
            _validate_target_keys(
                op.faith_operations,
                f"{source}/operations[{i}]/faith",
            )
        if op.granted_operations:
            _validate_target_keys(
                op.granted_operations,
                f"{source}/operations[{i}]/granted",
            )
        if op.then_operations:
            _validate_target_keys(
                op.then_operations,
                f"{source}/operations[{i}]/then",
            )
        if op.else_operations:
            _validate_target_keys(
                op.else_operations,
                f"{source}/operations[{i}]/else",
            )
        if op.optional_operations:
            _validate_target_keys(
                op.optional_operations,
                f"{source}/operations[{i}]/optional",
            )
        if op.repeat_operations:
            _validate_target_keys(
                op.repeat_operations,
                f"{source}/operations[{i}]/repeat",
            )
        for option_index, option in enumerate(op.random_choice_options):
            _validate_target_keys(
                option.operations,
                f"{source}/operations[{i}]/random_options[{option_index}]",
                initial_bindings=binding_operations,
            )
        for bucket_index, bucket in enumerate(
            op.random_distribution_operations
        ):
            _validate_target_keys(
                bucket,
                f"{source}/operations[{i}]/buckets[{bucket_index}]",
                initial_bindings=binding_operations,
            )
        for option_index, option in enumerate(op.choose_one_options):
            _validate_target_keys(
                option.operations,
                f"{source}/operations[{i}]/options[{option_index}]",
            )
