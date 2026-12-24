from __future__ import annotations

from dataclasses import dataclass
from swb.engine.abilities import RUNTIME_UNIT_KEYWORDS, normalize_keyword_name
from swb.engine.effects import EffectKind, EffectOperation, TargetKind
from swb.engine.rule_effects.target import TargetFields
from swb.engine.rule_targets import _validate_target_keys


@dataclass(frozen=True, slots=True)
class GrantsFields:
    granted_ops: tuple[EffectOperation, ...]
    keyword: str | None
    keywords: tuple[str, ...]


def parse_grants(
    raw: dict[str, object],
    source_file: str,
    card_id: int,
    _depth: int,
    target_fields: TargetFields,
) -> GrantsFields:
    from swb.engine.rule_effects import _parse_operation

    error_prefix = target_fields.error_prefix
    kind = target_fields.kind
    raw_amount = target_fields.raw_amount
    target = target_fields.target
    keyword = raw.get("keyword")
    if kind in (EffectKind.ADD_KEYWORD, EffectKind.REMOVE_KEYWORD):
        if not isinstance(keyword, str) or not keyword:
            raise ValueError(
                f"{source_file}/keyword card {card_id}: "
                f"'{kind.value}' requires a keyword"
            )
        try:
            keyword = normalize_keyword_name(keyword, strict=True)
        except ValueError as exc:
            raise ValueError(
                f"{source_file}/keyword card {card_id}: {exc}"
            ) from exc
        if keyword not in RUNTIME_UNIT_KEYWORDS:
            raise ValueError(
                f"{source_file}/keyword card {card_id}: keyword "
                f"{keyword!r} is not a supported runtime unit keyword"
            )
    raw_keywords = raw.get("keywords")
    keywords: tuple[str, ...] = ()
    if kind is EffectKind.ADD_RANDOM_KEYWORDS:
        follower_targets = {
            TargetKind.SELF,
            TargetKind.EVENT_SOURCE,
            TargetKind.OWN_UNIT,
            TargetKind.ENEMY_UNIT,
            TargetKind.ANY_UNIT,
            TargetKind.RANDOM_OWN_UNIT,
            TargetKind.RANDOM_ENEMY_UNIT,
            TargetKind.ALL_OWN_UNITS,
            TargetKind.ALL_ENEMY_UNITS,
            TargetKind.ALL_UNITS,
            TargetKind.PREVIOUS_TARGET,
        }
        if target not in follower_targets:
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "add_random_keywords requires a follower target"
            )
        if (
            not isinstance(raw_keywords, list)
            or not raw_keywords
        ):
            raise ValueError(
                f"{source_file}/keywords card {card_id}: "
                "add_random_keywords requires a non-empty list"
            )
        parsed_keywords: list[str] = []
        for index, raw_keyword in enumerate(raw_keywords):
            if not isinstance(raw_keyword, str) or not raw_keyword:
                raise ValueError(
                    f"{source_file}/keywords[{index}] card {card_id}: "
                    "must be a non-empty string"
                )
            try:
                canonical = normalize_keyword_name(raw_keyword, strict=True)
            except ValueError as exc:
                raise ValueError(
                    f"{source_file}/keywords[{index}] card {card_id}: {exc}"
                ) from exc
            if canonical not in RUNTIME_UNIT_KEYWORDS:
                raise ValueError(
                    f"{source_file}/keywords[{index}] card {card_id}: "
                    f"keyword {canonical!r} is not a supported runtime unit keyword"
                )
            parsed_keywords.append(canonical)
        if len(parsed_keywords) != len(set(parsed_keywords)):
            raise ValueError(
                f"{source_file}/keywords card {card_id}: "
                "must not contain duplicate normalized keywords"
            )
        if (
            not isinstance(raw_amount, int)
            or isinstance(raw_amount, bool)
            or raw_amount < 1
            or raw_amount > len(parsed_keywords)
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "add_random_keywords requires a positive integer no greater "
                "than the keyword candidate count"
            )
        keywords = tuple(parsed_keywords)
    elif raw_keywords is not None:
        raise ValueError(
            f"{source_file}/keywords card {card_id}: is only valid for "
            "add_random_keywords"
        )

    granted_ops: tuple[EffectOperation, ...] = ()
    grantable_follower_targets = {
        TargetKind.SELF,
        TargetKind.EVENT_SOURCE,
        TargetKind.OWN_UNIT,
        TargetKind.ENEMY_UNIT,
        TargetKind.ANY_UNIT,
        TargetKind.RANDOM_OWN_UNIT,
        TargetKind.RANDOM_ENEMY_UNIT,
        TargetKind.RANDOM_ANY_UNIT,
        TargetKind.ALL_OWN_UNITS,
        TargetKind.ALL_ENEMY_UNITS,
        TargetKind.ALL_UNITS,
        TargetKind.OWN_HAND,
        TargetKind.PREVIOUS_TARGET,
    }
    if kind in {
        EffectKind.GRANT_LAST_WORDS,
        EffectKind.GRANT_TURN_END_ABILITY,
        EffectKind.GRANT_EFFECT_DESTROY_IMMUNITY,
    } and target not in grantable_follower_targets:
        raise ValueError(
            f"{source_file}/target card {card_id}: {kind.value} "
            "requires a follower target"
        )
    if kind in {
        EffectKind.GRANT_LAST_WORDS,
        EffectKind.GRANT_TURN_END_ABILITY,
    }:
        if kind is EffectKind.GRANT_TURN_END_ABILITY:
            expected_keys = {
                "kind",
                "target",
                "operations",
                "conditions",
                "target_key",
                "turn_end_ability_timing",
            }
            unknown_grant_keys = set(raw) - expected_keys
            if unknown_grant_keys:
                raise ValueError(
                    f"{error_prefix}: {kind.value} has unknown fields "
                    f"{sorted(unknown_grant_keys)}"
                )
        raw_inner = raw.get("operations")
        if not isinstance(raw_inner, list) or not raw_inner:
            raise ValueError(
                f"{source_file} card {card_id}: {kind.value} requires "
                "a non-empty operations list"
            )
        granted_ops = tuple(
            _parse_operation(
                operation,
                f"{source_file}/operations[{index}]",
                card_id,
                _depth + 1,
                _allow_event_source=False,
                _allow_hand_self=False,
            )
            for index, operation in enumerate(raw_inner)
        )
        _validate_target_keys(
            granted_ops,
            f"{source_file} card {card_id} ({kind.value})",
        )

    if kind in {
        EffectKind.REMOVE_ALL_ABILITIES,
        EffectKind.REMOVE_LAST_WORDS,
    } and target not in (
        TargetKind.SELF,
        TargetKind.EVENT_SOURCE,
        TargetKind.OWN_UNIT,
        TargetKind.ENEMY_UNIT,
        TargetKind.ANY_UNIT,
        TargetKind.RANDOM_OWN_UNIT,
        TargetKind.RANDOM_ENEMY_UNIT,
        TargetKind.ALL_OWN_UNITS,
        TargetKind.ALL_ENEMY_UNITS,
        TargetKind.ALL_UNITS,
        TargetKind.PREVIOUS_TARGET,
    ):
        raise ValueError(
            f"{source_file}/target card {card_id}: {kind.value} "
            "requires a follower target"
        )
    if kind is EffectKind.GRANT_ATTACKS_PER_TURN:
        if target not in (
            TargetKind.SELF,
            TargetKind.EVENT_SOURCE,
            TargetKind.OWN_UNIT,
            TargetKind.ENEMY_UNIT,
            TargetKind.ANY_UNIT,
            TargetKind.RANDOM_OWN_UNIT,
            TargetKind.RANDOM_ENEMY_UNIT,
            TargetKind.ALL_OWN_UNITS,
            TargetKind.ALL_ENEMY_UNITS,
            TargetKind.ALL_UNITS,
            TargetKind.PREVIOUS_TARGET,
        ):
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "grant_attacks_per_turn requires a follower target"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 1
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "grant_attacks_per_turn requires a positive integer amount"
            )
    if kind is EffectKind.ADD_LEADER_DAMAGE_MODIFIER:
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "add_leader_damage_modifier requires a leader target"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "add_leader_damage_modifier requires an integer amount"
            )
    if kind is EffectKind.ADD_LEADER_BARRIER:
        unknown_barrier_keys = set(raw) - {
            "kind", "target", "amount", "conditions",
        }
        if unknown_barrier_keys:
            raise ValueError(
                f"{error_prefix}: add_leader_barrier has unknown fields "
                f"{sorted(unknown_barrier_keys)}"
            )
        if target not in (TargetKind.OWN_LEADER, TargetKind.ENEMY_LEADER):
            raise ValueError(
                f"{source_file}/target card {card_id}: "
                "add_leader_barrier requires a leader target"
            )
        if (
            raw_amount is None
            or isinstance(raw_amount, bool)
            or not isinstance(raw_amount, int)
            or raw_amount < 1
        ):
            raise ValueError(
                f"{source_file}/amount card {card_id}: "
                "add_leader_barrier requires a positive integer amount"
            )
    return GrantsFields(
        granted_ops=granted_ops,
        keyword=keyword,
        keywords=keywords,
    )
