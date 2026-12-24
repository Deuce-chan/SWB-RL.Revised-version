from __future__ import annotations

import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Sequence

from swb.db.repository import CardDefinition
from swb.engine.abilities import PlaceholderAbilityEvent
from swb.engine.card_rules import RuleBook
from swb.engine.environment_cache import EnvironmentCacheMixin
from swb.engine.environment_codec import ActionCodecMixin, _PageTurn
from swb.engine.environment_mask import ActionMaskMixin
from swb.engine.environment_observation import Observation, ObservationMixin
from swb.engine.play_modes import MAX_SPECIAL_MODES_PER_CARD
from swb.engine.resolution import GameConfig, GameEngine, GameEngineSnapshot
from swb.engine.runtime_coverage import RuntimeCoverageRecorder
from swb.engine.state import PlayerState

MATCH_SETUP_LEGACY = "legacy"
MATCH_SETUP_OFFICIAL = "official"
MATCH_SETUP_VALUES = frozenset({MATCH_SETUP_LEGACY, MATCH_SETUP_OFFICIAL})
_MATCH_SETUP_DEFAULT = object()


@dataclass(frozen=True)
class StepResult:
    observation: Observation
    reward: float
    terminated: bool
    truncated: bool
    info: dict[str, object]


@dataclass(frozen=True)
class EnvironmentSnapshot:
    core: GameEngineSnapshot
    graveyard_page: int
    last_choice_request_key: tuple[str, int] | None
    truncated: bool
    agent_steps: int
    transition_version: int


class ShadowverseEnv(EnvironmentCacheMixin, ActionCodecMixin, ActionMaskMixin, ObservationMixin):
    """RL adapter around the deterministic command-based game engine."""

    OBSERVATION_V1_SIZE = 304
    MAX_HAND = 9
    MAX_BOARD = 5
    MAX_MANA = 10
    MAX_TURNS = 200
    STARTING_HAND = 4
    STARTING_EVOLUTION_POINTS = 2
    EVOLUTION_UNLOCK_TURN = 5
    SECOND_PLAYER_EVOLUTION_UNLOCK_TURN = 4
    STARTING_SUPER_EVOLUTION_POINTS = 2
    FIRST_PLAYER_SUPER_EVOLUTION_UNLOCK_TURN = 7
    SECOND_PLAYER_SUPER_EVOLUTION_UNLOCK_TURN = 6
    CLASS_COUNT = 7

    END_TURN = 0
    PLAY_OFFSET = 1
    ATTACK_OFFSET = PLAY_OFFSET + MAX_HAND
    TARGETS_PER_ATTACKER = 1 + MAX_BOARD
    EVOLVE_OFFSET = ATTACK_OFFSET + MAX_BOARD * TARGETS_PER_ATTACKER
    CHOICE_OFFSET = EVOLVE_OFFSET + MAX_BOARD
    MAX_CHOICE_OPTIONS = 16

    GRAVEYARD_PAGE_SIZE = 16
    GRAVEYARD_CHOICE_OFFSET = CHOICE_OFFSET + MAX_CHOICE_OPTIONS
    GRAVEYARD_PREV_PAGE = GRAVEYARD_CHOICE_OFFSET
    GRAVEYARD_NEXT_PAGE = GRAVEYARD_CHOICE_OFFSET + 1
    GRAVEYARD_SLOT_OFFSET = GRAVEYARD_CHOICE_OFFSET + 2

    MODE_PLAY_OFFSET = GRAVEYARD_SLOT_OFFSET + GRAVEYARD_PAGE_SIZE

    SUPER_EVOLVE_OFFSET = MODE_PLAY_OFFSET + MAX_HAND * MAX_SPECIAL_MODES_PER_CARD

    USE_EXTRA_PP = SUPER_EVOLVE_OFFSET + MAX_BOARD
    ACTION_SIZE = USE_EXTRA_PP + 1

    DEFAULT_RULE_DIRECTORY = Path(__file__).resolve().parents[2] / "data" / "rules"

    def __init__(
        self,
        deck_a: Sequence[CardDefinition],
        deck_b: Sequence[CardDefinition],
        *,
        class_a: int,
        class_b: int,
        seed: int | None = None,
        rulebook: RuleBook | None = None,
        card_resolver: Callable[[int], CardDefinition | None] | None = None,
        debug_info: bool = False,
        validate_invariants: bool = False,
        observation_version: str = "v1",
        card_vocabulary: Sequence[int] | None = None,
        open_decklists: bool = False,
        max_game_turns: int | None = MAX_TURNS,
        max_agent_steps: int | None = 2000,
        debug_cache_validation: bool = False,
        training_mode: bool = False,
        training_event_history_limit: int = 256,
        audit_runtime_coverage: bool = False,
        audit_context: dict[str, object] | None = None,
        match_setup: str = MATCH_SETUP_LEGACY,
        starting_player: int | None | object = _MATCH_SETUP_DEFAULT,
        enable_mulligan: bool | None = None,
    ) -> None:
        if observation_version not in {"v1", "v2", "v3", "v4", "v4.1"}:
            raise ValueError(
                "observation_version must be 'v1', 'v2', 'v3', 'v4', "
                "or 'v4.1', "
                f"got {observation_version!r}"
            )
        for name, value in (
            ("max_game_turns", max_game_turns),
            ("max_agent_steps", max_agent_steps),
        ):
            if value is not None and (
                not isinstance(value, int) or isinstance(value, bool) or value <= 0
            ):
                raise ValueError(f"{name} must be a positive integer or None")
        if (
            not isinstance(training_event_history_limit, int)
            or isinstance(training_event_history_limit, bool)
            or training_event_history_limit <= 0
        ):
            raise ValueError(
                "training_event_history_limit must be a positive integer"
            )
        if match_setup not in MATCH_SETUP_VALUES:
            raise ValueError(
                "match_setup must be 'legacy' or 'official', "
                f"got {match_setup!r}"
            )
        if starting_player is _MATCH_SETUP_DEFAULT:
            resolved_starting_player = (
                None if match_setup == MATCH_SETUP_OFFICIAL else 0
            )
        else:
            resolved_starting_player = starting_player
        if resolved_starting_player not in (None, 0, 1):
            raise ValueError("starting_player must be 0, 1, or None")
        resolved_enable_mulligan = (
            match_setup == MATCH_SETUP_OFFICIAL
            if enable_mulligan is None
            else bool(enable_mulligan)
        )
        self.observation_version = observation_version
        self.open_decklists = bool(open_decklists)
        self.max_game_turns = max_game_turns
        self.max_agent_steps = max_agent_steps
        self.debug_cache_validation = bool(debug_cache_validation)
        self.training_mode = bool(training_mode)
        self.training_event_history_limit = training_event_history_limit
        self.audit_runtime_coverage = bool(audit_runtime_coverage)
        self.audit_context = dict(audit_context or {})
        self.match_setup = match_setup
        self.starting_player = resolved_starting_player
        self.enable_mulligan = resolved_enable_mulligan
        vocabulary = (
            []
            if observation_version == "v1" and card_vocabulary is None
            else (
                sorted({card.card_id for card in (*deck_a, *deck_b)})
                if card_vocabulary is None
                else list(card_vocabulary)
            )
        )
        if (
            any(
                not isinstance(card_id, int)
                or isinstance(card_id, bool)
                or card_id <= 0
                for card_id in vocabulary
            )
            or len(vocabulary) != len(set(vocabulary))
        ):
            raise ValueError(
                "card_vocabulary must contain unique positive integer card IDs"
            )
        self.card_vocabulary = tuple(vocabulary)
        self._v2_card_index = {
            card_id: index + 1 for index, card_id in enumerate(self.card_vocabulary)
        }
        resolved_rulebook = rulebook or RuleBook.from_directory(
            self.DEFAULT_RULE_DIRECTORY
        )
        self.debug_info = debug_info
        self._core = GameEngine(
            deck_a,
            deck_b,
            class_a=class_a,
            class_b=class_b,
            seed=seed,
            rulebook=resolved_rulebook,
            card_resolver=card_resolver,
            config=GameConfig(
                max_hand=self.MAX_HAND,
                max_board=self.MAX_BOARD,
                max_mana=self.MAX_MANA,
                # Time limits belong to the RL adapter and must truncate rather
                # than manufacture a rules-level winner from current health.
                max_turns=None,
                starting_hand=self.STARTING_HAND,
                starting_evolution_points=self.STARTING_EVOLUTION_POINTS,
                evolution_unlock_turn=self.EVOLUTION_UNLOCK_TURN,
                second_player_evolution_unlock_turn=(
                    self.SECOND_PLAYER_EVOLUTION_UNLOCK_TURN
                ),
                starting_super_evolution_points=self.STARTING_SUPER_EVOLUTION_POINTS,
                first_player_super_evolution_unlock_turn=(
                    self.FIRST_PLAYER_SUPER_EVOLUTION_UNLOCK_TURN
                ),
                second_player_super_evolution_unlock_turn=(
                    self.SECOND_PLAYER_SUPER_EVOLUTION_UNLOCK_TURN
                ),
                validate_invariants=validate_invariants,
                retain_text_logs=not self.training_mode,
                event_history_limit=(
                    self.training_event_history_limit
                    if self.training_mode
                    else None
                ),
                audit_runtime_coverage=self.audit_runtime_coverage,
                starting_player=self.starting_player,
                enable_mulligan=self.enable_mulligan,
            ),
        )
        if self._core.runtime_coverage is not None:
            self._core.runtime_coverage.set_context(**self.audit_context)
        self._graveyard_page: int = 0
        self._last_choice_request_key: tuple[str, int] | None = None
        self._truncated = False
        self._agent_steps = 0
        self._v2_faith_index = {
            faith_id: index + 1
            for index, faith_id in enumerate(
                sorted({
                    definition.faith_id
                    for definition in resolved_rulebook._faith_defs.values()
                })
            )
        }
        self._v2_emblem_index = {
            emblem_id: index + 1
            for index, emblem_id in enumerate(sorted(resolved_rulebook._emblem_defs))
        }
        self._initialize_caches()

    @property
    def core(self) -> GameEngine:
        """Expose mutable core state through an explicit cache boundary.

        Holding this object and mutating it later still requires callers to use
        :meth:`invalidate_cache`; ``debug_cache_validation=True`` detects a
        missed boundary before a cached result can be returned.
        """
        self.invalidate_cache(reason="mutable core access")
        return self._core

    @core.setter
    def core(self, value: GameEngine) -> None:
        """Replace the compatibility core and rebuild deck-derived caches."""
        if not isinstance(value, GameEngine):
            raise TypeError("core must be a GameEngine")
        self._core = value
        self._graveyard_page = 0
        self._last_choice_request_key = None
        self._initial_deck_histograms = tuple(
            self._build_card_histogram(deck) for deck in self._core.deck_lists
        )
        self.invalidate_cache(reason="mutable core replacement")

    @property
    def deck_lists(self) -> tuple[list[CardDefinition], list[CardDefinition]]:
        return self._core.deck_lists

    @property
    def players(self) -> list[PlayerState]:
        self.invalidate_cache(reason="mutable player access")
        return self._core.players

    def snapshot(self) -> EnvironmentSnapshot:
        return EnvironmentSnapshot(
            core=self._core.snapshot(),
            graveyard_page=self._graveyard_page,
            last_choice_request_key=self._last_choice_request_key,
            truncated=self._truncated,
            agent_steps=self._agent_steps,
            transition_version=self._transition_version,
        )

    def restore(self, snapshot: EnvironmentSnapshot) -> None:
        previous_version = self._transition_version
        self._core.restore(snapshot.core)
        self._graveyard_page = snapshot.graveyard_page
        self._last_choice_request_key = snapshot.last_choice_request_key
        self._truncated = snapshot.truncated
        self._agent_steps = snapshot.agent_steps
        self._transition_version = max(
            previous_version,
            snapshot.transition_version,
        ) + 1
        self._invalidate_caches(
            advance_transition=False,
            reason="snapshot restore",
        )

    def clone(self) -> ShadowverseEnv:
        clone = ShadowverseEnv(
            self._core.deck_lists[0],
            self._core.deck_lists[1],
            class_a=self._core.player_classes[0],
            class_b=self._core.player_classes[1],
            seed=0,
            rulebook=self._core.rulebook,
            card_resolver=self._core.card_resolver,
            debug_info=self.debug_info,
            validate_invariants=self._core.config.validate_invariants,
            observation_version=self.observation_version,
            card_vocabulary=self.card_vocabulary,
            open_decklists=self.open_decklists,
            max_game_turns=self.max_game_turns,
            max_agent_steps=self.max_agent_steps,
            debug_cache_validation=self.debug_cache_validation,
            training_mode=self.training_mode,
            training_event_history_limit=self.training_event_history_limit,
            audit_runtime_coverage=self.audit_runtime_coverage,
            audit_context=self.audit_context,
            match_setup=self.match_setup,
            starting_player=self.starting_player,
            enable_mulligan=self.enable_mulligan,
        )
        clone.restore(self.snapshot())
        return clone

    @property
    def current_player(self) -> int:
        return self._core.current_player

    @property
    def decision_player(self) -> int:
        pending = self._core.state.pending_choice
        if pending is not None:
            return pending.player_index
        return self._core.current_player

    @property
    def turn(self) -> int:
        return self._core.turn

    @property
    def terminated(self) -> bool:
        return self._core.terminated

    @property
    def truncated(self) -> bool:
        return self._truncated

    @property
    def agent_steps(self) -> int:
        return self._agent_steps

    @property
    def winner(self) -> int | None:
        return self._core.winner

    @property
    def logs(self) -> list[str]:
        return self._core.logs

    @property
    def placeholder_ability_events(self) -> list[PlaceholderAbilityEvent]:
        return self._core.placeholder_ability_events

    @property
    def runtime_coverage(self) -> RuntimeCoverageRecorder | None:
        return self._core.runtime_coverage

    def reset(
        self, *, seed: int | None = None
    ) -> tuple[Observation, dict[str, object]]:
        self._core.reset(seed=seed)
        self._graveyard_page = 0
        self._last_choice_request_key = None
        self._truncated = False
        self._agent_steps = 0
        self._invalidate_caches(advance_transition=True, reason="reset")
        mask = self.action_mask_view()
        return self.observation(action_mask=mask), self.info(action_mask=mask)

    def step(
        self,
        action: int,
        *,
        timing: dict[str, float] | None = None,
    ) -> StepResult:
        step_started = time.perf_counter() if timing is not None else 0.0
        if self.terminated or self.truncated:
            raise ValueError("Cannot step a finished environment; call reset()")
        page_before = self._graveyard_page
        choice_key_before = self._last_choice_request_key
        if action < 0 or action >= self.ACTION_SIZE:
            self._core._record_runtime_diagnostic(
                "illegal_action",
                detail=str(action),
            )
            raise ValueError(f"Illegal action: {action}")
        action_mask_started = (
            time.perf_counter() if timing is not None else 0.0
        )
        mask = self.action_mask_view()
        if timing is not None:
            timing["action_mask_seconds"] = (
                time.perf_counter() - action_mask_started
            )
        if not mask[action]:
            self._graveyard_page = page_before
            self._last_choice_request_key = choice_key_before
            self._core._record_runtime_diagnostic(
                "illegal_action",
                detail=str(action),
            )
            raise ValueError(f"Illegal action: {action}")
        acting_player = self.decision_player
        command_started = time.perf_counter() if timing is not None else 0.0
        try:
            command = self._decode_action(action)
        except _PageTurn:
            if timing is not None:
                timing["command_decode_seconds"] = (
                    time.perf_counter() - command_started
                )
                timing["resolution_seconds"] = 0.0
            post_started = (
                time.perf_counter() if timing is not None else 0.0
            )
            self._agent_steps += 1
            self._update_truncation()
            self._invalidate_caches(
                advance_transition=True,
                reason="graveyard page transition",
            )
            action_mask_started = (
                time.perf_counter() if timing is not None else 0.0
            )
            next_mask = self.action_mask_view()
            if timing is not None:
                timing["action_mask_seconds"] += (
                    time.perf_counter() - action_mask_started
                )
            observation_started = (
                time.perf_counter() if timing is not None else 0.0
            )
            next_observation = self.observation(action_mask=next_mask)
            if timing is not None:
                timing["observation_seconds"] = (
                    time.perf_counter() - observation_started
                )
            result = StepResult(
                observation=next_observation,
                reward=0.0,
                terminated=False,
                truncated=self.truncated,
                info=self.info(action_mask=next_mask),
            )
            if timing is not None:
                timing["post_step_seconds"] = (
                    time.perf_counter() - post_started
                )
                timing["step_total_seconds"] = (
                    time.perf_counter() - step_started
                )
            return result
        except ValueError:
            self._graveyard_page = page_before
            self._last_choice_request_key = choice_key_before
            self._core._record_runtime_diagnostic(
                "illegal_action",
                detail=str(action),
            )
            raise
        if timing is not None:
            timing["command_decode_seconds"] = (
                time.perf_counter() - command_started
            )
        resolution_started = (
            time.perf_counter() if timing is not None else 0.0
        )
        result = self._core.apply(command)
        if timing is not None:
            timing["resolution_seconds"] = (
                time.perf_counter() - resolution_started
            )
        post_started = time.perf_counter() if timing is not None else 0.0
        self._agent_steps += 1
        self._update_truncation()
        reward = 0.0 if result.winner is None else (
            1.0 if result.winner == acting_player else -1.0
        )
        self._sync_choice_page(invalidate=False)
        self._invalidate_caches(advance_transition=True, reason="legal step")
        action_mask_started = (
            time.perf_counter() if timing is not None else 0.0
        )
        next_mask = self.action_mask_view()
        if timing is not None:
            timing["action_mask_seconds"] += (
                time.perf_counter() - action_mask_started
            )
        observation_started = (
            time.perf_counter() if timing is not None else 0.0
        )
        next_observation = self.observation(action_mask=next_mask)
        if timing is not None:
            timing["observation_seconds"] = (
                time.perf_counter() - observation_started
            )
        step_result = StepResult(
            observation=next_observation,
            reward=reward,
            terminated=self._core.terminated,
            truncated=self.truncated,
            info=self.info(action_mask=next_mask),
        )
        if timing is not None:
            timing["post_step_seconds"] = (
                time.perf_counter() - post_started
            )
            timing["step_total_seconds"] = (
                time.perf_counter() - step_started
            )
        return step_result

    def _update_truncation(self) -> None:
        if self._core.terminated:
            self._truncated = False
            return
        turn_limit = (
            self.max_game_turns is not None and self.turn > self.max_game_turns
        )
        step_limit = (
            self.max_agent_steps is not None
            and self._agent_steps >= self.max_agent_steps
        )
        self._truncated = turn_limit or step_limit

    def info(
        self,
        *,
        debug: bool | None = None,
        action_mask: Sequence[bool] | None = None,
    ) -> dict[str, object]:
        self._sync_choice_page()
        total_pages = self._graveyard_total_pages()
        include_debug = self.debug_info if debug is None else debug
        info: dict[str, object] = {
            "current_player": self.current_player,
            "decision_player": self.decision_player,
            "turn": self.turn,
            "winner": self.winner,
            "first_player": self._core.state.first_player,
            "phase": self._core.state.phase.value,
            "mulligan_completed": tuple(
                self._core.state.mulligan_completed
            ),
            "player_classes": self._core.player_classes,
            "action_mask": list(
                self.action_mask_view() if action_mask is None else action_mask
            ),
            "super_evolution_points": (
                self._core.players[0].super_evolution_points,
                self._core.players[1].super_evolution_points,
            ),
            "extra_pp": tuple(
                {
                    "available": player.extra_pp_available,
                    "uses": player.extra_pp_uses,
                    "active": player.extra_pp_active_turn == self.turn,
                    "pending": bool(
                        getattr(player, "extra_pp_pending", False)
                    ),
                }
                for player in self._core.players
            ),
            "placeholder_ability_count": len(self.placeholder_ability_events),
            "graveyard_page": self._graveyard_page,
            "graveyard_total_pages": total_pages,
            "terminated": self.terminated,
            "truncated": self.truncated,
            "agent_steps": self.agent_steps,
        }
        if include_debug:
            info.update({
                "log": tuple(self.logs),
                "events": tuple(self._core.event_history),
                "placeholder_ability_events": tuple(self.placeholder_ability_events),
            })
        return info
