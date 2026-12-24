from __future__ import annotations

from swb.engine.emblem import (
    EmblemDefinition,
    EmblemPassive,
    EmblemStacking,
    EmblemTriggerRule,
    EventScope,
    TurnScope,
)
from swb.engine.events import EventType
from swb.engine.listeners import (
    CardListenerDefinition,
    EventCardFilter,
    LISTENER_EVENT_TYPES,
    ListenerZone,
    SourceRelation,
)
from swb.engine.rule_conditions import _parse_condition
from swb.engine.rule_effects import _parse_operation
from swb.engine.rule_filters import _VALID_CARD_TYPES
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import _check_target_conditions, _validate_target_keys


def _parse_listener_definition(
    raw: dict,
    source_path: str,
) -> CardListenerDefinition:
    if not isinstance(raw, dict):
        raise ValueError(f"{source_path}: listener definition must be an object")
    allowed_keys = {
        "card_id",
        "zone",
        "event",
        "event_filter",
        "event_scope",
        "turn_scope",
        "source_relation",
        "conditions",
        "once_per_turn",
        "max_activations",
        "activation_cycle_length",
        "operations",
        "coverage",
        "implemented_text",
        "unsupported_text",
        "notes",
    }
    unknown = sorted(set(raw) - allowed_keys)
    if unknown:
        raise ValueError(f"{source_path}: unknown listener fields {unknown}")

    card_id = raw.get("card_id")
    if isinstance(card_id, bool) or not isinstance(card_id, int) or card_id <= 0:
        raise ValueError(f"{source_path}/card_id: must be a positive integer")
    try:
        zone = ListenerZone(raw["zone"])
    except (KeyError, ValueError) as exc:
        raise ValueError(f"{source_path}/zone: invalid listener zone") from exc

    raw_event = raw.get("event")
    event_aliases = {
        "turn_start": EventType.TURN_STARTED,
        "turn_end": EventType.TURN_ENDED,
    }
    try:
        event = (
            event_aliases[raw_event]
            if raw_event in event_aliases
            else EventType(raw_event)
        )
    except (TypeError, ValueError) as exc:
        raise ValueError(f"{source_path}/event: invalid event {raw_event!r}") from exc
    if event not in LISTENER_EVENT_TYPES:
        raise ValueError(
            f"{source_path}/event: event {event.value!r} is not supported by card listeners"
        )

    try:
        event_scope = EventScope(
            raw.get("event_scope", EventScope.ANY_EVENT.value)
        )
        turn_scope = TurnScope(
            raw.get("turn_scope", TurnScope.ANY_TURN.value)
        )
        source_relation = SourceRelation(
            raw.get("source_relation", SourceRelation.ANY.value)
        )
    except ValueError as exc:
        raise ValueError(f"{source_path}: invalid scope or source_relation") from exc

    once_per_turn = raw.get("once_per_turn", False)
    if not isinstance(once_per_turn, bool):
        raise ValueError(f"{source_path}/once_per_turn: must be boolean")
    max_activations = raw.get("max_activations")
    if max_activations is not None:
        if (
            isinstance(max_activations, bool)
            or not isinstance(max_activations, int)
            or max_activations <= 0
        ):
            raise ValueError(
                f"{source_path}/max_activations: must be a positive integer"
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
    invalid_target_conditions = _check_target_conditions(conditions, source_path)
    if invalid_target_conditions:
        raise ValueError(
            f"{source_path}/conditions: listener-level conditions cannot depend "
            f"on an operation target: {sorted(invalid_target_conditions)}"
        )

    raw_operations = raw.get("operations")
    if not isinstance(raw_operations, list) or not raw_operations:
        raise ValueError(f"{source_path}/operations: must be a non-empty list")
    operations = tuple(
        _parse_operation(
            operation,
            f"{source_path}/operations[{index}]",
            card_id,
            _allow_event_source=True,
            _allow_hand_self=zone is ListenerZone.HAND,
        )
        for index, operation in enumerate(raw_operations)
    )
    _validate_target_keys(operations, source_path)

    event_filter = _parse_event_card_filter(
        raw.get("event_filter"),
        source_path,
        card_id,
    )
    if event_filter is not None and event in {
        EventType.TURN_STARTED,
        EventType.TURN_ENDED,
    }:
        raise ValueError(
            f"{source_path}/event_filter: turn events have no card source"
        )
    if (
        event_filter is not None
        and (
            event_filter.enhanced is not None
            or event_filter.cost_changed is not None
        )
        and event is not EventType.CARD_PLAYED
    ):
        raise ValueError(
            f"{source_path}/event_filter: enhanced and cost_changed are "
            "only valid for card_played"
        )
    return CardListenerDefinition(
        card_id=card_id,
        zone=zone,
        event=event,
        operations=operations,
        conditions=conditions,
        event_filter=event_filter,
        event_scope=event_scope,
        turn_scope=turn_scope,
        source_relation=source_relation,
        once_per_turn=once_per_turn,
        max_activations=max_activations,
        activation_cycle_length=raw.get("activation_cycle_length"),
    )


def _parse_event_card_filter(
    raw: dict | None,
    source_path: str,
    card_id: int,
) -> EventCardFilter | None:
    if raw is None:
        return None
    if not isinstance(raw, dict):
        raise ValueError(f"{source_path}/event_filter: must be an object")
    allowed = {
        "card_type",
        "class_id",
        "class_name",
        "tribe_id",
        "tribe_name",
        "cost_min",
        "cost_max",
        "current_costs",
        "card_id",
        "card_name",
        "keyword",
        "enhanced",
        "cost_changed",
    }
    unknown = sorted(set(raw) - allowed)
    if unknown:
        raise ValueError(
            f"{source_path}/event_filter: unknown fields {unknown}"
        )
    card_type = raw.get("card_type")
    if card_type is not None and card_type not in _VALID_CARD_TYPES:
        raise ValueError(
            f"{source_path}/event_filter/card_type: invalid card type {card_type!r}"
        )
    class_id = raw.get("class_id")
    if class_id is not None:
        class_id = _parse_non_negative_int(
            class_id,
            f"{source_path}/event_filter/class_id",
            card_id,
        )
    class_name = raw.get("class_name")
    if class_name is not None and not isinstance(class_name, str):
        raise ValueError(
            f"{source_path}/event_filter/class_name: must be a string"
        )
    tribe_id = raw.get("tribe_id")
    if tribe_id is not None:
        tribe_id = _parse_non_negative_int(
            tribe_id,
            f"{source_path}/event_filter/tribe_id",
            card_id,
        )
    tribe_name = raw.get("tribe_name")
    if tribe_name is not None and (
        not isinstance(tribe_name, str) or not tribe_name
    ):
        raise ValueError(
            f"{source_path}/event_filter/tribe_name: must be a non-empty string"
        )
    cost_min = raw.get("cost_min")
    if cost_min is not None:
        cost_min = _parse_non_negative_int(
            cost_min,
            f"{source_path}/event_filter/cost_min",
            card_id,
        )
    cost_max = raw.get("cost_max")
    if cost_max is not None:
        cost_max = _parse_non_negative_int(
            cost_max,
            f"{source_path}/event_filter/cost_max",
            card_id,
        )
    if cost_min is not None and cost_max is not None and cost_min > cost_max:
        raise ValueError(
            f"{source_path}/event_filter: cost_min must not exceed cost_max"
        )
    raw_current_costs = raw.get("current_costs", [])
    if not isinstance(raw_current_costs, list):
        raise ValueError(
            f"{source_path}/event_filter/current_costs: must be a list"
        )
    current_costs: list[int] = []
    for index, raw_cost in enumerate(raw_current_costs):
        cost = _parse_non_negative_int(
            raw_cost,
            f"{source_path}/event_filter/current_costs[{index}]",
            card_id,
        )
        if cost in current_costs:
            raise ValueError(
                f"{source_path}/event_filter/current_costs[{index}]: "
                f"duplicate cost {cost}"
            )
        current_costs.append(cost)
    if "current_costs" in raw and not current_costs:
        raise ValueError(
            f"{source_path}/event_filter/current_costs: must not be empty"
        )
    filter_card_id = raw.get("card_id")
    if filter_card_id is not None:
        filter_card_id = _parse_non_negative_int(
            filter_card_id,
            f"{source_path}/event_filter/card_id",
            card_id,
        )
    card_name = raw.get("card_name")
    if card_name is not None and not isinstance(card_name, str):
        raise ValueError(
            f"{source_path}/event_filter/card_name: must be a string"
        )
    keyword = raw.get("keyword")
    if keyword is not None and (not isinstance(keyword, str) or not keyword):
        raise ValueError(
            f"{source_path}/event_filter/keyword: must be a non-empty string"
        )
    enhanced = raw.get("enhanced")
    if enhanced is not None and not isinstance(enhanced, bool):
        raise ValueError(
            f"{source_path}/event_filter/enhanced: must be boolean"
        )
    cost_changed = raw.get("cost_changed")
    if cost_changed is not None and not isinstance(cost_changed, bool):
        raise ValueError(
            f"{source_path}/event_filter/cost_changed: must be boolean"
        )
    return EventCardFilter(
        card_type=card_type,
        class_id=class_id,
        class_name=class_name,
        tribe_id=tribe_id,
        tribe_name=tribe_name,
        cost_min=cost_min,
        cost_max=cost_max,
        current_costs=tuple(current_costs),
        card_id=filter_card_id,
        card_name=card_name,
        keyword=keyword,
        enhanced=enhanced,
        cost_changed=cost_changed,
    )


def _parse_emblem_definition(raw: dict, source_file: str, ops_parser) -> EmblemDefinition:
    error_prefix = source_file
    if not isinstance(raw, dict):
        raise ValueError(f"{error_prefix}: emblem definition must be an object")
    unknown_keys = set(raw) - {
        "id", "source_card_id", "stacking", "countdown", "triggers", "on_gain",
        "on_expire", "last_words", "passives",
    }
    if unknown_keys:
        raise ValueError(
            f"{error_prefix}: unknown fields {sorted(unknown_keys)}"
        )
    emblem_id = raw.get("id")
    if not isinstance(emblem_id, str) or not emblem_id:
        raise ValueError(f"{error_prefix}: emblem 'id' must be a non-empty string")
    source_card_id = raw.get("source_card_id")
    if source_card_id is None:
        raise ValueError(f"{error_prefix}/source_card_id: required")
    if not isinstance(source_card_id, int) or isinstance(source_card_id, bool):
        raise ValueError(f"{error_prefix}/source_card_id: must be an integer")
    if source_card_id <= 0:
        raise ValueError(f"{error_prefix}/source_card_id: must be positive")
    stacking_raw = raw.get("stacking", "allow")
    try:
        stacking = EmblemStacking(stacking_raw)
    except ValueError:
        raise ValueError(
            f"{error_prefix}/stacking: must be one of {sorted(s.value for s in EmblemStacking)}, "
            f"got {stacking_raw!r}"
        )
    countdown = raw.get("countdown")
    if countdown is not None:
        if isinstance(countdown, bool):
            raise ValueError(f"{error_prefix}/countdown: must be an integer, got bool")
        if not isinstance(countdown, int) or countdown < 0:
            raise ValueError(f"{error_prefix}/countdown: must be a non-negative integer")

    raw_passives = raw.get("passives", [])
    if not isinstance(raw_passives, list):
        raise ValueError(f"{error_prefix}/passives: must be a list")
    passives: set[EmblemPassive] = set()
    for index, raw_passive in enumerate(raw_passives):
        try:
            passive = EmblemPassive(raw_passive)
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{error_prefix}/passives[{index}]: invalid emblem passive "
                f"{raw_passive!r}"
            ) from exc
        if passive in passives:
            raise ValueError(
                f"{error_prefix}/passives[{index}]: duplicate emblem passive "
                f"{passive.value!r}"
            )
        passives.add(passive)

    raw_triggers = raw.get("triggers", [])
    if not isinstance(raw_triggers, list):
        raise ValueError(f"{error_prefix}: 'triggers' must be a list")
    triggers: list[EmblemTriggerRule] = []
    _VALID_EMBLEM_TRIGGERS = frozenset({
        "turn_start", "turn_end", "card_drawn", "follower_summoned",
        "follower_evolved", "follower_destroyed", "amulet_destroyed",
        "card_played", "leader_healed", "death_batch_end",
        "amulet_activated", "card_fused", "attack_declared",
    })
    for i, rt in enumerate(raw_triggers):
        t_source = f"{error_prefix}/triggers[{i}]"
        if not isinstance(rt, dict):
            raise ValueError(f"{t_source}: trigger must be an object")
        unknown_trigger_keys = set(rt) - {
            "trigger", "operations", "conditions",
            "turn_scope", "event_scope", "once_per_turn", "max_activations",
            "event_filter",
        }
        if unknown_trigger_keys:
            raise ValueError(
                f"{t_source}: unknown fields {sorted(unknown_trigger_keys)}"
            )
        trigger_name = rt.get("trigger")
        if trigger_name not in _VALID_EMBLEM_TRIGGERS:
            raise ValueError(
                f"{t_source}/trigger: must be one of {sorted(_VALID_EMBLEM_TRIGGERS)}, "
                f"got {trigger_name!r}"
            )

        turn_scope = None
        if "turn_scope" in rt:
            turn_scope_raw = rt["turn_scope"]
            try:
                turn_scope = TurnScope(turn_scope_raw)
            except ValueError:
                raise ValueError(
                    f"{t_source}/turn_scope: must be one of {sorted(s.value for s in TurnScope)}, "
                    f"got {turn_scope_raw!r}"
                )

        event_scope = None
        if "event_scope" in rt:
            event_scope_raw = rt["event_scope"]
            try:
                event_scope = EventScope(event_scope_raw)
            except ValueError:
                raise ValueError(
                    f"{t_source}/event_scope: must be one of {sorted(s.value for s in EventScope)}, "
                    f"got {event_scope_raw!r}"
                )

        once_per_turn = rt.get("once_per_turn", False)
        if not isinstance(once_per_turn, bool):
            raise ValueError(f"{t_source}/once_per_turn: must be a boolean, got {type(once_per_turn).__name__}")

        max_activations = rt.get("max_activations")
        if max_activations is not None:
            if isinstance(max_activations, bool):
                raise ValueError(f"{t_source}/max_activations: must be a positive integer, got bool")
            if not isinstance(max_activations, int) or max_activations <= 0:
                raise ValueError(
                    f"{t_source}/max_activations: must be a positive integer, got {max_activations!r}"
                )

        raw_ops = rt.get("operations", [])
        if not isinstance(raw_ops, list):
            raise ValueError(f"{t_source}: 'operations' must be a list")
        operations = tuple(
            ops_parser(
                op,
                f"{t_source}/operations[{idx}]",
                source_card_id,
                _allow_event_source=True,
            )
            for idx, op in enumerate(raw_ops)
        )
        _validate_target_keys(operations, t_source)
        conditions: tuple = ()
        raw_conds = rt.get("conditions")
        if raw_conds is not None:
            if not isinstance(raw_conds, list):
                raise ValueError(f"{t_source}: 'conditions' must be a list")
            conditions = tuple(
                _parse_condition(c, f"{t_source}/conditions[{j}]", source_card_id)
                for j, c in enumerate(raw_conds)
            )
        invalid_conditions = _check_target_conditions(conditions, t_source)
        if invalid_conditions:
            raise ValueError(
                f"{t_source}/conditions: emblem trigger conditions cannot "
                f"depend on a selected target: {sorted(invalid_conditions)}"
            )
        event_filter = _parse_event_card_filter(
            rt.get("event_filter"),
            t_source,
            source_card_id,
        )
        if event_filter is not None and trigger_name in {
            "turn_start",
            "turn_end",
            "death_batch_end",
        }:
            raise ValueError(
                f"{t_source}/event_filter: {trigger_name} has no card source"
            )
        if (
            event_filter is not None
            and (
                event_filter.enhanced is not None
                or event_filter.cost_changed is not None
            )
            and trigger_name != "card_played"
        ):
            raise ValueError(
                f"{t_source}/event_filter: enhanced and cost_changed are "
                "only valid for card_played"
            )
        triggers.append(EmblemTriggerRule(
            trigger=trigger_name,
            operations=operations,
            conditions=conditions,
            turn_scope=turn_scope,
            event_scope=event_scope,
            once_per_turn=once_per_turn,
            max_activations=max_activations,
            event_filter=event_filter,
        ))

    on_gain: tuple = ()
    raw_on_gain = raw.get("on_gain")
    if raw_on_gain is not None:
        if not isinstance(raw_on_gain, list):
            raise ValueError(f"{error_prefix}/on_gain: must be a list")
        on_gain = tuple(
            ops_parser(op, f"{error_prefix}/on_gain[{idx}]", source_card_id)
            for idx, op in enumerate(raw_on_gain)
        )
        _validate_target_keys(on_gain, f"{error_prefix}/on_gain")

    on_expire: tuple = ()
    raw_on_expire = raw.get("on_expire")
    if raw_on_expire is not None:
        if not isinstance(raw_on_expire, list):
            raise ValueError(f"{error_prefix}/on_expire: must be a list")
        on_expire = tuple(
            ops_parser(op, f"{error_prefix}/on_expire[{idx}]", source_card_id)
            for idx, op in enumerate(raw_on_expire)
        )
        _validate_target_keys(on_expire, f"{error_prefix}/on_expire")

    last_words: tuple = ()
    raw_last_words = raw.get("last_words")
    if raw_last_words is not None:
        if not isinstance(raw_last_words, list):
            raise ValueError(f"{error_prefix}/last_words: must be a list")
        last_words = tuple(
            ops_parser(op, f"{error_prefix}/last_words[{idx}]", source_card_id)
            for idx, op in enumerate(raw_last_words)
        )
        _validate_target_keys(last_words, f"{error_prefix}/last_words")

    return EmblemDefinition(
        emblem_id=emblem_id,
        source_card_id=source_card_id,
        stacking=stacking,
        countdown=countdown,
        triggers=tuple(triggers),
        on_gain=on_gain,
        on_expire=on_expire,
        last_words=last_words,
        passives=frozenset(passives),
    )
