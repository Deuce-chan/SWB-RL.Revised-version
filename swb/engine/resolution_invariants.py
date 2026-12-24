from __future__ import annotations

from typing import Callable
from swb.db.repository import CardDefinition
from swb.engine.abilities import RUNTIME_UNIT_KEYWORDS
from swb.engine.commands import ChoiceKind, ChoiceOption
from swb.engine.effects import (
    BoundTargetSnapshot,
    CostChangeMode,
    EmptyDeckOutcome,
    EffectFrame,
    EffectKind,
    EffectOperation,
    HandFilter,
    LeaderDamageMode,
    ModifierDuration,
    SourceStateSnapshot,
    TargetKind,
    TurnEndDestroyTiming,
)
from swb.engine.faith import FaithAbilityStacking, FaithTrigger
from swb.engine.listeners import ListenerZone
from swb.engine.state import (
    Amulet,
    DeckCard,
    FusionMaterial,
    GameState,
    GrantedTurnEndAbility,
    HandCard,
    Phase,
    PlayerState,
    Unit,
)
from swb.engine.resolution_common import (
    IllegalCommand,
    _is_leader_target_id,
    _leader_index_from_target_id,
    _operation_produces_output_binding,
)


class InvariantMixin:
    def assert_invariants(self) -> None:
        """Raise IllegalCommand if the mutable game state is internally invalid."""
        state = self.state
        if len(state.players) != 2:
            raise IllegalCommand("Invariant failed: game must have exactly two players")
        if state.active_player not in (0, 1):
            raise IllegalCommand(
                f"Invariant failed: active_player out of range: {state.active_player}"
            )
        if state.first_player not in (0, 1):
            raise IllegalCommand(
                f"Invariant failed: first_player out of range: {state.first_player}"
            )
        if (
            len(state.mulligan_completed) != 2
            or any(not isinstance(value, bool) for value in state.mulligan_completed)
        ):
            raise IllegalCommand(
                "Invariant failed: mulligan completion state is invalid"
            )
        if state.turn < 1:
            raise IllegalCommand(f"Invariant failed: turn must be positive: {state.turn}")
        if state.next_entity_id <= 0:
            raise IllegalCommand(
                f"Invariant failed: next_entity_id must be positive: {state.next_entity_id}"
            )
        if state.winner not in (None, 0, 1):
            raise IllegalCommand(f"Invariant failed: invalid winner {state.winner!r}")
        if state.terminated:
            if state.phase is not Phase.FINISHED:
                raise IllegalCommand("Invariant failed: terminated state must be FINISHED")
        elif state.phase is Phase.FINISHED:
            raise IllegalCommand("Invariant failed: FINISHED phase without termination")

        attack_context = self._active_super_evolution_attack
        if attack_context is not None:
            if attack_context.controller not in (0, 1):
                raise IllegalCommand(
                    "Invariant failed: super-evolution attack controller out of range"
                )
            for field_name, value in (
                ("attacker_id", attack_context.attacker_id),
                ("target_id", attack_context.target_id),
                ("attacker_card_id", attack_context.attacker_card_id),
            ):
                if (
                    not isinstance(value, int)
                    or isinstance(value, bool)
                    or value <= 0
                ):
                    raise IllegalCommand(
                        "Invariant failed: super-evolution attack "
                        f"{field_name} must be positive"
                    )
            if not isinstance(attack_context.bonus_resolved, bool):
                raise IllegalCommand(
                    "Invariant failed: super-evolution attack bonus flag invalid"
                )

        self._assert_pending_choice(state)

        self._assert_listeners(state)

        seen_entities: dict[int, str] = {}

        def remember(entity_id: int, zone: str) -> None:
            if entity_id <= 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} has non-positive entity_id {entity_id}"
                )
            previous = seen_entities.get(entity_id)
            if previous is not None:
                raise IllegalCommand(
                    f"Invariant failed: entity_id {entity_id} appears in both "
                    f"{previous} and {zone}"
                )
            seen_entities[entity_id] = zone

        self._assert_players(remember, state)

        self._assert_effect_stack(state)
        self._assert_event_queue(state)
        self._assert_history(state)

    def _assert_deck(self, player: PlayerState, prefix: str) -> None:
        for deck_index, deck_entry in enumerate(player.deck):
            zone = f"{prefix} deck[{deck_index}]"
            if isinstance(deck_entry, CardDefinition):
                continue
            if not isinstance(deck_entry, DeckCard):
                raise IllegalCommand(
                    f"Invariant failed: {zone} is not a card definition or DeckCard"
                )
            modifier_ids = [
                modifier.modifier_id
                for modifier in deck_entry.cost_modifiers
            ]
            if (
                len(modifier_ids) != len(set(modifier_ids))
                or any(modifier_id <= 0 for modifier_id in modifier_ids)
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} has invalid cost modifier ids"
                )
            for modifier in deck_entry.cost_modifiers:
                if modifier.mode not in {
                    mode.value for mode in CostChangeMode
                }:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid cost modifier mode"
                    )
                if (
                    modifier.duration != ModifierDuration.PERMANENT.value
                    or modifier.expires_for_player is not None
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has non-permanent cost modifier"
                    )
            deck_stat_modifier_ids = [
                modifier.modifier_id
                for modifier in deck_entry.stat_modifiers
            ]
            if (
                len(deck_stat_modifier_ids)
                != len(set(deck_stat_modifier_ids))
                or any(
                    modifier_id <= 0
                    for modifier_id in deck_stat_modifier_ids
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} has invalid stat modifier ids"
                )
            if (
                deck_entry.stat_modifiers
                and deck_entry.card_type != "随从"
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} has stat modifiers but is "
                    "not a follower"
                )
            for modifier in deck_entry.stat_modifiers:
                if (
                    modifier.duration
                    != ModifierDuration.PERMANENT.value
                    or modifier.expires_for_player is not None
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has non-permanent stat modifier"
                    )

    def _assert_hand(self, fusion_material_id_set: set[int], player: PlayerState, prefix: str, remember: Callable[[int, str], None], state: GameState) -> None:
        for hand_index, hand_card in enumerate(player.hand):
            if not isinstance(hand_card, HandCard):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] is not HandCard"
                )
            expected = player.hand_entity_ids[hand_index]
            if hand_card.entity_id != expected:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] "
                    f"entity_id {hand_card.entity_id} != hand_entity_ids {expected}"
                )
            remember(hand_card.entity_id, f"{prefix} hand[{hand_index}]")
            hand_cost_modifier_ids = [
                modifier.modifier_id
                for modifier in hand_card.cost_modifiers
            ]
            if (
                len(hand_cost_modifier_ids)
                != len(set(hand_cost_modifier_ids))
                or any(
                    modifier_id <= 0
                    for modifier_id in hand_cost_modifier_ids
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "invalid cost modifier ids"
                )
            for modifier in hand_card.cost_modifiers:
                if modifier.mode not in {
                    mode.value for mode in CostChangeMode
                } or modifier.duration not in {
                    duration.value for duration in ModifierDuration
                }:
                    raise IllegalCommand(
                        f"Invariant failed: {prefix} hand[{hand_index}] has "
                        "invalid cost modifier"
                    )
            hand_stat_modifier_ids = [
                modifier.modifier_id
                for modifier in hand_card.stat_modifiers
            ]
            if len(hand_stat_modifier_ids) != len(set(hand_stat_modifier_ids)):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "duplicate stat modifier ids"
                )
            if any(modifier_id <= 0 for modifier_id in hand_stat_modifier_ids):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has a "
                    "non-positive stat modifier id"
                )
            if hand_card.stat_modifiers and hand_card.card_type != "随从":
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "stat modifiers but is not a follower"
                )
            runtime_keyword_values = (
                set(hand_card.permanent_keywords)
                | set(hand_card.removed_keywords)
                | {
                    modifier.keyword
                    for modifier in hand_card.temporary_keywords
                }
                | {
                    modifier.keyword
                    for modifier in hand_card.temporary_keyword_removals
                }
            )
            if not hand_card.printed_keyword_overrides.issubset(
                RUNTIME_UNIT_KEYWORDS
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "an unsupported printed keyword override"
                )
            if runtime_keyword_values and hand_card.card_type != "随从":
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "runtime keywords but is not a follower"
                )
            if not runtime_keyword_values.issubset(RUNTIME_UNIT_KEYWORDS):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "an unsupported runtime keyword"
                )
            if hand_card.permanent_keywords & hand_card.removed_keywords:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "contradictory permanent keyword state"
                )
            if not isinstance(hand_card.effect_destroy_immunity, bool):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "invalid effect-destroy-immunity state"
                )
            if (
                hand_card.granted_last_words
                or hand_card.effect_destroy_immunity
            ) and hand_card.card_type != "随从":
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "follower-only granted abilities"
                )
            if (
                not isinstance(hand_card.granted_last_words, list)
                or any(
                    not isinstance(granted_ability, tuple)
                    or not granted_ability
                    or any(
                        not isinstance(operation, EffectOperation)
                        for operation in granted_ability
                    )
                    for granted_ability in hand_card.granted_last_words
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has "
                    "invalid granted last words"
                )
            for modifier in (
                *hand_card.temporary_keywords,
                *hand_card.temporary_keyword_removals,
            ):
                if modifier.duration not in {
                    duration.value for duration in ModifierDuration
                } or modifier.duration == ModifierDuration.PERMANENT.value:
                    raise IllegalCommand(
                        f"Invariant failed: {prefix} hand[{hand_index}] has "
                        "an invalid temporary keyword duration"
                    )
            if len(hand_card.fused_material_ids) != len(set(hand_card.fused_material_ids)):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has duplicate fused materials"
                )
            if (
                not isinstance(hand_card.evolutions_while_in_hand, int)
                or isinstance(hand_card.evolutions_while_in_hand, bool)
                or hand_card.evolutions_while_in_hand < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has invalid "
                    "evolutions_while_in_hand"
                )
            if (
                not isinstance(hand_card.union_burst_gauge_bonus, int)
                or isinstance(hand_card.union_burst_gauge_bonus, bool)
                or hand_card.union_burst_gauge_bonus < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has invalid "
                    "union_burst_gauge_bonus"
                )
            if any(
                material_id not in fusion_material_id_set
                for material_id in hand_card.fused_material_ids
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] references missing fusion material"
                )
            if (
                hand_card.fusion_used_turn is not None
                and (
                    hand_card.fusion_used_turn <= 0
                    or hand_card.fusion_used_turn > state.turn
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand[{hand_index}] has invalid fusion turn"
                )

    def _assert_board(self, fusion_material_id_set: set[int], player: PlayerState, player_index: int, prefix: str, remember: Callable[[int, str], None], state: GameState) -> None:
        for board_index, entity in enumerate(player.board):
            zone = f"{prefix} board[{board_index}]"
            if not isinstance(entity, (Unit, Amulet)):
                raise IllegalCommand(f"Invariant failed: {zone} is not a board entity")
            remember(entity.entity_id, zone)
            if len(entity.fused_material_ids) != len(set(entity.fused_material_ids)):
                raise IllegalCommand(
                    f"Invariant failed: {zone} has duplicate fused materials"
                )
            if any(
                material_id not in fusion_material_id_set
                for material_id in entity.fused_material_ids
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} references missing fusion material"
                )
            if isinstance(entity, Unit):
                if not isinstance(entity.printed_abilities_removed, bool):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} ability-removal flag is invalid"
                    )
                if not isinstance(entity.last_words_removed, bool):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} last-words-removal flag is invalid"
                    )
                if not isinstance(entity.effect_destroy_immunity, bool):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} effect-destroy-immunity "
                        "flag is invalid"
                    )
                if (
                    not isinstance(entity.granted_last_words, list)
                    or any(
                        not isinstance(granted_ability, tuple)
                        or not granted_ability
                        or any(
                            not isinstance(operation, EffectOperation)
                            for operation in granted_ability
                        )
                        for granted_ability in entity.granted_last_words
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid granted last words"
                    )
                if (
                    not isinstance(entity.turn_end_destroy_timings, set)
                    or any(
                        not isinstance(timing, TurnEndDestroyTiming)
                        for timing in entity.turn_end_destroy_timings
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid turn-end "
                        "destroy timings"
                    )
                if (
                    not isinstance(entity.turn_end_banish_timings, set)
                    or any(
                        not isinstance(timing, TurnEndDestroyTiming)
                        for timing in entity.turn_end_banish_timings
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid turn-end "
                        "banish timings"
                    )
                if (
                    not isinstance(
                        entity.granted_turn_end_abilities,
                        list,
                    )
                    or any(
                        not isinstance(
                            ability,
                            GrantedTurnEndAbility,
                        )
                        or not isinstance(
                            ability.timing,
                            TurnEndDestroyTiming,
                        )
                        or not isinstance(ability.operations, tuple)
                        or not ability.operations
                        or any(
                            not isinstance(
                                operation,
                                EffectOperation,
                            )
                            for operation in ability.operations
                        )
                        for ability in entity.granted_turn_end_abilities
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid granted "
                        "turn-end abilities"
                    )
                if (
                    not isinstance(entity.random_choice_history, dict)
                    or any(
                        not isinstance(key, str)
                        or not key
                        or not isinstance(indices, tuple)
                        or len(indices) != len(set(indices))
                        or any(
                            isinstance(index, bool)
                            or not isinstance(index, int)
                            or index < 0
                            for index in indices
                        )
                        for key, indices
                        in entity.random_choice_history.items()
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid random "
                        "choice history"
                    )
                if entity.attack < 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} attack is negative"
                    )
                if entity.max_health < 1:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} max_health is below 1"
                    )
                if entity.health <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has non-positive health"
                    )
                if entity.health > entity.max_health:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} health exceeds max_health"
                    )
                if entity.attacks_remaining < 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} attacks_remaining is negative"
                    )
                if entity.attacks_remaining > entity.attacks_per_turn:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} attacks_remaining exceeds capacity"
                    )
                for modifier in entity.attack_capacity_modifiers:
                    if modifier.attacks_per_turn < 1:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} attack capacity is not positive"
                        )
                    if modifier.duration not in {
                        duration.value for duration in ModifierDuration
                    }:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} attack capacity duration is invalid"
                        )
                if entity.super_evolved:
                    if entity.super_evolved_turn is None:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} super_evolved without turn stamp"
                        )
                    if entity.super_evolved_turn <= 0:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} super_evolved_turn is not positive"
                        )
                    if entity.super_evolved_turn > state.turn:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} super_evolved_turn is in the future"
                        )
                elif entity.super_evolved_turn is not None:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} super_evolved_turn without super_evolved"
                    )
                if entity.barrier_charges < 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} barrier_charges is negative"
                    )
            else:
                if entity.countdown is not None and entity.countdown < 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} countdown is negative"
                    )
                if entity.play_mode_id is not None and (
                    not isinstance(entity.play_mode_id, str)
                    or not entity.play_mode_id
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} play_mode_id is invalid"
                    )
                if entity.activated_turn is not None and (
                    not isinstance(entity.activated_turn, int)
                    or isinstance(entity.activated_turn, bool)
                    or entity.activated_turn <= 0
                    or entity.activated_turn > state.turn
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} activated_turn is invalid"
                    )
                is_earth_sigil = self._is_earth_sigil_amulet(entity)
                if entity.evidence_count < 0 or (entity.evidence_count and entity.definition.tribe_id != 21):
                    raise IllegalCommand(f"Invariant failed: {zone} invalid Evidence count")
                if entity.earth_sigil_count < 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} earth_sigil_count is negative"
                    )
                if not is_earth_sigil and entity.earth_sigil_count != 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} non-Earth-Sigil amulet "
                        "has earth_sigil_count"
                    )
                if (
                    is_earth_sigil
                    and entity.earth_sigil_count == 0
                    and not entity.pending_destroy
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} Earth Sigil has zero count "
                        "without pending destruction"
                    )

        earth_sigil_amulets = [
            entity
            for entity in player.board
            if self._is_earth_sigil_amulet(entity)
        ]
        if len(earth_sigil_amulets) > 1:
            raise IllegalCommand(
                f"Invariant failed: {prefix} has multiple Earth Sigil amulets"
            )

        for grave_index, graveyard_card in enumerate(player.graveyard):
            zone = f"{prefix} graveyard[{grave_index}]"
            if graveyard_card.owner != player_index:
                raise IllegalCommand(
                    f"Invariant failed: {zone} owner mismatch"
                )
            if graveyard_card.entered_sequence <= 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} entered_sequence must be positive"
                )
            remember(graveyard_card.entity_id, zone)

    def _assert_player_zones(self, player: PlayerState, player_index: int, prefix: str, remember: Callable[[int, str], None]) -> None:
        emblem_ids: set[str] = set()
        for emblem_index, emblem in enumerate(player.emblems):
            zone = f"{prefix} emblems[{emblem_index}]"
            if emblem.controller != player_index:
                raise IllegalCommand(
                    f"Invariant failed: {zone} controller mismatch"
                )
            if emblem.created_sequence <= 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} created_sequence must be positive"
                )
            if emblem.countdown is not None and emblem.countdown < 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} countdown is negative"
                )
            if emblem.emblem_id in emblem_ids:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} has duplicate emblem "
                    f"{emblem.emblem_id!r}"
                )
            emblem_ids.add(emblem.emblem_id)
            if (
                not isinstance(emblem.random_choice_history, dict)
                or any(
                    not isinstance(key, str)
                    or not key
                    or not isinstance(indices, tuple)
                    or len(indices) != len(set(indices))
                    or any(
                        isinstance(index, bool)
                        or not isinstance(index, int)
                        or index < 0
                        for index in indices
                    )
                    for key, indices
                    in emblem.random_choice_history.items()
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} has invalid random choice history"
                )
            remember(emblem.entity_id, zone)

        faith_ids: set[str] = set()
        for faith_index, faith in enumerate(player.faiths):
            zone = f"{prefix} faiths[{faith_index}]"
            if faith.controller != player_index:
                raise IllegalCommand(
                    f"Invariant failed: {zone} controller mismatch"
                )
            if faith.created_sequence <= 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} created_sequence must be positive"
                )
            if (
                not isinstance(faith.value, int)
                or isinstance(faith.value, bool)
                or faith.value < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} value is invalid"
                )
            if (
                not isinstance(faith.mode_selection_bonus, int)
                or isinstance(faith.mode_selection_bonus, bool)
                or faith.mode_selection_bonus < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} mode selection bonus is invalid"
                )
            if faith.faith_id in faith_ids:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} has duplicate faith "
                    f"{faith.faith_id!r}"
                )
            faith_ids.add(faith.faith_id)
            granted_sequences = [
                ability.granted_sequence
                for ability in faith.granted_abilities
            ]
            if (
                len(granted_sequences) != len(set(granted_sequences))
                or any(sequence <= 0 for sequence in granted_sequences)
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} granted ability sequences are invalid"
                )
            if faith._next_granted_ability_sequence <= max(
                granted_sequences, default=0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} next granted ability sequence is not ahead"
                )
            for ability_index, ability in enumerate(faith.granted_abilities):
                ability_zone = f"{zone}.granted_abilities[{ability_index}]"
                if (
                    not isinstance(ability.ability_id, str)
                    or not ability.ability_id
                    or not isinstance(ability.trigger, FaithTrigger)
                    or not isinstance(ability.operations, tuple)
                    or not ability.operations
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {ability_zone} is invalid"
                    )
            remember(faith.entity_id, zone)

    def _assert_target_snapshots(self, zone: str, frame: EffectFrame) -> None:
        for key, snapshots in frame._target_binding_snapshots.items():
            if not isinstance(snapshots, tuple) or len(snapshots) != len(
                frame._target_bindings[key]
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} target snapshots do not match binding"
                )
            for snapshot_index, snapshot in enumerate(snapshots):
                if not isinstance(snapshot, BoundTargetSnapshot):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} target snapshot is invalid"
                    )
                if snapshot.entity_id != frame._target_bindings[key][snapshot_index]:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} target snapshot entity differs"
                    )
                if (
                    snapshot.controller not in (0, 1)
                    or snapshot.zone not in {"board", "hand", "graveyard"}
                    or not isinstance(snapshot.card_id, int)
                    or isinstance(snapshot.card_id, bool)
                    or snapshot.card_id <= 0
                    or not isinstance(snapshot.card_type, str)
                    or not snapshot.card_type
                    or not isinstance(snapshot.card_name, str)
                    or not isinstance(snapshot.cost, int)
                    or isinstance(snapshot.cost, bool)
                    or snapshot.cost < 0
                    or not isinstance(snapshot.definition, CardDefinition)
                    or snapshot.definition.card_id != snapshot.card_id
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} target snapshot payload is invalid"
                    )
        if not isinstance(frame._decision_meta, dict):
            raise IllegalCommand(
                f"Invariant failed: {zone} _decision_meta must be a dict"
            )

    def _assert_frame_operations(self, zone: str, frame: EffectFrame) -> None:
        for operation_index, operation in enumerate(frame.operations):
            operation_zone = f"{zone} operation[{operation_index}]"
            if not isinstance(operation, EffectOperation):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} is not EffectOperation"
                )
            if not isinstance(operation.kind, EffectKind):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} kind is invalid"
                )
            if not isinstance(operation.target, TargetKind):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} target is invalid"
                )
            if (
                not isinstance(operation.target_count, int)
                or isinstance(operation.target_count, bool)
                or operation.target_count <= 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} target_count must be positive"
                )
            if not isinstance(operation.allow_duplicate_targets, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} duplicate-target policy is invalid"
                )
            if not isinstance(operation.requires_full_target_count, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} full-target policy is invalid"
                )
            if (
                operation.turn_end_destroy_timing is not None
                and not isinstance(
                    operation.turn_end_destroy_timing,
                    TurnEndDestroyTiming,
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} turn-end destroy timing is invalid"
                )
            if (
                operation.turn_end_banish_timing is not None
                and not isinstance(
                    operation.turn_end_banish_timing,
                    TurnEndDestroyTiming,
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} turn-end banish timing is invalid"
                )
            if (
                operation.turn_end_ability_timing is not None
                and not isinstance(
                    operation.turn_end_ability_timing,
                    TurnEndDestroyTiming,
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} turn-end ability timing is invalid"
                )
            if not isinstance(operation.exclude_source, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} source-exclusion policy is invalid"
                )
            if not isinstance(operation.exclude_attack_target, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} attack-target exclusion policy is invalid"
                )
            if not isinstance(operation.distinct_card_names, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} distinct-name policy is invalid"
                )
            if not isinstance(operation.highest_base_cost_only, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} "
                    "highest-cost policy is invalid"
                )
            if not isinstance(operation.bind_successful_targets, bool):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} successful-binding policy is invalid"
                )
            if (
                not isinstance(operation.keywords, tuple)
                or any(
                    not isinstance(keyword, str) or not keyword
                    for keyword in operation.keywords
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} keyword candidates are invalid"
                )
            if (
                operation.history_filter is not None
                and not isinstance(operation.history_filter, HandFilter)
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} history filter is invalid"
                )
            if operation.condition_target_key is not None and (
                operation.kind is not EffectKind.CONDITIONAL
                or not isinstance(operation.condition_target_key, str)
                or not operation.condition_target_key
            ):
                raise IllegalCommand(
                    f"Invariant failed: {operation_zone} condition target key is invalid"
                )
            if operation.kind is EffectKind.CONSUME_FAITH:
                if (
                    not isinstance(operation.faith_id, str)
                    or not operation.faith_id
                    or operation.amount <= 0
                    or not operation.faith_operations
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} consume_faith payload is invalid"
                    )
            if operation.kind is EffectKind.GRANT_FAITH_ABILITY:
                if (
                    not isinstance(operation.faith_id, str)
                    or not operation.faith_id
                    or not isinstance(operation.faith_ability_id, str)
                    or not operation.faith_ability_id
                    or operation.faith_trigger not in {
                        trigger.value for trigger in FaithTrigger
                    }
                    or operation.faith_stacking not in {
                        policy.value for policy in FaithAbilityStacking
                    }
                    or not operation.faith_operations
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} grant_faith_ability payload is invalid"
                    )
            if (
                operation.kind
                is EffectKind.GRANT_FAITH_MODE_SELECTION_BONUS
            ):
                if (
                    not isinstance(operation.faith_id, str)
                    or not operation.faith_id
                    or operation.amount <= 0
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} "
                        "grant_faith_mode_selection_bonus payload is invalid"
                    )
            if operation.kind is EffectKind.GRANT_TURN_END_ABILITY:
                if (
                    operation.turn_end_ability_timing is None
                    or not operation.granted_operations
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} "
                        "grant_turn_end_ability payload is invalid"
                    )
            if operation.kind is EffectKind.BUFF_DECK_CARDS:
                if (
                    operation.deck_filter is None
                    or operation.deck_filter.card_type != "随从"
                    or (
                        operation.amount == 0
                        and operation.secondary_amount == 0
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} "
                        "buff_deck_cards payload is invalid"
                    )
            if operation.kind is EffectKind.RANDOM_DISTRIBUTE:
                if (
                    not isinstance(operation.faith_id, str)
                    or not operation.faith_id
                    or len(operation.random_distribution_operations) < 2
                    or any(
                        not bucket
                        for bucket in operation.random_distribution_operations
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} random_distribute payload is invalid"
                    )
            if operation.kind is EffectKind.RANDOM_CHOICE:
                if (
                    len(operation.random_choice_options) < 2
                    or operation.amount < 1
                    or operation.amount
                    > len(operation.random_choice_options)
                    or any(
                        not option.operations
                        for option in operation.random_choice_options
                    )
                    or (
                        operation.random_choice_history_key is not None
                        and (
                            not isinstance(
                                operation.random_choice_history_key,
                                str,
                            )
                            or not operation.random_choice_history_key
                        )
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {operation_zone} random_choice payload is invalid"
                    )

    def _assert_frame_batches(self, zone: str, frame: EffectFrame) -> None:
        def check_positive_int(value: int | None, field: str) -> None:
            if value is None:
                return
            if not isinstance(value, int) or isinstance(value, bool) or value <= 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} {field} must be positive"
                )

        check_positive_int(frame.emblem_batch_id, "emblem_batch_id")
        if frame.emblem_batch_id is None:
            if any(
                value is not None
                for value in (
                    frame.emblem_activation_owner,
                    frame.emblem_activation_entity_id,
                    frame.emblem_activation_trigger_index,
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} emblem activation fields require batch"
                )
        else:
            if frame.emblem_activation_owner not in (0, 1):
                raise IllegalCommand(
                    f"Invariant failed: {zone} emblem_activation_owner out of range"
                )
            check_positive_int(
                frame.emblem_activation_entity_id,
                "emblem_activation_entity_id",
            )
            if (
                not isinstance(frame.emblem_activation_trigger_index, int)
                or isinstance(frame.emblem_activation_trigger_index, bool)
                or frame.emblem_activation_trigger_index < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} emblem_activation_trigger_index invalid"
                )

        check_positive_int(frame.listener_batch_id, "listener_batch_id")
        listener_context_fields = (
            frame.listener_activation_owner,
            frame.listener_activation_zone,
            frame.listener_activation_entity_id,
            frame.listener_activation_card_id,
            frame.listener_activation_definition_index,
        )
        has_listener_context = any(
            value is not None for value in listener_context_fields
        )
        if frame.listener_batch_id is not None and not has_listener_context:
            raise IllegalCommand(
                f"Invariant failed: {zone} listener batch requires context"
            )
        if has_listener_context:
            if frame.listener_activation_owner not in (0, 1):
                raise IllegalCommand(
                    f"Invariant failed: {zone} listener owner out of range"
                )
            if frame.listener_activation_zone not in {
                item.value for item in ListenerZone
            }:
                raise IllegalCommand(
                    f"Invariant failed: {zone} listener zone is invalid"
                )
            check_positive_int(
                frame.listener_activation_entity_id,
                "listener_activation_entity_id",
            )
            check_positive_int(
                frame.listener_activation_card_id,
                "listener_activation_card_id",
            )
            if (
                not isinstance(
                    frame.listener_activation_definition_index,
                    int,
                )
                or isinstance(
                    frame.listener_activation_definition_index,
                    bool,
                )
                or frame.listener_activation_definition_index < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} listener definition index invalid"
                )
            if (
                isinstance(frame.listener_activation_count, bool)
                or not isinstance(frame.listener_activation_count, int)
                or frame.listener_activation_count < 1
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} listener activation count invalid"
                )
        elif frame.listener_activation_count != 0:
            raise IllegalCommand(
                f"Invariant failed: {zone} listener activation count "
                "requires listener context"
            )
        check_positive_int(
            frame.event_source_entity_id,
            "event_source_entity_id",
        )
        if (
            frame.event_source_base_cost is not None
            and (
                isinstance(frame.event_source_base_cost, bool)
                or not isinstance(frame.event_source_base_cost, int)
                or frame.event_source_base_cost < 0
            )
        ):
            raise IllegalCommand(
                f"Invariant failed: {zone} event source base cost invalid"
            )
        check_positive_int(
            frame.attack_target_entity_id,
            "attack_target_entity_id",
        )

        check_positive_int(
            frame.emblem_expiration_batch_id,
            "emblem_expiration_batch_id",
        )
        if frame.emblem_expiration_batch_id is None:
            if any(
                value is not None
                for value in (
                    frame.expiring_emblem_owner,
                    frame.expiring_emblem_entity_id,
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} emblem expiration fields require batch"
                )
        else:
            if frame.expiring_emblem_owner not in (0, 1):
                raise IllegalCommand(
                    f"Invariant failed: {zone} expiring_emblem_owner out of range"
                )
            check_positive_int(
                frame.expiring_emblem_entity_id,
                "expiring_emblem_entity_id",
            )

    def _assert_pending_choice(self, state: GameState) -> None:
        if state.pending_choice is not None:
            request = state.pending_choice
            expected_choice_phase = (
                Phase.MULLIGAN
                if request.continuation_id == "match_mulligan"
                else Phase.AWAITING_CHOICE
            )
            if state.phase is not expected_choice_phase:
                raise IllegalCommand(
                    "Invariant failed: pending_choice phase mismatch"
                )
            if request.player_index not in (0, 1):
                raise IllegalCommand(
                    f"Invariant failed: choice player out of range: {request.player_index}"
                )
            if not request.options:
                raise IllegalCommand("Invariant failed: pending choice has no options")
            if request.request_id < 0:
                raise IllegalCommand(
                    f"Invariant failed: negative choice request_id {request.request_id}"
                )
            if not isinstance(request.choice_kind, ChoiceKind):
                raise IllegalCommand(
                    f"Invariant failed: invalid choice_kind {request.choice_kind!r}"
                )
            if (
                not isinstance(request.target_count, int)
                or isinstance(request.target_count, bool)
                or request.target_count <= 0
            ):
                raise IllegalCommand(
                    "Invariant failed: pending choice target_count must be positive"
                )
            if not isinstance(request.allow_duplicate_targets, bool):
                raise IllegalCommand(
                    "Invariant failed: pending choice duplicate-target policy must be boolean"
                )
            if not isinstance(request.selected_options, tuple):
                raise IllegalCommand(
                    "Invariant failed: pending choice selected_options must be a tuple"
                )
            if (
                request.choice_kind is not ChoiceKind.FUSION
                and len(request.selected_options) >= request.target_count
            ):
                raise IllegalCommand(
                    "Invariant failed: completed multi-target choice is still pending"
                )
            if any(
                not isinstance(selected, ChoiceOption)
                for selected in request.selected_options
            ):
                raise IllegalCommand(
                    "Invariant failed: pending choice selected_options contains invalid value"
                )
            selected_option_ids = [
                selected.option_id for selected in request.selected_options
            ]
            if (
                not request.allow_duplicate_targets
                and len(selected_option_ids) != len(set(selected_option_ids))
            ):
                raise IllegalCommand(
                    "Invariant failed: pending choice contains duplicate selected targets"
                )
            if (
                not request.allow_duplicate_targets
                and set(selected_option_ids)
                & {candidate.option_id for candidate in request.options}
            ):
                raise IllegalCommand(
                    "Invariant failed: selected target remains available when duplicates are forbidden"
                )
            if (
                not request.allow_duplicate_targets
                and len(request.selected_options) + len(request.options)
                < request.target_count
            ):
                raise IllegalCommand(
                    "Invariant failed: pending choice cannot reach target_count"
                )
            for selected_index, selected in enumerate(request.selected_options):
                zone = f"pending_choice selected_options[{selected_index}]"
                if not isinstance(selected, ChoiceOption):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} is not ChoiceOption"
                    )
                if not isinstance(selected.option_id, str) or not selected.option_id:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has empty option_id"
                    )
                if selected.entity_id is not None and selected.entity_id <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has non-positive entity_id"
                    )
                if selected.entity_id is not None:
                    matching_prefix = next(
                        (
                            prefix
                            for prefix in ("entity:", "hand:")
                            if selected.option_id.startswith(prefix)
                        ),
                        None,
                    )
                    if matching_prefix is not None:
                        raw_target_id = selected.option_id[len(matching_prefix):]
                        try:
                            selected_target_id = int(raw_target_id)
                        except ValueError as exc:
                            raise IllegalCommand(
                                f"Invariant failed: {zone} has malformed entity id"
                            ) from exc
                        if selected_target_id != selected.entity_id:
                            raise IllegalCommand(
                                f"Invariant failed: {zone} option_id mismatch"
                            )
                if (
                    selected.leader_player_index is not None
                    and selected.leader_player_index not in (0, 1)
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} leader_player_index out of range"
                    )
                if (
                    selected.entity_id is not None
                    and selected.leader_player_index is not None
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} cannot target both entity and leader"
                    )
                if selected.leader_player_index is not None:
                    expected_option_id = f"leader:{selected.leader_player_index}"
                    if selected.option_id != expected_option_id:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} leader option_id mismatch"
                        )
            seen_option_ids: set[str] = set()
            for option_index, option in enumerate(request.options):
                zone = f"pending_choice option[{option_index}]"
                if not isinstance(option.option_id, str) or not option.option_id:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has empty option_id"
                    )
                if option.option_id in seen_option_ids:
                    raise IllegalCommand(
                        f"Invariant failed: duplicate choice option_id {option.option_id!r}"
                    )
                seen_option_ids.add(option.option_id)
                if option.entity_id is not None and option.entity_id <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has non-positive entity_id "
                        f"{option.entity_id}"
                    )
                if option.entity_id is not None:
                    for prefix in ("entity:", "hand:"):
                        if not option.option_id.startswith(prefix):
                            continue
                        raw_target_id = option.option_id[len(prefix):]
                        try:
                            option_target_id = int(raw_target_id)
                        except ValueError as exc:
                            raise IllegalCommand(
                                f"Invariant failed: {zone} {prefix} option_id "
                                f"has malformed entity id {raw_target_id!r}"
                            ) from exc
                        if option_target_id != option.entity_id:
                            raise IllegalCommand(
                                f"Invariant failed: {zone} {prefix} option_id mismatch: "
                                f"{option_target_id} != {option.entity_id}"
                            )
                        break
                if (
                    option.leader_player_index is not None
                    and option.leader_player_index not in (0, 1)
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} leader_player_index out of range: "
                        f"{option.leader_player_index}"
                    )
                if option.entity_id is not None and option.leader_player_index is not None:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} cannot target both entity and leader"
                    )
                if option.leader_player_index is not None:
                    expected_option_id = f"leader:{option.leader_player_index}"
                    if option.option_id != expected_option_id:
                        raise IllegalCommand(
                            f"Invariant failed: {zone} leader option_id mismatch: "
                            f"{option.option_id!r} != {expected_option_id!r}"
                        )
        elif state.phase in (Phase.AWAITING_CHOICE, Phase.MULLIGAN):
            raise IllegalCommand(
                "Invariant failed: decision phase without pending_choice"
            )

    def _assert_listeners(self, state: GameState) -> None:
        for key, count in state.listener_activation_counts.items():
            if (
                not isinstance(key, tuple)
                or len(key) != 3
                or any(
                    not isinstance(value, int)
                    or isinstance(value, bool)
                    or value < (0 if index == 2 else 1)
                    for index, value in enumerate(key)
                )
            ):
                raise IllegalCommand(
                    "Invariant failed: invalid card-listener activation key"
                )
            if (
                not isinstance(count, int)
                or isinstance(count, bool)
                or count <= 0
            ):
                raise IllegalCommand(
                    "Invariant failed: card-listener activation count must be positive"
                )
        if not state.listener_once_per_turn_used.issubset(
            state.listener_activation_counts
        ):
            raise IllegalCommand(
                "Invariant failed: card-listener turn limit lacks activation count"
            )
        for batch_id, batch in self._listener_batches.items():
            if (
                not isinstance(batch_id, int)
                or isinstance(batch_id, bool)
                or batch_id <= 0
                or not isinstance(batch, dict)
                or not isinstance(batch.get("records"), list)
            ):
                raise IllegalCommand(
                    "Invariant failed: invalid card-listener batch"
                )
        if (
            not isinstance(self._next_listener_batch_id, int)
            or isinstance(self._next_listener_batch_id, bool)
            or self._next_listener_batch_id <= max(
                self._listener_batches,
                default=0,
            )
        ):
            raise IllegalCommand(
                "Invariant failed: next card-listener batch id is not ahead"
            )

    def _assert_players(self, remember: Callable[[int, str], None], state: GameState) -> None:
        for player_index, player in enumerate(state.players):
            prefix = f"player {player_index + 1}"
            fusion_material_ids = [
                material.entity_id for material in player.fusion_materials
            ]
            if len(fusion_material_ids) != len(set(fusion_material_ids)):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} has duplicate fusion material ids"
                )
            fusion_sequences = [
                material.consumed_sequence for material in player.fusion_materials
            ]
            if len(fusion_sequences) != len(set(fusion_sequences)):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} has duplicate fusion sequences"
                )
            if player._next_fusion_sequence <= max(fusion_sequences, default=0):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} next fusion sequence is not ahead"
                )
            fusion_material_id_set = set(fusion_material_ids)
            if player._copied_fusion_materials:
                foreign = {m.entity_id: m for m in state.players[1 - player_index].fusion_materials}
                for material_id, record in player._copied_fusion_materials.items():
                    if material_id not in foreign or foreign[material_id] != record:
                        raise IllegalCommand(f"Invariant failed: {prefix} invalid copied fusion material")
                    fusion_material_id_set.add(material_id)
            for material_index, material in enumerate(player.fusion_materials):
                zone = f"{prefix} fusion_materials[{material_index}]"
                if material.owner != player_index:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} owner mismatch"
                    )
                if material.consumed_sequence <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} consumed_sequence must be positive"
                    )
                if material.fused_into_entity_id <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} fused target id must be positive"
                    )
                if any(
                    inherited not in fusion_material_id_set
                    for inherited in material.inherited_material_ids
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} inherited material is missing"
                    )
                remember(material.entity_id, zone)
            if len(player.hand) != len(player.hand_entity_ids):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand/entity_id length mismatch"
                )
            if len(player.hand) > self.config.max_hand:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} hand exceeds max_hand"
                )
            if len(player.board) > self.config.max_board:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} board exceeds max_board"
                )
            if (
                len(player.faiths) + len(player.emblems)
                > self.config.leader_area_limit
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} leader area exceeds limit"
                )
            if not (0 <= player.max_mana <= self.config.max_mana):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} max_mana out of range: {player.max_mana}"
                )
            if not (0 <= player.mana <= self._effective_mana_cap(player)):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} mana out of range: {player.mana}/{player.max_mana}"
                )
            if (
                not isinstance(player.extra_pp_available, bool)
                or not isinstance(player.extra_pp_refresh_done, bool)
                or not isinstance(
                    getattr(player, "extra_pp_pending", False),
                    bool,
                )
                or not isinstance(player.extra_pp_uses, int)
                or isinstance(player.extra_pp_uses, bool)
                or not 0 <= player.extra_pp_uses <= 2
                or (
                    player.extra_pp_active_turn is not None
                    and (
                        not isinstance(player.extra_pp_active_turn, int)
                        or isinstance(player.extra_pp_active_turn, bool)
                        or player.extra_pp_active_turn != self.turn
                    )
                )
                or (
                    self._extra_pp_is_pending(player)
                    and (
                        player.extra_pp_active_turn != self.turn
                        or player.extra_pp_available
                        or player.mana < 1
                    )
                )
                or (
                    player.extra_pp_active_turn is None
                    and self._extra_pp_is_pending(player)
                )
                or (
                    player.extra_pp_active_turn is not None
                    and player.extra_pp_available
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} extra PP state is invalid"
                )
            if (
                player_index == state.first_player
                and (
                    player.extra_pp_available
                    or player.extra_pp_uses
                    or player.extra_pp_refresh_done
                    or player.extra_pp_active_turn is not None
                    or self._extra_pp_is_pending(player)
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} first player has extra PP"
                )
            if player.max_health < 1:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} max_health is below 1: "
                    f"{player.max_health}"
                )
            if player.health < 0 or player.health > player.max_health:
                raise IllegalCommand(
                    f"Invariant failed: {prefix} health out of range: "
                    f"{player.health}/{player.max_health}"
                )
            if (
                isinstance(player.leader_barrier_charges, bool)
                or not isinstance(player.leader_barrier_charges, int)
                or player.leader_barrier_charges < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} leader barrier charges are invalid"
                )
            modifier_ids = [
                modifier.modifier_id
                for modifier in player.leader_damage_modifiers
            ]
            if len(modifier_ids) != len(set(modifier_ids)):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} has duplicate leader damage modifier ids"
                )
            for modifier in player.leader_damage_modifiers:
                if modifier.modifier_id <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {prefix} leader damage modifier id is not positive"
                    )
                if modifier.duration == ModifierDuration.WHILE_SOURCE_IN_PLAY.value:
                    if (
                        modifier.source_controller not in (0, 1)
                        or modifier.source_entity_id is None
                        or modifier.source_entity_id <= 0
                        or modifier.source_card_id is None
                        or modifier.source_card_id <= 0
                    ):
                        raise IllegalCommand(
                            f"Invariant failed: {prefix} source-bound leader modifier is invalid"
                        )
                if modifier.mode not in {mode.value for mode in LeaderDamageMode}:
                    raise IllegalCommand(
                        f"Invariant failed: {prefix} leader damage modifier "
                        "mode is invalid"
                    )
            for name, value in (
                ("fatigue", player.fatigue),
                ("evolution_points", player.evolution_points),
                ("super_evolution_points", player.super_evolution_points),
                ("turns_started", player.turns_started),
                ("followers_evolved_this_match", player.followers_evolved_this_match),
                ("cards_played_this_turn", player.cards_played_this_turn),
                ("follower_attacks_this_turn", player.follower_attacks_this_turn),
                ("followers_destroyed_this_turn", player.followers_destroyed_this_turn),
                ("cooperation", player.cooperation),
                ("shadows", player.shadows),
            ):
                if value < 0:
                    raise IllegalCommand(
                        f"Invariant failed: {prefix} {name} is negative: {value}"
                    )
            if not isinstance(player.empty_deck_outcome, EmptyDeckOutcome):
                raise IllegalCommand(
                    f"Invariant failed: {prefix} empty_deck_outcome is invalid: "
                    f"{player.empty_deck_outcome!r}"
                )

            self._assert_deck(player, prefix)

            self._assert_hand(fusion_material_id_set, player, prefix, remember, state)

            self._assert_board(fusion_material_id_set, player, player_index, prefix, remember, state)

            self._assert_player_zones(player, player_index, prefix, remember)

    def _assert_effect_stack(self, state: GameState) -> None:
        for frame_index, frame in enumerate(state.effect_stack):
            zone = f"effect_stack[{frame_index}]"
            if not isinstance(frame, EffectFrame):
                raise IllegalCommand(
                    f"Invariant failed: {zone} is not EffectFrame"
                )
            if frame.controller not in (0, 1):
                raise IllegalCommand(
                    f"Invariant failed: {zone} controller out of range"
                )
            if not isinstance(frame.operations, tuple):
                raise IllegalCommand(
                    f"Invariant failed: {zone} operations must be a tuple"
                )
            if not isinstance(frame.fusion_materials, tuple) or any(
                not isinstance(material, FusionMaterial)
                for material in frame.fusion_materials
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} fusion_materials must be a tuple of records"
                )
            if (
                not isinstance(frame.next_index, int)
                or isinstance(frame.next_index, bool)
                or frame.next_index < 0
                or frame.next_index > len(frame.operations)
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} next_index out of range: "
                    f"{frame.next_index}/{len(frame.operations)}"
                )
            source_card_id = getattr(frame.source_card, "card_id", None)
            if frame.source_card_id != source_card_id:
                raise IllegalCommand(
                    f"Invariant failed: {zone} source_card_id mismatch"
                )
            if not isinstance(frame.source_name, str) or not frame.source_name:
                raise IllegalCommand(
                    f"Invariant failed: {zone} source_name is empty"
                )
            if frame.source_entity_id is not None and frame.source_entity_id <= 0:
                raise IllegalCommand(
                    f"Invariant failed: {zone} source_entity_id must be positive"
                )
            snapshot = frame.source_snapshot
            if snapshot is not None:
                if not isinstance(snapshot, SourceStateSnapshot):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} source_snapshot is invalid"
                    )
                if (
                    snapshot.entity_id != frame.source_entity_id
                    or snapshot.controller != frame.controller
                    or snapshot.card_id != frame.source_card_id
                    or snapshot.card_type != frame.source_card.card_type
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} source_snapshot identity mismatch"
                    )
                if any(
                    value is not None
                    and (
                        not isinstance(value, int)
                        or isinstance(value, bool)
                    )
                    for value in (snapshot.attack, snapshot.health)
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} source_snapshot stats are invalid"
                    )
                if (
                    not isinstance(snapshot.evolved, bool)
                    or not isinstance(snapshot.super_evolved, bool)
                    or snapshot.super_evolved and not snapshot.evolved
                    or not isinstance(snapshot.effective_keywords, frozenset)
                    or any(
                        not isinstance(keyword, str) or not keyword
                        for keyword in snapshot.effective_keywords
                    )
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} source_snapshot state is invalid"
                    )
            if (
                not isinstance(frame.source_spellboost_count, int)
                or isinstance(frame.source_spellboost_count, bool)
                or frame.source_spellboost_count < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} source_spellboost_count is invalid"
                )
            if (
                not isinstance(frame.source_cost, int)
                or isinstance(frame.source_cost, bool)
                or frame.source_cost < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} source_cost is invalid"
                )
            if (
                not isinstance(frame.distributed_value, int)
                or isinstance(frame.distributed_value, bool)
                or frame.distributed_value < 0
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} distributed_value is invalid"
                )
            if not isinstance(frame.label, str) or not frame.label:
                raise IllegalCommand(
                    f"Invariant failed: {zone} label is empty"
                )

            def check_effect_target_id(value: int | None, field: str) -> None:
                if value is None:
                    return
                if not isinstance(value, int) or isinstance(value, bool):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} {field} is not an integer target id"
                    )
                if _is_leader_target_id(value):
                    leader_index = _leader_index_from_target_id(value)
                    if leader_index not in (0, 1):
                        raise IllegalCommand(
                            f"Invariant failed: {zone} {field} leader index out of range"
                        )
                elif value <= 0:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} {field} must be positive or leader"
                    )

            check_effect_target_id(frame.pending_target_id, "pending_target_id")
            if not isinstance(frame.pending_target_ids, list):
                raise IllegalCommand(
                    f"Invariant failed: {zone} pending_target_ids must be a list"
                )
            if frame.pending_target_id is not None and frame.pending_target_ids:
                raise IllegalCommand(
                    f"Invariant failed: {zone} has both single and multi pending targets"
                )
            for target_index, target_id in enumerate(frame.pending_target_ids):
                check_effect_target_id(
                    target_id,
                    f"pending_target_ids[{target_index}]",
                )
            if not isinstance(frame._all_target_ids, list):
                raise IllegalCommand(
                    f"Invariant failed: {zone} _all_target_ids must be a list"
                )
            for target_index, target_id in enumerate(frame._all_target_ids):
                check_effect_target_id(target_id, f"_all_target_ids[{target_index}]")
            if (
                not isinstance(frame._all_target_index, int)
                or isinstance(frame._all_target_index, bool)
                or frame._all_target_index < 0
                or frame._all_target_index > len(frame._all_target_ids)
            ):
                raise IllegalCommand(
                    f"Invariant failed: {zone} _all_target_index out of range"
                )
            if not isinstance(frame._target_bindings, dict):
                raise IllegalCommand(
                    f"Invariant failed: {zone} _target_bindings must be a dict"
                )
            for key, target_ids in frame._target_bindings.items():
                if not isinstance(key, str) or not key:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} has invalid target binding key"
                    )
                if not isinstance(target_ids, tuple):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} target binding must be a tuple"
                    )
                for target_index, target_id in enumerate(target_ids):
                    check_effect_target_id(
                        target_id,
                        f"_target_bindings[{key!r}][{target_index}]",
                    )
            if not isinstance(frame._target_binding_operations, dict):
                raise IllegalCommand(
                    f"Invariant failed: {zone} _target_binding_operations must be a dict"
                )
            if set(frame._target_binding_operations) != set(frame._target_bindings):
                raise IllegalCommand(
                    f"Invariant failed: {zone} target bindings and operations differ"
                )
            for key, operation in frame._target_binding_operations.items():
                if key not in frame._target_bindings:
                    raise IllegalCommand(
                        f"Invariant failed: {zone} target binding operation lacks target"
                    )
                if not isinstance(operation, EffectOperation):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} target binding operation is invalid"
                    )
                if (
                    not frame._target_bindings[key]
                    and not _operation_produces_output_binding(operation)
                ):
                    raise IllegalCommand(
                        f"Invariant failed: {zone} selected target binding is empty"
                    )
            if not isinstance(frame._target_binding_snapshots, dict):
                raise IllegalCommand(
                    f"Invariant failed: {zone} _target_binding_snapshots must be a dict"
                )
            if set(frame._target_binding_snapshots) != set(frame._target_bindings):
                raise IllegalCommand(
                    f"Invariant failed: {zone} target bindings and snapshots differ"
                )
            self._assert_target_snapshots(zone, frame)
            self._assert_frame_operations(zone, frame)

            self._assert_frame_batches(zone, frame)

    def _assert_event_queue(self, state: GameState) -> None:
        for event_index, event in enumerate(state.event_queue):
            if event.player_index not in (0, 1):
                raise IllegalCommand(
                    f"Invariant failed: event_queue[{event_index}] player out of range"
                )
            if (
                event.listener_sources is not None
                and (
                    not isinstance(event.listener_sources, tuple)
                    or any(
                        not isinstance(record, tuple)
                        or len(record) != 4
                        or record[0] not in (0, 1)
                        or record[1] not in {
                            zone.value for zone in ListenerZone
                        }
                        or not isinstance(record[2], int)
                        or isinstance(record[2], bool)
                        or record[2] <= 0
                        or not isinstance(record[3], int)
                        or isinstance(record[3], bool)
                        or record[3] <= 0
                        for record in event.listener_sources
                    )
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: event_queue[{event_index}] "
                    "listener source snapshot is invalid"
                )
            if (
                event.emblem_sources is not None
                and (
                    not isinstance(event.emblem_sources, tuple)
                    or any(
                        not isinstance(record, tuple)
                        or len(record) != 2
                        or record[0] not in (0, 1)
                        or not isinstance(record[1], int)
                        or isinstance(record[1], bool)
                        or record[1] <= 0
                        for record in event.emblem_sources
                    )
                )
            ):
                raise IllegalCommand(
                    f"Invariant failed: event_queue[{event_index}] "
                    "emblem source snapshot is invalid"
                )

    def _assert_history(self, state: GameState) -> None:
        death_sequences: set[int] = set()
        for record in state.destroyed_followers:
            if record.owner not in (0, 1):
                raise IllegalCommand("Invariant failed: destroyed follower owner out of range")
            if (
                record.death_sequence <= 0
                or record.death_sequence in death_sequences
            ):
                raise IllegalCommand(
                    "Invariant failed: destroyed follower death_sequence "
                    "must be unique and positive"
                )
            death_sequences.add(record.death_sequence)
            if record.definition.card_type != "随从":
                raise IllegalCommand(
                    "Invariant failed: destroyed follower definition is not a follower"
                )
            if (
                not isinstance(record.destroyed_turn, int)
                or isinstance(record.destroyed_turn, bool)
                or record.destroyed_turn < 0
                or record.destroyed_turn > state.turn
            ):
                raise IllegalCommand(
                    "Invariant failed: destroyed follower destroyed_turn is invalid"
                )
        for record in state.destroyed_amulets:
            if record.owner not in (0, 1):
                raise IllegalCommand(
                    "Invariant failed: destroyed amulet owner out of range"
                )
            if (
                record.death_sequence <= 0
                or record.death_sequence in death_sequences
            ):
                raise IllegalCommand(
                    "Invariant failed: destroyed amulet death_sequence "
                    "must be unique and positive"
                )
            death_sequences.add(record.death_sequence)
            if record.play_mode_id is not None and (
                not isinstance(record.play_mode_id, str)
                or not record.play_mode_id
            ):
                raise IllegalCommand(
                    "Invariant failed: destroyed amulet play_mode_id is invalid"
                )
            if record.summon_countdown is not None and (
                not isinstance(record.summon_countdown, int)
                or isinstance(record.summon_countdown, bool)
                or record.summon_countdown < 0
            ):
                raise IllegalCommand(
                    "Invariant failed: destroyed amulet summon_countdown is invalid"
                )
            if (
                not isinstance(record.destroyed_turn, int)
                or isinstance(record.destroyed_turn, bool)
                or record.destroyed_turn < 0
                or record.destroyed_turn > state.turn
            ):
                raise IllegalCommand(
                    "Invariant failed: destroyed amulet destroyed_turn is invalid"
                )
        follower_entry_sequences: set[int] = set()
        for record in state.follower_entries:
            if record.owner not in (0, 1):
                raise IllegalCommand(
                    "Invariant failed: follower entry owner out of range"
                )
            if (
                record.entry_sequence <= 0
                or record.entry_sequence in follower_entry_sequences
            ):
                raise IllegalCommand(
                    "Invariant failed: follower entry sequence must be unique and positive"
                )
            follower_entry_sequences.add(record.entry_sequence)
            if (
                not isinstance(record.entered_turn, int)
                or isinstance(record.entered_turn, bool)
                or record.entered_turn < 0
                or record.entered_turn > state.turn
            ):
                raise IllegalCommand(
                    "Invariant failed: follower entry entered_turn is invalid"
                )
            if record.definition.card_type != "随从":
                raise IllegalCommand(
                    "Invariant failed: follower entry definition is not a follower"
                )
            if not isinstance(record.entry_cause, str) or not record.entry_cause:
                raise IllegalCommand(
                    "Invariant failed: follower entry cause is invalid"
                )
        if (
            state._next_follower_entry_sequence <= 0
            or state._next_follower_entry_sequence
            <= max(follower_entry_sequences, default=0)
        ):
            raise IllegalCommand(
                "Invariant failed: next follower entry sequence is invalid"
            )
        for batch in state.death_queue:
            if batch.batch_id <= 0:
                raise IllegalCommand("Invariant failed: death batch id must be positive")
            for record in batch.records:
                if record.owner not in (0, 1):
                    raise IllegalCommand("Invariant failed: death record owner out of range")
                if (
                    not isinstance(record.effective_keywords, frozenset)
                    or any(
                        not isinstance(keyword, str) or not keyword
                        for keyword in record.effective_keywords
                    )
                ):
                    raise IllegalCommand(
                        "Invariant failed: death record keywords are invalid"
                    )
                if any(
                    value is not None
                    and (
                        not isinstance(value, int)
                        or isinstance(value, bool)
                    )
                    for value in (record.attack, record.health)
                ):
                    raise IllegalCommand(
                        "Invariant failed: death record source stats are invalid"
                    )
                if (
                    not isinstance(record.evolved, bool)
                    or not isinstance(record.super_evolved, bool)
                    or record.super_evolved and not record.evolved
                ):
                    raise IllegalCommand(
                        "Invariant failed: death record evolution state is invalid"
                    )
