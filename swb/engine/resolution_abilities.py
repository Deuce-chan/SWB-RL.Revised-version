from __future__ import annotations

from dataclasses import replace
from swb.engine.card_rules import Trigger
from swb.engine.effects import (
    EffectFrame,
    EffectKind,
    EffectOperation,
    ModifierDuration,
    TargetKind,
    TurnEndDestroyTiming,
)
from swb.engine.events import EventType, GameEvent
from swb.engine.listeners import ListenerZone
from swb.engine.state import GrantedTurnEndAbility, HandCard, LeaderDamageModifier, Unit
from swb.engine.resolution_common import IllegalCommand, _expires_for_player


class AbilityMixin:
    def _execute_evolve_unit(
        self,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        try:
            target = self._find_board_entity(target_id)
        except IllegalCommand:
            return
        if not isinstance(target, Unit) or target.evolved:
            return
        owner = self._entity_owner(target.entity_id)
        if not self._apply_evolution_state(
            target,
            owner,
            super_evolve=False,
            cause="effect",
            trigger_abilities=False,
        ):
            return
        self._log(
            frame.controller,
            f"{frame.source_name} {frame.label}使 "
            f"{target.definition.name} 进化，变为 "
            f"{target.attack}/{target.health}",
        )

    def _execute_super_evolve_unit(
        self,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        try:
            target = self._find_board_entity(target_id)
        except IllegalCommand:
            return
        if not isinstance(target, Unit) or target.evolved:
            return
        owner = self._entity_owner(target.entity_id)
        if not self._apply_evolution_state(
            target,
            owner,
            super_evolve=True,
            cause="effect",
            trigger_abilities=False,
        ):
            return
        self._log(
            frame.controller,
            f"{frame.source_name} {frame.label}使 "
            f"{target.definition.name} 超进化，变为 "
            f"{target.attack}/{target.health}",
        )

    def _execute_add_combo(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.amount < 0:
            raise IllegalCommand("add_combo amount must be non-negative")
        player_index = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        self._record_combo(
            player_index,
            effect.amount,
            source_card_id=frame.source_card_id,
            source_entity_id=frame.source_entity_id,
            cause="effect",
        )
        if effect.amount:
            owner_name = "对方" if player_index != frame.controller else "自己"
            self._log(
                frame.controller,
                f"{frame.source_name} {frame.label}使{owner_name}的连击 +{effect.amount}",
            )

    def _execute_add_shadows(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.amount < 0:
            raise IllegalCommand("add_shadows amount must be non-negative")
        if effect.amount == 0:
            return
        player_index = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        player = self.players[player_index]
        before = player.shadows
        player.add_shadows(effect.amount)
        self._emit(
            GameEvent(
                EventType.SHADOWS_CHANGED,
                player_index,
                source_id=frame.source_entity_id,
                amount=effect.amount,
                metadata={
                    "change": "gain",
                    "shadows_before": before,
                    "shadows_after": player.shadows,
                    "source_card_id": frame.source_card_id,
                    "target_player": player_index,
                },
            )
        )
        owner_name = "对方" if player_index != frame.controller else "自己"
        self._log(
            frame.controller,
            f"{frame.source_name} {frame.label}使{owner_name}的墓场 +{effect.amount}",
        )

    def _execute_keyword_change(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
        *,
        add: bool,
    ) -> None:
        if effect.keyword is None:
            raise IllegalCommand(f"{effect.kind.value} requires a keyword")
        resolved_id = (
            (
                frame.listener_activation_entity_id
                if frame.listener_activation_zone == ListenerZone.HAND.value
                else frame.source_entity_id
            )
            if effect.target is TargetKind.SELF
            else target_id
        )
        hand_target: HandCard | None = None
        hand_target_required = (
            effect.target in {
                TargetKind.OWN_HAND,
                TargetKind.RANDOM_OWN_HAND,
                TargetKind.RANDOM_ENEMY_HAND,
                TargetKind.ALL_OWN_HAND,
                TargetKind.ALL_ENEMY_HAND,
            }
            or (
                effect.target is TargetKind.SELF
                and frame.listener_activation_zone == ListenerZone.HAND.value
            )
        )
        if hand_target_required or effect.target is TargetKind.PREVIOUS_TARGET:
            try:
                _, hand_target = self._find_hand_card_with_owner(resolved_id)
            except IllegalCommand:
                if hand_target_required:
                    raise
        expires_for_player = _expires_for_player(
            effect.duration,
            frame.controller,
            self.state.active_player,
        )
        if hand_target is not None:
            if hand_target.card_type != "随从":
                raise IllegalCommand("Keyword target must be a follower")
            if add:
                hand_target.add_keyword(
                    effect.keyword,
                    duration=effect.duration.value,
                    expires_for_player=expires_for_player,
                )
                verb = "获得"
            else:
                hand_target.remove_keyword(
                    effect.keyword,
                    duration=effect.duration.value,
                    expires_for_player=expires_for_player,
                )
                verb = "失去"
            self._log(
                frame.controller,
                f"手牌 {hand_target.name} {verb}关键词 {effect.keyword}",
            )
            return
        target = self._find_board_entity(resolved_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("Keyword target must be a follower")
        if add:
            target.add_keyword(
                effect.keyword,
                duration=effect.duration.value,
                expires_for_player=expires_for_player,
            )
            verb = "获得"
        else:
            target.remove_keyword(
                effect.keyword,
                duration=effect.duration.value,
                expires_for_player=expires_for_player,
            )
            verb = "失去"
        self._log(
            frame.controller,
            f"{target.definition.name} {verb}关键词 {effect.keyword}",
        )

    def _execute_add_random_keywords(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        clause_id = self._runtime_clause_id(effect, frame)
        if self.runtime_coverage is not None and clause_id is not None:
            self.runtime_coverage.record_target(
                clause_id,
                "random_keyword",
                candidate_count=len(effect.keywords),
                random=True,
                no_target=not effect.keywords,
            )
        if not effect.keywords or effect.amount > len(effect.keywords):
            raise IllegalCommand(
                "add_random_keywords requires enough keyword candidates"
            )
        selected = self.random.sample(effect.keywords, effect.amount)
        for keyword in selected:
            self._execute_keyword_change(
                replace(
                    effect,
                    kind=EffectKind.ADD_KEYWORD,
                    keyword=keyword,
                    keywords=(),
                ),
                frame,
                target_id,
                add=True,
            )

    def _grantable_follower_target(
        self,
        target_id: int | None,
    ) -> HandCard | Unit | None:
        if target_id is None:
            return None
        try:
            _, hand_card = self._find_hand_card_with_owner(target_id)
            return hand_card if hand_card.card_type == "随从" else None
        except IllegalCommand:
            pass
        try:
            target = self._find_board_entity(target_id)
        except IllegalCommand:
            return None
        return target if isinstance(target, Unit) else None

    def _execute_grant_last_words(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = self._grantable_follower_target(target_id)
        if target is None:
            return
        if not effect.granted_operations:
            raise IllegalCommand("grant_last_words requires operations")
        target.granted_last_words.append(effect.granted_operations)
        self._emit(
            GameEvent(
                EventType.CARD_ABILITY_GRANTED,
                frame.controller,
                source_id=frame.source_entity_id,
                target_id=target.entity_id,
                metadata={
                    "card_id": target.definition.card_id,
                    "ability": "last_words",
                    "zone": "hand" if isinstance(target, HandCard) else "board",
                    "source_card_id": frame.source_card_id,
                },
            )
        )
        self._log(
            frame.controller,
            f"{target.definition.name} 获得谢幕曲",
        )

    def _execute_grant_effect_destroy_immunity(
        self,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = self._grantable_follower_target(target_id)
        if target is None:
            return
        target.effect_destroy_immunity = True
        self._emit(
            GameEvent(
                EventType.CARD_ABILITY_GRANTED,
                frame.controller,
                source_id=frame.source_entity_id,
                target_id=target.entity_id,
                metadata={
                    "card_id": target.definition.card_id,
                    "ability": "cannot_be_destroyed_by_effects",
                    "zone": "hand" if isinstance(target, HandCard) else "board",
                    "source_card_id": frame.source_card_id,
                },
            )
        )
        self._log(frame.controller, f"{target.name} 获得能力破坏免疫")

    def _execute_remove_all_abilities(
        self, frame: EffectFrame, target_id: int | None
    ) -> None:
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("remove_all_abilities target must be a follower")
        target.remove_all_abilities()
        self._emit(GameEvent(
            EventType.FOLLOWER_ABILITIES_REMOVED,
            frame.controller,
            source_id=frame.source_entity_id,
            target_id=target.entity_id,
            metadata={"card_id": target.definition.card_id},
        ))
        self._log(frame.controller, f"{target.definition.name} 失去所有能力")

    def _execute_remove_last_words(
        self, frame: EffectFrame, target_id: int | None
    ) -> None:
        hand_target = next((c for c in self.players[frame.controller].hand
                            if isinstance(c, HandCard) and c.entity_id == target_id), None)
        if hand_target is not None:
            hand_target.last_words_removed = True
            return
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("remove_last_words target must be a follower")
        target.remove_last_words()
        self._emit(GameEvent(
            EventType.FOLLOWER_LAST_WORDS_REMOVED,
            frame.controller,
            source_id=frame.source_entity_id,
            target_id=target.entity_id,
            metadata={"card_id": target.definition.card_id},
        ))
        self._log(frame.controller, f"{target.definition.name} 失去谢幕曲")

    def _execute_add_leader_damage_modifier(
        self, effect: EffectOperation, frame: EffectFrame
    ) -> None:
        player_index = (
            frame.controller
            if effect.target is TargetKind.OWN_LEADER
            else 1 - frame.controller
        )
        source_bound = effect.duration is ModifierDuration.WHILE_SOURCE_IN_PLAY
        modifier = LeaderDamageModifier(
            modifier_id=self._allocate_modifier_id(),
            amount=effect.amount,
            duration=effect.duration.value,
            expires_for_player=_expires_for_player(
                effect.duration, frame.controller, self.state.active_player
            ),
            source_controller=frame.controller if source_bound else None,
            source_entity_id=frame.source_entity_id if source_bound else None,
            source_card_id=frame.source_card_id if source_bound else None,
            mode=effect.leader_damage_mode.value,
        )
        self.players[player_index].leader_damage_modifiers.append(modifier)
        self._emit(GameEvent(
            EventType.LEADER_DAMAGE_MODIFIER_ADDED,
            frame.controller,
            source_id=frame.source_entity_id,
            amount=effect.amount,
            metadata={
                "target_player": player_index,
                "duration": effect.duration.value,
                "modifier_id": modifier.modifier_id,
                "damage_mode": effect.leader_damage_mode.value,
            },
        ))

    def _execute_add_leader_barrier(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        player_index = (
            frame.controller
            if effect.target is TargetKind.OWN_LEADER
            else 1 - frame.controller
        )
        player = self.players[player_index]
        player.leader_barrier_charges += effect.amount
        self._emit(GameEvent(
            EventType.LEADER_BARRIER_GRANTED,
            frame.controller,
            source_id=frame.source_entity_id,
            amount=effect.amount,
            metadata={
                "target_player": player_index,
                "charges": player.leader_barrier_charges,
            },
        ))

    def _execute_replay_source_fanfare(
        self,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        source = self._find_board_entity(target_id)
        if not isinstance(source, Unit) or source.entity_id != frame.source_entity_id:
            return
        operations = self.rulebook.operations_for(
            source.definition.card_id,
            Trigger.FANFARE,
        )
        if not operations:
            return
        self._queue_effects_from_frame(
            frame,
            operations,
            label=f"{frame.label}/replay_fanfare",
        )

    def _execute_grant_attacks_per_turn(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand(
                "grant_attacks_per_turn target must be a follower"
            )
        before = target.attacks_per_turn
        target.grant_attacks_per_turn(
            effect.amount,
            duration=effect.duration.value,
            expires_for_player=_expires_for_player(
                effect.duration,
                frame.controller,
                self.state.active_player,
            ),
        )
        self._emit(GameEvent(
            EventType.FOLLOWER_ATTACK_CAPACITY_GRANTED,
            frame.controller,
            source_id=frame.source_entity_id,
            target_id=target.entity_id,
            amount=target.attacks_per_turn,
            metadata={
                "before": before,
                "duration": effect.duration.value,
            },
        ))
        self._log(
            frame.controller,
            f"{target.definition.name} 每回合可攻击 {target.attacks_per_turn} 次",
        )

    def _execute_grant_turn_end_destroy(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        if effect.turn_end_destroy_timing is None:
            raise IllegalCommand(
                "GRANT_TURN_END_DESTROY requires turn_end_destroy_timing"
            )
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand(
                "grant_turn_end_destroy target must be a follower"
            )
        if effect.turn_end_destroy_timing in target.turn_end_destroy_timings:
            return
        target.turn_end_destroy_timings.add(effect.turn_end_destroy_timing)
        self._emit(
            GameEvent(
                EventType.FOLLOWER_TURN_END_DESTROY_GRANTED,
                self._entity_owner(target.entity_id),
                source_id=frame.source_entity_id,
                target_id=target.entity_id,
                metadata={
                    "source_card_id": frame.source_card_id,
                    "target_card_id": target.definition.card_id,
                    "timing": effect.turn_end_destroy_timing.value,
                },
            )
        )
        timing_label = (
            "其控制者回合结束"
            if effect.turn_end_destroy_timing is TurnEndDestroyTiming.OWNER_TURN
            else "其控制者的对手回合结束"
        )
        self._log(
            frame.controller,
            f"{target.definition.name} 获得“{timing_label}时破坏自身”",
        )

    def _execute_grant_turn_end_banish(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        if effect.turn_end_banish_timing is None:
            raise IllegalCommand(
                "GRANT_TURN_END_BANISH requires turn_end_banish_timing"
            )
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand(
                "grant_turn_end_banish target must be a follower"
            )
        if effect.turn_end_banish_timing in target.turn_end_banish_timings:
            return
        target.turn_end_banish_timings.add(effect.turn_end_banish_timing)
        self._emit(
            GameEvent(
                EventType.FOLLOWER_TURN_END_BANISH_GRANTED,
                self._entity_owner(target.entity_id),
                source_id=frame.source_entity_id,
                target_id=target.entity_id,
                metadata={
                    "source_card_id": frame.source_card_id,
                    "target_card_id": target.definition.card_id,
                    "timing": effect.turn_end_banish_timing.value,
                },
            )
        )
        timing_label = (
            "其控制者回合结束"
            if effect.turn_end_banish_timing is TurnEndDestroyTiming.OWNER_TURN
            else "其控制者的对手回合结束"
        )
        self._log(
            frame.controller,
            f"{target.definition.name} 获得“{timing_label}时消失自身”",
        )

    def _execute_grant_turn_end_ability(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        if (
            effect.turn_end_ability_timing is None
            or not effect.granted_operations
        ):
            raise IllegalCommand(
                "GRANT_TURN_END_ABILITY requires timing and operations"
            )
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand(
                "grant_turn_end_ability target must be a follower"
            )
        granted = GrantedTurnEndAbility(
            timing=effect.turn_end_ability_timing,
            operations=effect.granted_operations,
        )
        target.granted_turn_end_abilities.append(granted)
        owner = self._entity_owner(target.entity_id)
        self._emit(
            GameEvent(
                EventType.FOLLOWER_TURN_END_ABILITY_GRANTED,
                owner,
                source_id=frame.source_entity_id,
                target_id=target.entity_id,
                metadata={
                    "source_card_id": frame.source_card_id,
                    "target_card_id": target.definition.card_id,
                    "timing": granted.timing.value,
                    "operation_count": len(granted.operations),
                },
            )
        )
        self._log(
            frame.controller,
            f"{target.definition.name} 获得回合结束能力",
        )
