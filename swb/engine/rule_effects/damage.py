from __future__ import annotations

from swb.engine.effects import EffectKind, MAX_REPEAT_COUNT, TargetKind
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_numbers import _parse_non_negative_int


def validate_damage(
    source_file: str,
    card_id: int,
    target_fields: TargetFields,
) -> None:
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    if kind is EffectKind.COPY_LEFTMOST_HAND_TO_HAND:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "copy_leftmost_hand_to_hand requires own_leader"
            )
        if (
            not isinstance(raw_amount, int)
            or isinstance(raw_amount, bool)
            or raw_amount < 1
            or raw_amount > MAX_REPEAT_COUNT
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "copy_leftmost_hand_to_hand requires an integer from 1 to "
                f"{MAX_REPEAT_COUNT}"
            )

    if kind is EffectKind.COPY_RANDOM_ENEMY_DECK_TO_HAND:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "copy_random_enemy_deck_to_hand requires own_leader"
            )
        if (
            not isinstance(raw_amount, int)
            or isinstance(raw_amount, bool)
            or raw_amount < 1
            or raw_amount > MAX_REPEAT_COUNT
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "copy_random_enemy_deck_to_hand requires an integer from 1 "
                f"to {MAX_REPEAT_COUNT}"
            )

    if kind is EffectKind.HEAL_UNIT_AND_LEADER:
        if target not in {
            TargetKind.SELF,
            TargetKind.EVENT_SOURCE,
            TargetKind.OWN_UNIT,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "heal_unit_and_leader requires an allied follower target"
            )
        if raw_amount is None or isinstance(raw_amount, bool):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "heal_unit_and_leader requires a non-negative amount or "
                "expression"
            )
        if not isinstance(raw_amount, dict):
            _parse_non_negative_int(
                raw_amount,
                f"{source_file}/amount",
                card_id,
            )

    if kind is EffectKind.BANISH_DECK_DUPLICATES:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "banish_deck_duplicates requires own_leader"
            )
        if raw_amount is not None:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "banish_deck_duplicates does not accept amount"
            )

    if kind is EffectKind.TRANSFORM_HAND_FROM_RANDOM_ENEMY_DECK:
        if target is not TargetKind.OWN_HAND:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "transform_hand_from_random_enemy_deck requires own_hand"
            )
        if raw_amount is not None:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "transform_hand_from_random_enemy_deck does not accept amount"
            )

    if kind is EffectKind.TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK:
        if target is not TargetKind.ALL_OWN_UNITS:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "transform_board_from_random_own_deck requires all_own_units"
            )
        if raw_amount is not None:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "transform_board_from_random_own_deck does not accept amount"
            )

    if kind is EffectKind.TRANSFORM_DECK_CARDS:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "transform_deck_cards requires own_leader"
            )
        if raw_amount is not None:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "transform_deck_cards does not accept amount"
            )

    if kind is EffectKind.CHANGE_MAX_MANA:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file}/target card {card_id}: change_max_mana "
                "requires a leader target"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount == 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: change_max_mana "
                "requires a non-zero integer amount"
            )

    if kind in {
        EffectKind.SET_LEADER_MAX_HEALTH,
        EffectKind.CHANGE_LEADER_MAX_HEALTH,
    }:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                f"{kind.value} requires a leader target"
            )
        if not (
            kind is EffectKind.SET_LEADER_MAX_HEALTH
            and target is TargetKind.ENEMY_LEADER
            and raw_amount == {"type": "half_opponent_max_health_rounded_up"}
        ) and (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or (
                kind is EffectKind.SET_LEADER_MAX_HEALTH
                and raw_amount < 1
            )
            or (
                kind is EffectKind.CHANGE_LEADER_MAX_HEALTH
                and raw_amount == 0
            )
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"{kind.value} requires "
                + (
                    "a positive integer amount"
                    if kind is EffectKind.SET_LEADER_MAX_HEALTH
                    else "a non-zero integer amount"
                )
            )
