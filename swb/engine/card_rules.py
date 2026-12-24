from __future__ import annotations

from pathlib import Path
from swb.engine.abilities import RUNTIME_UNIT_KEYWORDS, normalize_keyword_name
from swb.engine.effects import ConditionType, EffectOperation, ExprType, TargetKind
from swb.engine.emblem import EmblemDefinition
from swb.engine.events import EventType
from swb.engine.faith import FaithDefinition
from swb.engine.japanese_rules import normalize_printed_operations
from swb.engine.listeners import CardListenerDefinition
from swb.engine.play_modes import (
    MAX_SPECIAL_MODES_PER_CARD,
    PlayModeDefinition,
    validate_play_mode_definition,
    validate_runtime_play_mode,
)
from swb.engine.rule_conditions import _parse_condition
from swb.engine.rule_definitions import (
    _condition_reads_spellboost,
    _expr_reads_spellboost,
    _parse_activation_definition,
    _parse_faith_definition,
    _parse_fusion_definition,
    _parse_intrinsic_keyword_definition,
    _parse_invocation_definition,
    _parse_passive,
    _parse_union_burst_definition,
    _parse_vanilla_card_definition,
    _reads_spellboost,
    _validate_emblem_references,
    _validate_passives,
)
from swb.engine.rule_effects import _parse_operation
from swb.engine.rule_expressions import _expression_contains_type, _parse_expression
from swb.engine.rule_filters import _parse_board_filter, _parse_hand_filter
from swb.engine.rule_listeners import (
    _parse_emblem_definition,
    _parse_event_card_filter,
    _parse_listener_definition,
)
from swb.engine.rule_numbers import _parse_non_negative_int, _parse_optional_int
from swb.engine.rule_targets import (
    _check_source_conditions,
    _check_target_conditions,
    _expression_binding_keys,
    _expression_binding_requires_single,
    _expression_depends_on_target,
    _iter_nested_operations,
    _operation_produces_output_binding,
    _operations_use_target,
    _reject_unsupported_preselected_target_fields,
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
from swb.engine.rule_loader import read_document
from swb.engine.rule_validation import sibling_card_ids
from swb.engine.union_burst import UnionBurstDefinition, UnionBurstKind


class RuleBook:
    def __init__(
        self,
        rules: tuple[CardRule, ...] = (),
        passives: tuple[CardPassive, ...] = (),
        play_modes: dict[int, tuple[PlayModeDefinition, ...]] | None = None,
        emblem_defs: dict[str, EmblemDefinition] | None = None,
        fusion_defs: dict[int, FusionDefinition] | None = None,
        invocation_defs: dict[int, InvocationDefinition] | None = None,
        activation_defs: dict[int, ActivationDefinition] | None = None,
        faith_defs: dict[int, FaithDefinition] | None = None,
        union_burst_defs: dict[int, tuple[UnionBurstDefinition, ...]] | None = None,
        listener_defs: dict[int, tuple[CardListenerDefinition, ...]] | None = None,
        intrinsic_keyword_defs: dict[int, tuple[str, ...]] | None = None,
        vanilla_card_ids: frozenset[int] | set[int] | None = None,
    ):
        self._rules: dict[tuple[int, Trigger], tuple[EffectOperation, ...]] = {}
        for rule in rules:
            if (
                rule.trigger not in {Trigger.ATTACK, Trigger.CLASH}
                and _operations_use_target(
                    rule.operations,
                    TargetKind.ATTACK_TARGET,
                )
            ):
                raise ValueError(
                    f"card {rule.card_id}: attack_target is only valid for "
                    f"the {Trigger.ATTACK.value!r} or "
                    f"{Trigger.CLASH.value!r} trigger"
                )
            key = (rule.card_id, rule.trigger)
            if key in self._rules:
                raise ValueError(
                    f"duplicate rule for card {rule.card_id} trigger "
                    f"{rule.trigger.value!r}"
                )
            self._rules[key] = rule.operations
        self._countdowns = {
            rule.card_id: rule.countdown
            for rule in rules
            if rule.countdown is not None
        }
        self._passives: dict[int, list[CardPassive]] = {}
        for p in passives:
            self._passives.setdefault(p.card_id, []).append(p)
        self._play_modes: dict[int, tuple[PlayModeDefinition, ...]] = play_modes or {}
        for card_id, modes in self._play_modes.items():
            if len(modes) > MAX_SPECIAL_MODES_PER_CARD:
                raise ValueError(
                    f"card {card_id}: has {len(modes)} play modes, "
                    f"maximum is {MAX_SPECIAL_MODES_PER_CARD}"
                )
            seen: set[str] = set()
            for m in modes:
                validate_runtime_play_mode(
                    m, f"card {card_id}/play_modes/{m.mode_id}"
                )
                if m.mode_id in seen:
                    raise ValueError(
                        f"card {card_id}: duplicate play mode id {m.mode_id!r}"
                    )
                seen.add(m.mode_id)
        self._emblem_defs: dict[str, EmblemDefinition] = emblem_defs or {}
        self._fusion_defs: dict[int, FusionDefinition] = fusion_defs or {}
        self._invocation_defs: dict[int, InvocationDefinition] = invocation_defs or {}
        self._activation_defs: dict[int, ActivationDefinition] = activation_defs or {}
        self._faith_defs: dict[int, FaithDefinition] = faith_defs or {}
        self._listener_defs: dict[int, tuple[CardListenerDefinition, ...]] = (
            listener_defs or {}
        )
        self._intrinsic_keyword_defs: dict[int, tuple[str, ...]] = {}
        for card_id, keywords in (intrinsic_keyword_defs or {}).items():
            if (
                isinstance(card_id, bool)
                or not isinstance(card_id, int)
                or card_id <= 0
            ):
                raise ValueError(
                    "intrinsic keyword card_id must be a positive integer"
                )
            if not keywords:
                raise ValueError(
                    f"card {card_id}: intrinsic keywords must not be empty"
                )
            normalized: list[str] = []
            for keyword in keywords:
                try:
                    canonical = normalize_keyword_name(keyword, strict=True)
                except (TypeError, ValueError) as exc:
                    raise ValueError(
                        f"card {card_id}: invalid intrinsic keyword {keyword!r}"
                    ) from exc
                if canonical not in RUNTIME_UNIT_KEYWORDS:
                    raise ValueError(
                        f"card {card_id}: {canonical!r} is not a runtime "
                        "follower keyword"
                    )
                if canonical in normalized:
                    raise ValueError(
                        f"card {card_id}: duplicate intrinsic keyword "
                        f"{canonical!r}"
                    )
                normalized.append(canonical)
            self._intrinsic_keyword_defs[card_id] = tuple(normalized)
        self._union_burst_defs: dict[int, tuple[UnionBurstDefinition, ...]] = {}
        for card_id, definitions in (union_burst_defs or {}).items():
            if (
                isinstance(card_id, bool)
                or not isinstance(card_id, int)
                or card_id <= 0
            ):
                raise ValueError(
                    "union burst card_id must be a positive integer"
                )
            if not definitions:
                raise ValueError(
                    f"card {card_id}: union burst definitions must not be empty"
                )
            seen_kinds: set[UnionBurstKind] = set()
            for definition in definitions:
                if definition.card_id != card_id:
                    raise ValueError(
                        f"card {card_id}: union burst definition card_id mismatch "
                        f"({definition.card_id})"
                    )
                if definition.kind in seen_kinds:
                    raise ValueError(
                        f"card {card_id}: duplicate union burst kind "
                        f"{definition.kind.value!r}"
                    )
                if not definition.operations:
                    raise ValueError(
                        f"card {card_id}: union burst operations must not be empty"
                    )
                seen_kinds.add(definition.kind)
            self._union_burst_defs[card_id] = tuple(
                sorted(definitions, key=lambda item: item.threshold)
            )
        self._vanilla_card_ids = frozenset(vanilla_card_ids or ())
        for card_id in self._vanilla_card_ids:
            if (
                isinstance(card_id, bool)
                or not isinstance(card_id, int)
                or card_id <= 0
            ):
                raise ValueError(
                    "vanilla card_id must be a positive integer"
                )
        behavior_card_ids = (
            {card_id for card_id, _ in self._rules}
            | set(self._passives)
            | set(self._play_modes)
            | {
                definition.source_card_id
                for definition in self._emblem_defs.values()
            }
            | set(self._fusion_defs)
            | set(self._invocation_defs)
            | set(self._activation_defs)
            | set(self._faith_defs)
            | set(self._union_burst_defs)
            | set(self._listener_defs)
            | set(self._intrinsic_keyword_defs)
        )
        self._spellboost_cards = frozenset(
            {cid for cid in self._passives if self.spellboost_cost_reduction(cid) > 0}
            | {cid for cid, definitions in self._listener_defs.items()
               if any(d.event == EventType.SPELLBOOSTED or _reads_spellboost(d.operations)
                      or any(map(_condition_reads_spellboost, d.conditions))
                      for d in definitions)}
            | {cid for (cid, _), ops in self._rules.items() if _reads_spellboost(ops)}
            | {cid for cid, modes in self._play_modes.items()
               if any(_reads_spellboost(m.operations) for m in modes)}
        )
        overlap = sorted(self._vanilla_card_ids & behavior_card_ids)
        if overlap:
            raise ValueError(
                "vanilla cards cannot also have behavior definitions: "
                f"{overlap}"
            )
        for card_id in self._fusion_defs:
            if len(self._play_modes.get(card_id, ())) + 1 > MAX_SPECIAL_MODES_PER_CARD:
                raise ValueError(
                    f"card {card_id}: fusion plus play modes exceeds "
                    f"{MAX_SPECIAL_MODES_PER_CARD} special actions"
                )
        for card_id in self._activation_defs:
            if not self.operations_for(card_id, Trigger.ACTIVATE):
                raise ValueError(
                    f"card {card_id}: activation definition requires a non-empty "
                    f"{Trigger.ACTIVATE.value!r} rule"
                )
        for card_id, trigger in self._rules:
            if trigger is Trigger.ACTIVATE and card_id not in self._activation_defs:
                raise ValueError(
                    f"card {card_id}: {Trigger.ACTIVATE.value!r} rule requires an "
                    "activation definition"
                )

    def operations_for(
        self, card_id: int, trigger: Trigger
    ) -> tuple[EffectOperation, ...]:
        return self._rules.get((card_id, trigger), ())

    def checks_amulet_activation(self, card_id: int) -> bool:
        def uses_act(expr):
            return expr is not None and (expr.type == ExprType.EVIDENCE_ACTED
                                         or any(uses_act(v) for v in expr.values))

        if any(crest.source_card_id == card_id and any(
                tr.trigger == "amulet_activated" for tr in crest.triggers)
               for crest in self._emblem_defs.values()):
            return True
        return any(
            uses_act(op.amount_expr)
            or any(c.type in {ConditionType.AMULET_ACTED_THIS_TURN,
                              ConditionType.EVIDENCE_ACTED_THIS_TURN} for c in op.conditions)
            for op in self.operations_for(card_id, Trigger.PLAY)
        )

    def countdown_for(self, card_id: int) -> int | None:
        return self._countdowns.get(card_id)

    def modes_for(self, card_id: int) -> tuple[PlayModeDefinition, ...]:
        return self._play_modes.get(card_id, ())

    def emblem_def(self, emblem_id: str) -> EmblemDefinition | None:
        return self._emblem_defs.get(emblem_id)

    def fusion_for(self, card_id: int) -> FusionDefinition | None:
        return self._fusion_defs.get(card_id)

    def invocation_for(self, card_id: int) -> InvocationDefinition | None:
        return self._invocation_defs.get(card_id)

    def activation_for(self, card_id: int) -> ActivationDefinition | None:
        return self._activation_defs.get(card_id)

    def faith_for(self, card_id: int) -> FaithDefinition | None:
        return self._faith_defs.get(card_id)

    def union_bursts_for(
        self,
        card_id: int,
    ) -> tuple[UnionBurstDefinition, ...]:
        return self._union_burst_defs.get(card_id, ())

    def listeners_for(
        self,
        card_id: int,
    ) -> tuple[CardListenerDefinition, ...]:
        return self._listener_defs.get(card_id, ())

    def intrinsic_keywords_for(self, card_id: int) -> tuple[str, ...]:
        """Return explicitly audited printed keywords for keyword-only cards."""

        return self._intrinsic_keyword_defs.get(card_id, ())

    def is_explicit_vanilla(self, card_id: int) -> bool:
        """Return whether a card is audited as having no printed ability."""

        return card_id in self._vanilla_card_ids

    def emblem_trigger_ops_for(self, emblem_id: str, trigger: str) -> tuple[EffectOperation, ...]:
        from swb.engine.emblem import EmblemTriggerRule
        ed = self._emblem_defs.get(emblem_id)
        if ed is None:
            return ()
        for tr in ed.triggers:
            if tr.trigger == trigger:
                return tr.operations
        return ()

    def tracks_spellboost(self, card_id: int) -> bool:
        """Count boosts only when this card uses the event or its own count."""
        return card_id in self._spellboost_cards

    def spellboost_cost_reduction(self, card_id: int) -> int:
        for p in self._passives.get(card_id, []):
            if p.kind == "spellboost_cost_reduction":
                return p.amount
        return 0

    def attacks_per_turn(self, card_id: int) -> int:
        return max(
            (
                passive.amount
                for passive in self._passives.get(card_id, ())
                if passive.kind == "attacks_per_turn"
            ),
            default=1,
        )

    def cannot_be_played(self, card_id: int) -> bool:
        return any(
            p.kind == "cannot_be_played"
            for p in self._passives.get(card_id, [])
        )

    def banish_on_leave(self, card_id: int) -> bool:
        return any(
            p.kind == "banish_on_leave"
            for p in self._passives.get(card_id, [])
        )

    def cannot_be_destroyed_by_effects(self, card_id: int) -> bool:
        return any(
            p.kind == "cannot_be_destroyed_by_effects"
            for p in self._passives.get(card_id, [])
        )

    def incoming_damage_replacement(
        self,
        card_id: int,
    ) -> tuple[int, int] | None:
        for passive in self._passives.get(card_id, ()):
            if passive.kind == "incoming_damage_replacement":
                if passive.threshold is None:
                    raise ValueError(
                        "incoming_damage_replacement passive lacks threshold"
                    )
                return passive.threshold, passive.amount
        return None

    def forces_enemy_ability_target(self, card_id: int) -> bool:
        return any(
            p.kind == "forces_enemy_ability_target"
            for p in self._passives.get(card_id, [])
        )

    def ignores_ward(self, card_id: int) -> bool:
        return any(
            p.kind == "ignores_ward"
            for p in self._passives.get(card_id, [])
        )

    def non_intrinsic_keywords(self, card_id: int) -> frozenset[str]:
        return frozenset(
            passive.keyword
            for passive in self._passives.get(card_id, ())
            if passive.kind == "non_intrinsic_keyword"
            and passive.keyword is not None
        )

    @classmethod
    def from_directory(cls, directory: str | Path) -> "RuleBook":
        path = Path(directory)
        if not path.exists():
            return cls()
        rules: list[CardRule] = []
        seen_rules: dict[tuple[int, Trigger], str] = {}
        passives: list[tuple[CardPassive, str]] = []
        all_play_modes: dict[int, list[PlayModeDefinition]] = {}
        all_emblem_defs: dict[str, EmblemDefinition] = {}
        all_fusion_defs: dict[int, FusionDefinition] = {}
        all_invocation_defs: dict[int, InvocationDefinition] = {}
        all_activation_defs: dict[int, ActivationDefinition] = {}
        all_faith_defs: dict[int, FaithDefinition] = {}
        all_union_burst_defs: dict[int, list[UnionBurstDefinition]] = {}
        all_listener_defs: dict[int, list[CardListenerDefinition]] = {}
        all_intrinsic_keyword_defs: dict[int, tuple[str, ...]] = {}
        all_vanilla_card_ids: set[int] = set()
        known_cards = sibling_card_ids(path)
        for file_path in sorted(path.glob("*.json")):
            payload, contract_error = read_document(file_path, known_cards)
            if isinstance(payload, list):
                entries = payload
                raw_passives = []
                raw_fusions = []
                raw_invocations = []
                raw_activations = []
                raw_faiths = []
                raw_union_bursts = []
                raw_listeners = []
                raw_intrinsic_keywords = []
                raw_vanilla_cards = []
            else:
                entries = payload.get("rules", [])
                raw_passives = payload.get("passives", [])
                raw_fusions = payload.get("fusions", [])
                raw_invocations = payload.get("invocations", [])
                raw_activations = payload.get("activations", [])
                raw_faiths = payload.get("faiths", [])
                raw_union_bursts = payload.get("union_bursts", [])
                raw_listeners = payload.get("listeners", [])
                raw_intrinsic_keywords = payload.get("intrinsic_keywords", [])
                raw_vanilla_cards = payload.get("vanilla_cards", [])
                if not isinstance(raw_fusions, list):
                    raise ValueError(f"{file_path.name}: 'fusions' must be a list")
                if not isinstance(raw_invocations, list):
                    raise ValueError(
                        f"{file_path.name}: 'invocations' must be a list"
                    )
                if not isinstance(raw_activations, list):
                    raise ValueError(
                        f"{file_path.name}: 'activations' must be a list"
                    )
                if not isinstance(raw_faiths, list):
                    raise ValueError(f"{file_path.name}: 'faiths' must be a list")
                if not isinstance(raw_union_bursts, list):
                    raise ValueError(
                        f"{file_path.name}: 'union_bursts' must be a list"
                    )
                if not isinstance(raw_listeners, list):
                    raise ValueError(
                        f"{file_path.name}: 'listeners' must be a list"
                    )
                if not isinstance(raw_intrinsic_keywords, list):
                    raise ValueError(
                        f"{file_path.name}: 'intrinsic_keywords' must be a list"
                    )
                if not isinstance(raw_vanilla_cards, list):
                    raise ValueError(
                        f"{file_path.name}: 'vanilla_cards' must be a list"
                    )
                raw_emblems = payload.get("emblems")
                if raw_emblems is not None:
                    if not isinstance(raw_emblems, list):
                        raise ValueError(
                            f"{file_path.name}: 'emblems' must be a list"
                        )
                    for index, raw_emblem in enumerate(raw_emblems):
                        ed = _parse_emblem_definition(
                            raw_emblem,
                            f"{file_path.name}/emblems[{index}]",
                            _parse_operation,
                        )
                        if ed.emblem_id in all_emblem_defs:
                            raise ValueError(
                                f"{file_path.name}/emblems[{index}]: "
                                f"duplicate emblem id {ed.emblem_id!r}"
                            )
                        all_emblem_defs[ed.emblem_id] = ed
            normalize_printed_operations(entries, raw_listeners)
            for entry in entries:
                operations = tuple(
                    _parse_operation(
                        operation,
                        f"{file_path.name}/operations[{index}]",
                        entry["card_id"],
                    )
                    for index, operation in enumerate(
                        entry.get("operations", [])
                    )
                )
                _validate_target_keys(operations, f"{file_path.name} card {entry['card_id']}")
                card_id = int(entry["card_id"])
                trigger = Trigger(entry["trigger"])
                source = f"{file_path.name} card {card_id} trigger {trigger.value!r}"
                key = (card_id, trigger)
                if key in seen_rules:
                    raise ValueError(
                        f"{source}: duplicate rule; first defined at "
                        f"{seen_rules[key]}"
                    )
                seen_rules[key] = source
                rules.append(
                    CardRule(
                        card_id=card_id,
                        trigger=trigger,
                        operations=operations,
                        countdown=entry.get("countdown"),
                    )
                )
                raw_modes = entry.get("play_modes")
                if raw_modes is not None:
                    if not isinstance(raw_modes, list):
                        raise ValueError(
                            f"{file_path.name} card {entry['card_id']}: "
                            f"'play_modes' must be a list"
                        )
                    if len(raw_modes) > MAX_SPECIAL_MODES_PER_CARD:
                        raise ValueError(
                            f"{file_path.name} card {entry['card_id']}: "
                            f"play_modes has {len(raw_modes)} entries, "
                            f"maximum is {MAX_SPECIAL_MODES_PER_CARD}"
                        )
                    mode_ids_seen: set[str] = set()
                    for index, raw_mode in enumerate(raw_modes):
                        mode_def = validate_play_mode_definition(
                            raw_mode,
                            file_path.name,
                            entry["card_id"],
                            _parse_operation,
                        )
                        if mode_def.mode_id in mode_ids_seen:
                            raise ValueError(
                                f"{file_path.name} card {entry['card_id']}: "
                                f"duplicate play mode id {mode_def.mode_id!r}"
                            )
                        mode_ids_seen.add(mode_def.mode_id)
                        _validate_target_keys(
                            mode_def.operations,
                            f"{file_path.name} card {entry['card_id']}/play_modes/{mode_def.mode_id}",
                            initial_bindings={
                                operation.target_key: operation
                                for operation in operations
                                if operation.target_key
                                and operation.target is not TargetKind.PREVIOUS_TARGET
                            },
                        )
                        card_modes = all_play_modes.setdefault(int(entry["card_id"]), [])
                        if len(card_modes) >= MAX_SPECIAL_MODES_PER_CARD:
                            raise ValueError(
                                f"{file_path.name} card {entry['card_id']}: "
                                f"total play_modes across entries exceeds "
                                f"maximum of {MAX_SPECIAL_MODES_PER_CARD}"
                            )
                        card_modes.append(mode_def)
            for index, raw_passive in enumerate(raw_passives):
                source_path = f"{file_path.name}/passives[{index}]"
                passives.append(
                    (_parse_passive(raw_passive, source_path), source_path)
                )
            for index, raw_fusion in enumerate(raw_fusions):
                source_path = f"{file_path.name}/fusions[{index}]"
                fusion = _parse_fusion_definition(raw_fusion, source_path)
                if fusion.card_id in all_fusion_defs:
                    raise ValueError(
                        f"{source_path}: duplicate fusion definition for card "
                        f"{fusion.card_id}"
                    )
                all_fusion_defs[fusion.card_id] = fusion
            for index, raw_invocation in enumerate(raw_invocations):
                source_path = f"{file_path.name}/invocations[{index}]"
                invocation = _parse_invocation_definition(
                    raw_invocation,
                    source_path,
                )
                if invocation.card_id in all_invocation_defs:
                    raise ValueError(
                        f"{source_path}: duplicate invocation definition for "
                        f"card {invocation.card_id}"
                    )
                all_invocation_defs[invocation.card_id] = invocation
            for index, raw_activation in enumerate(raw_activations):
                source_path = f"{file_path.name}/activations[{index}]"
                activation = _parse_activation_definition(
                    raw_activation,
                    source_path,
                )
                if activation.card_id in all_activation_defs:
                    raise ValueError(
                        f"{source_path}: duplicate activation definition for "
                        f"card {activation.card_id}"
                    )
                all_activation_defs[activation.card_id] = activation
            for index, raw_faith in enumerate(raw_faiths):
                source_path = f"{file_path.name}/faiths[{index}]"
                faith = _parse_faith_definition(raw_faith, source_path)
                if faith.source_card_id in all_faith_defs:
                    raise ValueError(
                        f"{source_path}: duplicate faith definition for card "
                        f"{faith.source_card_id}"
                    )
                all_faith_defs[faith.source_card_id] = faith
            for index, raw_union_burst in enumerate(raw_union_bursts):
                source_path = f"{file_path.name}/union_bursts[{index}]"
                definition = _parse_union_burst_definition(
                    raw_union_burst,
                    source_path,
                )
                definitions = all_union_burst_defs.setdefault(
                    definition.card_id,
                    [],
                )
                if any(item.kind is definition.kind for item in definitions):
                    raise ValueError(
                        f"{source_path}: duplicate {definition.kind.value!r} "
                        f"definition for card {definition.card_id}"
                    )
                definitions.append(definition)
            for index, raw_listener in enumerate(raw_listeners):
                source_path = f"{file_path.name}/listeners[{index}]"
                listener = _parse_listener_definition(
                    raw_listener,
                    source_path,
                )
                all_listener_defs.setdefault(listener.card_id, []).append(
                    listener
                )
            for index, raw_definition in enumerate(raw_intrinsic_keywords):
                source_path = f"{file_path.name}/intrinsic_keywords[{index}]"
                card_id, keywords = _parse_intrinsic_keyword_definition(
                    raw_definition,
                    source_path,
                )
                if card_id in all_intrinsic_keyword_defs:
                    raise ValueError(
                        f"{source_path}: duplicate intrinsic keyword definition "
                        f"for card {card_id}"
                    )
                all_intrinsic_keyword_defs[card_id] = keywords
            for index, raw_definition in enumerate(raw_vanilla_cards):
                source_path = f"{file_path.name}/vanilla_cards[{index}]"
                card_id = _parse_vanilla_card_definition(
                    raw_definition,
                    source_path,
                )
                if card_id in all_vanilla_card_ids:
                    raise ValueError(
                        f"{source_path}: duplicate vanilla definition for "
                        f"card {card_id}"
                    )
                all_vanilla_card_ids.add(card_id)
            if contract_error is not None:
                raise contract_error
        _validate_passives(passives)
        frozen_modes = {
            cid: tuple(modes) for cid, modes in all_play_modes.items()
        }
        _validate_emblem_references(rules, frozen_modes, all_emblem_defs)
        return cls(
            rules=tuple(rules),
            passives=tuple(passive for passive, _ in passives),
            play_modes=frozen_modes,
            emblem_defs=all_emblem_defs,
            fusion_defs=all_fusion_defs,
            invocation_defs=all_invocation_defs,
            activation_defs=all_activation_defs,
            faith_defs=all_faith_defs,
            union_burst_defs={
                card_id: tuple(
                    sorted(definitions, key=lambda item: item.threshold)
                )
                for card_id, definitions in all_union_burst_defs.items()
            },
            listener_defs={
                card_id: tuple(definitions)
                for card_id, definitions in all_listener_defs.items()
            },
            intrinsic_keyword_defs=all_intrinsic_keyword_defs,
            vanilla_card_ids=all_vanilla_card_ids,
        )
