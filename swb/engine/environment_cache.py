"""Derived data and transition boundaries for ShadowverseEnv."""
from __future__ import annotations

from collections import Counter
from collections.abc import Iterable
from typing import TYPE_CHECKING

from swb.db.repository import CardDefinition
from swb.engine.commands import GameCommand

if TYPE_CHECKING:
    import numpy as np
    from swb.engine.environment_observation import _ArrayView


class EnvironmentCacheMixin:
    def _initialize_caches(self) -> None:
        self._transition_version = 0
        self._legal_commands_cache: tuple[GameCommand, ...] | None = None
        self._action_mask_cache: tuple[bool, ...] | None = None
        self._observation_cache: dict[
            tuple[int, int, str, int, tuple[bool, ...] | None, bool],
            dict[str, np.ndarray] | _ArrayView,
        ] = {}
        self._zone_histogram_cache: dict[tuple[object, ...], tuple[int, ...]] = {}
        self._debug_cache_fingerprint: dict[str, object] | None = None
        self._cache_stats: Counter[str] = Counter()
        self._initial_deck_histograms = tuple(
            self._build_card_histogram(deck) for deck in self._core.deck_lists
        )

    @property
    def state_version(self) -> int:
        return self._core.state_version

    @property
    def transition_version(self) -> int:
        return self._transition_version

    @property
    def cache_stats(self) -> dict[str, int]:
        return dict(self._cache_stats)

    def invalidate_cache(self, *, reason: str = "external state mutation") -> None:
        """Invalidate all derived RL state after direct/debug mutation."""
        self._invalidate_caches(advance_transition=True, reason=reason)

    def _invalidate_caches(
        self,
        *,
        advance_transition: bool,
        reason: str,
    ) -> None:
        if advance_transition:
            self._transition_version += 1
        self._legal_commands_cache = None
        self._action_mask_cache = None
        self._observation_cache.clear()
        self._zone_histogram_cache.clear()
        self._debug_cache_fingerprint = None
        self._cache_stats["invalidations"] += 1
        self._cache_stats[f"invalidation:{reason}"] += 1

    def _record_debug_cache_fingerprint(self) -> None:
        if self.debug_cache_validation:
            self._debug_cache_fingerprint = self._core.deterministic_fingerprint()

    def _assert_cache_coherent(self) -> None:
        if not self.debug_cache_validation or self._debug_cache_fingerprint is None:
            return
        if self._debug_cache_fingerprint != self._core.deterministic_fingerprint():
            self._invalidate_caches(
                advance_transition=True,
                reason="debug mutation detected",
            )
            raise RuntimeError(
                "Engine state changed outside an official transition; "
                "call env.invalidate_cache() after direct debug/test mutation"
            )

    def _build_card_histogram(self, definitions: Iterable[CardDefinition]) -> tuple[int, ...]:
        counts = Counter(
            self._v2_card_index.get(definition.card_id, 0)
            for definition in definitions
        )
        counts.pop(0, None)
        return tuple(
            counts.get(index, 0)
            for index in range(1, len(self.card_vocabulary) + 1)
        )

    def cached_card_histogram(
        self,
        zone_key: tuple[object, ...],
        definitions: Iterable[CardDefinition],
    ) -> tuple[int, ...]:
        """Return one zone histogram per environment transition."""
        key = (self._transition_version, self._core.state_version, *zone_key)
        cached = self._zone_histogram_cache.get(key)
        if cached is not None:
            self._assert_cache_coherent()
            self._cache_stats["histogram_hits"] += 1
            return cached
        result = self._build_card_histogram(definitions)
        self._zone_histogram_cache[key] = result
        self._cache_stats["histogram_misses"] += 1
        self._record_debug_cache_fingerprint()
        return result

    def _cached_legal_commands(self) -> tuple[GameCommand, ...]:
        cached = self._legal_commands_cache
        if cached is not None:
            self._assert_cache_coherent()
            self._cache_stats["legal_command_hits"] += 1
            return cached
        commands = tuple(self._core.legal_commands())
        self._legal_commands_cache = commands
        self._cache_stats["legal_command_misses"] += 1
        self._record_debug_cache_fingerprint()
        return commands
