from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import (
    ChooseOneOption,
    EffectKind,
    EffectOperation,
    MAX_REPEAT_COUNT,
    TargetKind,
)
from swb.engine.rule_conditions import _parse_condition
from swb.engine.rule_effects.summon import SummonFields
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import (
    _GRAVEYARD_TARGETS,
    _check_target_conditions,
    _expression_depends_on_target,
    _iter_nested_operations,
    _validate_target_keys,
)


@dataclass(frozen=True, slots=True)
class ChoicesFields:
    choose_count: int
    choose_one_options: tuple[ChooseOneOption, ...]
    else_ops: tuple[EffectOperation, ...]
    optional_ops: tuple[EffectOperation, ...]
    optional_prompt: str | None
    random_choice_history_key: str | None
    random_choice_options: tuple[ChooseOneOption, ...]
    random_distribution_ops: tuple[tuple[EffectOperation, ...], ...]
    repeat_ops: tuple[EffectOperation, ...]
    then_ops: tuple[EffectOperation, ...]


def parse_choices(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    _depth: int,
    _allow_event_source: bool,
    _allow_hand_self: bool,
    target_fields: TargetFields,
    summon_fields: SummonFields,
) -> ChoicesFields:
    from swb.engine.rule_effects import _parse_operation

    amount_expr = target_fields.amount_expr
    conditions = target_fields.conditions
    error_prefix = target_fields.error_prefix
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    condition_target_key = summon_fields.condition_target_key
    then_ops: tuple = ()
    else_ops: tuple = ()
    choose_one_options: tuple = ()
    choose_count = 1
    optional_prompt: str | None = None
    optional_ops: tuple = ()
    repeat_ops: tuple = ()
    random_choice_options: tuple[ChooseOneOption, ...] = ()
    random_choice_history_key: str | None = None
    random_distribution_ops: tuple[tuple[EffectOperation, ...], ...] = ()

    if kind is EffectKind.BANISH_DECK_FILTERED:
        unknown_banish_deck_keys = set(raw) - {
            "use_base_cost",
            "kind",
            "target",
            "conditions",
            "costs",
            "operations",
        }
        if unknown_banish_deck_keys:
            raise ValueError(
                f"{error_prefix}: banish_deck_filtered has unknown fields "
                f"{sorted(unknown_banish_deck_keys)}"
            )
        raw_followups = raw.get("operations")
        if not isinstance(raw_followups, list) or not raw_followups:
            raise ValueError(
                f"{source_file}/operations card {card_id}: "
                "banish_deck_filtered requires non-empty follow-up operations"
            )
        then_ops = tuple(
            _parse_operation(
                child,
                f"{source_file}/operations[{child_index}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_distributed_value=True,
                _allow_hand_self=_allow_hand_self,
            )
            for child_index, child in enumerate(raw_followups)
        )
        _validate_target_keys(then_ops, f"{source_file}/operations")

    elif kind is EffectKind.RANDOM_CHOICE:
        unknown_random_choice_keys = set(raw) - {
            "kind",
            "target",
            "amount",
            "options",
            "history_key",
        }
        if unknown_random_choice_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields "
                f"{sorted(unknown_random_choice_keys)}"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: random_choice "
                "requires target 'own_leader'"
            )
        raw_options = raw.get("options")
        if not isinstance(raw_options, list) or len(raw_options) < 2:
            raise ValueError(
                f"{error_prefix}: random_choice requires at least two options"
            )
        parsed_options: list[ChooseOneOption] = []
        seen_option_ids: set[str] = set()
        for option_index, raw_option in enumerate(raw_options):
            option_source = f"{source_file}/options[{option_index}]"
            if not isinstance(raw_option, dict):
                raise ValueError(f"{option_source}: option must be an object")
            unknown_option_keys = set(raw_option) - {"id", "operations"}
            if unknown_option_keys:
                raise ValueError(
                    f"{option_source}: unknown fields "
                    f"{sorted(unknown_option_keys)}"
                )
            option_id = raw_option.get("id")
            if not isinstance(option_id, str) or not option_id:
                raise ValueError(
                    f"{option_source}/id: must be a non-empty string"
                )
            if option_id in seen_option_ids:
                raise ValueError(
                    f"{option_source}/id: duplicate option id {option_id!r}"
                )
            seen_option_ids.add(option_id)
            raw_option_operations = raw_option.get("operations")
            if (
                not isinstance(raw_option_operations, list)
                or not raw_option_operations
            ):
                raise ValueError(
                    f"{option_source}/operations: must be a non-empty list"
                )
            option_operations = tuple(
                _parse_operation(
                    child,
                    f"{option_source}/operations[{child_index}]",
                    card_id,
                    _depth + 1,
                    _allow_event_source=_allow_event_source,
                    _allow_hand_self=_allow_hand_self,
                )
                for child_index, child in enumerate(raw_option_operations)
            )
            _validate_target_keys(option_operations, option_source)
            parsed_options.append(
                ChooseOneOption(
                    option_id=option_id,
                    label=option_id,
                    operations=option_operations,
                )
            )
        if (
            not isinstance(raw_amount, int)
            or isinstance(raw_amount, bool)
            or raw_amount < 1
            or raw_amount > len(parsed_options)
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: random_choice requires "
                "a positive integer no greater than the option count"
            )
        raw_history_key = raw.get("history_key")
        if raw_history_key is not None and (
            not isinstance(raw_history_key, str) or not raw_history_key
        ):
            raise ValueError(
                f"{source_file}/history_key card {card_id}: must be a "
                "non-empty string"
            )
        random_choice_history_key = raw_history_key
        random_choice_options = tuple(parsed_options)

    elif kind is EffectKind.RANDOM_DISTRIBUTE:
        unknown_distribution_keys = set(raw) - {
            "kind",
            "target",
            "faith_id",
            "conditions",
            "buckets",
        }
        if unknown_distribution_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields "
                f"{sorted(unknown_distribution_keys)}"
            )
        invalid_distribution_conditions = _check_target_conditions(
            conditions,
            f"{source_file} card {card_id}",
        )
        if invalid_distribution_conditions:
            raise ValueError(
                f"{error_prefix}/conditions: random_distribute conditions "
                "cannot depend on a nested target"
            )
        raw_buckets = raw.get("buckets")
        if not isinstance(raw_buckets, list) or len(raw_buckets) < 2:
            raise ValueError(
                f"{error_prefix}: random_distribute requires at least two "
                "non-empty buckets"
            )
        parsed_buckets: list[tuple[EffectOperation, ...]] = []
        for bucket_index, raw_bucket in enumerate(raw_buckets):
            bucket_source = f"{source_file}/buckets[{bucket_index}]"
            if not isinstance(raw_bucket, list) or not raw_bucket:
                raise ValueError(f"{bucket_source}: must be a non-empty list")
            parsed_buckets.append(tuple(
                _parse_operation(
                    operation,
                    f"{bucket_source}[{operation_index}]",
                    card_id,
                    _depth + 1,
                    _allow_event_source=_allow_event_source,
                    _allow_distributed_value=True,
                    _allow_hand_self=_allow_hand_self,
                )
                for operation_index, operation in enumerate(raw_bucket)
            ))
        random_distribution_ops = tuple(parsed_buckets)

    elif kind is EffectKind.REPEAT:
        unknown_repeat_keys = set(raw) - {
            "kind", "target", "amount", "conditions", "operations",
        }
        if unknown_repeat_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields {sorted(unknown_repeat_keys)}"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: repeat requires "
                "target 'own_leader'"
            )
        if raw_amount is None or isinstance(raw_amount, bool):
            raise ValueError(
                f"{source_file}/amount card {card_id}: repeat requires a "
                "non-negative integer or expression"
            )
        if isinstance(raw_amount, dict):
            if amount_expr is None:
                raise ValueError(
                    f"{source_file}/amount card {card_id}: invalid repeat expression"
                )
            if _expression_depends_on_target(amount_expr):
                raise ValueError(
                    f"{source_file}/amount card {card_id}: repeat count cannot "
                    "depend on a target selected inside the repeat"
                )
        else:
            repeat_count = _parse_non_negative_int(
                raw_amount,
                f"{source_file}/amount",
                card_id,
            )
            if repeat_count > MAX_REPEAT_COUNT:
                raise ValueError(
                    f"{source_file}/amount card {card_id}: repeat count exceeds "
                    f"maximum of {MAX_REPEAT_COUNT}"
                )
        invalid_repeat_conditions = _check_target_conditions(
            conditions,
            f"{source_file} card {card_id}",
        )
        if invalid_repeat_conditions:
            raise ValueError(
                f"{error_prefix}/conditions: repeat conditions cannot depend "
                f"on an inner target: {sorted(invalid_repeat_conditions)}"
            )
        raw_repeat_ops = raw.get("operations")
        if not isinstance(raw_repeat_ops, list) or not raw_repeat_ops:
            raise ValueError(
                f"{error_prefix}: repeat requires a non-empty 'operations' list"
            )
        repeat_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/operations[{idx}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for idx, op in enumerate(raw_repeat_ops)
        )
        if any(
            operation.requires_target
            for operation in _iter_nested_operations(repeat_ops)
        ):
            raise ValueError(
                f"{error_prefix}: repeat operations cannot use "
                "requires_target; each iteration must revalidate and safely "
                "skip an empty candidate set"
            )
        _validate_target_keys(
            repeat_ops,
            f"{source_file}/operations (card {card_id}, repeat)",
        )

    elif kind is EffectKind.CONDITIONAL:
        unknown_conditional_keys = set(raw) - {
            "kind", "target", "conditions", "then", "else",
            "condition_target_key",
        }
        if unknown_conditional_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields {sorted(unknown_conditional_keys)}"
            )
        if not conditions:
            raise ValueError(f"{error_prefix}: CONDITIONAL requires non-empty 'conditions'")
        invalid_conditional_conditions = _check_target_conditions(
            conditions,
            f"{source_file} card {card_id}",
        )
        if invalid_conditional_conditions and condition_target_key is None:
            raise ValueError(
                f"{error_prefix}/conditions: conditional conditions cannot "
                f"depend on a selected target: {sorted(invalid_conditional_conditions)}"
            )
        raw_then = raw.get("then")
        if raw_then is None:
            raise ValueError(f"{error_prefix}: CONDITIONAL requires 'then'")
        if not isinstance(raw_then, list):
            raise ValueError(f"{error_prefix}/then: must be a list")
        then_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/then[{idx}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for idx, op in enumerate(raw_then)
        )
        _validate_target_keys(then_ops, f"{source_file}/then (card {card_id})")
        raw_else = raw.get("else")
        if raw_else is not None:
            if not isinstance(raw_else, list):
                raise ValueError(f"{error_prefix}/else: must be a list")
            else_ops = tuple(
                _parse_operation(
                    op,
                    f"{source_file}/else[{idx}]",
                    card_id,
                    _depth + 1,
                    _allow_event_source=_allow_event_source,
                    _allow_hand_self=_allow_hand_self,
                )
                for idx, op in enumerate(raw_else)
            )
            _validate_target_keys(else_ops, f"{source_file}/else (card {card_id})")

    elif kind is EffectKind.TARGET_EXISTS:
        unknown_target_exists_keys = set(raw) - {
            "kind", "target", "conditions", "then", "else",
            "target_card_type_filter", "target_cost_min", "target_cost_max",
            "target_class_id_filter", "target_class_name_filter",
            "target_card_id_filter", "target_card_name_filter",
            "target_tribe_id_filter", "target_tribe_name_filter",
            "target_evolved_filter", "target_super_evolved_filter",
            "target_damaged_filter", "target_attacked_this_turn_filter",
            "exclude_source",
        }
        if unknown_target_exists_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields {sorted(unknown_target_exists_keys)}"
            )
        if not ("then" in raw or "else" in raw):
            raise ValueError(
                f"{error_prefix}: TARGET_EXISTS requires at least one of 'then' or 'else'"
            )
        invalid_target_conditions = _check_target_conditions(
            conditions,
            f"{source_file} card {card_id}",
        )
        if invalid_target_conditions and (
            target in _GRAVEYARD_TARGETS
            or target in {
                TargetKind.OWN_HAND,
                TargetKind.RANDOM_OWN_HAND,
                TargetKind.RANDOM_ENEMY_HAND,
                TargetKind.ALL_OWN_HAND,
                TargetKind.ALL_ENEMY_HAND,
            }
        ):
            raise ValueError(
                f"{error_prefix}/conditions: target_exists conditions cannot "
                f"depend on non-board targets: {sorted(invalid_target_conditions)}"
            )
        raw_then = raw.get("then", [])
        if not isinstance(raw_then, list):
            raise ValueError(f"{error_prefix}/then: must be a list")
        then_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/then[{idx}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for idx, op in enumerate(raw_then)
        )
        _validate_target_keys(then_ops, f"{source_file}/then (card {card_id})")
        raw_else = raw.get("else", [])
        if not isinstance(raw_else, list):
            raise ValueError(f"{error_prefix}/else: must be a list")
        else_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/else[{idx}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for idx, op in enumerate(raw_else)
        )
        _validate_target_keys(else_ops, f"{source_file}/else (card {card_id})")
        if not then_ops and not else_ops:
            raise ValueError(
                f"{error_prefix}: TARGET_EXISTS requires a non-empty branch"
            )

    elif kind is EffectKind.CHOOSE_ONE:
        unknown_choose_keys = set(raw) - {
            "kind", "target", "options", "choose_count",
        }
        if unknown_choose_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields {sorted(unknown_choose_keys)}"
            )
        raw_options = raw.get("options")
        if not isinstance(raw_options, list) or len(raw_options) == 0:
            raise ValueError(f"{error_prefix}: CHOOSE_ONE requires non-empty 'options' list")
        choose_ops: list = []
        seen_ids: set[str] = set()
        for idx, raw_opt in enumerate(raw_options):
            opt_source = f"{source_file}/options[{idx}]"
            if not isinstance(raw_opt, dict):
                raise ValueError(f"{opt_source}: option must be an object")
            unknown_opt_keys = set(raw_opt) - {"id", "label", "conditions", "operations"}
            if unknown_opt_keys:
                raise ValueError(
                    f"{opt_source}: unknown fields {sorted(unknown_opt_keys)}"
                )
            opt_id = raw_opt.get("id")
            if not isinstance(opt_id, str) or not opt_id:
                raise ValueError(f"{opt_source}/id: must be a non-empty string")
            if opt_id in seen_ids:
                raise ValueError(f"{opt_source}/id: duplicate option id {opt_id!r}")
            seen_ids.add(opt_id)
            opt_label = raw_opt.get("label", opt_id)
            if not isinstance(opt_label, str):
                raise ValueError(f"{opt_source}/label: must be a string")
            opt_conditions: tuple = ()
            raw_opt_conds = raw_opt.get("conditions")
            if raw_opt_conds is not None:
                if not isinstance(raw_opt_conds, list):
                    raise ValueError(f"{opt_source}/conditions: must be a list")
                opt_conditions = tuple(
                    _parse_condition(c, f"{opt_source}/conditions[{j}]", card_id)
                    for j, c in enumerate(raw_opt_conds)
                )
                invalid_option_conditions = _check_target_conditions(
                    opt_conditions,
                    opt_source,
                )
                if invalid_option_conditions:
                    raise ValueError(
                        f"{opt_source}/conditions: choose_one option conditions cannot "
                        f"depend on a selected target: {sorted(invalid_option_conditions)}"
                    )
            raw_opt_ops = raw_opt.get("operations", [])
            if not isinstance(raw_opt_ops, list):
                raise ValueError(f"{opt_source}/operations: must be a list")
            opt_operations = tuple(
                _parse_operation(
                    op,
                    f"{opt_source}/operations[{j}]",
                    card_id,
                    _depth + 1,
                    _allow_event_source=_allow_event_source,
                    _allow_hand_self=_allow_hand_self,
                )
                for j, op in enumerate(raw_opt_ops)
            )
            _validate_target_keys(opt_operations, opt_source)
            choose_ops.append(ChooseOneOption(
                option_id=opt_id,
                label=opt_label,
                conditions=opt_conditions,
                operations=opt_operations,
            ))
        choose_one_options = tuple(choose_ops)
        raw_choose_count = raw.get("choose_count", 1)
        if (
            not isinstance(raw_choose_count, int)
            or isinstance(raw_choose_count, bool)
            or raw_choose_count < 1
        ):
            raise ValueError(
                f"{error_prefix}/choose_count: must be a positive integer"
            )
        if raw_choose_count > len(choose_one_options):
            raise ValueError(
                f"{error_prefix}/choose_count: cannot exceed the number of options"
            )
        choose_count = raw_choose_count

    elif kind is EffectKind.OPTIONAL:
        unknown_optional_keys = set(raw) - {
            "kind", "target", "prompt", "operations",
        }
        if unknown_optional_keys:
            raise ValueError(
                f"{error_prefix}: unknown fields {sorted(unknown_optional_keys)}"
            )
        optional_prompt = raw.get("prompt", "是否发动？")
        if not isinstance(optional_prompt, str) or not optional_prompt:
            raise ValueError(f"{error_prefix}/prompt: must be a non-empty string")
        raw_ops = raw.get("operations", [])
        if not isinstance(raw_ops, list):
            raise ValueError(f"{error_prefix}/operations: must be a list")
        optional_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/operations[{idx}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for idx, op in enumerate(raw_ops)
        )
        _validate_target_keys(optional_ops, f"{source_file}/operations (card {card_id})")
    return ChoicesFields(
        choose_count=choose_count,
        choose_one_options=choose_one_options,
        else_ops=else_ops,
        optional_ops=optional_ops,
        optional_prompt=optional_prompt,
        random_choice_history_key=random_choice_history_key,
        random_choice_options=random_choice_options,
        random_distribution_ops=random_distribution_ops,
        repeat_ops=repeat_ops,
        then_ops=then_ops,
    )
