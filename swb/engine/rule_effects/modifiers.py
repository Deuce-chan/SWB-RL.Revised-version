from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import (
    CostChangeMode,
    EffectKind,
    LeaderDamageMode,
    ModifierDuration,
    TargetKind,
)
from swb.engine.rule_effects.target import TargetFields


@dataclass(frozen=True, slots=True)
class ModifiersFields:
    duration: ModifierDuration
    leader_damage_mode: LeaderDamageMode
    mode: CostChangeMode | None
    operation_card_id: int | None
    restriction: str | None


def parse_modifiers(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    target_fields: TargetFields,
) -> ModifiersFields:
    error_prefix = target_fields.error_prefix
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    if kind is EffectKind.REPLAY_SOURCE_FANFARE:
        unknown_replay_keys = set(raw) - {"kind", "target", "conditions"}
        if unknown_replay_keys:
            raise ValueError(
                f"{error_prefix}: replay_source_fanfare has unknown fields "
                f"{sorted(unknown_replay_keys)}"
            )
        if target is not TargetKind.SELF:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "replay_source_fanfare requires target 'self'"
            )

    restriction = raw.get("restriction")
    if kind in (
        EffectKind.ADD_ATTACK_RESTRICTION,
        EffectKind.REMOVE_ATTACK_RESTRICTION,
        EffectKind.ADD_TARGETING_RESTRICTION,
        EffectKind.REMOVE_TARGETING_RESTRICTION,
    ):
        if not isinstance(restriction, str) or not restriction:
            raise ValueError(
                f"{source_file}/restriction card {card_id}: "
                f"'{kind.value}' requires a non-empty restriction"
            )
        from swb.engine.state import AttackRestriction, TargetingRestriction
        valid_attack = set(r.value for r in AttackRestriction)
        valid_targeting = set(r.value for r in TargetingRestriction)
        if kind in (EffectKind.ADD_ATTACK_RESTRICTION, EffectKind.REMOVE_ATTACK_RESTRICTION):
            if restriction not in valid_attack:
                raise ValueError(
                    f"{source_file}/restriction card {card_id}: "
                    f"unknown attack restriction {restriction!r}"
                )
        else:
            if restriction not in valid_targeting:
                raise ValueError(
                    f"{source_file}/restriction card {card_id}: "
                    f"unknown targeting restriction {restriction!r}"
                )

    mode = None
    if kind in {
        EffectKind.CHANGE_COST,
        EffectKind.CHANGE_DECK_COST,
        EffectKind.COPY_TO_HAND,
    } or (
        kind in {EffectKind.TRANSFORM, EffectKind.ADD_CARD}
        and "mode" in raw
    ):
        raw_mode = raw.get("mode", CostChangeMode.ADD.value)
        try:
            mode = CostChangeMode(raw_mode)
        except ValueError as exc:
            raise ValueError(
                f"{source_file}/mode card {card_id}: invalid cost mode "
                f"{raw_mode!r}"
            ) from exc

    leader_damage_mode = LeaderDamageMode.ADDITIVE
    if kind is EffectKind.ADD_LEADER_DAMAGE_MODIFIER:
        raw_leader_damage_mode = raw.get(
            "damage_mode",
            LeaderDamageMode.ADDITIVE.value,
        )
        try:
            leader_damage_mode = LeaderDamageMode(raw_leader_damage_mode)
        except ValueError as exc:
            raise ValueError(
                f"{source_file}/damage_mode card {card_id}: invalid leader "
                f"damage mode {raw_leader_damage_mode!r}"
            ) from exc
        if (
            leader_damage_mode is LeaderDamageMode.SET_ZERO_IF_POSITIVE
            and raw_amount != 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "set_zero_if_positive requires amount 0"
            )
    elif "damage_mode" in raw:
        raise ValueError(
            f"{source_file}/damage_mode card {card_id}: damage_mode is only "
            "valid for add_leader_damage_modifier"
        )

    if kind is EffectKind.CHANGE_DECK_COST:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: change_deck_cost "
                "requires target 'own_leader'"
            )
        if mode is CostChangeMode.HALVE_ROUND_UP:
            if "amount" in raw:
                raise ValueError(
                    f"{source_file}/amount card {card_id}: halve_round_up "
                    "derives its value from each card's current cost"
                )
        elif (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: change_deck_cost "
                "requires a non-negative integer amount"
            )
    if (
        kind is EffectKind.CHANGE_COST
        and mode is CostChangeMode.HALVE_ROUND_UP
        and "amount" in raw
    ):
        raise ValueError(
            f"{source_file}/amount card {card_id}: halve_round_up derives "
            "its value from the card's current cost"
        )
    if kind is EffectKind.BANISH_SAME_NAME:
        if target is not TargetKind.PREVIOUS_TARGET:
            raise ValueError(
                f"{source_file}/target card {card_id}: banish_same_name "
                "requires target 'previous_target'"
            )
    if kind is EffectKind.ADD_CARD:
        if "amount" in raw and "mode" not in raw:
            raise ValueError(
                f"{source_file}/amount card {card_id}: add_card cost "
                "changes require an explicit mode"
            )
        if "mode" in raw and (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: add_card cost "
                "changes require a non-negative integer amount"
            )
    if kind is EffectKind.TRANSFORM and "mode" in raw:
        if target not in {
            TargetKind.OWN_HAND,
            TargetKind.RANDOM_OWN_HAND,
            TargetKind.ALL_OWN_HAND,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: transform cost fields "
                "require an own-hand target"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: transform cost fields "
                "require a non-negative integer amount"
            )

    raw_duration = raw.get("duration", ModifierDuration.PERMANENT.value)
    try:
        duration = ModifierDuration(raw_duration)
    except ValueError as exc:
        raise ValueError(
            f"{source_file}/duration card {card_id}: invalid duration "
            f"{raw_duration!r}"
        ) from exc
    if (
        kind is EffectKind.CHANGE_DECK_COST
        and duration is not ModifierDuration.PERMANENT
    ):
        raise ValueError(
            f"{source_file}/duration card {card_id}: change_deck_cost "
            "currently requires permanent duration"
        )

    operation_card_id = raw.get("card_id")
    if kind in (
        EffectKind.SUMMON,
        EffectKind.ADD_CARD,
        EffectKind.ADD_CARD_TO_DECK,
        EffectKind.TRANSFORM,
        EffectKind.TRANSFORM_DECK_CARDS,
    ):
        if operation_card_id is None:
            raise ValueError(
                f"{source_file}/card_id card {card_id}: "
                f"'{kind.value}' requires card_id"
            )
        try:
            operation_card_id = int(operation_card_id)
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/card_id card {card_id}: expected an integer"
            ) from exc
    if kind is EffectKind.SUMMON and target not in {
        TargetKind.OWN_LEADER,
        TargetKind.ENEMY_LEADER,
    }:
        raise ValueError(
            f"{source_file}/target card {card_id}: summon requires "
            "a leader target"
        )
    if kind is EffectKind.ADD_CARD_TO_DECK and target is not TargetKind.OWN_LEADER:
        raise ValueError(
            f"{source_file}/target card {card_id}: add_card_to_deck requires "
            "target 'own_leader'"
        )
    return ModifiersFields(
        duration=duration,
        leader_damage_mode=leader_damage_mode,
        mode=mode,
        operation_card_id=operation_card_id,
        restriction=restriction,
    )
