"""Full matches plus comparisons of every decision against the Python engine."""
import json
import random
import subprocess
import sys
from battles import check, BIN, CardRepository, GameEngine
engine=GameEngine

db="data/cards.sqlite3"
cards={c.card_id:c for c in CardRepository(db).all_cards()}
# Explicit opt-in reference inputs. Keep the unmodified Python replay available.
if "--jp" in sys.argv:
    from dataclasses import replace
    from battles import RULES
    from swb.engine.card_rules import Trigger
    # オルカの呼び声 draws another copy by name; the Python loader loses deck_card_id_filter.
    key=(10241310,Trigger.PLAY)
    summon,draw=RULES._rules[key]
    assert draw.kind.value=="draw_filtered" and draw.deck_filter.card_id is None
    RULES._rules[key]=(summon,replace(draw,deck_filter=replace(draw.deck_filter,card_id=10241310)))
    # 尽小花・イマリ explicitly draws a spell. The Python loader drops the nested filter.
    key=(10574120,Trigger.FANFARE)
    discard,draw=RULES._rules[key]
    assert draw.kind.value=="draw_filtered" and draw.deck_filter.card_type is None
    RULES._rules[key]=(discard,replace(draw,deck_filter=replace(draw.deck_filter,card_type="法术")))
    card=cards[10434110]
    cards[10434110]=replace(card,keywords=card.keywords-{"屏障"},
        ability_keywords=frozenset(k for k in card.ability_keywords if k.value!="屏障"))
    # イステンデッドVSマルチルゲート mentions Last Words in its crest,
    # but has no printed Last Words of its own. Granted abilities remain valid.
    # 光の理・ル・オー references Storm on the attacker, not itself.
    card=cards[10474110]
    cards[10474110]=replace(card,keywords=card.keywords-{"疾驰"},
        ability_keywords=frozenset(k for k in card.ability_keywords if k.value!="疾驰"))
    card=cards[10954110]
    cards[10954110]=replace(card,keywords=card.keywords-{"谢幕曲"},
        ability_keywords=frozenset(k for k in card.ability_keywords if k.value!="谢幕曲"))
    card=cards[10851110]
    cards[10851110]=replace(card,keywords=card.keywords-{"守护"},
        ability_keywords=frozenset(k for k in card.ability_keywords if k.value!="守护"))
    for trigger in (Trigger.FANFARE,Trigger.EVOLVE):
        key=(10912120,trigger)
        op,=RULES._rules[key]
        assert op.kind.value=="copy_to_hand" and op.amount==1 and op.mode.value=="add"
        RULES._rules[key]=(replace(op,amount=0),)
    # Neither Japanese card specifies an expiry for its Earth Rite cost reduction.
    for cid in (10731310,10733310):
        listener,=RULES.listeners_for(cid)
        op,=listener.operations
        assert listener.event.value=="earth_rite_activated" and op.kind.value=="change_cost"
        assert op.amount==-1 and op.duration.value=="until_end_of_turn"
        RULES._listener_defs[cid]=(replace(listener,operations=(replace(op,duration=type(op.duration).PERMANENT),)),)
    # バベロンシティ explicitly discards the chosen hand card before raising countdown.
    key=(10703210,Trigger.ACTIVATE)
    select,discard,extend=RULES._rules[key]
    assert select.target.value=="own_hand" and select.target_key==discard.target_key
    assert discard.kind.value=="discard" and extend.kind.value=="increase_countdown"
    RULES._rules[key]=(replace(discard,target=select.target,target_key=None),extend)
    key=(10032110,Trigger.SUPER_EVOLVE)
    evolve,buff=RULES._rules[key]
    assert evolve.kind.value=="evolve_unit" and evolve.target_key==buff.target_key
    select=replace(evolve,kind=type(evolve.kind).SELECT_TARGETS)
    follow=replace(evolve,target=type(evolve.target).PREVIOUS_TARGET)
    RULES._rules[key]=(select,follow,buff)

    # 最凶の収容 heals on play, below the printed separator.
    listener,=RULES.listeners_for(11073310)
    summon,heal=listener.operations
    assert heal.kind.value=="heal_leader" and heal.amount==2
    RULES._listener_defs[11073310]=(replace(listener,operations=(summon,)),)
    key=(11073310,Trigger.PLAY)
    RULES._rules[key]=(heal,*RULES._rules[key])
    # Crystallized followers count as amulets for both selection and board counts.
    from swb.engine import conditions
    from swb.engine.state import Amulet
    from copy import copy
    original_board_count=conditions._matching_board_count
    def board_type_count(board,cond):
        adjusted=[]
        for unit in board:
            if isinstance(unit,Amulet) and unit.definition.card_type!="护符":
                unit=copy(unit)
                unit.definition=replace(unit.definition,card_type="护符")
            adjusted.append(unit)
        return original_board_count(adjusted,cond)
    conditions._matching_board_count=board_type_count
    class JapaneseEngine(GameEngine):
        def _execute_change_deck_cost(self, effect, frame):
            if frame.source_card_id != 10334120:
                return super()._execute_change_deck_cost(effect, frame)
            # Raio stops at zero before later increases from 絶尽の偽証.
            deck = self.players[frame.controller].deck
            before = [c.cost for c in deck]
            super()._execute_change_deck_cost(effect, frame)
            for card, cost in zip(deck, before, strict=True):
                if cost < effect.amount and getattr(card, "definition", card).card_type == "随从":
                    card.cost_modifiers[-1] = replace(card.cost_modifiers[-1], amount=cost)

        def __init__(self, *args, **kwargs):
            # Generated cards must use the same printed definitions as initial decks.
            resolver=kwargs["card_resolver"]
            kwargs["card_resolver"]=lambda cid: cards[cid] if cid in (10434110,10851110,10954110,10474110) else resolver(cid)
            super().__init__(*args, **kwargs)
        # Japanese ruling: keep the modifiers of the exact deck entry removed,
        # before the summoning spell applies any additional board buff.
        def _execute_summon_from_deck(self, effect, frame):
            player = self.players[frame.controller]
            before = tuple(player.deck)
            old = getattr(self, "_direct_deck_entries", ())
            self._direct_deck_entries = before
            try:
                return super()._execute_summon_from_deck(effect, frame)
            finally:
                self._direct_deck_entries = old

        def _summon_follower_to_board(self, player_index, definition, **kwargs):
            unit = super()._summon_follower_to_board(player_index, definition, **kwargs)
            if unit is not None and kwargs.get("summon_cause") == "deck_summon":
                remaining = {id(entry) for entry in self.players[player_index].deck}
                for entry in self._direct_deck_entries:
                    if entry.card_id == definition.card_id and id(entry) not in remaining:
                        for modifier in getattr(entry, "stat_modifiers", ()):
                            unit.add_stat_modifier(modifier)
                        break
            return unit
        def _bound_target_snapshot(self,target_id):
            from swb.engine.state import Amulet
            snapshot=super()._bound_target_snapshot(target_id)
            if isinstance(self._find_board_entity(target_id),Amulet):
                return replace(snapshot,card_type="护符")
            return snapshot
        def _execute_remove_all_emblems(self, frame, target_id):
            # アルビオンバハムート banishes crests without activating Last Words.
            from swb.engine.resolution import _leader_index_from_target_id
            side=_leader_index_from_target_id(target_id)
            for crest in tuple(self.players[side].emblems):
                self._remove_emblem_instance(side,crest,removal_cause="effect")
        def _resume_suspended_action(self):
            super()._resume_suspended_action()
            if self.state.death_queue and not self.state.pending_choice and not self.terminated:
                self._stabilize()
        def _execute_keyword_change(self, effect, frame, target_id, *, add):
            # Removing ward on evolution does not cancel the right to attack followers.
            source=next((u for u in self.players[frame.controller].board
                         if u.entity_id==frame.source_entity_id and u.definition.card_id==10544110),None)
            preserve=not add and source is not None and source.evolved and source.can_attack
            if preserve:
                rush=source.rush_only
            super()._execute_keyword_change(effect,frame,target_id,add=add)
            if preserve:
                source.can_attack=True
                source.rush_only=rush
    print("10663210, 10761110: use board type for crystals")
    engine=JapaneseEngine
    print("JP reference: 10334120 floor at zero before increases; 10474110 no Storm; 10241310 draw same name; 10954110 has no printed Last Words; use corrected generated definitions; preserve deck buffs on direct summons; 10804110 banish crests without Last Words; 10574120 draw a spell; 10434110 barrier only on other followers; 10544110 preserve attack permission, 10851110 no ward, 10912120 unchanged cost; 10731310 and 10733310 persistent discount; 10703210 discard selected card; 10032110 allow evolved golems; 11073310 heal on play; finish pending destruction before next action",flush=True)
    sys.argv.remove("--jp")
catalog=json.loads(subprocess.check_output([BIN/"swb",db,"rules"]))
pool=catalog["enabled"]
compiled=set(catalog["compiled"])
played=set()
triggers=set()
failed=0
total=0
for flag in tuple(sys.argv[1:]):
    interactions=flag=="--interaction-fixtures"
    if not interactions and not flag.startswith("--historical-set="):
        continue
    # Exercise rotated followers and spells without modifying the live catalog.
    import sqlite3
    from contextlib import closing
    from pathlib import Path
    from tempfile import TemporaryDirectory
    pack=None if interactions else int(flag.split("=")[1])
    if not interactions and pack not in range(10001,10005):
        raise ValueError("expected a historical set from 10001 through 10004")
    sys.argv.remove(flag)
    audit=json.loads(subprocess.check_output([BIN/"swb",db,"inventory"]))
    defined={int(key.split(":")[0]) for key in audit["rule_keys"]}
    with TemporaryDirectory() as folder:
        test_db=str(Path(folder)/"cards.sqlite3")
        with closing(sqlite3.connect(f"file:{db}?mode=ro",uri=True)) as src, closing(sqlite3.connect(test_db)) as dst:
            src.backup(dst)
            dst.execute("UPDATE card_sets SET is_collectible=1 WHERE id BETWEEN 10001 AND 10004")
            dst.commit()
        from dataclasses import replace
        if interactions:
            # Repeated decks for generated cards, activation targets, and evolution timing.
            groups=[
                [10272310, 10772110, 10872110],
                [10172320, 10772110, 10872110],
                [10334120, 10031310, 10001120],
                [10321120],
                [10173130],
                [10451120],
                [10104110],
                [10154110],
                [10243110],
                [10254120],
                [10374110],
                [10134310, 10031310],
                [10142110, 10642310],
                [10404110, 10001120, 10001110],
                [10451120, 10052310, 10451120],
                [10404110, 10403110, 10001120],
                [10104120, 10001120],
                [10634120, 10031310],
                [10834110, 10031310, 10031310, 10031310],
                [10114120, 10011110, 10011120],
                [10272110, 10071120, 10071120],
                [10664120, 10061120, 10001120],
                [10614120, 10011110, 10011120],
                [10572110, 10572110, 10001120],
                [10664120, 10662210, 10662210, 10001120],
                [10614120, 10411120, 10203110, 10411120],
            ]
            cases=((group,seed) for group in groups for seed in range(4))
        else:
            targets=sorted(cid for cid in defined if cid in cards
                           and cards[cid].card_set_id==pack and not cards[cid].is_collectible)
            if not targets:
                raise ValueError("no historical fixtures found")
            cases=(([cid,cid,10001120,10001110],0) for cid in targets)
        for group,seed in cases:
            cid=group[0]
            cl=cards[cid].class_id or 1
            definitions=[replace(cards[k],is_collectible=True)
                         if 10001<=cards[k].card_set_id<=10004 else cards[k] for k in group]
            decks=[(definitions*40)[:40] for _ in range(2)]
            actual=set()
            seen=set()
            try:
                count=check(seed,structured=True,custom=([cl,cl],decks),engine=engine,
                            played=seen,triggers=actual,db=test_db)
            except (AssertionError,subprocess.CalledProcessError) as exc:
                print(group,seed,type(exc).__name__,str(exc)[:240],flush=True)
                failed+=1
                continue
            total+=count
            triggers.update(actual)
            played.update(seen)
            if interactions:
                print("interaction",",".join(map(str,group)),seed,count,*sorted(actual),flush=True)
            else:
                print("historical",cid,count,*sorted(actual),flush=True)
if "--super-fixture" in sys.argv:
    sys.argv.remove("--super-fixture")
    # Deliberately repeated test deck, never used by training or official deck validation.
    fixture=[[cards[10821110]]*40 for _ in range(2)]
    count=check(0,engine=engine,structured=True,custom=([2,2],fixture),played=played,triggers=triggers)
    assert "10821110:super_evolve" in triggers
    print(f"extra fixture seed=0 card=10821110 super_evolve frames={count}")
    total+=count
if "--effect-fixtures" in sys.argv:
    sys.argv.remove("--effect-fixtures")
    # Deterministic repeated decks exercise infrequent effects, independent of rotation.
    for cl, ids, target in [
        (5,[10554110],"10554110:self_super_evolved"),
        (7,[10674110],"10674110:super_evolve"),
        (2,[10722120],"10722120:evolve"),
        (7,[10871120],"10871120:super_evolve"),
        (4,[11044120],"11044120:super_evolve"),
        (3,[10534120],"10534120:evolve"),
        (6,[10964120,10863210],"10964120:evolve"),
        (6,[11064120,10061110],"11064120:evolve"),
        (6,[10062110],"10062110:super_evolve"),
        (3,[10534110],"10534110:super_evolve"),
        (7,[10572110],"10572110:super_evolve"),
        (4,[10744120],"10744120:super_evolve"),
        (5,[10753110],"10753110:super_evolve"),
        (2,[10824120],"10824120:super_evolve"),
        (7,[10574120,10071310],"10574120:super_evolve"),
        (3,[10631120],"10631120:super_evolve"),
        (3,[10834120],"10834120:evolve"),
        (7,[11072110],"11072110:evolve"),
        (3,[10833110],"10833110:super_evolve"),
        (3,[10931120],"10931120:evolve"),
        (6,[11064110],"11064110:super_evolve"),
        (2,[10521120],"10521120:evolve"),
        (3,[10533110],"10533110:super_evolve"),
        (7,[10774120],"10774120:super_evolve"),
        (5,[10854110],"10854110:evolve"),
        (2,[10923110],"10923110:super_evolve"),
        (1,[11014120],"11014120:super_evolve"),
        (2,[11022120],"11022120:super_evolve"),
        (2,[11023110],"11023110:evolve"),
        (2,[11024120],"11024120:super_evolve"),
        (5,[11053110],"11053110:super_evolve"),
        (4,[10543110],"10543110:super_evolve"),
        (1,[10714120],"10714120:super_evolve"),
        (3,[10731120],"10731120:evolve"),
        (3,[10932110],"10932110:evolve"),
        (6,[11063110],"11063110:super_evolve"),
        (2,[10022120],"10022120:super_evolve"),
        (6,[10563110],"10563110:super_evolve"),
        (6,[10664110],"10664110:super_evolve"),
        (2,[10524120],"10524120:super_evolve"),
        (5,[10751120],"10751120:evolve"),
        (4,[10042110],"10042110:super_evolve"),
        (3,[10734120],"10734120:super_evolve"),
        (2,[10624110],"10624110:super_evolve"),
        (3,[10732110],"10732110:super_evolve"),
        (7,[10974120],"10974120:super_evolve"),
        (3,[10631110,10632310],"10632310:play"),
        (3,[10032110,10731310],"10032110:super_evolve"),
        (4,[10541110],"10541110:super_evolve"),
        (5,[10554120,10001130,10001130],"10554120:super_evolve"),
        (4,[10644120,10641110],"10644120:discarded"),
        (1,[10914110],"10914110:super_evolve"),
        (6,[10963110],"10963110:super_evolve"),
        (5,[10554120],"10554120:fanfare"),
        (3,[10932120],"10932120:fanfare"),
        (5,[10553310],"10553310:play"),
        (4,[11043110],"11043110:evolve"),
        (7,[10772110],"10772110:evolve"),
        (3,[10634120],"10634120:evolve"),
        (5,[10654110],"10654110:super_evolve"),
        (4,[10744110],"10744110:super_evolve"),
        (5,[10754110],"10754110:super_evolve"),
        (1,[11014110,10901110],"11014110:super_evolve"),
        (3,[10934110,10933110],"10934110:card_fused"),
        (7,[11072310,11073310,11074110,10002210,10001210],"11073310:card_fused"),
        (2,[10821110],"10821110:super_evolve"),
        (4,[10544110],"10544110:evolve"),
        (4,[10844120],"10844120:super_evolve"),
        (5, [10052120], "10052120:super_evolve"),
        (5, [10953110], "10953110:super_evolve"),
        (6, [10862110], "10862110:super_evolve"),
        (1, [10614110], "10614110:super_evolve"),
        (6, [10764120], "10764120:super_evolve"),
        (4, [10641310,10641110], "10641310:discarded"),
        (7, [10671110], "10671110:mode:accelerate_2"),
        (4, [10901110], "10901110:mode:accelerate_1"),
    ]:
        fixture=[([cards[c] for c in ids]*40)[:40] for _ in range(2)]
        actual=set()
        # Rusty draws every copy in Japanese. Use three copies to compare with the Python cap.
        if target=="10022120:super_evolve":
            fixture=[[cards[10021130]]*37+[cards[10022120]]*3 for _ in range(2)]
        fixture_seed={"10022120:super_evolve":5,"10534110:super_evolve":1,"10744120:super_evolve":4,"10824120:super_evolve":2}.get(target,0)
        count=check(fixture_seed,engine=engine,structured=True,custom=([cl,cl],fixture),played=played,triggers=actual)
        assert target in actual,(target,actual)
        triggers.update(actual)
        print(f"fixture seed={fixture_seed} trigger={target} frames={count}")
        total+=count
for seed in range(int(sys.argv[1]) if len(sys.argv)>1 else 49):
    rng=random.Random(seed+250)
    classes=[1+seed%7,1+(seed//7)%7]
    decks=[]
    for cl in classes:
        group=[cards[k] for k in pool if cards[k].class_id in (0,cl)]
        rng.shuffle(group)
        decks.append((group*40)[:40])
    try:
        total+=check(seed,engine=engine,structured=True,custom=(classes,decks),played=played,triggers=triggers)
    except Exception as e:
        print(seed,type(e).__name__,str(e)[:230],flush=True)
        failed+=1
print(f"frames={total} played={len(played)} failed={failed} missing={sorted(set(pool)-played)}")
audit=json.loads(subprocess.check_output([BIN/"swb",db,"inventory"]))
enabled={key for key in audit["rule_keys"] if int(key.split(":")[0]) in pool}
print(f"enabled={len(enabled)} observed={len(enabled & triggers)} unobserved={sorted(enabled-triggers)}")
if failed:
    raise SystemExit(1)
if len(sys.argv)>2:
    import csv
    with open(sys.argv[2],"w",encoding="utf-8-sig",newline="") as stream:
        writer=csv.writer(stream)
        writer.writerow(["card_id","trigger","status","source","operations","compiled","initial_eligible"])
        for row in audit["entries"]:
            if row["section"]!="rules":
                continue
            key=f"{row['card_id']}:{row['trigger']}"
            effects=row["features"]["occurrences"].get("effects",{})
            if key not in enabled:
                status="初期デッキ対象外・発動確認" if key in triggers else "初期デッキ未対応"
            elif key in triggers:
                status="発動処理を確認"
            elif row["trigger"]=="play" and any(t.startswith(f"{row['card_id']}:mode:") for t in triggers):
                status="別モードの発動確認"
            elif not effects and row["card_id"] in played:
                status="空定義・プレイ確認"
            else:
                status="対応・未発動"
            writer.writerow([row["card_id"],row["trigger"],status,row["source"],", ".join(effects),row["card_id"] in compiled,row["card_id"] in pool])
