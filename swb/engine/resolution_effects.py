from __future__ import annotations

from dataclasses import replace
from swb.engine.effects import (
    BoundTargetSnapshot,
    EffectFrame,
    EffectKind,
    EffectOperation,
    TargetKind,
)
from swb.engine.events import EventType, GameEvent
from swb.engine.state import Amulet, StatModifier, Unit
from swb.engine.resolution_common import (
    DamageType,
    IllegalCommand,
    _expires_for_player,
    _is_leader_target_id,
    _leader_index_from_target_id,
)


class EffectMixin:
    def _execute_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        if effect.kind is EffectKind.SELECT_TARGETS:
            return
        if effect.kind is EffectKind.DRAW:
            self._resolve_draw_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.DRAW_SUMMON_FOREST_FOLLOWER:
            drawn = self._draw(frame.controller, reason=frame.source_name)
            if drawn and drawn.definition.class_id == 1 and drawn.card_type == "随从":
                self._execute_summon_from_hand(effect, frame, drawn.entity_id)
        elif effect.kind is EffectKind.DRAW_FILTERED:
            self._resolve_draw_filtered_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.HEAL_LEADER:
            self._resolve_heal_leader_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.HEAL_UNIT:
            self._resolve_heal_unit_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.HEAL_UNIT_AND_LEADER:
            self._resolve_heal_unit_and_leader_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.DAMAGE_LEADER:
            self._resolve_damage_leader_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.DAMAGE_UNIT:
            self._resolve_damage_unit_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.DISTRIBUTE_DAMAGE:
            self._execute_distribute_damage(effect, frame)
        elif effect.kind is EffectKind.SPEND_MANA:
            self._resolve_spend_mana_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.RESTORE_MANA:
            self._resolve_restore_mana_effect(effect, frame, target_id)
        elif effect.kind in {
            EffectKind.RESTORE_EVOLUTION_POINTS,
            EffectKind.RESTORE_SUPER_EVOLUTION_POINTS,
        }:
            self._resolve_restore_evolution_points_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.CHANGE_MAX_MANA:
            self._resolve_change_max_mana_effect(effect, frame, target_id)
        elif effect.kind in {
            EffectKind.SET_LEADER_MAX_HEALTH,
            EffectKind.CHANGE_LEADER_MAX_HEALTH,
        }:
            self._resolve_set_leader_max_health_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.BUFF_UNIT:
            self._resolve_buff_unit_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.SWAP_HAND_STATS:
            self._resolve_swap_hand_stats_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.BUFF_HAND_CARD:
            self._resolve_buff_hand_card_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.ADD_UNION_BURST_GAUGE:
            self._resolve_add_union_burst_gauge_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.DESTROY_SAME_NAME:
            self._resolve_destroy_same_name_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.DESTROY:
            self._resolve_destroy_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON:
            self._execute_summon(effect, frame)
        elif effect.kind is EffectKind.SUMMON_EVENT_DEFINITION:
            self._resolve_summon_event_definition_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON_SOURCE_DEFINITION:
            definition_id = frame.source_card_id
            if definition_id is not None:
                self._execute_summon(replace(effect, kind=EffectKind.SUMMON, card_id=definition_id), frame)
        elif effect.kind is EffectKind.SUMMON_COPY:
            self._execute_summon_copy(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON_EXACT_COPY:
            self._execute_summon_exact_copy(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON_HAND_COPY:
            self._execute_summon_hand_copy(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON_FROM_HAND:
            self._execute_summon_from_hand(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON_FROM_DECK:
            self._execute_summon_from_deck(effect, frame)
        elif effect.kind is EffectKind.SUMMON_DESTROYED_AMULETS:
            self._execute_summon_destroyed_amulets(effect, frame)
        elif effect.kind is EffectKind.BANISH:
            self._execute_banish(target_id, frame)
        elif effect.kind is EffectKind.BANISH_SAME_NAME:
            self._execute_banish_same_name(effect, frame, target_id)
        elif effect.kind is EffectKind.ADD_CARD:
            self._execute_add_card(effect, frame)
        elif effect.kind is EffectKind.ADD_CARD_TO_DECK:
            self._execute_add_card_to_deck(effect, frame)
        elif effect.kind is EffectKind.COPY_TO_HAND:
            self._execute_copy_to_hand(effect, frame, target_id)
        elif effect.kind is EffectKind.COPY_LEFTMOST_HAND_TO_HAND:
            self._execute_copy_leftmost_hand_to_hand(effect, frame)
        elif effect.kind is EffectKind.COPY_RANDOM_ENEMY_DECK_TO_HAND:
            self._execute_copy_random_enemy_deck_to_hand(effect, frame)
        elif effect.kind in {EffectKind.SHUFFLE_HIGHEST_DESTROYED, EffectKind.SUMMON_DISTINCT_DESTROYED}:
            self._resolve_destroyed_copies(effect, frame)
        elif effect.kind is EffectKind.COPY_DESTROYED_FOLLOWERS_TO_HAND:
            self._execute_copy_destroyed_followers_to_hand(effect, frame)
        elif effect.kind is EffectKind.REDRAW_HAND:
            self._execute_redraw_hand(frame)
        elif effect.kind is EffectKind.RETURN_TO_HAND:
            self._execute_return_to_hand(target_id, frame)
        elif effect.kind is EffectKind.RETURN_TO_DECK:
            self._execute_return_to_deck(target_id, frame)
        elif effect.kind is EffectKind.REDUCE_COUNTDOWN:
            self._execute_reduce_countdown(effect, frame, target_id)
        elif effect.kind is EffectKind.INCREASE_COUNTDOWN:
            self._execute_increase_countdown(effect, frame, target_id)
        elif effect.kind is EffectKind.DISCARD:
            self._execute_discard(target_id, frame)
        elif effect.kind is EffectKind.ADD_KEYWORD:
            self._execute_keyword_change(effect, frame, target_id, add=True)
        elif effect.kind is EffectKind.ADD_RANDOM_KEYWORDS:
            self._execute_add_random_keywords(effect, frame, target_id)
        elif effect.kind is EffectKind.GRANT_LAST_WORDS:
            self._execute_grant_last_words(effect, frame, target_id)
        elif effect.kind is EffectKind.GRANT_EFFECT_DESTROY_IMMUNITY:
            self._execute_grant_effect_destroy_immunity(frame, target_id)
        elif effect.kind is EffectKind.REMOVE_KEYWORD:
            self._execute_keyword_change(effect, frame, target_id, add=False)
        elif effect.kind is EffectKind.REMOVE_ALL_ABILITIES:
            self._execute_remove_all_abilities(frame, target_id)
        elif effect.kind is EffectKind.REMOVE_LAST_WORDS:
            self._execute_remove_last_words(frame, target_id)
        elif effect.kind is EffectKind.GRANT_ATTACKS_PER_TURN:
            self._execute_grant_attacks_per_turn(effect, frame, target_id)
        elif effect.kind is EffectKind.GRANT_TURN_END_DESTROY:
            self._execute_grant_turn_end_destroy(effect, frame, target_id)
        elif effect.kind is EffectKind.GRANT_TURN_END_BANISH:
            self._execute_grant_turn_end_banish(effect, frame, target_id)
        elif effect.kind is EffectKind.GRANT_TURN_END_ABILITY:
            self._execute_grant_turn_end_ability(effect, frame, target_id)
        elif effect.kind is EffectKind.ADD_LEADER_BARRIER:
            self._execute_add_leader_barrier(effect, frame)
        elif effect.kind is EffectKind.ADD_LEADER_DAMAGE_MODIFIER:
            self._execute_add_leader_damage_modifier(effect, frame)
        elif effect.kind is EffectKind.CHANGE_COST:
            self._execute_change_cost(effect, frame, target_id)
        elif effect.kind is EffectKind.CHANGE_DECK_COST:
            self._execute_change_deck_cost(effect, frame)
        elif effect.kind is EffectKind.BUFF_DECK_CARDS:
            self._execute_buff_deck_cards(effect, frame)
        elif effect.kind is EffectKind.REPLACE_DECK:
            self._execute_replace_deck(effect, frame)
        elif effect.kind is EffectKind.BANISH_LOWEST_COST_HAND:
            self._banish_lowest_cost_hand(frame)
        elif effect.kind is EffectKind.BANISH_DECK_DUPLICATES:
            self._execute_banish_deck_duplicates(frame)
        elif effect.kind is EffectKind.DISCARD_EVIDENCE_DAMAGE:
            self._resolve_discard_evidence_damage_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.BANISH_DECK_FILTERED:
            self._execute_banish_deck_filtered(effect, frame)
        elif effect.kind is EffectKind.SET_EMPTY_DECK_OUTCOME:
            self._execute_set_empty_deck_outcome(effect, frame)
        elif effect.kind is EffectKind.TRANSFORM:
            self._execute_transform(effect, frame, target_id)
        elif effect.kind is EffectKind.TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK:
            self._resolve_transform_board_from_random_own_deck_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.TRANSFORM_DECK_CARDS:
            self._execute_transform_deck_cards(effect, frame)
        elif effect.kind is EffectKind.TRANSFORM_HAND_FROM_RANDOM_ENEMY_DECK:
            self._resolve_transform_hand_from_random_enemy_deck_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.SET_STATS:
            self._execute_set_stats(effect, frame, target_id)
        elif effect.kind is EffectKind.EVOLVE_UNIT:
            self._execute_evolve_unit(frame, target_id)
        elif effect.kind is EffectKind.SUPER_EVOLVE_UNIT:
            self._execute_super_evolve_unit(frame, target_id)
        elif effect.kind is EffectKind.ADD_ATTACK_RESTRICTION:
            self._execute_attack_restriction(effect, frame, target_id, add=True)
        elif effect.kind is EffectKind.REMOVE_ATTACK_RESTRICTION:
            self._execute_attack_restriction(effect, frame, target_id, add=False)
        elif effect.kind is EffectKind.ADD_TARGETING_RESTRICTION:
            self._execute_targeting_restriction(effect, frame, target_id, add=True)
        elif effect.kind is EffectKind.REMOVE_TARGETING_RESTRICTION:
            self._execute_targeting_restriction(effect, frame, target_id, add=False)
        elif effect.kind is EffectKind.SPELLBOOST_HAND:
            self._execute_spellboost_hand(effect, frame, target_id)
        elif effect.kind is EffectKind.ADD_COMBO:
            self._execute_add_combo(effect, frame)
        elif effect.kind is EffectKind.ADD_SHADOWS:
            self._execute_add_shadows(effect, frame)
        elif effect.kind is EffectKind.CONSUME_EVIDENCE:
            self._resolve_consume_evidence_effect(effect, frame, target_id)
        elif effect.kind is EffectKind.ADD_EARTH_SIGILS:
            self._execute_add_earth_sigils(effect, frame)
        elif effect.kind is EffectKind.EARTH_RITE:
            self._execute_earth_rite(effect, frame)
        elif effect.kind is EffectKind.CONSUME_FAITH:
            self._execute_consume_faith(effect, frame)
        elif effect.kind is EffectKind.GRANT_FAITH_ABILITY:
            self._execute_grant_faith_ability(effect, frame)
        elif effect.kind is EffectKind.GRANT_FAITH_MODE_SELECTION_BONUS:
            self._execute_grant_faith_mode_selection_bonus(effect, frame)
        elif effect.kind is EffectKind.RANDOM_CHOICE:
            self._execute_random_choice(effect, frame)
        elif effect.kind is EffectKind.RANDOM_DISTRIBUTE:
            self._execute_random_distribute(effect, frame)
        elif effect.kind is EffectKind.NECROMANCY:
            self._execute_necromancy(effect, frame, target_id)
        elif effect.kind is EffectKind.REANIMATE:
            self._execute_reanimate(effect, frame, target_id)
        elif effect.kind is EffectKind.SUMMON_FROM_GRAVEYARD:
            self._execute_summon_from_graveyard(effect, frame, target_id)
        elif effect.kind is EffectKind.RETURN_FROM_GRAVEYARD_TO_HAND:
            self._execute_return_from_graveyard_to_hand(effect, frame, target_id)
        elif effect.kind is EffectKind.BANISH_FROM_GRAVEYARD:
            self._execute_banish_from_graveyard(effect, frame, target_id)
        elif effect.kind in (EffectKind.GAIN_EMBLEM, EffectKind.ADD_EMBLEM):
            self._execute_gain_emblem(effect, frame)
        elif effect.kind is EffectKind.REMOVE_EMBLEM:
            self._execute_remove_emblem(effect, frame)
        elif effect.kind is EffectKind.REMOVE_ALL_EMBLEMS:
            self._execute_remove_all_emblems(frame, target_id)
        elif effect.kind is EffectKind.CONDITIONAL:
            self._execute_conditional(effect, frame)
        elif effect.kind is EffectKind.CHOOSE_ONE:
            self._execute_choose_one(effect, frame)
        elif effect.kind is EffectKind.OPTIONAL:
            self._execute_optional(effect, frame)
        elif effect.kind is EffectKind.TARGET_EXISTS:
            self._execute_target_exists(effect, frame)
        elif effect.kind is EffectKind.REPEAT:
            self._execute_repeat(effect, frame)
        elif effect.kind is EffectKind.REPLAY_SOURCE_FANFARE:
            self._execute_replay_source_fanfare(frame, target_id)
        else:
            self._record_runtime_diagnostic(
                "unsupported",
                card_id=frame.source_card_id,
                clause_id=self._runtime_clause_id(effect, frame),
                detail=effect.kind.value,
            )
            self._log(
                frame.controller,
                f"[未实现效果] {name} {frame.label}: {effect.kind.value}",
            )

    def _resolve_draw_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        draw_player = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        drawn_snapshots: list[BoundTargetSnapshot] = []
        for _ in range(effect.amount):
            snapshot = self._draw(
                draw_player,
                reason=f"{name} {frame.label}抽牌",
            )
            if snapshot is not None:
                drawn_snapshots.append(snapshot)
            if self.terminated:
                break
        if effect.target_key:
            self._bind_targets(
                frame,
                effect.target_key,
                tuple(snapshot.entity_id for snapshot in drawn_snapshots),
                effect,
                snapshots=tuple(drawn_snapshots),
            )

    def _resolve_draw_filtered_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        draw_player = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        drawn_snapshots = []
        drawn_card_names: set[str] = set()
        for _ in range(effect.amount):
            snapshot = self._draw_filtered(
                draw_player,
                deck_filter=effect.deck_filter,
                excluded_card_names=(
                    frozenset(drawn_card_names)
                    if effect.distinct_card_names
                    else frozenset()
                ),
                reason=f"{name} {frame.label}抽牌",
            )
            if snapshot is not None:
                drawn_snapshots.append(snapshot)
                drawn_card_names.add(snapshot.card_name)
        if effect.target_key:
            self._bind_targets(
                frame,
                effect.target_key,
                tuple(snapshot.entity_id for snapshot in drawn_snapshots),
                effect,
                snapshots=tuple(drawn_snapshots),
            )

    def _resolve_heal_leader_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        target_idx = (
            _leader_index_from_target_id(target_id)
            if _is_leader_target_id(target_id)
            else frame.controller
        )
        target_player = self.players[target_idx]
        before = target_player.health
        target_player.health = min(
            target_player.max_health,
            target_player.health + effect.amount,
        )
        actual_heal = target_player.health - before
        self._log(
            frame.controller,
            f"{name} {frame.label}回复 {actual_heal} 点生命"
            f"（生命 {target_player.health}）",
        )
        if actual_heal > 0:
            self._emit(GameEvent(
                EventType.LEADER_HEALED,
                target_idx,
                source_id=frame.source_entity_id,
                amount=actual_heal,
                metadata={"card_id": frame.source_card_id},
            ))

    def _resolve_heal_unit_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("Heal target must be a follower")
        before = target.health
        target.health = min(target.max_health, target.health + effect.amount)
        actual_heal = target.health - before
        self._log(
            frame.controller,
            f"{name} {frame.label}回复 {target.definition.name} "
            f"{actual_heal} 点生命（生命 {target.health}）",
        )
        if actual_heal > 0:
            self._emit(
                GameEvent(
                    EventType.FOLLOWER_HEALED,
                    self._entity_owner(target.entity_id),
                    source_id=frame.source_entity_id,
                    target_id=target.entity_id,
                    amount=actual_heal,
                    metadata={
                        "card_id": frame.source_card_id,
                        "target": target,
                    },
                )
            )

    def _resolve_heal_unit_and_leader_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("Heal target must be a follower")
        unit_before = target.health
        target.health = min(
            target.max_health,
            target.health + effect.amount,
        )
        actual_heal = target.health - unit_before
        self._log(
            frame.controller,
            f"{name} {frame.label}回复 {target.definition.name} "
            f"{actual_heal} 点生命（生命 {target.health}）",
        )
        if actual_heal > 0:
            self._emit(
                GameEvent(
                    EventType.FOLLOWER_HEALED,
                    self._entity_owner(target.entity_id),
                    source_id=frame.source_entity_id,
                    target_id=target.entity_id,
                    amount=actual_heal,
                    metadata={
                        "card_id": frame.source_card_id,
                        "target": target,
                    },
                )
            )
            leader = self.players[frame.controller]
            leader_before = leader.health
            leader.health = min(
                leader.max_health,
                leader.health + actual_heal,
            )
            leader_actual_heal = leader.health - leader_before
            self._log(
                frame.controller,
                f"{name} {frame.label}回复主战者 "
                f"{leader_actual_heal} 点生命（生命 {leader.health}）",
            )
            if leader_actual_heal > 0:
                self._emit(
                    GameEvent(
                        EventType.LEADER_HEALED,
                        frame.controller,
                        source_id=frame.source_entity_id,
                        amount=leader_actual_heal,
                        metadata={"card_id": frame.source_card_id},
                    )
                )

    def _resolve_damage_leader_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        target_idx = (
            _leader_index_from_target_id(target_id)
            if _is_leader_target_id(target_id)
            else (
                1 - frame.controller
                if effect.target is TargetKind.ENEMY_LEADER
                else frame.controller
            )
        )
        is_enemy = target_idx != frame.controller
        self.apply_damage(None, None, effect.amount,
                         DamageType.EFFECT if is_enemy else DamageType.ABILITY,
                         frame.controller, target_player_index=target_idx)
        target_player = self.players[target_idx]
        target_name = "对方" if is_enemy else "己方"
        self._log(
            frame.controller,
            f"{name} {frame.label}对{target_name}主战者造成 {effect.amount} 点伤害"
            f"（生命 {target_player.health}）",
        )

    def _resolve_damage_unit_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        if _is_leader_target_id(target_id):
            target_idx = _leader_index_from_target_id(target_id)
            self.apply_damage(
                None,
                None,
                effect.amount,
                DamageType.EFFECT,
                frame.controller,
                target_player_index=target_idx,
            )
            target_player = self.players[target_idx]
            target_name = "己方" if target_idx == frame.controller else "对方"
            self._log(
                frame.controller,
                f"{name} {frame.label}对{target_name}主战者造成 {effect.amount} 点伤害"
                f"（生命 {target_player.health}）",
            )
            return
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("Damage target must be a follower")
        self.apply_damage(None, target, effect.amount, DamageType.EFFECT, frame.controller)

    def _resolve_spend_mana_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        if not 0 <= effect.amount <= player.mana:
            raise IllegalCommand("invalid PP expenditure")
        self._commit_extra_pp_for_cost(frame.controller, effect.amount)
        player.mana -= effect.amount

    def _resolve_restore_mana_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        name = frame.source_name
        restored = min(
            effect.amount,
            self._effective_mana_cap(player) - player.mana,
        )
        player.mana += restored
        self._log(
            frame.controller,
            f"{name} {frame.label}回复 {restored} 点能量",
        )

    def _resolve_restore_evolution_points_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        name = frame.source_name
        is_super = effect.kind is EffectKind.RESTORE_SUPER_EVOLUTION_POINTS
        attribute = (
            "super_evolution_points" if is_super else "evolution_points"
        )
        maximum = (
            self.config.starting_super_evolution_points
            if is_super
            else self.config.starting_evolution_points
        )
        before = getattr(player, attribute)
        after = min(maximum, before + effect.amount)
        restored = after - before
        setattr(player, attribute, after)
        self._emit(GameEvent(
            (
                EventType.SUPER_EVOLUTION_POINTS_RESTORED
                if is_super
                else EventType.EVOLUTION_POINTS_RESTORED
            ),
            frame.controller,
            source_id=frame.source_entity_id,
            amount=restored,
            metadata={
                "source_card_id": frame.source_card_id,
                "requested_amount": effect.amount,
                "before": before,
                "after": after,
                "maximum": maximum,
            },
        ))
        resource_name = "超进化点" if is_super else "进化点"
        self._log(
            frame.controller,
            f"{name} {frame.label}回复 {restored} 点{resource_name}",
        )

    def _resolve_change_max_mana_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        target_player_index = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        target_player = self.players[target_player_index]
        before_max = target_player.max_mana
        before_mana = target_player.mana
        target_player.max_mana = max(
            0,
            min(self.config.max_mana, before_max + effect.amount),
        )
        target_player.mana = min(
            target_player.mana,
            self._effective_mana_cap(target_player),
        )
        self._emit(GameEvent(
            EventType.MAX_MANA_CHANGED,
            target_player_index,
            source_id=frame.source_entity_id,
            metadata={
                "source_card_id": frame.source_card_id,
                "requested_amount": effect.amount,
                "applied_amount": target_player.max_mana - before_max,
                "before_max_mana": before_max,
                "after_max_mana": target_player.max_mana,
                "before_mana": before_mana,
                "after_mana": target_player.mana,
            },
        ))
        self._log(
            frame.controller,
            f"{name} {frame.label}使能量上限由 {before_max} "
            f"变为 {target_player.max_mana}",
        )

    def _resolve_set_leader_max_health_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        name = frame.source_name
        target_player_index = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        target_player = self.players[target_player_index]
        previous_max = target_player.max_health
        previous_health = target_player.health
        target_player.max_health = (
            effect.amount
            if effect.kind is EffectKind.SET_LEADER_MAX_HEALTH
            else max(1, previous_max + effect.amount)
        )
        target_player.health = min(
            target_player.health,
            target_player.max_health,
        )
        self._emit(GameEvent(
            EventType.LEADER_MAX_HEALTH_CHANGED,
            target_player_index,
            source_id=frame.source_entity_id,
            amount=target_player.max_health - previous_max,
            metadata={
                "source_card_id": frame.source_card_id,
                "requested_amount": effect.amount,
                "applied_amount": target_player.max_health - previous_max,
                "previous_max_health": previous_max,
                "current_max_health": target_player.max_health,
                "previous_health": previous_health,
                "current_health": target_player.health,
            },
        ))
        self._log(
            frame.controller,
            f"{name} {frame.label}使玩家 {target_player_index + 1} "
            f"的生命值上限由 {previous_max} "
            f"变为 {target_player.max_health}",
        )

    def _resolve_buff_unit_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = (
            self._find_board_entity(target_id)
            if target_id is not None
            else (
                self._find_board_entity(frame.source_entity_id)
                if frame.source_entity_id is not None
                else None
            )
        )
        if not isinstance(target, Unit):
            raise IllegalCommand("Buff target must be a follower")
        modifier = StatModifier(
            modifier_id=self._allocate_modifier_id(),
            attack_delta=effect.amount,
            health_delta=effect.secondary_amount,
            duration=effect.duration.value,
            expires_for_player=_expires_for_player(
                effect.duration,
                frame.controller,
                self.state.active_player,
            ),
        )
        target.add_stat_modifier(modifier)
        if effect.amount > 0 or effect.secondary_amount > 0:
            owner = self._entity_owner(target.entity_id)
            self._emit(
                GameEvent(
                    EventType.FOLLOWER_STATS_INCREASED,
                    owner,
                    source_id=target.entity_id,
                    amount=max(0, effect.amount),
                    metadata={
                        "source": target,
                        "card_id": target.definition.card_id,
                        "attack_delta": max(0, effect.amount),
                        "health_delta": max(0, effect.secondary_amount),
                        "effect_source_card_id": frame.source_card_id,
                        "effect_source_entity_id": frame.source_entity_id,
                    },
                )
            )
        if effect.amount < 0 or effect.secondary_amount < 0:
            owner = self._entity_owner(target.entity_id)
            self._emit(
                GameEvent(
                    EventType.FOLLOWER_STATS_DECREASED,
                    owner,
                    source_id=target.entity_id,
                    amount=max(
                        0,
                        -effect.amount,
                        -effect.secondary_amount,
                    ),
                    metadata={
                        "source": target,
                        "card_id": target.definition.card_id,
                        "attack_delta": min(0, effect.amount),
                        "health_delta": min(
                            0,
                            effect.secondary_amount,
                        ),
                        "effect_source_card_id": frame.source_card_id,
                        "effect_source_entity_id": (
                            frame.source_entity_id
                        ),
                    },
                )
            )
        self._log(
            frame.controller,
            f"属性变化 {effect.amount}/{effect.secondary_amount}",
        )

    def _resolve_swap_hand_stats_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        owner, card = self._find_hand_card_with_owner(frame.source_entity_id)
        if owner != frame.controller or card.attack is None or card.life is None:
            raise IllegalCommand("Stat swap requires a follower in your hand")
        delta = card.life - card.attack
        card.add_stat_modifier(StatModifier(
            modifier_id=self._allocate_modifier_id(), attack_delta=delta,
            health_delta=-delta, duration=effect.duration.value,
        ))

    def _resolve_buff_hand_card_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        owner, hand_card = self._find_hand_card_with_owner(target_id)
        expected_owner = (
            1 - frame.controller
            if effect.target in {
                TargetKind.RANDOM_ENEMY_HAND,
                TargetKind.ALL_ENEMY_HAND,
            }
            else frame.controller
        )
        if owner != expected_owner:
            raise IllegalCommand(
                "Hand stat buff target belongs to the wrong player"
            )
        if hand_card.card_type != "随从":
            raise IllegalCommand("Hand stat buff target must be a follower")
        modifier = StatModifier(
            modifier_id=self._allocate_modifier_id(),
            attack_delta=effect.amount,
            health_delta=effect.secondary_amount,
            duration=effect.duration.value,
            expires_for_player=_expires_for_player(
                effect.duration,
                frame.controller,
                self.state.active_player,
            ),
        )
        hand_card.add_stat_modifier(modifier)
        if effect.amount > 0 or effect.secondary_amount > 0:
            self._emit(
                GameEvent(
                    EventType.HAND_FOLLOWER_STATS_INCREASED,
                    owner,
                    source_id=frame.source_entity_id,
                    target_id=hand_card.entity_id,
                    amount=max(0, effect.amount),
                    metadata={
                        "card_id": hand_card.card_id,
                        "attack_delta": max(0, effect.amount),
                        "health_delta": max(0, effect.secondary_amount),
                        "effect_source_card_id": frame.source_card_id,
                        "effect_source_entity_id": frame.source_entity_id,
                    },
                )
            )
        self._log(
            frame.controller,
            f"手牌 {hand_card.name} 属性变化 "
            f"{effect.amount}/{effect.secondary_amount}",
        )

    def _resolve_add_union_burst_gauge_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        owner, hand_card = self._find_hand_card_with_owner(target_id)
        if owner != frame.controller:
            raise IllegalCommand(
                "Union Burst gauge target must be in the controller's hand"
            )
        if not self.rulebook.union_bursts_for(hand_card.card_id):
            return
        before = hand_card.union_burst_gauge(
            self.players[owner].turns_started
        )
        hand_card.union_burst_gauge_bonus += effect.amount
        after = hand_card.union_burst_gauge(
            self.players[owner].turns_started
        )
        self._emit(
            GameEvent(
                EventType.UNION_BURST_GAUGE_CHANGED,
                owner,
                source_id=frame.source_entity_id,
                target_id=hand_card.entity_id,
                amount=effect.amount,
                metadata={
                    "card_id": hand_card.card_id,
                    "gauge_before": before,
                    "gauge_after": after,
                    "source_card_id": frame.source_card_id,
                },
            )
        )
        self._log(
            frame.controller,
            f"手牌 {hand_card.name} 的奥义计量 +{effect.amount}",
        )

    def _resolve_destroy_same_name_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        selected = self._find_board_entity(target_id)
        for unit in tuple(self.players[1 - frame.controller].board):
            if isinstance(unit, Unit) and unit.definition.name == selected.definition.name:
                self._attempt_effect_destroy_unit(
                    unit, controller=frame.controller,
                    source_entity_id=frame.source_entity_id,
                    source_card_id=frame.source_card_id,
                )

    def _resolve_destroy_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = self._find_board_entity(target_id)
        target_snapshot = (
            self._bound_target_snapshot(target.entity_id)
            if effect.bind_successful_targets
            else None
        )
        if isinstance(target, Unit):
            if not self._attempt_effect_destroy_unit(
                target,
                controller=frame.controller,
                source_entity_id=frame.source_entity_id,
                source_card_id=frame.source_card_id,
            ):
                return
        elif isinstance(target, Amulet):
            if self._is_earth_sigil_amulet(target):
                self._emit(
                    GameEvent(
                        EventType.EARTH_SIGIL_DESTROY_PREVENTED,
                        frame.controller,
                        source_id=frame.source_entity_id,
                        target_id=target.entity_id,
                        metadata={"source_card_id": frame.source_card_id},
                    )
                )
                self._log(
                    frame.controller,
                    f"{target.definition.name} 的土之印规则阻止了效果破坏",
                )
                return
            target.pending_destroy = True
        if effect.bind_successful_targets and target_snapshot is not None:
            previous_ids = frame._target_bindings.get(
                effect.target_key,
                (),
            )
            previous_snapshots = frame._target_binding_snapshots.get(
                effect.target_key,
                (),
            )
            self._bind_targets(
                frame,
                effect.target_key,
                (*previous_ids, target.entity_id),
                effect,
                snapshots=(*previous_snapshots, target_snapshot),
            )

    def _resolve_summon_event_definition_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        batch = self._listener_batches.get(frame.listener_batch_id, {})
        source = batch.get("event_metadata", {}).get("source")
        if isinstance(source, Unit):
            self._summon_follower_copy(frame, source.definition, source.entity_id, source)

    def _resolve_discard_evidence_damage_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        materials = [c.entity_id for c in self._hand_cards(frame.controller)
                     if c.definition.tribe_id == 21 and c.definition.card_type == "护符"]
        for entity_id in materials:
            self._execute_discard(entity_id, frame)
        if materials:
            hit = EffectOperation(EffectKind.DAMAGE_UNIT, TargetKind.RANDOM_ENEMY_UNIT,
                                  amount=effect.amount)
            self._queue_effects_from_frame(frame, (hit,) * len(materials),
                                           label=f"Evidence × {len(materials)}")

    def _resolve_transform_board_from_random_own_deck_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        self._execute_transform_board_from_random_own_deck(
            effect,
            frame,
            target_id,
        )

    def _resolve_transform_hand_from_random_enemy_deck_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        self._execute_transform_hand_from_random_enemy_deck(
            effect,
            frame,
            target_id,
        )

    def _resolve_consume_evidence_effect(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        for evidence in self.players[frame.controller].board:
            if isinstance(evidence, Amulet) and evidence.evidence_count:
                evidence.evidence_count = max(0, evidence.evidence_count - effect.amount)
                if not evidence.evidence_count:
                    self._destroy_amulet(evidence, player_index=frame.controller)
                break
