"""Map stable RL action indices to game commands and back."""
from __future__ import annotations

from swb.engine.commands import (
    ActivateAmulet, Attack, BeginFusion, ChoiceKind, Choose, EndTurn, Evolve,
    GameCommand, PlayCard, SuperEvolve, UseExtraPP,
)
from swb.engine.play_modes import MAX_SPECIAL_MODES_PER_CARD
from swb.engine.state import Amulet, BoardCard


class ActionCodecMixin:
    def _decode_action(self, action: int) -> GameCommand:
        if action == self.END_TURN:
            return EndTurn(self.current_player)
        if action == self.USE_EXTRA_PP:
            return UseExtraPP(self.current_player)
        if action == self.GRAVEYARD_PREV_PAGE:
            self._graveyard_page = max(0, self._graveyard_page - 1)
            raise _PageTurn()
        if action == self.GRAVEYARD_NEXT_PAGE:
            self._graveyard_page += 1
            raise _PageTurn()
        if action >= self.GRAVEYARD_SLOT_OFFSET and action < self.MODE_PLAY_OFFSET:
            request = self._core.state.pending_choice
            if request is None or request.choice_kind is not ChoiceKind.GRAVEYARD:
                raise ValueError("No graveyard choice is pending")
            slot_idx = action - self.GRAVEYARD_SLOT_OFFSET
            global_idx = self._graveyard_page * self.GRAVEYARD_PAGE_SIZE + slot_idx
            if global_idx >= len(request.options):
                raise ValueError(f"Graveyard choice index {global_idx} out of range")
            return Choose(request.player_index, request.options[global_idx].option_id)
        if action >= self.CHOICE_OFFSET and action < self.GRAVEYARD_CHOICE_OFFSET:
            request = self._core.state.pending_choice
            if request is None:
                raise ValueError("No choice is pending")
            option_index = action - self.CHOICE_OFFSET
            if option_index >= len(request.options):
                raise ValueError(f"Choice index {option_index} out of range")
            return Choose(request.player_index, request.options[option_index].option_id)
        if action >= self.MODE_PLAY_OFFSET:
            if action >= self.SUPER_EVOLVE_OFFSET:
                board_index = action - self.SUPER_EVOLVE_OFFSET
                return SuperEvolve(
                    self.current_player,
                    self._core.players[self.current_player].board[board_index].entity_id,
                )
            return self._decode_mode_play(action)
        if action < self.ATTACK_OFFSET:
            return PlayCard(self.current_player, action - self.PLAY_OFFSET)
        if action >= self.EVOLVE_OFFSET:
            board_index = action - self.EVOLVE_OFFSET
            entity = self._core.players[self.current_player].board[board_index]
            if isinstance(entity, Amulet):
                return ActivateAmulet(self.current_player, entity.entity_id)
            return Evolve(self.current_player, entity.entity_id)
        relative = action - self.ATTACK_OFFSET
        attacker_index = relative // self.TARGETS_PER_ATTACKER
        target_slot = relative % self.TARGETS_PER_ATTACKER
        attacker = self._core.players[self.current_player].board[attacker_index]
        target_id = None
        if target_slot:
            target_id = self._core.players[1 - self.current_player].board[target_slot - 1].entity_id
        return Attack(self.current_player, attacker.entity_id, target_id)

    def _special_hand_commands(self, hand_index: int) -> list[GameCommand]:
        player = self._core.players[self.current_player]
        if hand_index >= len(player.hand):
            return []
        entity_id = player.hand[hand_index].entity_id
        return [
            command
            for command in self._cached_legal_commands()
            if (
                isinstance(command, BeginFusion)
                and command.fusion_entity_id == entity_id
            )
            or (
                isinstance(command, PlayCard)
                and command.hand_index == hand_index
                and command.mode_id != "normal"
            )
        ]

    def _decode_mode_play(self, action: int) -> GameCommand:
        relative = action - self.MODE_PLAY_OFFSET
        hand_index = relative // MAX_SPECIAL_MODES_PER_CARD
        mode_slot = relative % MAX_SPECIAL_MODES_PER_CARD
        if hand_index >= len(self._core.players[self.current_player].hand):
            raise ValueError(f"Hand index {hand_index} out of range")
        commands = self._special_hand_commands(hand_index)
        if mode_slot >= len(commands):
            raise ValueError(f"Special slot {mode_slot} out of range for hand index {hand_index}")
        return commands[mode_slot]

    def _encode_command(self, command: GameCommand) -> int | None:
        if isinstance(command, EndTurn):
            return self.END_TURN
        if isinstance(command, UseExtraPP):
            return self.USE_EXTRA_PP
        if isinstance(command, Choose):
            request = self._core.state.pending_choice
            if request is None:
                return None
            if request.choice_kind is ChoiceKind.GRAVEYARD:
                for index, option in enumerate(request.options):
                    if option.option_id == command.option_id:
                        page_start = self._graveyard_page * self.GRAVEYARD_PAGE_SIZE
                        page_end = page_start + self.GRAVEYARD_PAGE_SIZE
                        if page_start <= index < page_end:
                            slot = index - page_start
                            return self.GRAVEYARD_SLOT_OFFSET + slot
                        return None
                return None
            for index, option in enumerate(request.options[: self.MAX_CHOICE_OPTIONS]):
                if option.option_id == command.option_id:
                    return self.CHOICE_OFFSET + index
            return None
        if isinstance(command, PlayCard):
            if command.mode_id == "normal":
                return self.PLAY_OFFSET + command.hand_index
            for idx, special in enumerate(self._special_hand_commands(command.hand_index)):
                if special == command and idx < MAX_SPECIAL_MODES_PER_CARD:
                    return self.MODE_PLAY_OFFSET + command.hand_index * MAX_SPECIAL_MODES_PER_CARD + idx
            return None
        if isinstance(command, BeginFusion):
            hand_index = next(
                (
                    index
                    for index, card in enumerate(self._core.players[self.current_player].hand)
                    if card.entity_id == command.fusion_entity_id
                ),
                None,
            )
            if hand_index is None:
                return None
            for idx, special in enumerate(self._special_hand_commands(hand_index)):
                if special == command and idx < MAX_SPECIAL_MODES_PER_CARD:
                    return self.MODE_PLAY_OFFSET + hand_index * MAX_SPECIAL_MODES_PER_CARD + idx
            return None
        if isinstance(command, ActivateAmulet):
            index = self._unit_index(
                self._core.players[self.current_player].board,
                command.amulet_id,
            )
            return self.EVOLVE_OFFSET + index
        if isinstance(command, Evolve):
            index = self._unit_index(self._core.players[self.current_player].board, command.unit_id)
            return self.EVOLVE_OFFSET + index
        if isinstance(command, SuperEvolve):
            index = self._unit_index(self._core.players[self.current_player].board, command.unit_id)
            return self.SUPER_EVOLVE_OFFSET + index
        if isinstance(command, Attack):
            attacker_index = self._unit_index(self._core.players[self.current_player].board, command.attacker_id)
            base = self.ATTACK_OFFSET + attacker_index * self.TARGETS_PER_ATTACKER
            if command.target_id is None:
                return base
            target_index = self._unit_index(self._core.players[1 - self.current_player].board, command.target_id)
            return base + 1 + target_index
        return None

    def _graveyard_total_pages(self) -> int:
        request = self._core.state.pending_choice
        if request is None or request.choice_kind is not ChoiceKind.GRAVEYARD:
            return 0
        return max(
            1,
            (len(request.options) + self.GRAVEYARD_PAGE_SIZE - 1)
            // self.GRAVEYARD_PAGE_SIZE,
        )

    def _sync_choice_page(self, *, invalidate: bool = True) -> None:
        request = self._core.state.pending_choice
        if request is None:
            request_key = None
        else:
            identity = request.request_id if request.request_id > 0 else id(request)
            request_key = (request.continuation_id, identity)
        if request_key != self._last_choice_request_key:
            self._graveyard_page = 0
            self._last_choice_request_key = request_key
            if invalidate:
                self._invalidate_caches(
                    advance_transition=True,
                    reason="pending choice changed",
                )

    @staticmethod
    def _unit_index(board: list[BoardCard], entity_id: int) -> int:
        for index, unit in enumerate(board):
            if unit.entity_id == entity_id:
                return index
        raise ValueError(f"Unit {entity_id} is not on the board")


class _PageTurn(Exception):
    """Signal that a page-turn action was executed; step() catches this."""
    pass
