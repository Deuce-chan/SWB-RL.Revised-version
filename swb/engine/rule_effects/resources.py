from __future__ import annotations

from dataclasses import dataclass
from swb.engine.effects import EffectKind, EffectOperation, TargetKind
from swb.engine.faith import FaithAbilityStacking, FaithTrigger
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_numbers import _parse_non_negative_int
from swb.engine.rule_targets import _expression_depends_on_target, _validate_target_keys


@dataclass(frozen=True, slots=True)
class ResourcesFields:
    earth_rite_ops: tuple[EffectOperation, ...]
    faith_ability_id: str | None
    faith_id: str | None
    faith_ops: tuple[EffectOperation, ...]
    faith_stacking: str
    faith_trigger: str | None
    necromancy_ops: tuple[EffectOperation, ...]


def parse_resources(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    _depth: int,
    _allow_event_source: bool,
    _allow_hand_self: bool,
    target_fields: TargetFields,
) -> ResourcesFields:
    from swb.engine.rule_effects import _parse_operation

    amount_expr = target_fields.amount_expr
    error_prefix = target_fields.error_prefix
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    if kind in {
        EffectKind.RESTORE_EVOLUTION_POINTS,
        EffectKind.RESTORE_SUPER_EVOLUTION_POINTS,
    }:
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: {kind.value} requires "
                f"own_leader, got {target.value!r}"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount <= 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: {kind.value} "
                f"requires a positive integer amount, got {raw_amount!r}"
            )

    earth_rite_ops: tuple = ()
    if kind is EffectKind.EARTH_RITE:
        raw_inner = raw.get("operations")
        if not isinstance(raw_inner, list) or len(raw_inner) == 0:
            raise ValueError(
                f"{source_file} card {card_id}: "
                "EARTH_RITE requires non-empty 'operations' list"
            )
        earth_rite_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/operations[{i}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for i, op in enumerate(raw_inner)
        )
        _validate_target_keys(
            earth_rite_ops,
            f"{source_file} card {card_id} (earth_rite)",
            allow_undefined_external_bindings=True,
        )

    if kind in (EffectKind.ADD_EARTH_SIGILS, EffectKind.EARTH_RITE, EffectKind.CONSUME_EVIDENCE):
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount <= 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: {kind.value} "
                f"requires a positive integer amount, got {raw_amount!r}"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: {kind.value} "
                "requires target 'own_leader'"
            )

    faith_ops: tuple = ()
    faith_id = raw.get("faith_id")
    faith_ability_id = raw.get("ability_id")
    faith_trigger = raw.get("faith_trigger")
    faith_stacking = raw.get("stacking", FaithAbilityStacking.UNIQUE.value)
    if kind is EffectKind.CONSUME_FAITH:
        if not isinstance(faith_id, str) or not faith_id:
            raise ValueError(
                f"{source_file}/faith_id card {card_id}: "
                "consume_faith requires a non-empty faith_id"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount <= 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: consume_faith "
                f"requires a positive integer amount, got {raw_amount!r}"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: consume_faith "
                "requires target 'own_leader'"
            )
        raw_inner = raw.get("operations")
        if not isinstance(raw_inner, list) or not raw_inner:
            raise ValueError(
                f"{source_file} card {card_id}: consume_faith requires "
                "a non-empty operations list"
            )
        faith_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/operations[{i}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for i, op in enumerate(raw_inner)
        )
        _validate_target_keys(
            faith_ops,
            f"{source_file} card {card_id} (consume_faith)",
        )
    elif kind is EffectKind.GRANT_FAITH_ABILITY:
        if not isinstance(faith_id, str) or not faith_id:
            raise ValueError(
                f"{source_file}/faith_id card {card_id}: "
                "grant_faith_ability requires a non-empty faith_id"
            )
        if not isinstance(faith_ability_id, str) or not faith_ability_id:
            raise ValueError(
                f"{source_file}/ability_id card {card_id}: "
                "grant_faith_ability requires a non-empty ability_id"
            )
        try:
            faith_trigger = FaithTrigger(faith_trigger).value
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/faith_trigger card {card_id}: invalid Faith trigger"
            ) from exc
        try:
            faith_stacking = FaithAbilityStacking(faith_stacking).value
        except (TypeError, ValueError) as exc:
            raise ValueError(
                f"{source_file}/stacking card {card_id}: invalid Faith stacking policy"
            ) from exc
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: grant_faith_ability "
                "requires target 'own_leader'"
            )
        raw_inner = raw.get("operations")
        if not isinstance(raw_inner, list) or not raw_inner:
            raise ValueError(
                f"{source_file} card {card_id}: grant_faith_ability requires "
                "a non-empty operations list"
            )
        faith_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/operations[{i}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for i, op in enumerate(raw_inner)
        )
        _validate_target_keys(
            faith_ops,
            f"{source_file} card {card_id} (grant_faith_ability)",
        )
    elif kind is EffectKind.GRANT_FAITH_MODE_SELECTION_BONUS:
        if not isinstance(faith_id, str) or not faith_id:
            raise ValueError(
                f"{source_file}/faith_id card {card_id}: "
                "grant_faith_mode_selection_bonus requires a non-empty faith_id"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount <= 0
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "grant_faith_mode_selection_bonus requires a positive integer"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "grant_faith_mode_selection_bonus requires target 'own_leader'"
            )
        unknown_bonus_keys = set(raw) - {
            "kind",
            "target",
            "faith_id",
            "amount",
            "conditions",
        }
        if unknown_bonus_keys:
            raise ValueError(
                f"{error_prefix}: grant_faith_mode_selection_bonus has "
                f"unknown fields {sorted(unknown_bonus_keys)}"
            )
    elif kind is EffectKind.RANDOM_DISTRIBUTE:
        if not isinstance(faith_id, str) or not faith_id:
            raise ValueError(
                f"{source_file}/faith_id card {card_id}: "
                "random_distribute requires a non-empty faith_id"
            )
        if target is not TargetKind.OWN_LEADER:
            raise ValueError(
                f"{source_file}/target card {card_id}: random_distribute "
                "requires target 'own_leader'"
            )
    elif any(
        value is not None
        for value in (faith_id, faith_ability_id, faith_trigger)
    ) or "stacking" in raw:
        raise ValueError(
            f"{source_file} card {card_id}: Faith ability fields are only valid "
            "for consume_faith, grant_faith_ability, "
            "grant_faith_mode_selection_bonus, or random_distribute"
        )

    necromancy_ops: tuple = ()
    if kind is EffectKind.NECROMANCY:
        raw_inner = raw.get("operations")
        if not isinstance(raw_inner, list) or len(raw_inner) == 0:
            raise ValueError(
                f"{source_file} card {card_id}: "
                f"NECROMANCY requires non-empty 'operations' list"
            )
        necromancy_ops = tuple(
            _parse_operation(
                op,
                f"{source_file}/operations[{i}]",
                card_id,
                _depth + 1,
                _allow_event_source=_allow_event_source,
                _allow_hand_self=_allow_hand_self,
            )
            for i, op in enumerate(raw_inner)
        )
        # validate nested target bindings
        _validate_target_keys(necromancy_ops, f"{source_file} card {card_id} (necromancy)")
        if raw_amount is None or raw_amount is True or raw_amount is False:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"NECROMANCY requires a non-negative integer amount, got {raw_amount!r}"
            )
        if not isinstance(raw_amount, (int, float)) or raw_amount < 0:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"NECROMANCY amount must be a non-negative integer, got {raw_amount!r}"
            )
        if isinstance(raw_amount, float) and raw_amount != int(raw_amount):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"NECROMANCY amount must be an integer, got {raw_amount!r}"
            )

    if kind is EffectKind.REANIMATE:
        if raw_amount is None or isinstance(raw_amount, bool):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"REANIMATE requires a non-negative integer amount, got {raw_amount!r}"
            )
        if not isinstance(raw_amount, (int, float)) or raw_amount < 0:
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"REANIMATE amount must be a non-negative integer, got {raw_amount!r}"
            )
        if isinstance(raw_amount, float) and raw_amount != int(raw_amount):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"REANIMATE amount must be an integer, got {raw_amount!r}"
            )

    if kind is EffectKind.ADD_COMBO:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file} card {card_id}: add_combo requires own_leader "
                f"or enemy_leader target, got {target.value!r}"
            )
        if raw_amount is None or isinstance(raw_amount, dict):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                f"add_combo requires a non-negative integer amount"
            )
        _parse_non_negative_int(raw_amount, f"{source_file}/amount", card_id)

    if kind is EffectKind.ADD_SHADOWS:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file} card {card_id}: add_shadows requires "
                f"own_leader or enemy_leader target, got {target.value!r}"
            )
        if raw_amount is None or isinstance(raw_amount, bool):
            raise ValueError(
                f"{source_file}/amount card {card_id}: add_shadows requires "
                "a non-negative integer or expression"
            )
        if isinstance(raw_amount, dict):
            if amount_expr is None or _expression_depends_on_target(amount_expr):
                raise ValueError(
                    f"{source_file}/amount card {card_id}: add_shadows "
                    "expression cannot depend on a selected target"
                )
        else:
            _parse_non_negative_int(
                raw_amount,
                f"{source_file}/amount",
                card_id,
            )

    if kind is EffectKind.ADD_UNION_BURST_GAUGE:
        if target not in {
            TargetKind.OWN_HAND,
            TargetKind.RANDOM_OWN_HAND,
            TargetKind.ALL_OWN_HAND,
            TargetKind.PREVIOUS_TARGET,
        }:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "add_union_burst_gauge requires an own-hand target"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or isinstance(raw_amount, dict)
            or not isinstance(raw_amount, int)
            or raw_amount < 1
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "add_union_burst_gauge requires a positive integer"
            )
    return ResourcesFields(
        earth_rite_ops=earth_rite_ops,
        faith_ability_id=faith_ability_id,
        faith_id=faith_id,
        faith_ops=faith_ops,
        faith_stacking=faith_stacking,
        faith_trigger=faith_trigger,
        necromancy_ops=necromancy_ops,
    )
