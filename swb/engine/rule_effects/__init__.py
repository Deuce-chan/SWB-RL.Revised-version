from __future__ import annotations

from swb.engine.effects import EffectKind, EffectOperation
from swb.engine.faith import FaithAbilityStacking
from swb.engine.rule_effects.choices import parse_choices
from swb.engine.rule_effects.damage import validate_damage
from swb.engine.rule_effects.deck import parse_deck
from swb.engine.rule_effects.delayed import parse_delayed
from swb.engine.rule_effects.filters import parse_filters
from swb.engine.rule_effects.grants import parse_grants
from swb.engine.rule_effects.modifiers import parse_modifiers
from swb.engine.rule_effects.resources import parse_resources
from swb.engine.rule_effects.summon import parse_summon
from swb.engine.rule_effects.target import parse_target
from swb.engine.rule_numbers import _parse_optional_int


def _parse_operation(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    _depth: int = 0,
    *,
    _allow_event_source: bool = False,
    _allow_distributed_value: bool = False,
    _allow_hand_self: bool = False,
) -> EffectOperation:
    target_fields = parse_target(
        raw, source_file, card_id, _depth, _allow_event_source, _allow_distributed_value,
    )
    validate_damage(source_file, card_id, target_fields)
    grants_fields = parse_grants(raw, source_file, card_id, _depth, target_fields)
    modifiers_fields = parse_modifiers(raw, source_file, card_id, target_fields)
    summon_fields = parse_summon(raw, source_file, card_id, target_fields)
    resources_fields = parse_resources(
        raw, source_file, card_id, _depth, _allow_event_source, _allow_hand_self, target_fields,
    )
    deck_fields = parse_deck(raw, source_file, card_id, target_fields)
    delayed_fields = parse_delayed(raw, source_file, card_id, target_fields)
    filters_fields = parse_filters(
        raw, source_file, card_id, _allow_hand_self, deck_fields, target_fields,
    )
    choices_fields = parse_choices(
        raw, source_file, card_id, _depth, _allow_event_source, _allow_hand_self, target_fields, summon_fields,
    )
    return EffectOperation(
        kind=target_fields.kind,
        target=target_fields.target,
        amount=_parse_optional_int(target_fields.raw_amount, f"{source_file}/amount", card_id),
        secondary_amount=_parse_optional_int(
            target_fields.raw_secondary,
            f"{source_file}/secondary_amount",
            card_id,
        ),
        card_id=modifiers_fields.operation_card_id,
        card_ids=summon_fields.operation_card_ids,
        shuffle=summon_fields.shuffle,
        empty_deck_outcome=summon_fields.empty_deck_outcome,
        emblem_id=summon_fields.emblem_id,
        emblem_remove_mode=summon_fields.emblem_remove_mode if target_fields.kind is EffectKind.REMOVE_EMBLEM else "first",
        keyword=grants_fields.keyword,
        keywords=grants_fields.keywords,
        restriction=modifiers_fields.restriction,
        conditions=target_fields.conditions,
        amount_expr=target_fields.amount_expr,
        secondary_expr=target_fields.secondary_expr,
        mode=modifiers_fields.mode,
        leader_damage_mode=modifiers_fields.leader_damage_mode,
        duration=modifiers_fields.duration,
        set_attack=(
            target_fields.kind is EffectKind.SET_STATS
            and (raw.get("amount") is not None or raw.get("attack") is not None or target_fields.amount_expr is not None)
        ),
        set_health=(
            target_fields.kind is EffectKind.SET_STATS
            and (raw.get("secondary_amount") is not None or raw.get("health") is not None or target_fields.secondary_expr is not None)
        ),
        target_key=summon_fields.target_key,
        bind_successful_targets=summon_fields.bind_successful_targets,
        condition_target_key=summon_fields.condition_target_key,
        earth_rite_operations=resources_fields.earth_rite_ops,
        necromancy_operations=resources_fields.necromancy_ops,
        faith_id=(
            resources_fields.faith_id
            if target_fields.kind in {
                EffectKind.CONSUME_FAITH,
                EffectKind.GRANT_FAITH_ABILITY,
                EffectKind.GRANT_FAITH_MODE_SELECTION_BONUS,
                EffectKind.RANDOM_DISTRIBUTE,
            }
            else None
        ),
        faith_ability_id=(
            resources_fields.faith_ability_id
            if target_fields.kind is EffectKind.GRANT_FAITH_ABILITY
            else None
        ),
        faith_trigger=(
            resources_fields.faith_trigger if target_fields.kind is EffectKind.GRANT_FAITH_ABILITY else None
        ),
        faith_stacking=(
            resources_fields.faith_stacking
            if target_fields.kind is EffectKind.GRANT_FAITH_ABILITY
            else FaithAbilityStacking.UNIQUE.value
        ),
        faith_operations=resources_fields.faith_ops,
        graveyard_cost_max=deck_fields.graveyard_cost_max,
        graveyard_cost_min=deck_fields.graveyard_cost_min,
        graveyard_follower_only=filters_fields.graveyard_follower_only,
        graveyard_card_type=deck_fields.graveyard_card_type,
        deck_filter=filters_fields.deck_filter,
        deck_filter_cost_expr=filters_fields.deck_filter_cost_expr,
        hand_filter=filters_fields.hand_filter,
        history_filter=filters_fields.history_filter,
        distinct_card_names=filters_fields.distinct_card_names,
        highest_base_cost_only=filters_fields.highest_base_cost_only,
        board_filter=filters_fields.board_filter,
        candidate_extreme=target_fields.candidate_extreme,
        then_operations=choices_fields.then_ops,
        else_operations=choices_fields.else_ops,
        choose_one_options=choices_fields.choose_one_options,
        choose_count=choices_fields.choose_count,
        optional_prompt=choices_fields.optional_prompt,
        optional_operations=choices_fields.optional_ops,
        repeat_operations=choices_fields.repeat_ops,
        granted_operations=grants_fields.granted_ops,
        random_choice_options=choices_fields.random_choice_options,
        random_choice_history_key=choices_fields.random_choice_history_key,
        random_distribution_operations=choices_fields.random_distribution_ops,
        requires_target=summon_fields.requires_target,
        requires_full_target_count=summon_fields.requires_full_target_count,
        target_count=target_fields.target_count,
        target_count_expr=target_fields.target_count_expr,
        allow_duplicate_targets=target_fields.allow_duplicate_targets,
        exclude_source=target_fields.exclude_source,
        exclude_attack_target=target_fields.exclude_attack_target,
        exclude_bound_key=raw.get("exclude_bound_key"),
        include_leader=target_fields.include_leader,
        turn_end_destroy_timing=delayed_fields.turn_end_destroy_timing,
        turn_end_banish_timing=delayed_fields.turn_end_banish_timing,
        turn_end_ability_timing=delayed_fields.turn_end_ability_timing,
    )
