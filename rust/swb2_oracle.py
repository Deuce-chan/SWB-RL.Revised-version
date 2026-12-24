"""Independent Python oracle for the training worker's little-endian SWB2 row."""
from __future__ import annotations

from hashlib import sha256
from struct import Struct, unpack_from
from typing import TYPE_CHECKING

from swb.engine.commands import BeginFusion, ChoiceKind

if TYPE_CHECKING:
    from swb.engine.environment import ShadowverseEnv

ROW = Struct("<4B112B403f")


def identity(env: ShadowverseEnv, vocab: dict[int, int]) -> list[float]:
    state = env.core.state
    seat = env.decision_player
    own, enemy = state.players[seat], state.players[1 - seat]
    row = [0.0] * 99
    for start, zone in ((0, own.hand), (9, own.board), (14, enemy.board)):
        for pos, obj in enumerate(zone):
            row[start + pos] = vocab[obj.definition.card_id]
    req = state.pending_choice
    if req is None:
        return row
    if req.continuation_id == "match_mulligan":
        row[35:] = [float(bool(subset & bit)) for subset in range(16) for bit in (1, 2, 4, 8)]
        return row

    page = env._graveyard_page if req.choice_kind == ChoiceKind.GRAVEYARD else 0
    fusion = req.choice_kind == ChoiceKind.FUSION
    dest = 0
    if fusion:
        target = int(req.continuation_id.split(":")[1])
        dest = next(i for i, c in enumerate(own.hand, 1) if c.entity_id == target)
    visible = {c.entity_id: (side, i, c)
               for side, zone in ((1, own.board), (-1, enemy.board))
               for i, c in enumerate(zone, 1)}
    for j, opt in enumerate(req.options[16 * page:16 * page + 16]):
        eid = opt.entity_id
        token = 0
        if req.choice_kind == ChoiceKind.MODE:
            frame = state.effect_stack[-1]
            original = frame._decision_meta["choose_one_options"]
            rank = next(i for i, o in enumerate(original, 1) if f"choose_one:{o.option_id}" == opt.option_id)
            a, b = unpack_from("<HH", sha256(opt.option_id.encode()).digest())
            # Activation can destroy its own amulet before the mode prompt.
            # The frame still knows the source, but a departed entity has no
            # visible slot. A spell resolving before discard is still public.
            if frame.source_entity_id in visible:
                token = vocab[visible[frame.source_entity_id][2].definition.card_id]
            elif any(parent.move_source_to_graveyard and parent.controller == seat
                     and parent.source_card_id == frame.source_card_id
                     and parent.source_entity_id == frame.source_entity_id
                     for parent in state.effect_stack):
                # A conditional sub-frame may defer the discard to its parent.
                token = vocab[frame.source_card_id]
            features = (.5, rank / 16, a / 65535, b / 65535)
        elif req.choice_kind == ChoiceKind.GRAVEYARD:
            pages = (len(req.options) + 15) // 16
            card = next(c for c in own.graveyard if c.entity_id == eid)
            token = vocab[card.definition.card_id]
            features = (.625, (j + 1) / 16, page / pages, pages / 16)
        elif opt.leader_player_index is not None:
            leader = state.players[opt.leader_player_index]
            features = (.25 if leader is own else -.25, 0, leader.health / 20, leader.max_health / 20)
        elif eid in visible:
            side, pos, unit = visible[eid]
            token = vocab[unit.definition.card_id]
            features = (side / 8, pos / 5, getattr(unit, "attack", 0) / 10, getattr(unit, "health", 0) / 10)
        elif fusion and opt.option_id in ("fusion:confirm", "fusion:cancel"):
            token = row[dest - 1]
            features = (.875 if opt.option_id == "fusion:confirm" else 1., dest / 9, 0, 0)
        else:
            for pos, card in enumerate(own.hand, 1):
                if card.entity_id == eid:
                    token = vocab[card.definition.card_id]
                    features = (.75 if fusion else .375, pos / 9, card.cost / 10, dest / 9)
                    break
            else:
                features = (0., 0., 0., 0.)
        row[19 + j] = token
        row[35 + 4*j:39 + 4*j] = features
    return row


def check_row(env: ShadowverseEnv, vocab: dict[int, int], obs: list[float],
              actual: bytes, frame: int) -> None:
    state = env.core.state
    if state.winner is not None:
        expected = bytes((0, state.winner + 1)) + bytes(ROW.size - 2)
    else:
        mask = list(env.action_mask())
        hand = state.players[env.decision_player].hand
        for cmd in env.core.legal_commands():
            if isinstance(cmd, BeginFusion):
                pos = next(i for i, c in enumerate(hand) if c.entity_id == cmd.fusion_entity_id)
                mask[env._encode_command(cmd)] = False
                mask[80 + 3 * pos] = True
        expected = ROW.pack(env.decision_player, 0, 0, 0, *mask, *obs, *identity(env, vocab))
    if actual != expected:
        index = next(i for i, (a, b) in enumerate(zip(expected, actual)) if a != b)
        field = f"header/mask byte {index}" if index < 116 else f"observation {(index-116)//4}"
        raise AssertionError((frame, field, ROW.unpack(expected)[min(index,116)+(max(0,index-116)//4)],
                              ROW.unpack(actual)[min(index,116)+(max(0,index-116)//4)], str(state.pending_choice)[:200]))
