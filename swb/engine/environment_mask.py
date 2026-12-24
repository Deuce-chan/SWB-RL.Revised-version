"""Compute and audit legal actions for the current decision."""
from __future__ import annotations

from collections.abc import Sequence

from swb.engine.commands import ChoiceKind, Choose, GameCommand


class ActionMaskMixin:
    def _build_grave_page_mask(self) -> list[bool]:
        mask = [False] * self.ACTION_SIZE
        request = self._core.state.pending_choice
        if request is None or request.choice_kind is not ChoiceKind.GRAVEYARD:
            return mask
        total = len(request.options)
        page_start = self._graveyard_page * self.GRAVEYARD_PAGE_SIZE
        page_end = min(page_start + self.GRAVEYARD_PAGE_SIZE, total)
        for i in range(page_start, page_end):
            mask[self.GRAVEYARD_SLOT_OFFSET + (i - page_start)] = True
        if self._graveyard_page > 0:
            mask[self.GRAVEYARD_PREV_PAGE] = True
        if page_end < total:
            mask[self.GRAVEYARD_NEXT_PAGE] = True
        return mask

    def _legal_non_choice_mask(
        self, commands: Sequence[GameCommand] | None = None
    ) -> list[bool]:
        mask = [False] * self.ACTION_SIZE
        for command in self._core.legal_commands() if commands is None else commands:
            if not isinstance(command, Choose):
                action = self._encode_command(command)
                if action is not None:
                    mask[action] = True
        return mask

    def _legal_choice_mask(
        self, commands: Sequence[GameCommand] | None = None
    ) -> list[bool]:
        mask = [False] * self.ACTION_SIZE
        request = self._core.state.pending_choice
        if request is None:
            return mask
        if request.choice_kind is ChoiceKind.GRAVEYARD:
            return self._build_grave_page_mask()
        for command in self._core.legal_commands() if commands is None else commands:
            if isinstance(command, Choose) and request.choice_kind is not ChoiceKind.GRAVEYARD:
                action = self._encode_command(command)
                if action is not None:
                    mask[action] = True
        return mask

    def action_mask(self) -> list[bool]:
        return list(self.action_mask_view())

    def action_mask_view(self) -> tuple[bool, ...]:
        """Immutable legal actions for this decision, shared until invalidation."""
        self._sync_choice_page()
        if self._action_mask_cache is not None:
            self._assert_cache_coherent()
            self._cache_stats["action_mask_hits"] += 1
            return self._action_mask_cache
        if self.terminated or self.truncated:
            self._action_mask_cache = (False,) * self.ACTION_SIZE
            self._cache_stats["action_mask_misses"] += 1
            self._record_debug_cache_fingerprint()
            return self._action_mask_cache
        request = self._core.state.pending_choice
        if request is not None and request.choice_kind is ChoiceKind.GRAVEYARD:
            mask = self._build_grave_page_mask()
        else:
            commands = self._cached_legal_commands()
            if request is not None:
                mask = self._legal_choice_mask(commands)
            else:
                mask = self._legal_non_choice_mask(commands)
        self._action_mask_cache = tuple(mask)
        self._audit_action_mask(mask)
        self._cache_stats["action_mask_misses"] += 1
        self._record_debug_cache_fingerprint()
        return self._action_mask_cache

    def _audit_action_mask(self, mask: Sequence[bool]) -> None:
        recorder = self._core.runtime_coverage
        if recorder is None:
            return
        commands = self._cached_legal_commands()
        mismatches: list[str] = []
        encoded: dict[int, GameCommand] = {}
        for command in commands:
            action = self._encode_command(command)
            if action is None:
                mismatches.append(f"unencoded:{type(command).__name__}")
                continue
            encoded[action] = command
            if action >= len(mask) or not mask[action]:
                mismatches.append(
                    f"masked:{type(command).__name__}:{action}"
                )
        page_actions = {self.GRAVEYARD_PREV_PAGE, self.GRAVEYARD_NEXT_PAGE}
        for action, allowed in enumerate(mask):
            if not allowed or action in page_actions:
                continue
            try:
                decoded = self._decode_action(action)
            except (IndexError, ValueError):
                mismatches.append(f"undecodable:{action}")
                continue
            if encoded.get(action) != decoded:
                mismatches.append(f"decode_disagrees:{action}")
        if mismatches:
            recorder.record_diagnostic(
                "action_mask_mismatch",
                detail="|".join(sorted(mismatches)),
            )
