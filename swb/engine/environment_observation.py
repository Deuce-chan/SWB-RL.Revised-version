"""Observation versions, public perspectives, and V1 features."""
from __future__ import annotations

from collections.abc import Iterator, Mapping, Sequence
from dataclasses import dataclass
from types import MappingProxyType
from typing import TYPE_CHECKING, Literal, TypeAlias, overload

from swb.db.repository import CardDefinition
from swb.engine.abilities import AbilityKeyword
from swb.engine.conditions import OVERFLOW_MAX_MANA_THRESHOLD
from swb.engine.state import Amulet, BoardCard, HandCard

if TYPE_CHECKING:
    import numpy as np
    from gymnasium import spaces


Observation: TypeAlias = list[float] | dict[str, object] | dict[str, "np.ndarray"]
ObservationView: TypeAlias = tuple[float, ...] | Mapping[str, object]


@dataclass(frozen=True, slots=True, eq=False)
class _ArrayView(Mapping[str, "np.ndarray"]):
    """Own immutable buffers. Each lookup returns an independent array header.

    Merely disabling writes on an owning NumPy array lets callers re-enable
    writes, or change its shape. Never expose a cached array or mutable base.
    """

    _fields: Mapping[str, tuple[np.dtype, tuple[int, ...], bytes]]

    def __init__(self, arrays: Mapping[str, np.ndarray]) -> None:
        fields = {
            name: (array.dtype, array.shape, array.tobytes())
            for name, array in arrays.items()
        }
        object.__setattr__(self, "_fields", MappingProxyType(fields))

    def __getitem__(self, key: str) -> np.ndarray:
        import numpy as np

        dtype, shape, data = self._fields[key]
        return np.ndarray(shape, dtype=dtype, buffer=data)

    def __iter__(self) -> Iterator[str]:
        return iter(self._fields)

    def __len__(self) -> int:
        return len(self._fields)

    def __reduce__(self):
        return type(self), (dict(self),)


def _freeze_v2(value: object) -> object:
    if isinstance(value, dict):
        return MappingProxyType({key: _freeze_v2(item) for key, item in value.items()})
    if isinstance(value, (tuple, list)):
        return tuple(_freeze_v2(item) for item in value)
    return value


def _copy_arrays(arrays: Mapping[str, np.ndarray]) -> dict[str, np.ndarray]:
    return {name: array.copy(order="K") for name, array in arrays.items()}


class ObservationMixin:
    def observation_view(self, *, perspective: int | None = None) -> ObservationView:
        """Read-only snapshot of one seat. Use observation() for writable copies.

        V3 and later reuse immutable buffers during the same transition.
        V1 and V2 rebuild for compatibility with retained mutable references.
        V2 respects open_decklists and hides the other seat's legal actions.
        """
        seat = self._observation_seat(perspective)
        if self.observation_version == "v1":
            return tuple(self._observation_v1(perspective=seat))
        if self.observation_version == "v2":
            from swb.engine.observation_v2 import encode_observation_v2

            mask = (
                self.action_mask_view()
                if seat == self.decision_player
                else (False,) * self.ACTION_SIZE
            )
            raw = encode_observation_v2(
                self,
                perspective=seat,
                action_mask=mask,
                open_decklists=self.open_decklists,
            )
            return MappingProxyType({name: _freeze_v2(value) for name, value in raw.items()})
        return self._array_observation(seat, None, readonly=True)

    def observation(
        self,
        *,
        perspective: int | None = None,
        action_mask: Sequence[bool] | None = None,
    ) -> Observation:
        seat = self._observation_seat(perspective)
        result: Observation
        if self.observation_version == "v2":
            from swb.engine.observation_v2 import encode_observation_v2

            result = encode_observation_v2(self, perspective=seat, action_mask=action_mask)
        elif self.observation_version == "v1":
            result = self._observation_v1(perspective=seat)
        else:
            return self._array_observation(seat, action_mask, readonly=False)
        self._cache_stats["observation_misses"] += 1
        self._record_debug_cache_fingerprint()
        return result

    def _observation_seat(self, perspective: int | None) -> int:
        if perspective is not None and perspective not in (0, 1):
            raise ValueError("perspective must be 0 or 1")
        self._sync_choice_page()
        return self.decision_player if perspective is None else perspective

    @overload
    def _array_observation(
        self, seat: int, action_mask: Sequence[bool] | None, *, readonly: Literal[True],
    ) -> _ArrayView: ...

    @overload
    def _array_observation(
        self, seat: int, action_mask: Sequence[bool] | None, *, readonly: Literal[False],
    ) -> dict[str, np.ndarray]: ...

    def _array_observation(
        self,
        seat: int,
        action_mask: Sequence[bool] | None,
        *,
        readonly: bool,
    ) -> dict[str, np.ndarray] | _ArrayView:
        # A reset/step already computed the acting seat's canonical mask.
        # Never reuse a caller override for implicit or non-acting observations.
        mask_key = None
        if action_mask is not None and not (
            action_mask is self._action_mask_cache and seat == self.decision_player
        ):
            mask_key = tuple(bool(x) for x in action_mask)
        key = (
            self._transition_version,
            self._core.state_version,
            self.observation_version,
            seat,
            mask_key,
            self.open_decklists,
        )
        cached = self._observation_cache.get(key)
        if cached is not None:
            self._assert_cache_coherent()
            self._cache_stats["observation_hits"] += 1
            if not readonly:
                return _copy_arrays(cached)
            if not isinstance(cached, _ArrayView):
                cached = _ArrayView(cached)
                self._observation_cache[key] = cached
            return cached

        if self.observation_version == "v3":
            from swb.engine.observation_v3 import encode_observation_v3 as encode
        elif self.observation_version == "v4":
            from swb.engine.observation_v4 import encode_observation_v4 as encode
        else:
            from swb.engine.observation_v4_1 import encode_observation_v4_1 as encode
        arrays = encode(
            self,
            perspective=seat,
            action_mask=action_mask,
            open_decklists=self.open_decklists,
        )
        self._cache_stats["observation_misses"] += 1
        self._record_debug_cache_fingerprint()
        if readonly:
            view = _ArrayView(arrays)
            self._observation_cache[key] = view
            return view
        self._observation_cache[key] = _copy_arrays(arrays)
        return arrays

    def observation_v2_spec(self) -> dict[str, object]:
        if self.observation_version != "v2":
            raise ValueError("observation_v2_spec requires observation_version='v2'")
        from swb.engine.observation_v2 import observation_v2_spec

        return observation_v2_spec(self)

    def recurrent_observation(self) -> dict[str, object]:
        """Return v2 public history for a caller-owned recurrent/belief state."""
        if self.observation_version != "v2":
            raise ValueError("recurrent_observation requires observation_version='v2'")
        from swb.engine.observation_v2 import encode_observation_v2

        return encode_observation_v2(self)

    def observation_v3_space(self) -> spaces.Dict:
        if self.observation_version != "v3":
            raise ValueError("observation_v3_space requires observation_version='v3'")
        from swb.engine.observation_v3 import observation_v3_space

        return observation_v3_space(self)

    def observation_v4_space(self) -> spaces.Dict:
        if self.observation_version != "v4":
            raise ValueError("observation_v4_space requires observation_version='v4'")
        from swb.engine.observation_v4 import observation_v4_space

        return observation_v4_space(self)

    def observation_v4_1_space(self) -> spaces.Dict:
        if self.observation_version != "v4.1":
            raise ValueError(
                "observation_v4_1_space requires "
                "observation_version='v4.1'"
            )
        from swb.engine.observation_v4_1 import observation_v4_1_space

        return observation_v4_1_space(self)

    def _observation_v1(self, perspective: int | None = None) -> list[float]:
        self._sync_choice_page()
        perspective = self.decision_player if perspective is None else perspective
        me = self._core.players[perspective]
        opponent = self._core.players[1 - perspective]
        values = [
            me.health / 20, opponent.health / 20,
            me.mana / self.MAX_MANA, me.max_mana / self.MAX_MANA,
            len(me.deck) / max(1, len(self.deck_lists[perspective])),
            len(opponent.deck) / max(1, len(self.deck_lists[1 - perspective])),
            len(me.hand) / self.MAX_HAND, len(opponent.hand) / self.MAX_HAND,
            self.turn / self.MAX_TURNS,
            me.evolution_points / self.STARTING_EVOLUTION_POINTS,
            opponent.evolution_points / self.STARTING_EVOLUTION_POINTS,
            me.turns_started / self.MAX_TURNS,
            opponent.turns_started / self.MAX_TURNS,
            float(me.evolved_this_turn),
            float(opponent.evolved_this_turn),
            float(self._core.state.pending_choice is not None),
            me.shadows / 20, opponent.shadows / 20,
            me.cooperation / 10, opponent.cooperation / 10,
            me.cards_played_this_turn / 10,
            opponent.cards_played_this_turn / 10,
            me.follower_attacks_this_turn / 10,
            opponent.follower_attacks_this_turn / 10,
        ]
        total_pages = self._graveyard_total_pages()
        values.extend([
            (
                self._graveyard_page / max(1, total_pages - 1)
                if total_pages > 0
                else 0.0
            ),
            float(total_pages),
        ])
        me_countdowns = [
            emblem.countdown
            for emblem in me.emblems
            if emblem.countdown is not None
        ]
        opponent_countdowns = [
            emblem.countdown
            for emblem in opponent.emblems
            if emblem.countdown is not None
        ]
        values.extend([
            len(me.emblems) / 10,
            len(opponent.emblems) / 10,
            float(bool(me_countdowns)),
            float(bool(opponent_countdowns)),
            min(me_countdowns, default=0) / 10,
            min(opponent_countdowns, default=0) / 10,
        ])
        values.extend(float(me.class_id == cid) for cid in range(1, self.CLASS_COUNT + 1))
        values.extend(float(opponent.class_id == cid) for cid in range(1, self.CLASS_COUNT + 1))
        values.extend([
            me.super_evolution_points / self.STARTING_SUPER_EVOLUTION_POINTS,
            opponent.super_evolution_points / self.STARTING_SUPER_EVOLUTION_POINTS,
            float(me.super_evolved_this_turn),
            float(opponent.super_evolved_this_turn),
        ])
        values.extend([
            float(me.max_mana >= OVERFLOW_MAX_MANA_THRESHOLD),
            float(opponent.max_mana >= OVERFLOW_MAX_MANA_THRESHOLD),
        ])
        for index in range(self.MAX_HAND):
            card = me.hand[index] if index < len(me.hand) else None
            values.extend(self._card_features(card, perspective=perspective))
        for board in (me.board, opponent.board):
            for index in range(self.MAX_BOARD):
                unit = board[index] if index < len(board) else None
                values.extend(self._board_features(unit))
        values.extend([
            me.followers_evolved_this_match / 10,
            opponent.followers_evolved_this_match / 10,
        ])
        pending = self._core.state.pending_choice
        pending_target_count = 0 if pending is None else pending.target_count
        pending_selected_count = (
            0 if pending is None else len(pending.selected_options)
        )
        values.extend([
            min(pending_target_count, self.MAX_CHOICE_OPTIONS)
            / self.MAX_CHOICE_OPTIONS,
            (
                pending_selected_count / pending_target_count
                if pending_target_count > 0
                else 0.0
            ),
        ])
        values.extend([
            me.earth_sigils / 20,
            opponent.earth_sigils / 20,
        ])
        values.extend([
            len(me.faiths) / 5,
            len(opponent.faiths) / 5,
            sum(faith.value for faith in me.faiths) / 50,
            sum(faith.value for faith in opponent.faiths) / 50,
        ])
        values.extend([
            min(self._artifact_entry_kind_count(perspective), 40) / 40,
            min(self._artifact_entry_kind_count(1 - perspective), 40) / 40,
        ])
        values.extend([
            float(perspective == self._core.state.first_player),
            float(self._core.state.phase.value == "mulligan"),
            float(self._core.state.mulligan_completed[perspective]),
            float(self._core.state.mulligan_completed[1 - perspective]),
            float(me.extra_pp_available),
            float(opponent.extra_pp_available),
            me.extra_pp_uses / 2,
            opponent.extra_pp_uses / 2,
            float(me.extra_pp_active_turn == self.turn),
            float(opponent.extra_pp_active_turn == self.turn),
        ])
        return values

    def _artifact_entry_kind_count(self, player_index: int) -> int:
        return len({
            record.definition.name
            for record in self._core.state.follower_entries
            if record.owner == player_index
            and record.definition.card_type == "随从"
            and record.definition.tribe_name == "创造物"
        })

    def _card_features(
        self,
        card: CardDefinition | HandCard | None,
        *,
        perspective: int | None = None,
    ) -> list[float]:
        if card is None:
            return [0.0] * 10
        fused_count = len(card.fused_material_ids) if isinstance(card, HandCard) else 0
        fusion_used = (
            isinstance(card, HandCard) and card.fusion_used_turn == self.turn
        )
        union_burst_gauge = 0
        if (
            isinstance(card, HandCard)
            and self._core.rulebook.union_bursts_for(card.card_id)
        ):
            player_index = self.decision_player if perspective is None else perspective
            union_burst_gauge = card.union_burst_gauge(
                self._core.players[player_index].turns_started
            )
        return [
            1.0, card.cost / self.MAX_MANA,
            (card.attack or 0) / 20, (card.life or 0) / 20,
            float(card.card_type == "随从"),
            float(card.card_type == "护符"),
            float(card.card_type == "法术"),
            min(union_burst_gauge, 15) / 15,
            fused_count / self.MAX_HAND,
            float(fusion_used),
        ]

    def _board_features(self, entity: BoardCard | None) -> list[float]:
        if entity is None:
            return [0.0] * 14
        if isinstance(entity, Amulet):
            return [1.0, 0.0, (entity.countdown or 0) / 10, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, float(entity.activated_turn == self.turn), len(entity.fused_material_ids) / self.MAX_HAND, 0.0, float(AbilityKeyword.AURA in entity.definition.abilities)]
        unit = entity
        return [
            1.0, unit.attack / 20, unit.health / 20,
            float(unit.can_attack), float(unit.has_guard),
            float(unit.has_keyword("疾驰")),
            float(unit.evolved), float(unit.rush_only), float(unit.super_evolved),
            float(unit.barrier_charges > 0), float(unit.ambush_active),
            len(unit.fused_material_ids) / self.MAX_HAND,
            float(unit.has_intimidate),
            float(unit.has_aura),
        ]
