from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import EffectKind, TargetKind, TurnEndDestroyTiming
from swb.engine.rule_effects.target import TargetFields


@dataclass(frozen=True, slots=True)
class DelayedFields:
    turn_end_ability_timing: TurnEndDestroyTiming | None
    turn_end_banish_timing: TurnEndDestroyTiming | None
    turn_end_destroy_timing: TurnEndDestroyTiming | None


def parse_delayed(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    target_fields: TargetFields,
) -> DelayedFields:
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    if kind is EffectKind.COPY_TO_HAND:
        if target not in {
            TargetKind.OWN_UNIT,
            TargetKind.ENEMY_UNIT,
            TargetKind.ANY_UNIT,
            TargetKind.OWN_BOARD,
            TargetKind.ENEMY_BOARD,
            TargetKind.ANY_BOARD,
            TargetKind.RANDOM_OWN_UNIT,
            TargetKind.RANDOM_ENEMY_UNIT,
            TargetKind.RANDOM_OWN_BOARD,
            TargetKind.RANDOM_ENEMY_BOARD,
            TargetKind.RANDOM_ENEMY_HAND,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: copy_to_hand "
                f"requires a board target, got {target.value!r}"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: copy_to_hand "
                "requires a non-negative integer cost-change amount"
            )
    if kind in {EffectKind.SUMMON_COPY, EffectKind.SUMMON_EXACT_COPY}:
        if target not in {
            TargetKind.SELF,
            TargetKind.OWN_UNIT,
            TargetKind.ENEMY_UNIT,
            TargetKind.ANY_UNIT,
            TargetKind.RANDOM_OWN_UNIT,
            TargetKind.RANDOM_ENEMY_UNIT,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: {kind.value} requires "
                f"a follower, self, or previous target, got {target.value!r}"
            )
    if kind is EffectKind.SUMMON_HAND_COPY and target is not TargetKind.OWN_HAND:
        raise ValueError(
            f"{source_file}/target card {card_id}: summon_hand_copy requires "
            f"own_hand, got {target.value!r}"
        )
    raw_turn_end_destroy_timing = raw.get("turn_end_destroy_timing")
    turn_end_destroy_timing = None
    if kind is EffectKind.GRANT_TURN_END_DESTROY:
        try:
            turn_end_destroy_timing = TurnEndDestroyTiming(
                raw_turn_end_destroy_timing
            )
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/turn_end_destroy_timing card {card_id}: "
                "grant_turn_end_destroy requires owner_turn or opponent_turn"
            ) from exc
        if target not in {
            TargetKind.SELF,
            TargetKind.EVENT_SOURCE,
            TargetKind.OWN_UNIT,
            TargetKind.ENEMY_UNIT,
            TargetKind.ANY_UNIT,
            TargetKind.OWN_BOARD,
            TargetKind.ENEMY_BOARD,
            TargetKind.ANY_BOARD,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "grant_turn_end_destroy requires a follower target"
            )
    elif raw_turn_end_destroy_timing is not None:
        raise ValueError(
            f"{source_file}/turn_end_destroy_timing card {card_id}: is only "
            "valid for grant_turn_end_destroy"
        )
    raw_turn_end_banish_timing = raw.get("turn_end_banish_timing")
    turn_end_banish_timing = None
    if kind is EffectKind.GRANT_TURN_END_BANISH:
        try:
            turn_end_banish_timing = TurnEndDestroyTiming(
                raw_turn_end_banish_timing
            )
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/turn_end_banish_timing card {card_id}: "
                "grant_turn_end_banish requires owner_turn or opponent_turn"
            ) from exc
        if target not in {
            TargetKind.SELF,
            TargetKind.EVENT_SOURCE,
            TargetKind.ATTACK_TARGET,
            TargetKind.OWN_UNIT,
            TargetKind.ENEMY_UNIT,
            TargetKind.ANY_UNIT,
            TargetKind.OWN_BOARD,
            TargetKind.ENEMY_BOARD,
            TargetKind.ANY_BOARD,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "grant_turn_end_banish requires a follower target"
            )
    elif raw_turn_end_banish_timing is not None:
        raise ValueError(
            f"{source_file}/turn_end_banish_timing card {card_id}: is only "
            "valid for grant_turn_end_banish"
        )
    raw_turn_end_ability_timing = raw.get("turn_end_ability_timing")
    turn_end_ability_timing = None
    if kind is EffectKind.GRANT_TURN_END_ABILITY:
        try:
            turn_end_ability_timing = TurnEndDestroyTiming(
                raw_turn_end_ability_timing
            )
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/turn_end_ability_timing card {card_id}: "
                "grant_turn_end_ability requires owner_turn or opponent_turn"
            ) from exc
    elif raw_turn_end_ability_timing is not None:
        raise ValueError(
            f"{source_file}/turn_end_ability_timing card {card_id}: is only "
            "valid for grant_turn_end_ability"
        )
    return DelayedFields(
        turn_end_ability_timing=turn_end_ability_timing,
        turn_end_banish_timing=turn_end_banish_timing,
        turn_end_destroy_timing=turn_end_destroy_timing,
    )
