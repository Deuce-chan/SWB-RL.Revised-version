from __future__ import annotations

from dataclasses import replace
from swb.db.repository import CardDefinition
from swb.engine.effects import (
    BoundTargetSnapshot,
    CostChangeMode,
    EffectFrame,
    EffectKind,
    EffectOperation,
    ModifierDuration,
    TargetKind,
)
from swb.engine.events import EventType, GameEvent
from swb.engine.origin import (
    CardOrigin,
    is_derived,
    is_graveyard_return_eligible,
    is_reanimate_eligible,
    is_token_definition,
    origin_for_added_card,
    origin_for_summoned_card,
)
from swb.engine.state import (
    Amulet,
    DeckCard,
    DestroyedAmuletRecord,
    DestroyedFollowerRecord,
    HandCard,
    CostModifier,
    StatModifier,
    Unit,
)
from swb.engine.conditions import evaluate_expression
from swb.engine.resolution_common import IllegalCommand, _expires_for_player


class ZoneMixin:
    def _execute_change_cost(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        if effect.mode is None:
            raise IllegalCommand("CHANGE_COST requires a mode")
        hand_owner = (
            1 - frame.controller
            if effect.target is TargetKind.ALL_ENEMY_HAND
            else frame.controller
        )
        hand_card = self._find_hand_card(hand_owner, target_id)
        before = hand_card.current_cost
        hand_card.cost_modifiers.append(
            CostModifier(
                modifier_id=self._allocate_modifier_id(),
                mode=effect.mode.value,
                amount=effect.amount,
                duration=effect.duration.value,
                expires_for_player=_expires_for_player(
                    effect.duration,
                    frame.controller,
                    self.state.active_player,
                ),
            )
        )
        self._log(
            frame.controller,
            f"{hand_card.name} 费用由 {before} 变为 {hand_card.current_cost}",
        )

    def _execute_change_deck_cost(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.mode is None:
            raise IllegalCommand("CHANGE_DECK_COST requires a mode")
        if effect.deck_filter is None:
            raise IllegalCommand("CHANGE_DECK_COST requires a deck filter")
        player = self.players[frame.controller]
        changed = 0
        for index, raw_card in enumerate(list(player.deck)):
            definition = (
                raw_card.definition
                if isinstance(raw_card, DeckCard)
                else raw_card
            )
            if not effect.deck_filter.matches(definition):
                continue
            deck_card = (
                raw_card
                if isinstance(raw_card, DeckCard)
                else DeckCard(definition=definition)
            )
            before = deck_card.current_cost
            deck_card.cost_modifiers.append(CostModifier(
                modifier_id=self._allocate_modifier_id(),
                mode=effect.mode.value,
                # A later surcharge starts from zero, never from a negative cost.
                amount=(min(before, effect.amount)
                        if effect.mode is CostChangeMode.SUBTRACT else effect.amount),
                duration=ModifierDuration.PERMANENT.value,
                expires_for_player=None,
            ))
            player.deck[index] = deck_card
            changed += 1
            self._emit(GameEvent(
                EventType.DECK_CARD_COST_CHANGED,
                frame.controller,
                source_id=frame.source_entity_id,
                amount=deck_card.current_cost - before,
                metadata={
                    "source_card_id": frame.source_card_id,
                    "target_card_id": definition.card_id,
                    "before": before,
                    "after": deck_card.current_cost,
                    "mode": effect.mode.value,
                    "requested_amount": effect.amount,
                },
            ))
        self._log(
            frame.controller,
            f"{frame.source_name} 使牌组中 {changed} 张卡牌的费用发生变化",
        )

    def _execute_buff_deck_cards(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.deck_filter is None:
            raise IllegalCommand("BUFF_DECK_CARDS requires a deck filter")
        player = self.players[frame.controller]
        changed = 0
        for index, raw_card in enumerate(list(player.deck)):
            definition = (
                raw_card.definition
                if isinstance(raw_card, DeckCard)
                else raw_card
            )
            if not effect.deck_filter.matches(definition):
                continue
            deck_card = (
                raw_card
                if isinstance(raw_card, DeckCard)
                else DeckCard(definition=definition)
            )
            deck_card.stat_modifiers.append(
                StatModifier(
                    modifier_id=self._allocate_modifier_id(),
                    attack_delta=effect.amount,
                    health_delta=effect.secondary_amount,
                    duration=ModifierDuration.PERMANENT.value,
                    expires_for_player=None,
                )
            )
            player.deck[index] = deck_card
            changed += 1
        self._emit(
            GameEvent(
                EventType.DECK_FOLLOWERS_BUFFED,
                frame.controller,
                source_id=frame.source_entity_id,
                amount=changed,
                metadata={
                    "source_card_id": frame.source_card_id,
                    "attack_delta": effect.amount,
                    "health_delta": effect.secondary_amount,
                    "changed_count": changed,
                },
            )
        )
        self._log(
            frame.controller,
            f"{frame.source_name} 使牌组中 {changed} 张随从 "
            f"+{effect.amount}/+{effect.secondary_amount}",
        )

    def _execute_replace_deck(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if not effect.card_ids:
            raise IllegalCommand("REPLACE_DECK requires card_ids")
        if self.card_resolver is None:
            raise IllegalCommand("No card_resolver registered for REPLACE_DECK")
        definitions: list[CardDefinition] = []
        for card_id in effect.card_ids:
            definition = self.card_resolver(card_id)
            if definition is None:
                raise IllegalCommand(
                    f"REPLACE_DECK could not resolve card {card_id}"
                )
            definitions.append(definition)
        if effect.shuffle:
            self.random.shuffle(definitions)
        target_player_index = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        player = self.players[target_player_index]
        previous_count = len(player.deck)
        player.deck = definitions
        self._emit(GameEvent(
            EventType.DECK_REPLACED,
            target_player_index,
            source_id=frame.source_entity_id,
            amount=len(definitions),
            metadata={
                "source_card_id": frame.source_card_id,
                "previous_count": previous_count,
                "new_count": len(definitions),
                "card_ids": tuple(card.card_id for card in definitions),
                "shuffled": effect.shuffle,
            },
        ))
        self._log(
            frame.controller,
            f"{frame.source_name} 将牌组替换为 {len(definitions)} 张卡牌",
        )

    def _banish_lowest_cost_hand(self, frame: EffectFrame) -> None:
        player = self.players[frame.controller]
        if not player.hand:
            return
        minimum = min(card.current_cost for card in player.hand)
        chosen = self.random.choice([c for c in player.hand if c.current_cost == minimum])
        player.hand.remove(chosen)
        player.banished.append(chosen.definition)
        self._emit(GameEvent(
            EventType.CARD_BANISHED, frame.controller,
            source_id=frame.source_entity_id,
            metadata={"source_card_id": frame.source_card_id,
                      "card_id": chosen.definition.card_id,
                      "definition": chosen.definition, "from_zone": "hand"},
        ))

    def _execute_banish_deck_duplicates(
        self,
        frame: EffectFrame,
    ) -> None:
        player = self.players[frame.controller]
        retained_card_ids: set[int] = set()
        retained_cards: list[CardDefinition | DeckCard] = []
        banished_definitions: list[CardDefinition] = []
        for raw_card in player.deck:
            definition = (
                raw_card.definition
                if isinstance(raw_card, DeckCard)
                else raw_card
            )
            if definition.card_id not in retained_card_ids:
                retained_card_ids.add(definition.card_id)
                retained_cards.append(raw_card)
                continue
            banished_definitions.append(definition)

        if not banished_definitions:
            return
        player.deck = retained_cards
        for definition in banished_definitions:
            player.banished.append(definition)
            self._emit(
                GameEvent(
                    EventType.CARD_BANISHED,
                    frame.controller,
                    source_id=frame.source_entity_id,
                    metadata={
                        "source_card_id": frame.source_card_id,
                        "card_id": definition.card_id,
                        "definition": definition,
                        "from_zone": "deck",
                    },
                )
            )
        self._emit(
            GameEvent(
                EventType.DECK_DUPLICATES_BANISHED,
                frame.controller,
                source_id=frame.source_entity_id,
                amount=len(banished_definitions),
                metadata={
                    "source_card_id": frame.source_card_id,
                    "banished_card_ids": tuple(
                        definition.card_id
                        for definition in banished_definitions
                    ),
                    "remaining_count": len(player.deck),
                },
            )
        )
        self._log(
            frame.controller,
            f"{frame.source_name} 使牌组中 {len(banished_definitions)} "
            "张重复卡牌消失",
        )

    def _execute_banish_deck_filtered(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.deck_filter is None:
            raise IllegalCommand("BANISH_DECK_FILTERED requires a deck filter")

        player = self.players[frame.controller]
        retained_cards: list[CardDefinition | DeckCard] = []
        banished_cards: list[tuple[CardDefinition, int]] = []
        for raw_card in player.deck:
            if not effect.deck_filter.matches(raw_card):
                retained_cards.append(raw_card)
                continue
            definition = (
                raw_card.definition
                if isinstance(raw_card, DeckCard)
                else raw_card
            )
            current_cost = (
                raw_card.current_cost
                if isinstance(raw_card, DeckCard)
                else raw_card.cost
            )
            banished_cards.append((definition, current_cost))

        player.deck = retained_cards
        for definition, current_cost in banished_cards:
            player.banished.append(definition)
            self._emit(
                GameEvent(
                    EventType.CARD_BANISHED,
                    frame.controller,
                    source_id=frame.source_entity_id,
                    metadata={
                        "source_card_id": frame.source_card_id,
                        "card_id": definition.card_id,
                        "definition": definition,
                        "from_zone": "deck",
                        "current_cost": current_cost,
                    },
                )
            )
        count = len(banished_cards)
        self._log(
            frame.controller,
            f"{frame.source_name} 使牌组中 {count} 张符合条件的卡牌消失",
        )
        if effect.then_operations:
            self._queue_effects_from_frame(
                frame,
                effect.then_operations,
                label=f"{frame.label}/banished×{count}",
                distributed_value=count,
            )

    def _execute_set_empty_deck_outcome(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.empty_deck_outcome is None:
            raise IllegalCommand(
                "SET_EMPTY_DECK_OUTCOME requires empty_deck_outcome"
            )
        target_player_index = (
            1 - frame.controller
            if effect.target is TargetKind.ENEMY_LEADER
            else frame.controller
        )
        player = self.players[target_player_index]
        previous = player.empty_deck_outcome
        player.empty_deck_outcome = effect.empty_deck_outcome
        self._emit(GameEvent(
            EventType.EMPTY_DECK_OUTCOME_CHANGED,
            target_player_index,
            source_id=frame.source_entity_id,
            metadata={
                "source_card_id": frame.source_card_id,
                "previous": previous.value,
                "current": player.empty_deck_outcome.value,
            },
        ))
        self._log(
            frame.controller,
            f"{frame.source_name} 将空牌组抽牌结果设为"
            f"{player.empty_deck_outcome.value}",
        )

    def _inherit_hand_state(self, copied: HandCard, source: HandCard) -> None:
        copied.cost_modifiers = [
            replace(
                modifier,
                modifier_id=self._allocate_modifier_id(),
            )
            for modifier in source.cost_modifiers
        ]
        copied.stat_modifiers = [
            replace(
                modifier,
                modifier_id=self._allocate_modifier_id(),
            )
            for modifier in source.stat_modifiers
        ]
        copied.last_words_removed = source.last_words_removed
        copied.spellboost_count = source.spellboost_count
        copied.spellboost_cost_reduction = source.spellboost_cost_reduction
        copied.cannot_be_played = source.cannot_be_played
        copied.fusion_used_turn = source.fusion_used_turn
        copied.evolutions_while_in_hand = source.evolutions_while_in_hand
        copied.union_burst_gauge_bonus = source.union_burst_gauge_bonus
        copied.printed_keyword_overrides = set(
            source.printed_keyword_overrides
        )
        copied.permanent_keywords = set(source.permanent_keywords)
        copied.temporary_keywords = list(source.temporary_keywords)
        copied.removed_keywords = set(source.removed_keywords)
        copied.temporary_keyword_removals = list(
            source.temporary_keyword_removals
        )
        copied.granted_last_words = list(source.granted_last_words)
        copied.effect_destroy_immunity = source.effect_destroy_immunity

    def _execute_copy_to_hand(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = None
        if target_id is not None:
            try:
                target = self._find_board_entity(target_id)
            except IllegalCommand:
                target = next(
                    (
                        card
                        for player_index in (0, 1)
                        for card in self._hand_cards(player_index)
                        if card.entity_id == target_id
                    ),
                    None,
                )
        snapshot = self._bound_snapshot_for_effect(
            effect,
            frame,
            target_id,
        )
        if target is not None:
            card_def = target.definition
        elif snapshot is not None:
            card_def = snapshot.definition
        else:
            return
        player = self.players[frame.controller]
        origin = origin_for_added_card(card_def)
        if len(player.hand) >= self.config.max_hand:
            self._log(
                frame.controller,
                f"{frame.source_name} 复制卡牌失败：手牌已满",
            )
            self._send_to_graveyard(
                frame.controller,
                card_def,
                "hand_full",
                derived=True,
                origin=origin,
                token=is_token_definition(card_def),
            )
            return
        copied = self._append_hand_card(player, card_def, origin=origin)
        if isinstance(target, HandCard):
            self._inherit_hand_state(copied, target)
            copied.fused_material_ids = list(target.fused_material_ids)
            if target.fused_material_ids:
                # Preserve the immutable records, not new cards or consumed events.
                # A copy returned to the original owner already has those records.
                source_owner = next(
                    p for p in self.players if target.entity_id in p.hand_entity_ids
                )
                for material in self._fusion_material_records(source_owner, target.fused_material_ids):
                    if material.owner != frame.controller:
                        player._copied_fusion_materials[material.entity_id] = material
        if effect.mode is not None:
            copied.cost_modifiers.append(
                CostModifier(
                    modifier_id=self._allocate_modifier_id(),
                    mode=effect.mode.value,
                    amount=effect.amount,
                    duration=effect.duration.value,
                    expires_for_player=_expires_for_player(
                        effect.duration,
                        frame.controller,
                        self.state.active_player,
                    ),
                )
            )
        self._log(
            frame.controller,
            f"{frame.source_name} 将1张复制卡以非公开形式加入手牌",
        )
        self._emit(
            GameEvent(
                EventType.CARD_ADDED_TO_HAND,
                frame.controller,
                source_id=copied.entity_id,
                metadata={
                    "card_id": card_def.card_id,
                    "card": card_def,
                    "source": copied,
                    "origin": origin.value,
                    "derived": True,
                    "token": is_token_definition(card_def),
                    "copied_from_entity_id": target_id,
                    "revealed": False,
                    "cost_after": copied.current_cost,
                },
            )
        )

    def _execute_copy_leftmost_hand_to_hand(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        player = self.players[frame.controller]
        sources = tuple(self._hand_cards(frame.controller)[:effect.amount])
        for source in sources:
            origin = origin_for_added_card(source.definition)
            if len(player.hand) >= self.config.max_hand:
                self._send_to_graveyard(
                    frame.controller,
                    source.definition,
                    "hand_full",
                    derived=True,
                    origin=origin,
                    token=(
                        is_token_definition(source.definition)
                        or origin is CardOrigin.TOKEN
                    ),
                )
                self._log(
                    frame.controller,
                    f"{frame.source_name} 完全相同复制卡牌失败：手牌已满",
                )
                continue

            copied = self._make_hand_card(
                source.definition,
                self.state.allocate_entity_id(),
                origin=origin,
                source_origin=source.source_origin or source.origin,
                fused_material_ids=tuple(source.fused_material_ids),
            )
            self._inherit_hand_state(copied, source)
            player.hand.append(copied)
            player.hand_entity_ids.append(copied.entity_id)
            self._emit(
                GameEvent(
                    EventType.CARD_ADDED_TO_HAND,
                    frame.controller,
                    source_id=copied.entity_id,
                    metadata={
                        "card_id": copied.card_id,
                        "card": copied.definition,
                        "source": copied,
                        "origin": copied.origin.value,
                        "derived": True,
                        "token": is_token_definition(copied.definition),
                        "copied_from_entity_id": source.entity_id,
                        "revealed": False,
                        "exact_copy": True,
                        "cost_after": copied.current_cost,
                    },
                )
            )
        if sources:
            self._log(
                frame.controller,
                f"{frame.source_name} 将最左侧 {len(sources)} 张手牌的"
                "完全相同复制品以非公开形式加入手牌",
            )

    def _execute_copy_random_enemy_deck_to_hand(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        enemy_deck = self.players[1 - frame.controller].deck
        if not enemy_deck:
            self._log(
                frame.controller,
                f"{frame.source_name} 复制失败：敌方牌组为空",
            )
            return

        selected = self.random.sample(
            enemy_deck,
            min(effect.amount, len(enemy_deck)),
        )
        player = self.players[frame.controller]
        copied_count = 0
        copy_snapshots = []
        for raw_card in selected:
            definition = (
                raw_card.definition
                if isinstance(raw_card, DeckCard)
                else raw_card
            )
            origin = origin_for_added_card(definition)
            if len(player.hand) >= self.config.max_hand:
                self._send_to_graveyard(
                    frame.controller,
                    definition,
                    "hand_full",
                    derived=True,
                    origin=origin,
                    token=(
                        is_token_definition(definition)
                        or origin is CardOrigin.TOKEN
                    ),
                )
                self._log(
                    frame.controller,
                    f"{frame.source_name} 复制敌方牌组卡牌失败：手牌已满",
                )
                continue

            copied = self._append_hand_card(
                player,
                definition,
                origin=origin,
                source_origin=CardOrigin.DECK,
            )
            if isinstance(raw_card, DeckCard):
                copied.cost_modifiers = [
                    replace(
                        modifier,
                        modifier_id=self._allocate_modifier_id(),
                    )
                    for modifier in raw_card.cost_modifiers
                ]
            copy_snapshots.append(self._bound_hand_snapshot(frame.controller, copied))
            copied_count += 1
            self._emit(
                GameEvent(
                    EventType.CARD_ADDED_TO_HAND,
                    frame.controller,
                    source_id=copied.entity_id,
                    metadata={
                        "card_id": definition.card_id,
                        "card": definition,
                        "source": copied,
                        "origin": copied.origin.value,
                        "derived": True,
                        "token": (
                            is_token_definition(definition)
                            or copied.origin is CardOrigin.TOKEN
                        ),
                        "copied_from_zone": "enemy_deck",
                        "revealed": False,
                        "exact_copy": True,
                        "cost_after": copied.current_cost,
                    },
                )
            )
        if effect.target_key:
            self._bind_targets(frame, effect.target_key, tuple(c.entity_id for c in copy_snapshots),
                               effect, snapshots=tuple(copy_snapshots))
        self._log(
            frame.controller,
            f"{frame.source_name} 将敌方牌组中随机 {len(selected)} 张卡牌"
            f"的完全相同复制品以非公开形式加入手牌（成功 {copied_count} 张）",
        )

    def _resolve_destroyed_copies(self, effect, frame):
        cards = [r.definition for r in self.state.destroyed_followers
                 if r.owner == frame.controller]
        if not cards:
            return
        if effect.kind is EffectKind.SHUFFLE_HIGHEST_DESTROYED:
            cost = max(c.cost for c in cards)
            card = self.random.choice([c for c in cards if c.cost == cost])
            self._execute_add_card_to_deck(
                replace(effect, kind=EffectKind.ADD_CARD_TO_DECK, card_id=card.card_id), frame)
        else:
            names = list({c.name: c for c in cards}.values())
            for card in self.random.sample(names, min(effect.amount, len(names))):
                self._execute_summon(
                    replace(effect, kind=EffectKind.SUMMON, card_id=card.card_id, amount=1), frame)

    def _execute_copy_destroyed_followers_to_hand(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        records = [
            record
            for record in sorted(
                self.state.destroyed_followers,
                key=lambda candidate: candidate.death_sequence,
            )
            if record.owner == frame.controller
            and (
                effect.history_filter is None
                or effect.history_filter.matches(record.definition)
            )
        ]
        if effect.distinct_card_names:
            distinct_records: dict[str, DestroyedFollowerRecord] = {}
            for record in records:
                distinct_records.setdefault(record.definition.name, record)
            records = list(distinct_records.values())
        if not records:
            return

        selected = self.random.sample(records, min(effect.amount, len(records)))
        player = self.players[frame.controller]
        added_count = 0
        for record in selected:
            card_def = record.definition
            origin = origin_for_added_card(card_def)
            if len(player.hand) >= self.config.max_hand:
                self._send_to_graveyard(
                    frame.controller,
                    card_def,
                    "hand_full",
                    derived=True,
                    origin=origin,
                    token=(
                        is_token_definition(card_def)
                        or origin is CardOrigin.TOKEN
                    ),
                )
                self._log(
                    frame.controller,
                    f"{frame.source_name} 复制已破坏随从失败：手牌已满",
                )
                continue
            copied = self._append_hand_card(player, card_def, origin=origin)
            added_count += 1
            self._emit(
                GameEvent(
                    EventType.CARD_ADDED_TO_HAND,
                    frame.controller,
                    source_id=copied.entity_id,
                    metadata={
                        "card_id": card_def.card_id,
                        "card": card_def,
                        "source": copied,
                        "origin": origin.value,
                        "derived": True,
                        "token": (
                            is_token_definition(card_def)
                            or origin is CardOrigin.TOKEN
                        ),
                        "copied_from_death_sequence": record.death_sequence,
                        "revealed": False,
                        "cost_after": copied.current_cost,
                    },
                )
            )
        if added_count:
            self._log(
                frame.controller,
                f"{frame.source_name} 将{added_count}张已破坏随从的同名卡"
                "以非公开形式加入手牌",
            )

    def _execute_summon_destroyed_amulets(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        player = self.players[frame.controller]
        available_slots = self.config.max_board - len(player.board)
        if available_slots <= 0:
            if effect.target_key:
                self._bind_targets(frame, effect.target_key, (), effect)
            self._log(
                frame.controller,
                f"{frame.source_name} 召唤已破坏护符失败：场地已满",
            )
            return

        records = [
            record
            for record in sorted(
                self.state.destroyed_amulets,
                key=lambda candidate: candidate.death_sequence,
            )
            if record.owner == frame.controller
            and (
                effect.history_filter is None
                or replace(
                    effect.history_filter,
                    card_type=None,
                ).matches(record.definition)
            )
        ]
        if effect.highest_base_cost_only and records:
            highest_cost = max(record.definition.cost for record in records)
            records = [
                record
                for record in records
                if record.definition.cost == highest_cost
            ]
        if effect.distinct_card_names:
            distinct_records: dict[str, DestroyedAmuletRecord] = {}
            for record in records:
                distinct_records.setdefault(record.definition.name, record)
            records = list(distinct_records.values())
        if not records:
            if effect.target_key:
                self._bind_targets(frame, effect.target_key, (), effect)
            return

        summon_count = min(effect.amount, available_slots, len(records))
        selected = self.random.sample(records, summon_count)
        summoned_entity_ids: list[int] = []
        for record in selected:
            definition = record.definition
            origin = origin_for_summoned_card(definition)
            amulet = Amulet(
                definition=definition,
                entity_id=self.state.allocate_entity_id(),
                countdown=record.summon_countdown,
                play_mode_id=record.play_mode_id,
                entered_turn=self.turn,
                origin=origin,
                source_origin=record.source_origin or record.origin,
            )
            player.board.append(amulet)
            summoned_entity_ids.append(amulet.entity_id)
            self._emit(
                GameEvent(
                    EventType.AMULET_ENTERED,
                    frame.controller,
                    source_id=amulet.entity_id,
                    metadata={
                        "source": amulet,
                        "card_id": definition.card_id,
                        "origin": amulet.origin.value,
                        "derived": True,
                        "token": (
                            is_token_definition(definition)
                            or amulet.origin is CardOrigin.TOKEN
                        ),
                        "via": "destroyed_amulet_history",
                        "copied_from_death_sequence": record.death_sequence,
                    },
                )
            )
            self._initialize_amulet_stack(amulet, frame.controller)
        if effect.target_key:
            self._bind_targets(
                frame,
                effect.target_key,
                tuple(summoned_entity_ids),
                effect,
            )
        self._log(
            frame.controller,
            f"{frame.source_name} 召唤 {len(summoned_entity_ids)} "
            "张已破坏护符的同名卡",
        )

    def _execute_redraw_hand(self, frame: EffectFrame) -> None:
        player = self.players[frame.controller]
        self._ensure_entity_ids()
        returned_cards = list(player.hand)
        returned_entity_ids = list(player.hand_entity_ids)
        if not returned_cards:
            return

        player.hand.clear()
        player.hand_entity_ids.clear()
        for raw_card, entity_id in zip(
            returned_cards,
            returned_entity_ids,
            strict=True,
        ):
            definition = (
                raw_card.definition
                if isinstance(raw_card, HandCard)
                else raw_card
            )
            insert_pos = self.random.randint(0, len(player.deck))
            player.deck.insert(insert_pos, DeckCard.from_hand(raw_card))
            self._emit(
                GameEvent(
                    EventType.CARD_RETURNED_TO_DECK,
                    frame.controller,
                    source_id=entity_id,
                    metadata={
                        "source": raw_card,
                        "definition": definition,
                        "card_id": definition.card_id,
                        "from_zone": "hand",
                    },
                )
            )
        returned_count = len(returned_cards)
        self._log(
            frame.controller,
            f"{frame.source_name} 将 {returned_count} 张手牌返回牌组",
        )
        for _ in range(returned_count):
            self._draw(
                frame.controller,
                reason=f"{frame.source_name} 重抽",
            )
            if self.terminated:
                break

    @staticmethod
    def _bound_snapshot_for_effect(
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> BoundTargetSnapshot | None:
        if effect.target_key is None or target_id is None:
            return None
        return next(
            (
                snapshot
                for snapshot in frame._target_binding_snapshots.get(
                    effect.target_key,
                    (),
                )
                if snapshot.entity_id == target_id
            ),
            None,
        )

    def _inherit_follower_state(self, unit: Unit, source: Unit) -> None:
        unit.fused_material_ids = list(source.fused_material_ids)
        unit.base_attack = source.base_attack
        unit.base_health = source.base_health
        unit.attack = source.attack
        unit.health = source.health
        unit.max_health = source.max_health
        unit.evolved = source.evolved
        unit.super_evolved = source.super_evolved
        unit.super_evolved_turn = source.super_evolved_turn
        unit.permanent_keywords = set(source.permanent_keywords)
        unit.temporary_keywords = list(source.temporary_keywords)
        unit.removed_keywords = set(source.removed_keywords)
        unit.temporary_keyword_removals = list(
            source.temporary_keyword_removals
        )
        unit.stat_modifiers = [
            replace(
                modifier,
                modifier_id=self._allocate_modifier_id(),
            )
            for modifier in source.stat_modifiers
        ]
        unit.attack_capacity_modifiers = list(
            source.attack_capacity_modifiers
        )
        unit.attack_restrictions = list(source.attack_restrictions)
        unit.targeting_restrictions = list(source.targeting_restrictions)
        unit.printed_abilities_removed = source.printed_abilities_removed
        unit.last_words_removed = source.last_words_removed
        unit.turn_end_destroy_timings = set(source.turn_end_destroy_timings)
        unit.turn_end_banish_timings = set(source.turn_end_banish_timings)
        unit.granted_turn_end_abilities = list(
            source.granted_turn_end_abilities
        )
        unit.granted_last_words = list(source.granted_last_words)
        unit.random_choice_history = dict(source.random_choice_history)
        unit.effect_destroy_immunity = source.effect_destroy_immunity
        unit.barrier_charges = source.barrier_charges
        unit.ambush_active = source.ambush_active
        unit.attacks_remaining = unit.attacks_per_turn
        unit.summoned_this_turn = True
        unit._synchronize_keyword_state()
        unit.can_attack = (
            unit.attacks_remaining > 0
            and (
                unit.has_keyword("疾驰")
                or unit.has_keyword("突进")
            )
        )
        unit.rush_only = (
            unit.can_attack
            and unit.has_keyword("突进")
            and not unit.has_keyword("疾驰")
        )

    def _execute_summon_copy(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        target = None
        if target_id is not None:
            try:
                target = self._find_board_entity(target_id)
            except IllegalCommand:
                target = None
        snapshot = self._bound_snapshot_for_effect(
            effect,
            frame,
            target_id,
        )
        definition = (
            target.definition
            if target is not None
            else (snapshot.definition if snapshot is not None else None)
        )
        if definition is None:
            return
        source = target if isinstance(target, Unit) else snapshot.banished_unit if snapshot else None
        self._summon_follower_copy(frame, definition, target_id, source)

    def _summon_follower_copy(
        self, frame: EffectFrame, definition: CardDefinition, target_id: int | None, source: Unit | None,
    ) -> None:
        if definition.card_type != "随从":
            raise IllegalCommand("SUMMON_COPY requires a follower definition")
        player = self.players[frame.controller]
        if len(player.board) >= self.config.max_board:
            self._log(
                frame.controller,
                f"{frame.source_name} 复制召唤失败：场地已满",
            )
            return
        origin = origin_for_summoned_card(definition)
        unit = self._summon_follower_to_board(
            frame.controller,
            definition,
            summon_cause="copy_summon",
            origin=origin,
        )
        if unit is None:
            self._log(
                frame.controller,
                f"{frame.source_name} 复制召唤失败：场地已满",
            )
            return
        if source is not None:
            self._inherit_follower_state(unit, source)
        self._log(
            frame.controller,
            f"{frame.source_name} 召唤 {definition.name} 的复制随从 "
            f"({unit.attack}/{unit.health})",
        )
        self._emit(
            GameEvent(
                EventType.FOLLOWER_SUMMONED,
                frame.controller,
                source_id=unit.entity_id,
                metadata={
                    "source": unit,
                    "card_id": definition.card_id,
                    "origin": unit.origin.value,
                    "derived": True,
                    "token": is_token_definition(definition),
                    "via": "copy_summon",
                    "copied_from_entity_id": target_id,
                    "source_card_id": frame.source_card_id,
                },
            )
        )

    def _execute_summon_exact_copy(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        try:
            source = self._find_board_entity(target_id)
        except IllegalCommand:
            return
        if not isinstance(source, Unit):
            raise IllegalCommand(
                "SUMMON_EXACT_COPY requires a live follower target"
            )
        player = self.players[frame.controller]
        if len(player.board) >= self.config.max_board:
            self._log(
                frame.controller,
                f"{frame.source_name} 完全相同复制召唤失败：场地已满",
            )
            return

        unit = self._summon_follower_to_board(
            frame.controller,
            source.definition,
            summon_cause="exact_copy_summon",
            origin=origin_for_summoned_card(source.definition),
            source_origin=source.source_origin or source.origin,
        )
        if unit is None:
            return

        self._inherit_follower_state(unit, source)

        if effect.amount or effect.secondary_amount:
            unit.add_stat_modifier(StatModifier(
                modifier_id=self._allocate_modifier_id(),
                attack_delta=effect.amount,
                health_delta=effect.secondary_amount,
                duration=effect.duration.value,
                expires_for_player=_expires_for_player(
                    effect.duration,
                    frame.controller,
                    self.state.active_player,
                ),
            ))

        if effect.target_key:
            previous_outputs = frame._target_bindings.get(
                effect.target_key,
                (),
            )
            self._bind_targets(
                frame,
                effect.target_key,
                (*previous_outputs, unit.entity_id),
                effect,
            )
        self._log(
            frame.controller,
            f"{frame.source_name} 召唤 {source.definition.name} 的完全相同复制品 "
            f"({unit.attack}/{unit.health})",
        )
        self._emit(GameEvent(
            EventType.FOLLOWER_SUMMONED,
            frame.controller,
            source_id=unit.entity_id,
            metadata={
                "source": unit,
                "card_id": unit.definition.card_id,
                "origin": unit.origin.value,
                "derived": True,
                "token": is_token_definition(unit.definition),
                "via": "exact_copy_summon",
                "copied_from_entity_id": source.entity_id,
                "source_card_id": frame.source_card_id,
            },
        ))

    def _execute_summon_hand_copy(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        hand_card = next(
            (
                card
                for card in self._hand_cards(frame.controller)
                if card.entity_id == target_id
            ),
            None,
        )
        if hand_card is None:
            return
        if hand_card.card_type != "随从":
            raise IllegalCommand("SUMMON_HAND_COPY requires a follower in hand")
        player = self.players[frame.controller]
        if len(player.board) >= self.config.max_board:
            self._log(
                frame.controller,
                f"{frame.source_name} 手牌复制召唤失败：场地已满",
            )
            return
        origin = origin_for_summoned_card(hand_card.definition)
        unit = self._summon_follower_to_board(
            frame.controller,
            hand_card.definition,
            summon_cause="hand_copy_summon",
            fused_material_ids=tuple(hand_card.fused_material_ids),
            origin=origin,
            source_origin=hand_card.source_origin or hand_card.origin,
        )
        if unit is None:
            self._log(
                frame.controller,
                f"{frame.source_name} 手牌复制召唤失败：场地已满",
            )
            return
        for modifier in hand_card.stat_modifiers:
            unit.add_stat_modifier(
                replace(
                    modifier,
                    modifier_id=self._allocate_modifier_id(),
                )
            )
        self._apply_hand_card_runtime_to_unit(hand_card, unit)
        if effect.target_key:
            previous_outputs = frame._target_bindings.get(
                effect.target_key,
                (),
            )
            self._bind_targets(
                frame,
                effect.target_key,
                (*previous_outputs, unit.entity_id),
                effect,
            )
        self._log(
            frame.controller,
            f"{frame.source_name} 召唤手牌中 {hand_card.name} 的完全相同复制品 "
            f"({unit.attack}/{unit.health})",
        )
        self._emit(
            GameEvent(
                EventType.FOLLOWER_SUMMONED,
                frame.controller,
                source_id=unit.entity_id,
                metadata={
                    "source": unit,
                    "card_id": hand_card.card_id,
                    "origin": unit.origin.value,
                    "derived": True,
                    "token": is_token_definition(hand_card.definition),
                    "via": "hand_copy_summon",
                    "copied_from_entity_id": hand_card.entity_id,
                    "source_card_id": frame.source_card_id,
                },
            )
        )

    def _execute_summon_from_hand(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        hand_card = next(
            (
                card
                for card in self._hand_cards(frame.controller)
                if card.entity_id == target_id
            ),
            None,
        )
        if hand_card is None:
            return
        if hand_card.card_type != "随从":
            raise IllegalCommand("SUMMON_FROM_HAND requires a follower in hand")
        if len(player.board) >= self.config.max_board:
            self._log(
                frame.controller,
                f"{frame.source_name} 从手牌召唤失败：场地已满",
            )
            return

        hand_index = player.hand.index(hand_card)
        player.hand.pop(hand_index)
        player.hand_entity_ids.pop(hand_index)
        unit = self._summon_follower_to_board(
            frame.controller,
            hand_card.definition,
            summon_cause="summon_from_hand",
            entity_id=hand_card.entity_id,
            origin=hand_card.origin,
            source_origin=hand_card.source_origin,
            fused_material_ids=tuple(hand_card.fused_material_ids),
        )
        if unit is None:
            player.hand.insert(hand_index, hand_card)
            player.hand_entity_ids.insert(hand_index, hand_card.entity_id)
            return
        for modifier in hand_card.stat_modifiers:
            unit.add_stat_modifier(modifier)
        self._apply_hand_card_runtime_to_unit(hand_card, unit)
        self._emit(
            GameEvent(
                EventType.HAND_CARD_SUMMONED,
                frame.controller,
                source_id=unit.entity_id,
                metadata={
                    "card_id": unit.definition.card_id,
                    "entity_id": unit.entity_id,
                    "source_card_id": frame.source_card_id,
                    "from_zone": "hand",
                    "to_zone": "board",
                },
            )
        )
        self._emit(
            GameEvent(
                EventType.FOLLOWER_SUMMONED,
                frame.controller,
                source_id=unit.entity_id,
                metadata={
                    "source": unit,
                    "card_id": unit.definition.card_id,
                    "via": "summon_from_hand",
                    "origin": unit.origin.value,
                    "derived": is_derived(unit.origin),
                    "token": is_token_definition(unit.definition)
                    or unit.origin is CardOrigin.TOKEN,
                    "source_card_id": frame.source_card_id,
                },
            )
        )
        self._log(
            frame.controller,
            f"{frame.source_name} 从手牌召唤 {hand_card.name} "
            f"({unit.attack}/{unit.health})",
        )

    def _execute_transform_hand_from_random_enemy_deck(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        try:
            hand_target = self._find_hand_card(frame.controller, target_id)
        except IllegalCommand:
            return
        enemy_deck = self.players[1 - frame.controller].deck
        if not enemy_deck:
            self._log(
                frame.controller,
                f"{frame.source_name} 变身失败：敌方牌组为空",
            )
            return

        selected = self.random.choice(enemy_deck)
        replacement = (
            selected.definition
            if isinstance(selected, DeckCard)
            else selected
        )
        inherited_cost_modifiers = (
            [
                replace(
                    modifier,
                    modifier_id=self._allocate_modifier_id(),
                )
                for modifier in selected.cost_modifiers
            ]
            if isinstance(selected, DeckCard)
            else []
        )
        old_name = hand_target.name
        transform_event = self._transform_hand_card(
            hand_target,
            replacement,
            frame.controller,
            preserve_fused_materials=False,
        )
        hand_target.cost_modifiers.extend(inherited_cost_modifiers)
        transform_event.metadata.update({
            "source_card_id": frame.source_card_id,
            "copied_from_zone": "enemy_deck",
            "copied_card_id": replacement.card_id,
            "cost_after": hand_target.current_cost,
        })
        self._emit(transform_event)
        self._log(
            frame.controller,
            f"手牌 {old_name} 变身为敌方牌组中的随机卡牌",
        )

    def _execute_transform_board_from_random_own_deck(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        if effect.deck_filter is None:
            raise IllegalCommand(
                "TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK requires a deck filter"
            )
        candidates = tuple(
            card
            for card in self.players[frame.controller].deck
            if effect.deck_filter.matches(card)
        )
        if not candidates:
            self._log(
                frame.controller,
                f"{frame.source_name} 变形失败：牌组中没有符合条件的卡牌",
            )
            return
        try:
            target = self._find_board_entity(target_id)
        except IllegalCommand:
            return
        if not isinstance(target, Unit):
            raise IllegalCommand(
                "TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK target must be a follower"
            )

        selected = self.random.choice(candidates)
        replacement = (
            selected.definition
            if isinstance(selected, DeckCard)
            else selected
        )
        self._execute_transform(
            replace(
                effect,
                kind=EffectKind.TRANSFORM,
                card_id=replacement.card_id,
            ),
            frame,
            target.entity_id,
            replacement=replacement,
        )
        transformed = self._find_board_entity(target.entity_id)
        if not isinstance(transformed, Unit):
            raise IllegalCommand(
                "TRANSFORM_BOARD_FROM_RANDOM_OWN_DECK replacement must be "
                "a follower"
            )
        if isinstance(selected, DeckCard):
            for modifier in selected.stat_modifiers:
                transformed.add_stat_modifier(
                    replace(
                        modifier,
                        modifier_id=self._allocate_modifier_id(),
                    )
                )
        for event in reversed(self.state.event_queue):
            if (
                event.type is EventType.BOARD_CARD_TRANSFORMED
                and event.source_id == transformed.entity_id
            ):
                event.metadata.update({
                    "copied_from_zone": "own_deck",
                    "copied_card_id": replacement.card_id,
                    "exact_copy": True,
                    "with_replacement": True,
                })
                break

    def _execute_transform_deck_cards(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
    ) -> None:
        if effect.card_id is None:
            raise IllegalCommand("TRANSFORM_DECK_CARDS requires a card_id")
        if effect.deck_filter is None:
            raise IllegalCommand(
                "TRANSFORM_DECK_CARDS requires a deck filter"
            )
        if self.card_resolver is None:
            raise IllegalCommand(
                "No card_resolver registered for TRANSFORM_DECK_CARDS"
            )
        try:
            replacement = self.card_resolver(effect.card_id)
        except KeyError as exc:
            raise IllegalCommand(
                f"Card {effect.card_id} not found for TRANSFORM_DECK_CARDS"
            ) from exc
        if replacement is None:
            raise IllegalCommand(
                f"Card {effect.card_id} not found for TRANSFORM_DECK_CARDS"
            )

        player = self.players[frame.controller]
        transformed_count = 0
        for index, raw_card in enumerate(player.deck):
            if not effect.deck_filter.matches(raw_card):
                continue
            old_definition = (
                raw_card.definition
                if isinstance(raw_card, DeckCard)
                else raw_card
            )
            player.deck[index] = replacement
            transformed_count += 1
            self._emit(GameEvent(
                EventType.DECK_CARD_TRANSFORMED,
                frame.controller,
                source_id=frame.source_entity_id,
                metadata={
                    "source_card_id": frame.source_card_id,
                    "old_card_id": old_definition.card_id,
                    "new_card_id": replacement.card_id,
                    "old_definition": old_definition,
                    "new_definition": replacement,
                    "deck_index": index,
                },
            ))
        if transformed_count:
            self._log(
                frame.controller,
                f"{frame.source_name} 使牌组中的 {transformed_count} 张卡牌变形",
            )

    def _execute_transform(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
        *,
        replacement: CardDefinition | None = None,
    ) -> None:
        if replacement is None:
            if effect.card_id is None:
                raise IllegalCommand("TRANSFORM requires a card_id")
            if self.card_resolver is None:
                raise IllegalCommand("No card_resolver registered for TRANSFORM")
            try:
                replacement = self.card_resolver(effect.card_id)
            except KeyError as exc:
                raise IllegalCommand(
                    f"Card {effect.card_id} not found for TRANSFORM"
                ) from exc
            if replacement is None:
                raise IllegalCommand(
                    f"Card {effect.card_id} not found for TRANSFORM"
                )

        hand_target = next(
            (
                card
                for card in self._hand_cards(frame.controller)
                if card.entity_id == target_id
            ),
            None,
        )
        if hand_target is not None:
            old_name = hand_target.name
            transform_event = self._transform_hand_card(
                hand_target,
                replacement,
                frame.controller,
                preserve_fused_materials=False,
            )
            if effect.mode is not None:
                hand_target.cost_modifiers.append(CostModifier(
                    modifier_id=self._allocate_modifier_id(),
                    mode=effect.mode.value,
                    amount=effect.amount,
                    duration=effect.duration.value,
                    expires_for_player=_expires_for_player(
                        effect.duration,
                        frame.controller,
                        self.state.active_player,
                    ),
                ))
                transform_event.metadata.update({
                    "cost_after": hand_target.current_cost,
                    "cost_mode": effect.mode.value,
                    "cost_amount": effect.amount,
                    "cost_duration": effect.duration.value,
                })
            self._emit(transform_event)
            self._log(
                frame.controller,
                f"手牌 {old_name} 变形为 {replacement.name}",
            )
            return

        target = self._find_board_entity(target_id)
        if replacement.card_type not in {"随从", "护符"}:
            raise IllegalCommand(
                "TRANSFORM board replacement must be a follower or amulet"
            )
        old_name = target.definition.name
        old_definition = target.definition
        owner = self._entity_owner(target.entity_id)
        if replacement.card_type == "护符":
            previous_origin = target.source_origin or target.origin
            fresh = Amulet(
                definition=replacement,
                entity_id=target.entity_id,
                countdown=self.rulebook.countdown_for(replacement.card_id),
                entered_turn=self.turn,
                origin=CardOrigin.TRANSFORMED,
                source_origin=previous_origin,
                fused_material_ids=list(target.fused_material_ids),
            )
            board = self.players[owner].board
            board[board.index(target)] = fresh
            self._death_causes.pop(fresh.entity_id, None)
            self._emit(
                GameEvent(
                    EventType.BOARD_CARD_TRANSFORMED,
                    owner,
                    source_id=fresh.entity_id,
                    metadata={
                        "source": fresh,
                        "old_definition": old_definition,
                        "new_definition": replacement,
                        "old_card_id": old_definition.card_id,
                        "new_card_id": replacement.card_id,
                        "old_card_type": old_definition.card_type,
                        "new_card_type": replacement.card_type,
                    },
                )
            )
            self._initialize_amulet_stack(fresh, owner)
            self._log(
                frame.controller,
                f"{old_name} 变形为护符 {replacement.name}",
            )
            return
        if isinstance(target, Amulet):
            previous_origin = target.source_origin or target.origin
            fresh = Unit.summon(
                replacement,
                entity_id=target.entity_id,
                origin=CardOrigin.TRANSFORMED,
                source_origin=previous_origin,
            )
            fresh.fused_material_ids = list(target.fused_material_ids)
            self._apply_initial_keyword_overrides(fresh)
            self._apply_initial_passives(fresh)
            fresh._synchronize_keyword_state()
            board = self.players[owner].board
            board[board.index(target)] = fresh
            self._death_causes.pop(fresh.entity_id, None)
            self._emit(
                GameEvent(
                    EventType.BOARD_CARD_TRANSFORMED,
                    owner,
                    source_id=fresh.entity_id,
                    metadata={
                        "source": fresh,
                        "old_definition": old_definition,
                        "new_definition": replacement,
                        "old_card_id": old_definition.card_id,
                        "new_card_id": replacement.card_id,
                        "old_card_type": old_definition.card_type,
                        "new_card_type": replacement.card_type,
                    },
                )
            )
            self._log(
                frame.controller,
                f"{old_name} 变形为 {replacement.name}"
                f"（{fresh.attack}/{fresh.health}）",
            )
            return
        if not isinstance(target, Unit):
            raise IllegalCommand("TRANSFORM target must be a board card or own hand card")
        can_attack = target.can_attack
        attacks_used = max(
            0, target.attacks_per_turn - target.attacks_remaining
        )
        summoned_this_turn = target.summoned_this_turn
        previous_origin = target.source_origin or target.origin
        fresh = Unit.summon(
            replacement,
            entity_id=target.entity_id,
            origin=CardOrigin.TRANSFORMED,
            source_origin=previous_origin,
        )
        target.definition = fresh.definition
        target.base_attack = fresh.base_attack
        target.base_health = fresh.base_health
        target.attack = fresh.attack
        target.health = fresh.health
        target.max_health = fresh.max_health
        target.origin = fresh.origin
        target.source_origin = fresh.source_origin
        target.can_attack = can_attack
        target.attacks_remaining = max(0, 1 - attacks_used)
        target.can_attack = can_attack and target.attacks_remaining > 0
        target.evolved = False
        target.super_evolved = False
        target.super_evolved_turn = None
        target.rush_only = False
        target.barrier_charges = fresh.barrier_charges
        target.ambush_active = fresh.ambush_active
        target.summoned_this_turn = summoned_this_turn
        target.permanent_keywords.clear()
        target.temporary_keywords.clear()
        target.removed_keywords.clear()
        target.temporary_keyword_removals.clear()
        target.stat_modifiers.clear()
        target.attack_capacity_modifiers.clear()
        target.attack_restrictions.clear()
        target.targeting_restrictions.clear()
        target.printed_abilities_removed = False
        target.last_words_removed = False
        target.granted_last_words.clear()
        target.effect_destroy_immunity = False
        target.turn_end_destroy_timings.clear()
        target.turn_end_banish_timings.clear()
        self._apply_initial_keyword_overrides(target)
        self._apply_initial_passives(target)
        target._synchronize_keyword_state()
        self._death_causes.pop(target.entity_id, None)
        self._emit(
            GameEvent(
                EventType.BOARD_CARD_TRANSFORMED,
                owner,
                source_id=target.entity_id,
                metadata={
                    "source": target,
                    "old_definition": old_definition,
                    "new_definition": replacement,
                    "old_card_id": old_definition.card_id,
                    "new_card_id": replacement.card_id,
                    "old_card_type": old_definition.card_type,
                    "new_card_type": replacement.card_type,
                },
            )
        )
        self._log(
            frame.controller,
            f"{old_name} 变形为 {replacement.name}"
            f"（{target.attack}/{target.health}）",
        )

    def _execute_set_stats(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None
    ) -> None:
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("SET_STATS target must be a follower")

        attack_val: int | None = None
        if effect.set_attack:
            attack_val = (
                effect.amount
                if not effect.amount_expr
                else evaluate_expression(
                    effect.amount_expr,
                    self._build_eval_context(frame, target_id),
                )
            )
            if attack_val < 0:
                attack_val = 0

        health_val: int | None = None
        if effect.set_health:
            health_val = (
                effect.secondary_amount
                if not effect.secondary_expr
                else evaluate_expression(
                    effect.secondary_expr,
                    self._build_eval_context(frame, target_id),
                )
            )
            if health_val < 1:
                health_val = 1

        target.set_stats(attack=attack_val, health=health_val)

    def _execute_attack_restriction(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None, *, add: bool
    ) -> None:
        if effect.restriction is None:
            raise IllegalCommand(f"{effect.kind.value} requires a restriction")
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("Attack restriction target must be a follower")
        from swb.engine.state import AttackRestriction
        restriction = AttackRestriction(effect.restriction)
        if add:
            target.add_attack_restriction(
                restriction,
                duration=effect.duration.value,
                expires_for_player=_expires_for_player(
                    effect.duration,
                    frame.controller,
                    self.state.active_player,
                ),
            )
        else:
            target.remove_attack_restriction(restriction)

    def _execute_targeting_restriction(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None, *, add: bool
    ) -> None:
        if effect.restriction is None:
            raise IllegalCommand(f"{effect.kind.value} requires a restriction")
        target = self._find_board_entity(target_id)
        if not isinstance(target, Unit):
            raise IllegalCommand("Targeting restriction target must be a follower")
        from swb.engine.state import TargetingRestriction
        restriction = TargetingRestriction(effect.restriction)
        if add:
            target.add_targeting_restriction(
                restriction,
                duration=effect.duration.value,
                expires_for_player=_expires_for_player(
                    effect.duration,
                    frame.controller,
                    self.state.active_player,
                ),
            )
        else:
            target.remove_targeting_restriction(restriction)

    def _execute_spellboost_hand(
        self,
        effect: EffectOperation,
        frame: EffectFrame,
        target_id: int | None,
    ) -> None:
        amount = effect.amount
        if effect.amount_expr is not None:
            amount = evaluate_expression(
                effect.amount_expr,
                self._build_eval_context(frame, target_id),
            )
        if amount <= 0:
            return

        if target_id is None:
            return
        hand_card = self._find_hand_card(frame.controller, target_id)
        if not isinstance(hand_card, HandCard) or not self.rulebook.tracks_spellboost(hand_card.card_id):
            return

        hand_card.apply_spellboost(amount)
        self._emit(
            GameEvent(
                EventType.SPELLBOOSTED,
                frame.controller,
                source_id=hand_card.entity_id,
                amount=amount,
                metadata={
                    "card_id": hand_card.card_id,
                    "spellboost_count": hand_card.spellboost_count,
                    "source_card_id": frame.source_card_id,
                    "source_entity_id": frame.source_entity_id,
                },
            )
        )

    def _execute_necromancy(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None,
    ) -> None:
        cost = effect.amount
        if effect.amount_expr is not None:
            cost = evaluate_expression(effect.amount_expr, self._build_eval_context(frame, target_id))
        player = self.players[frame.controller]
        before = player.shadows
        if not player.consume_shadows(cost):
            return
        self._emit(GameEvent(EventType.NECROMANCY_ACTIVATED, frame.controller, amount=cost,
            metadata={"shadows_before": before, "shadows_after": player.shadows, "source_card_id": frame.source_card_id}))
        self._log(frame.controller, f"死灵术 {cost}：墓场 {before} → {player.shadows}")
        self._emit(
            GameEvent(
                EventType.SHADOWS_CHANGED,
                frame.controller,
                amount=cost,
                metadata={
                    "change": "spend",
                    "shadows_before": before,
                    "shadows_after": player.shadows,
                },
            )
        )
        self._queue_effects_from_frame(
            frame,
            effect.necromancy_operations,
            label="死灵术",
        )

    def _execute_reanimate(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        max_cost = effect.amount
        candidates = [
            record
            for record in self.state.destroyed_followers
            if record.owner == frame.controller
            and record.definition.cost <= max_cost
            and is_reanimate_eligible(record)
        ]
        if not candidates:
            if effect.target_key:
                self._bind_targets(frame, effect.target_key, (), effect)
            return
        max_c = max(r.definition.cost for r in candidates)
        best = [r for r in candidates if r.definition.cost == max_c]
        chosen = self.random.choice(best)
        unit = self._summon_follower_to_board(
            frame.controller,
            chosen.definition,
            summon_cause="reanimate",
            origin=CardOrigin.REANIMATED,
            source_origin=chosen.source_origin or chosen.origin,
        )
        if unit is None:
            if effect.target_key:
                self._bind_targets(frame, effect.target_key, (), effect)
            return
        if effect.target_key:
            self._bind_targets(
                frame,
                effect.target_key,
                (unit.entity_id,),
                effect,
            )
        self._emit(GameEvent(EventType.REANIMATE_RESOLVED, frame.controller,
            amount=max_cost,
            metadata={"reanimated_card_id": chosen.definition.card_id, "new_entity_id": unit.entity_id,
                       "source_card_id": frame.source_card_id,
                       "origin": CardOrigin.REANIMATED.value,
                       "derived": True,
                       "token": is_token_definition(chosen.definition) or chosen.token,
                       "was_derived": chosen.derived,
                       "was_token": chosen.token,
                       "source_origin": (chosen.source_origin or chosen.origin).value}))
        self._log(frame.controller, f"亡者召还：{chosen.definition.name} ({unit.attack}/{unit.health})")
        self._emit(GameEvent(EventType.FOLLOWER_SUMMONED, frame.controller, source_id=unit.entity_id,
            metadata={"source": unit, "card_id": unit.definition.card_id, "via": "reanimate",
                       "origin": unit.origin.value, "derived": is_derived(unit.origin),
                       "token": is_token_definition(unit.definition) or unit.origin is CardOrigin.TOKEN}))

    def _execute_summon_from_graveyard(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        gc = next((g for g in player.graveyard if g.entity_id == target_id), None)
        if gc is None:
            return
        unit = self._summon_follower_to_board(
            frame.controller,
            gc.definition,
            summon_cause="summon_from_graveyard",
            entity_id=gc.entity_id,
            origin=gc.origin,
            source_origin=gc.source_origin,
        )
        if unit is None:
            return
        player.graveyard.remove(gc)
        self._emit(GameEvent(EventType.GRAVEYARD_CARD_SUMMONED, frame.controller,
            source_id=unit.entity_id,
            metadata={
                "card_id": gc.definition.card_id,
                "entity_id": unit.entity_id,
                "source_card_id": frame.source_card_id,
                "from_zone": "graveyard",
                "to_zone": "board",
                "cause": "summon_from_graveyard",
                "origin": gc.origin.value,
                "derived": gc.derived,
                "token": gc.token,
            }))
        self._log(frame.controller, f"从墓地召唤：{gc.definition.name} ({unit.attack}/{unit.health})")
        self._emit(GameEvent(EventType.FOLLOWER_SUMMONED, frame.controller, source_id=unit.entity_id,
            metadata={"source": unit, "card_id": unit.definition.card_id, "via": "summon_from_graveyard",
                       "origin": unit.origin.value, "derived": is_derived(unit.origin),
                       "token": is_token_definition(unit.definition) or unit.origin is CardOrigin.TOKEN}))

    def _execute_return_from_graveyard_to_hand(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        gc = next((g for g in player.graveyard if g.entity_id == target_id), None)
        if gc is None or not is_graveyard_return_eligible(gc):
            return
        if len(player.hand) >= self.config.max_hand:
            return
        player.graveyard.remove(gc)
        hand_card = self._make_hand_card(
            gc.definition,
            gc.entity_id,
            origin=gc.origin,
            source_origin=gc.source_origin,
        )
        player.hand.append(hand_card)
        player.hand_entity_ids.append(hand_card.entity_id)
        self._emit(GameEvent(EventType.GRAVEYARD_CARD_RETURNED, frame.controller,
            source_id=frame.source_entity_id,
            target_id=gc.entity_id,
            metadata={
                "card_id": gc.definition.card_id,
                "entity_id": gc.entity_id,
                "source_card_id": frame.source_card_id,
                "from_zone": "graveyard",
                "to_zone": "hand",
                "cause": "return_from_graveyard",
                "origin": gc.origin.value,
                "derived": gc.derived,
                "token": gc.token,
            }))
        self._log(frame.controller, f"从墓地回手：{gc.definition.name}")

    def _execute_banish_from_graveyard(
        self, effect: EffectOperation, frame: EffectFrame, target_id: int | None,
    ) -> None:
        player = self.players[frame.controller]
        gc = next((g for g in player.graveyard if g.entity_id == target_id), None)
        if gc is None:
            return
        player.graveyard.remove(gc)
        player.banished.append(gc.definition)
        self._emit(GameEvent(EventType.GRAVEYARD_CARD_BANISHED, frame.controller,
            source_id=frame.source_entity_id,
            target_id=gc.entity_id,
            metadata={
                "card_id": gc.definition.card_id,
                "entity_id": gc.entity_id,
                "source_card_id": frame.source_card_id,
                "from_zone": "graveyard",
                "to_zone": "banished",
                "cause": "banish_from_graveyard",
            }))
        self._log(frame.controller, f"从墓地消失：{gc.definition.name}")
