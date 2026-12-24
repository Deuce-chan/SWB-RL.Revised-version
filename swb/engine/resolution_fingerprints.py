from __future__ import annotations

from enum import Enum
from swb.db.repository import CardDefinition
from swb.engine.abilities import PlaceholderAbilityEvent
from swb.engine.commands import ChoiceOption, ChoiceRequest
from swb.engine.effects import (
    BoundTargetSnapshot,
    Condition,
    DeckFilter,
    EffectFrame,
    EffectOperation,
    HandFilter,
    SourceStateSnapshot,
    ValueExpression,
)
from swb.engine.events import GameEvent
from swb.engine.faith import FaithInstance
from swb.engine.state import (
    Amulet,
    BoardCard,
    DeathBatch,
    DeathRecord,
    DeckCard,
    DestroyedAmuletRecord,
    DestroyedFollowerRecord,
    FollowerEntryRecord,
    FusionMaterial,
    GraveyardCard,
    HandCard,
    CostModifier,
    PlayerState,
    StatModifier,
    Unit,
)


class FingerprintMixin:
    def deterministic_fingerprint(self) -> dict[str, object]:
        """Return a comparable full-state summary for replay diagnostics.

        The fingerprint intentionally includes hidden state such as deck order
        and RNG state. It is for engine tests and debugging, not RL
        observations or public match info.
        """
        return {
            "state": {
                "active_player": self.state.active_player,
                "first_player": self.state.first_player,
                "mulligan_completed": tuple(self.state.mulligan_completed),
                "turn": self.state.turn,
                "phase": self.state.phase.value,
                "winner": self.state.winner,
                "resolution_steps": self.state.resolution_steps,
                "next_entity_id": self.state.next_entity_id,
                "next_death_sequence": self.state._next_death_sequence,
                "next_follower_entry_sequence": (
                    self.state._next_follower_entry_sequence
                ),
                "players": tuple(
                    self._player_fingerprint(player)
                    for player in self.state.players
                ),
                "event_queue": tuple(
                    self._event_fingerprint(event)
                    for event in self.state.event_queue
                ),
                "pending_choice": self._choice_fingerprint(
                    self.state.pending_choice
                ),
                "effect_stack": tuple(
                    self._effect_frame_fingerprint(frame)
                    for frame in self.state.effect_stack
                ),
                "death_queue": tuple(
                    self._death_batch_fingerprint(batch)
                    for batch in self.state.death_queue
                ),
                "destroyed_followers": tuple(
                    self._destroyed_follower_fingerprint(record)
                    for record in self.state.destroyed_followers
                ),
                "destroyed_amulets": tuple(
                    self._destroyed_amulet_fingerprint(record)
                    for record in self.state.destroyed_amulets
                ),
                "follower_entries": tuple(
                    self._follower_entry_fingerprint(record)
                    for record in self.state.follower_entries
                ),
                "listener_activation_counts": tuple(
                    sorted(self.state.listener_activation_counts.items())
                ),
                "listener_once_per_turn_used": tuple(
                    sorted(self.state.listener_once_per_turn_used)
                ),
            },
            "logs": tuple(self.logs),
            "event_history": tuple(
                self._event_fingerprint(event)
                for event in self.event_history
            ),
            "placeholder_ability_events": tuple(
                self._placeholder_event_fingerprint(event)
                for event in self.placeholder_ability_events
            ),
            "rng_state": self.random.getstate(),
            "internals": {
                "death_causes": tuple(
                    (entity_id, cause.value)
                    for entity_id, cause in sorted(self._death_causes.items())
                ),
                "suspended_batch": self._death_batch_fingerprint(
                    self._suspended_batch
                ),
                "suspended_record": self._death_record_fingerprint(
                    self._suspended_record
                ),
                "suspended_lw_records": tuple(
                    self._death_record_fingerprint(record)
                    for record in self._suspended_lw_records
                ),
                "defer_last_words": self._defer_last_words,
                "deferred_death_batches": tuple(
                    (
                        self._death_batch_fingerprint(batch),
                        tuple(
                            self._death_record_fingerprint(record)
                            for record in records
                        ),
                    )
                    for batch, records in self._deferred_death_batches
                ),
                "suspended_action": self._suspended_action,
                "suspended_action_state": self._fingerprint_value(
                    self._suspended_action_state
                ),
                "suspended_event_state": self._fingerprint_value(
                    self._suspended_event_state
                ),
                "spellboost_pending": self._spellboost_pending,
                "pending_spellboost_player": self._pending_spellboost_player,
                "pending_spellboost_source_card_id": (
                    self._pending_spellboost_source_card_id
                ),
                "pending_spellboost_source_entity_id": (
                    self._pending_spellboost_source_entity_id
                ),
                "emblem_batches": tuple(
                    (
                        batch_id,
                        self._fingerprint_value(batch),
                    )
                    for batch_id, batch in sorted(self._emblem_batches.items())
                ),
                "next_emblem_batch_id": self._next_emblem_batch_id,
                "listener_batches": tuple(
                    (
                        batch_id,
                        self._fingerprint_value(batch),
                    )
                    for batch_id, batch in sorted(self._listener_batches.items())
                ),
                "next_listener_batch_id": self._next_listener_batch_id,
                "emblem_expiration_batches": tuple(
                    (
                        batch_id,
                        self._fingerprint_value(batch),
                    )
                    for batch_id, batch in sorted(
                        self._emblem_expiration_batches.items()
                    )
                ),
                "next_emblem_expiration_batch_id": (
                    self._next_emblem_expiration_batch_id
                ),
                "stabilizing": self._stabilizing,
                "next_modifier_id": self._next_modifier_id,
                "next_choice_request_id": self._next_choice_request_id,
                "active_super_evolution_attack": (
                    None
                    if self._active_super_evolution_attack is None
                    else (
                        self._active_super_evolution_attack.controller,
                        self._active_super_evolution_attack.attacker_id,
                        self._active_super_evolution_attack.target_id,
                        self._active_super_evolution_attack.attacker_card_id,
                        self._active_super_evolution_attack.attacker_name,
                        self._active_super_evolution_attack.bonus_resolved,
                    )
                ),
            },
        }

    def _player_fingerprint(self, player: PlayerState) -> dict[str, object]:
        fingerprint = {
            "class_id": player.class_id,
            "class_name": player.class_name,
            "health": player.health,
            "max_health": player.max_health,
            "max_mana": player.max_mana,
            "mana": player.mana,
            "extra_pp_available": player.extra_pp_available,
            "extra_pp_uses": player.extra_pp_uses,
            "extra_pp_refresh_done": player.extra_pp_refresh_done,
            "extra_pp_active_turn": player.extra_pp_active_turn,
            "fatigue": player.fatigue,
            "empty_deck_outcome": player.empty_deck_outcome.value,
            "evolution_points": player.evolution_points,
            "super_evolution_points": player.super_evolution_points,
            "turns_started": player.turns_started,
            "evolved_this_turn": player.evolved_this_turn,
            "super_evolved_this_turn": player.super_evolved_this_turn,
            "followers_evolved_this_match": player.followers_evolved_this_match,
            "amulet_acted_this_turn": player.amulet_acted_this_turn,
            "evidence_acted_this_turn": player.evidence_acted_this_turn,
            "cards_played_this_turn": player.cards_played_this_turn,
            "played_base_costs": sorted(player.played_base_costs),
            "attacked_leader_this_turn": player.attacked_leader_this_turn,
            "attacked_leader_last_turn": player.attacked_leader_last_turn,
            "follower_attacks_this_turn": player.follower_attacks_this_turn,
            "followers_destroyed_this_turn": (
                player.followers_destroyed_this_turn
            ),
            "cooperation": player.cooperation,
            "shadows": player.shadows,
            "leader_barrier_charges": player.leader_barrier_charges,
            "leader_damage_modifiers": tuple(
                (
                    modifier.modifier_id,
                    modifier.amount,
                    modifier.duration,
                    modifier.expires_for_player,
                    modifier.source_controller,
                    modifier.source_entity_id,
                    modifier.source_card_id,
                    modifier.mode,
                )
                for modifier in player.leader_damage_modifiers
            ),
            "next_graveyard_sequence": player._next_graveyard_sequence,
            "next_emblem_sequence": player._next_emblem_sequence,
            "next_faith_sequence": player._next_faith_sequence,
            "next_fusion_sequence": player._next_fusion_sequence,
            "deck": tuple(
                self._deck_card_fingerprint(card)
                for card in player.deck
            ),
            "hand": tuple(
                self._hand_card_fingerprint(card)
                for card in player.hand
            ),
            "hand_entity_ids": tuple(player.hand_entity_ids),
            **({"copied_fusion_ids": tuple(sorted(player._copied_fusion_materials))}
               if player._copied_fusion_materials else {}),
            "fusion_materials": tuple(
                self._fusion_material_fingerprint(material)
                for material in player.fusion_materials
            ),
            "board": tuple(
                self._board_entity_fingerprint(entity)
                for entity in player.board
            ),
            "graveyard": tuple(
                self._graveyard_card_fingerprint(card)
                for card in player.graveyard
            ),
            "banished": tuple(
                self._card_fingerprint(card)
                for card in player.banished
            ),
            "emblems": tuple(
                self._emblem_instance_fingerprint(emblem)
                for emblem in player.emblems
            ),
            "faiths": tuple(
                self._faith_instance_fingerprint(faith)
                for faith in player.faiths
            ),
        }
        if self._extra_pp_is_pending(player):
            fingerprint["extra_pp_pending"] = True
        return fingerprint

    def _card_fingerprint(
        self,
        card: CardDefinition | None,
    ) -> tuple[object, ...] | None:
        if card is None:
            return None
        return (
            card.card_id,
            card.card_set_id,
            card.class_id,
            card.class_name,
            card.tribe_id,
            card.tribe_name,
            card.name,
            card.cost,
            card.card_type,
            card.attack,
            card.life,
            tuple(sorted(card.keywords)),
            card.support_level,
            card.is_collectible,
            tuple(
                (
                    effect.kind,
                    effect.amount,
                    effect.secondary_amount,
                )
                for effect in card.fanfare_effects
            ),
            tuple(sorted(ability.value for ability in card.ability_keywords)),
        )

    def _deck_card_fingerprint(
        self,
        card: CardDefinition | DeckCard,
    ) -> object:
        if not isinstance(card, DeckCard):
            return self._card_fingerprint(card)
        return {
            "zone_type": "DeckCard",
            "returned_hand": (
                self._hand_card_fingerprint(card.returned_hand)
                if card.returned_hand is not None else None
            ),
            "definition": self._card_fingerprint(card.definition),
            "current_cost": card.current_cost,
            "attack": card.attack,
            "life": card.life,
            "cost_modifiers": tuple(
                self._cost_modifier_fingerprint(modifier)
                for modifier in card.cost_modifiers
            ),
            "stat_modifiers": tuple(
                self._stat_modifier_fingerprint(modifier)
                for modifier in card.stat_modifiers
            ),
        }

    def _hand_card_fingerprint(self, card) -> dict[str, object]:
        if not isinstance(card, HandCard):
            return {
                "zone_type": type(card).__name__,
                "definition": self._card_fingerprint(card),
                "entity_id": None,
            }
        return {
            "zone_type": "HandCard",
            "last_words_removed": card.last_words_removed,
            "definition": self._card_fingerprint(card.definition),
            "entity_id": card.entity_id,
            "current_cost": card.current_cost,
            "spellboost_count": card.spellboost_count,
            "spellboost_cost_reduction": card.spellboost_cost_reduction,
            "cannot_be_played": card.cannot_be_played,
            "origin": card.origin.value,
            "source_origin": (
                None if card.source_origin is None else card.source_origin.value
            ),
            "cost_modifiers": tuple(
                self._cost_modifier_fingerprint(modifier)
                for modifier in card.cost_modifiers
            ),
            "stat_modifiers": tuple(
                self._stat_modifier_fingerprint(modifier)
                for modifier in card.stat_modifiers
            ),
            "fused_material_ids": tuple(card.fused_material_ids),
            "fusion_used_turn": card.fusion_used_turn,
            "evolutions_while_in_hand": card.evolutions_while_in_hand,
            "union_burst_gauge_bonus": card.union_burst_gauge_bonus,
            "effective_keywords": tuple(sorted(card.effective_keywords)),
            "printed_keyword_overrides": tuple(
                sorted(card.printed_keyword_overrides)
            ),
            "permanent_keywords": tuple(sorted(card.permanent_keywords)),
            "temporary_keywords": tuple(
                (
                    modifier.keyword,
                    modifier.duration,
                    modifier.expires_for_player,
                )
                for modifier in card.temporary_keywords
            ),
            "removed_keywords": tuple(sorted(card.removed_keywords)),
            "temporary_keyword_removals": tuple(
                (
                    modifier.keyword,
                    modifier.duration,
                    modifier.expires_for_player,
                )
                for modifier in card.temporary_keyword_removals
            ),
            "granted_last_words": tuple(
                tuple(
                    self._operation_fingerprint(operation)
                    for operation in granted_ability
                )
                for granted_ability in card.granted_last_words
            ),
            "effect_destroy_immunity": card.effect_destroy_immunity,
        }

    def _board_entity_fingerprint(
        self,
        entity: BoardCard,
    ) -> dict[str, object]:
        base = {
            "zone_type": type(entity).__name__,
            "definition": self._card_fingerprint(entity.definition),
            "entity_id": entity.entity_id,
            "origin": entity.origin.value,
            "source_origin": (
                None if entity.source_origin is None else entity.source_origin.value
            ),
            "fused_material_ids": tuple(entity.fused_material_ids),
        }
        if isinstance(entity, Unit):
            base.update({
                "attack": entity.attack,
                "health": entity.health,
                "max_health": entity.max_health,
                "base_attack": entity.base_attack,
                "base_health": entity.base_health,
                "can_attack": entity.can_attack,
                "attacks_remaining": entity.attacks_remaining,
                "attacks_per_turn": entity.attacks_per_turn,
                "attack_capacity_modifiers": tuple(
                    (
                        modifier.attacks_per_turn,
                        modifier.duration,
                        modifier.expires_for_player,
                    )
                    for modifier in entity.attack_capacity_modifiers
                ),
                "evolved": entity.evolved,
                "super_evolved": entity.super_evolved,
                "super_evolved_turn": entity.super_evolved_turn,
                "rush_only": entity.rush_only,
                "barrier_charges": entity.barrier_charges,
                "ambush_active": entity.ambush_active,
                "summoned_this_turn": entity.summoned_this_turn,
                "permanent_keywords": tuple(sorted(entity.permanent_keywords)),
                "temporary_keywords": tuple(
                    self._keyword_modifier_fingerprint(modifier)
                    for modifier in entity.temporary_keywords
                ),
                "removed_keywords": tuple(sorted(entity.removed_keywords)),
                "temporary_keyword_removals": tuple(
                    self._keyword_removal_fingerprint(modifier)
                    for modifier in entity.temporary_keyword_removals
                ),
                "stat_modifiers": tuple(
                    self._stat_modifier_fingerprint(modifier)
                    for modifier in entity.stat_modifiers
                ),
                "attack_restrictions": tuple(
                    self._attack_restriction_fingerprint(modifier)
                    for modifier in entity.attack_restrictions
                ),
                "targeting_restrictions": tuple(
                    self._targeting_restriction_fingerprint(modifier)
                    for modifier in entity.targeting_restrictions
                ),
                "printed_abilities_removed": entity.printed_abilities_removed,
                "last_words_removed": entity.last_words_removed,
                "granted_last_words": tuple(
                    tuple(
                        self._operation_fingerprint(operation)
                        for operation in granted_ability
                    )
                    for granted_ability in entity.granted_last_words
                ),
                "effect_destroy_immunity": entity.effect_destroy_immunity,
                "turn_end_destroy_timings": tuple(
                    sorted(
                        timing.value
                        for timing in entity.turn_end_destroy_timings
                    )
                ),
                "turn_end_banish_timings": tuple(
                    sorted(
                        timing.value
                        for timing in entity.turn_end_banish_timings
                    )
                ),
                "granted_turn_end_abilities": tuple(
                    (
                        ability.timing.value,
                        tuple(
                            self._operation_fingerprint(operation)
                            for operation in ability.operations
                        ),
                    )
                    for ability in entity.granted_turn_end_abilities
                ),
                "random_choice_history": tuple(
                    sorted(entity.random_choice_history.items())
                ),
            })
        elif isinstance(entity, Amulet):
            base.update({
                "countdown": entity.countdown,
                "play_mode_id": entity.play_mode_id,
                "earth_sigil_count": entity.earth_sigil_count,
                "evidence_count": entity.evidence_count,
                "entered_turn": entity.entered_turn,
                "activated_turn": entity.activated_turn,
                "pending_destroy": entity.pending_destroy,
            })
        return base

    def _fusion_material_fingerprint(
        self,
        material: FusionMaterial,
    ) -> tuple[object, ...]:
        return (
            self._card_fingerprint(material.definition),
            material.entity_id,
            material.owner,
            material.consumed_sequence,
            material.fused_into_entity_id,
            material.origin.value,
            None if material.source_origin is None else material.source_origin.value,
            material.inherited_material_ids,
        )

    def _graveyard_card_fingerprint(
        self,
        card: GraveyardCard,
    ) -> tuple[object, ...]:
        return (
            self._card_fingerprint(card.definition),
            card.entity_id,
            card.owner,
            card.entered_sequence,
            card.entry_cause,
            card.derived,
            card.origin.value,
            card.token,
            None if card.source_origin is None else card.source_origin.value,
        )

    def _destroyed_follower_fingerprint(
        self,
        record: DestroyedFollowerRecord,
    ) -> tuple[object, ...]:
        return (
            self._card_fingerprint(record.definition),
            record.owner,
            record.death_sequence,
            record.cause.value,
            record.derived,
            record.token,
            record.origin.value,
            None if record.source_origin is None else record.source_origin.value,
            record.destroyed_turn,
        )

    def _destroyed_amulet_fingerprint(
        self,
        record: DestroyedAmuletRecord,
    ) -> tuple[object, ...]:
        return (
            self._card_fingerprint(record.definition),
            record.owner,
            record.death_sequence,
            record.cause.value,
            record.derived,
            record.token,
            record.origin.value,
            None if record.source_origin is None else record.source_origin.value,
            record.destroyed_turn,
            record.play_mode_id,
            record.summon_countdown,
        )

    def _follower_entry_fingerprint(
        self,
        record: FollowerEntryRecord,
    ) -> tuple[object, ...]:
        return (
            self._card_fingerprint(record.definition),
            record.owner,
            record.entry_sequence,
            record.entered_turn,
            record.entry_cause,
        )

    def _event_fingerprint(self, event: GameEvent) -> tuple[object, ...]:
        return (
            event.type.value,
            event.player_index,
            event.source_id,
            event.target_id,
            event.amount,
            self._fingerprint_value(event.metadata),
            event.listener_sources,
            event.emblem_sources,
        )

    def _choice_fingerprint(
        self,
        request: ChoiceRequest | None,
    ) -> dict[str, object] | None:
        if request is None:
            return None
        return {
            "player_index": request.player_index,
            "prompt": request.prompt,
            "continuation_id": request.continuation_id,
            "choice_kind": request.choice_kind.value,
            "request_id": request.request_id,
            "target_count": request.target_count,
            "allow_duplicate_targets": request.allow_duplicate_targets,
            "selected_options": tuple(
                (
                    option.option_id,
                    option.label,
                    option.entity_id,
                    option.leader_player_index,
                )
                for option in request.selected_options
            ),
            "options": tuple(
                (
                    option.option_id,
                    option.label,
                    option.entity_id,
                    option.leader_player_index,
                )
                for option in request.options
            ),
        }

    def _effect_frame_fingerprint(
        self,
        frame: EffectFrame,
    ) -> dict[str, object]:
        return {
            "controller": frame.controller,
            "source_card_id": frame.source_card_id,
            "source_name": frame.source_name,
            "source_entity_id": frame.source_entity_id,
            "source_card": self._card_fingerprint(frame.source_card),
            "source_snapshot": self._fingerprint_value(frame.source_snapshot),
            "source_spellboost_count": frame.source_spellboost_count,
            "source_cost": frame.source_cost,
            "distributed_value": frame.distributed_value,
            "operations": tuple(
                self._operation_fingerprint(operation)
                for operation in frame.operations
            ),
            "fusion_materials": tuple(
                self._fusion_material_fingerprint(material)
                for material in frame.fusion_materials
            ),
            "label": frame.label,
            "next_index": frame.next_index,
            "pending_target_id": frame.pending_target_id,
            "pending_target_ids": tuple(frame.pending_target_ids),
            "move_source_to_graveyard": frame.move_source_to_graveyard,
            "all_target_ids": tuple(frame._all_target_ids),
            "all_target_index": frame._all_target_index,
            "defer_stabilize": frame.defer_stabilize,
            "auto_resolve_choices": frame.auto_resolve_choices,
            "hand_source_entity_id": frame._hand_source_entity_id,
            "hand_source_origin": self._fingerprint_value(
                frame._hand_source_origin
            ),
            "hand_source_origin_parent": self._fingerprint_value(
                frame._hand_source_origin_parent
            ),
            "target_bindings": self._fingerprint_value(frame._target_bindings),
            "target_binding_operations": self._fingerprint_value(
                frame._target_binding_operations
            ),
            "target_binding_snapshots": self._fingerprint_value(
                frame._target_binding_snapshots
            ),
            "decision_meta": self._fingerprint_value(frame._decision_meta),
            "emblem_batch_id": frame.emblem_batch_id,
            "emblem_activation_owner": frame.emblem_activation_owner,
            "emblem_activation_entity_id": frame.emblem_activation_entity_id,
            "emblem_activation_trigger_index": (
                frame.emblem_activation_trigger_index
            ),
            "listener_batch_id": frame.listener_batch_id,
            "listener_activation_owner": frame.listener_activation_owner,
            "listener_activation_zone": frame.listener_activation_zone,
            "listener_activation_entity_id": (
                frame.listener_activation_entity_id
            ),
            "listener_activation_card_id": frame.listener_activation_card_id,
            "listener_activation_definition_index": (
                frame.listener_activation_definition_index
            ),
            "listener_activation_count": frame.listener_activation_count,
            "event_source_entity_id": frame.event_source_entity_id,
            "event_source_base_cost": frame.event_source_base_cost,
            "attack_target_entity_id": frame.attack_target_entity_id,
            "emblem_expiration_batch_id": frame.emblem_expiration_batch_id,
            "expiring_emblem_owner": frame.expiring_emblem_owner,
            "expiring_emblem_entity_id": frame.expiring_emblem_entity_id,
        }

    def _operation_fingerprint(
        self,
        operation: EffectOperation,
    ) -> tuple[object, ...]:
        return (
            operation.kind.value,
            operation.target.value,
            operation.amount,
            operation.secondary_amount,
            operation.card_id,
            operation.card_ids,
            operation.shuffle,
            (
                None
                if operation.empty_deck_outcome is None
                else operation.empty_deck_outcome.value
            ),
            operation.emblem_id,
            operation.keyword,
            operation.keywords,
            operation.restriction,
            tuple(
                self._condition_fingerprint(condition)
                for condition in operation.conditions
            ),
            self._expression_fingerprint(operation.amount_expr),
            self._expression_fingerprint(operation.secondary_expr),
            None if operation.mode is None else operation.mode.value,
            operation.leader_damage_mode.value,
            operation.duration.value,
            operation.set_attack,
            operation.set_health,
            operation.target_key,
            operation.bind_successful_targets,
            operation.condition_target_key,
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.earth_rite_operations
            ),
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.necromancy_operations
            ),
            operation.faith_id,
            operation.faith_ability_id,
            operation.faith_trigger,
            operation.faith_stacking,
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.faith_operations
            ),
            operation.graveyard_cost_max,
            operation.graveyard_cost_min,
            operation.graveyard_follower_only,
            operation.graveyard_card_type,
            self._deck_filter_fingerprint(operation.deck_filter),
            self._expression_fingerprint(operation.deck_filter_cost_expr),
            self._board_filter_fingerprint(operation.board_filter),
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.then_operations
            ),
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.else_operations
            ),
            tuple(
                (
                    option.option_id,
                    option.label,
                    tuple(
                        self._condition_fingerprint(condition)
                        for condition in option.conditions
                    ),
                    tuple(
                        self._operation_fingerprint(nested)
                        for nested in option.operations
                    ),
                )
                for option in operation.choose_one_options
            ),
            operation.choose_count,
            operation.optional_prompt,
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.optional_operations
            ),
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.repeat_operations
            ),
            tuple(
                self._operation_fingerprint(nested)
                for nested in operation.granted_operations
            ),
            tuple(
                (
                    option.option_id,
                    option.label,
                    tuple(
                        self._operation_fingerprint(nested)
                        for nested in option.operations
                    ),
                )
                for option in operation.random_choice_options
            ),
            tuple(
                tuple(
                    self._operation_fingerprint(nested)
                    for nested in bucket
                )
                for bucket in operation.random_distribution_operations
            ),
            operation.random_choice_history_key,
            operation.emblem_remove_mode,
            operation.requires_target,
            operation.requires_full_target_count,
            operation.target_count,
            self._expression_fingerprint(operation.target_count_expr),
            operation.allow_duplicate_targets,
            operation.exclude_source,
            operation.exclude_attack_target,
            operation.exclude_bound_key,
            self._hand_filter_fingerprint(operation.hand_filter),
            self._hand_filter_fingerprint(operation.history_filter),
            operation.distinct_card_names,
            operation.highest_base_cost_only,
            operation.include_leader,
            (
                None
                if operation.candidate_extreme is None
                else operation.candidate_extreme.value
            ),
            (
                None
                if operation.turn_end_destroy_timing is None
                else operation.turn_end_destroy_timing.value
            ),
            (
                None
                if operation.turn_end_banish_timing is None
                else operation.turn_end_banish_timing.value
            ),
            (
                None
                if operation.turn_end_ability_timing is None
                else operation.turn_end_ability_timing.value
            ),
        )

    def _condition_fingerprint(
        self,
        condition: Condition,
    ) -> tuple[object, ...]:
        return (
            condition.type.value,
            condition.value,
            condition.keyword,
            condition.card_type,
            self._board_filter_fingerprint(condition.board_filter),
            self._hand_filter_fingerprint(condition.card_filter),
            tuple(
                self._condition_fingerprint(nested)
                for nested in condition.conditions
            ),
        )

    def _expression_fingerprint(
        self,
        expression: ValueExpression | None,
    ) -> tuple[object, ...] | None:
        if expression is None:
            return None
        return (
            expression.type.value,
            expression.value,
            expression.binding_key,
            self._hand_filter_fingerprint(expression.card_filter),
            self._board_filter_fingerprint(expression.board_filter),
            tuple(
                self._expression_fingerprint(value)
                for value in expression.values
            ),
        )

    def _deck_filter_fingerprint(
        self,
        deck_filter: DeckFilter | None,
    ) -> tuple[object, ...] | None:
        if deck_filter is None:
            return None
        return (
            deck_filter.card_type,
            deck_filter.class_id,
            deck_filter.class_name,
            deck_filter.cost_min,
            deck_filter.cost_max,
            deck_filter.use_base_cost,
            deck_filter.costs,
            deck_filter.card_id,
            deck_filter.card_ids,
            deck_filter.card_name,
            deck_filter.tribe_id,
            deck_filter.tribe_name,
            deck_filter.life_min,
            deck_filter.life_max,
        ) + ((deck_filter.ability_filter,) if deck_filter.ability_filter else ())

    def _board_filter_fingerprint(
        self,
        board_filter,
    ) -> tuple[object, ...] | None:
        if board_filter is None:
            return None
        return (
            board_filter.card_type,
            board_filter.class_id,
            board_filter.class_name,
            board_filter.cost_min,
            board_filter.cost_max,
            board_filter.card_id,
            board_filter.card_name,
            board_filter.tribe_id,
            board_filter.tribe_name,
            board_filter.exclude_tribe_name,
            board_filter.evolved,
            board_filter.super_evolved,
            board_filter.damaged,
            board_filter.attacked_this_turn,
            board_filter.keyword,
        )

    def _hand_filter_fingerprint(
        self,
        hand_filter: HandFilter | None,
    ) -> tuple[object, ...] | None:
        if hand_filter is None:
            return None
        return (
            hand_filter.card_type,
            hand_filter.class_id,
            hand_filter.class_name,
            hand_filter.cost_min,
            hand_filter.cost_max,
            hand_filter.card_id,
            hand_filter.exclude_card_ids,
            hand_filter.card_name,
            hand_filter.tribe_id,
            hand_filter.tribe_name,
            hand_filter.keyword,
        )

    def _death_batch_fingerprint(
        self,
        batch: DeathBatch | None,
    ) -> tuple[object, ...] | None:
        if batch is None:
            return None
        return (
            batch.batch_id,
            tuple(
                self._death_record_fingerprint(record)
                for record in batch.records
            ),
        )

    def _death_record_fingerprint(
        self,
        record: DeathRecord | None,
    ) -> tuple[object, ...] | None:
        if record is None:
            return None
        return (
            record.owner,
            record.entity_id,
            record.card_id,
            record.card_name,
            record.card_type,
            self._card_fingerprint(record.definition),
            record.cause.value,
            record.source_player,
            record.source_entity_id,
            record.board_position,
            record.allows_last_words,
            tuple(sorted(record.effective_keywords)),
            record.attack,
            record.health,
            record.evolved,
            record.super_evolved,
            tuple(
                self._operation_fingerprint(operation)
                for operation in record.granted_last_words
            ),
        )

    def _emblem_instance_fingerprint(
        self,
        emblem,
    ) -> dict[str, object]:
        return {
            "emblem_id": emblem.emblem_id,
            "definition": self._emblem_definition_fingerprint(
                emblem.definition
            ),
            "entity_id": emblem.entity_id,
            "controller": emblem.controller,
            "created_sequence": emblem.created_sequence,
            "countdown": emblem.countdown,
            "countdown_before": emblem.countdown_before,
            "activation_counts": tuple(
                sorted(emblem.activation_counts.items())
            ),
            "random_choice_history": tuple(
                sorted(emblem.random_choice_history.items())
            ),
            "once_per_turn_used": tuple(sorted(emblem._once_per_turn_used)),
        }

    def _faith_instance_fingerprint(
        self,
        faith: FaithInstance,
    ) -> tuple[object, ...]:
        return (
            faith.faith_id,
            faith.source_card_id,
            faith.entity_id,
            faith.controller,
            faith.created_sequence,
            faith.value,
            faith.definition.initial_value,
            tuple(
                (
                    trigger.trigger.value,
                    trigger.amount,
                    (
                        None
                        if trigger.event_filter is None
                        else (
                            trigger.event_filter.card_type,
                            trigger.event_filter.class_id,
                            trigger.event_filter.class_name,
                            trigger.event_filter.tribe_id,
                            trigger.event_filter.tribe_name,
                            trigger.event_filter.cost_min,
                            trigger.event_filter.cost_max,
                            trigger.event_filter.current_costs,
                            trigger.event_filter.card_id,
                            trigger.event_filter.card_name,
                            trigger.event_filter.keyword,
                            trigger.event_filter.enhanced,
                            trigger.event_filter.cost_changed,
                        )
                    ),
                )
                for trigger in faith.definition.triggers
            ),
            tuple(
                (
                    ability.ability_id,
                    ability.trigger.value,
                    ability.granted_sequence,
                    tuple(
                        self._operation_fingerprint(operation)
                        for operation in ability.operations
                    ),
                )
                for ability in faith.granted_abilities
            ),
            faith._next_granted_ability_sequence,
            faith.mode_selection_bonus,
        )

    def _emblem_definition_fingerprint(
        self,
        definition,
    ) -> tuple[object, ...]:
        return (
            definition.emblem_id,
            definition.source_card_id,
            definition.stacking.value,
            definition.countdown,
            tuple(
                (
                    trigger.trigger,
                    tuple(
                        self._operation_fingerprint(operation)
                        for operation in trigger.operations
                    ),
                    tuple(
                        self._condition_fingerprint(condition)
                        for condition in trigger.conditions
                    ),
                    None if trigger.turn_scope is None else trigger.turn_scope.value,
                    None if trigger.event_scope is None else trigger.event_scope.value,
                    trigger.once_per_turn,
                    trigger.max_activations,
                    (
                        None
                        if trigger.event_filter is None
                        else (
                            trigger.event_filter.card_type,
                            trigger.event_filter.class_id,
                            trigger.event_filter.class_name,
                            trigger.event_filter.tribe_id,
                            trigger.event_filter.tribe_name,
                            trigger.event_filter.cost_min,
                            trigger.event_filter.cost_max,
                            trigger.event_filter.current_costs,
                            trigger.event_filter.card_id,
                            trigger.event_filter.card_name,
                            trigger.event_filter.keyword,
                            trigger.event_filter.enhanced,
                            trigger.event_filter.cost_changed,
                        )
                    ),
                )
                for trigger in definition.triggers
            ),
            tuple(
                self._operation_fingerprint(operation)
                for operation in definition.on_gain
            ),
            tuple(
                self._operation_fingerprint(operation)
                for operation in definition.on_expire
            ),
            tuple(
                self._operation_fingerprint(operation)
                for operation in definition.last_words
            ),
            tuple(sorted(passive.value for passive in definition.passives)),
        )

    def _cost_modifier_fingerprint(
        self,
        modifier: CostModifier,
    ) -> tuple[object, ...]:
        return (
            modifier.modifier_id,
            modifier.mode,
            modifier.amount,
            modifier.duration,
            modifier.expires_for_player,
        )

    def _keyword_modifier_fingerprint(
        self,
        modifier,
    ) -> tuple[object, ...]:
        return (
            modifier.keyword,
            modifier.duration,
            modifier.expires_for_player,
        )

    def _keyword_removal_fingerprint(
        self,
        modifier,
    ) -> tuple[object, ...]:
        return (
            modifier.keyword,
            modifier.duration,
            modifier.expires_for_player,
            modifier.restore_barrier_charge,
            modifier.restore_ambush,
        )

    def _stat_modifier_fingerprint(
        self,
        modifier: StatModifier,
    ) -> tuple[object, ...]:
        return (
            modifier.modifier_id,
            modifier.attack_delta,
            modifier.health_delta,
            modifier.duration,
            modifier.expires_for_player,
        )

    def _attack_restriction_fingerprint(
        self,
        modifier,
    ) -> tuple[object, ...]:
        return (
            modifier.restriction.value,
            modifier.duration,
            modifier.expires_for_player,
        )

    def _targeting_restriction_fingerprint(
        self,
        modifier,
    ) -> tuple[object, ...]:
        return (
            modifier.restriction.value,
            modifier.duration,
            modifier.expires_for_player,
        )

    def _placeholder_event_fingerprint(
        self,
        event: PlaceholderAbilityEvent,
    ) -> tuple[object, ...]:
        return (
            event.turn,
            event.player_index,
            event.card_id,
            event.card_name,
            event.ability.value,
            event.event.value,
        )

    def _fingerprint_value(self, value):
        if value is None or isinstance(value, (str, int, float, bool)):
            return value
        if isinstance(value, Enum):
            return value.value
        if isinstance(value, CardDefinition):
            return self._card_fingerprint(value)
        if isinstance(value, GameEvent):
            return self._event_fingerprint(value)
        if isinstance(value, EffectOperation):
            return self._operation_fingerprint(value)
        if isinstance(value, BoundTargetSnapshot):
            return (
                value.entity_id,
                value.controller,
                value.zone,
                value.card_id,
                value.card_type,
                value.card_name,
                value.cost,
                value.attack,
                self._card_fingerprint(value.definition),
            )
        if isinstance(value, SourceStateSnapshot):
            return (
                value.entity_id,
                value.controller,
                value.card_id,
                value.card_type,
                value.attack,
                value.health,
                value.evolved,
                value.super_evolved,
                tuple(sorted(value.effective_keywords)),
            )
        if isinstance(value, Condition):
            return self._condition_fingerprint(value)
        if isinstance(value, ValueExpression):
            return self._expression_fingerprint(value)
        if isinstance(value, EffectFrame):
            return self._effect_frame_fingerprint(value)
        if isinstance(value, ChoiceRequest):
            return self._choice_fingerprint(value)
        if isinstance(value, ChoiceOption):
            return (
                value.option_id,
                value.label,
                value.entity_id,
                value.leader_player_index,
            )
        if isinstance(value, DeathBatch):
            return self._death_batch_fingerprint(value)
        if isinstance(value, DeathRecord):
            return self._death_record_fingerprint(value)
        if isinstance(value, DestroyedFollowerRecord):
            return self._destroyed_follower_fingerprint(value)
        if isinstance(value, DestroyedAmuletRecord):
            return self._destroyed_amulet_fingerprint(value)
        if isinstance(value, FollowerEntryRecord):
            return self._follower_entry_fingerprint(value)
        if isinstance(value, GraveyardCard):
            return self._graveyard_card_fingerprint(value)
        if isinstance(value, HandCard):
            return self._hand_card_fingerprint(value)
        if isinstance(value, (Unit, Amulet)):
            return self._board_entity_fingerprint(value)
        if isinstance(value, (list, tuple)):
            return tuple(self._fingerprint_value(item) for item in value)
        if isinstance(value, (set, frozenset)):
            return tuple(
                sorted(
                    (
                        self._fingerprint_value(item)
                        for item in value
                    ),
                    key=repr,
                )
            )
        if isinstance(value, dict):
            return tuple(
                (
                    self._fingerprint_value(key),
                    self._fingerprint_value(item),
                )
                for key, item in sorted(value.items(), key=lambda pair: repr(pair[0]))
            )
        return repr(value)
