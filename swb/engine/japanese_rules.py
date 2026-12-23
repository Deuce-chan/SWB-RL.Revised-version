"""Compile wording corrections for the shared historical JSON format.

Match the original operation shapes before validation. A custom rule or
a corrected source entry must not be overwritten just because its ID matches.
"""


def normalize_printed_operations(entries: list, listeners: list) -> None:
    """Normalize a freshly decoded rule file, before binding and validation."""
    play = None
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        key = (entry.get("card_id"), entry.get("trigger"))
        ops = entry.get("operations")
        if key in ((10912120, "fanfare"), (10912120, "evolve")) and ops == [
            {"kind": "copy_to_hand", "target": "random_enemy_hand", "amount": 1}
        ]:
            # スパリゾートモンキー copies one card with no cost adjustment.
            ops[0]["amount"] = 0
        elif key == (10703210, "activate") and ops == [
            {"kind": "select_targets", "target": "own_hand", "target_key": "babelon_discard"},
            {"kind": "discard", "target": "previous_target", "target_key": "babelon_discard"},
            {"kind": "increase_countdown", "target": "self", "amount": 1},
        ]:
            # バベロンシティ discards the selected hand card before extending.
            entry["operations"] = [{"kind": "discard", "target": "own_hand"}, ops[2]]
        elif key == (10032110, "super_evolve") and ops == [
            {"kind": "evolve_unit", "target": "own_unit",
             "target_tribe_name_filter": "巨像", "target_key": "remi_rami_golem"},
            {"kind": "buff_unit", "target": "previous_target",
             "target_key": "remi_rami_golem", "amount": 3, "secondary_amount": 3},
        ]:
            # レミラミ can select an already evolved Golem for the buff.
            entry["operations"] = [
                dict(ops[0], kind="select_targets"),
                {"kind": "evolve_unit", "target": "previous_target",
                 "target_key": "remi_rami_golem"},
                ops[1],
            ]
        elif key == (11073310, "play"):
            play = ops

    for listener in listeners:
        if not isinstance(listener, dict) or listener.get("zone") != "hand":
            continue
        card_id = listener.get("card_id")
        event = listener.get("event")
        ops = listener.get("operations")
        if card_id in (10731310, 10733310) and event == "earth_rite_activated" and ops == [
            {"kind": "change_cost", "target": "self", "mode": "add",
             "amount": -1, "duration": "until_end_of_turn"}
        ]:
            # Neither Earth Rite reduction has a turn limit in the printed text.
            ops[0]["duration"] = "permanent"
        elif card_id == 11073310 and event == "card_fused" and ops == [
            {"kind": "summon", "target": "own_leader", "card_id": 90001210},
            {"kind": "heal_leader", "target": "own_leader", "amount": 2},
        ]:
            # 最凶の収容 places the heal below the Fusion separator.
            if not isinstance(play, list) or ops[1] in play:
                raise ValueError("11073310: ambiguous placement of play heal")
            play.insert(0, ops.pop())
