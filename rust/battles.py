"""Replay native actions through the original deterministic engine."""
from verify import BIN, CardRepository, GameEngine, GameConfig, snapshot
import hashlib
import json
import subprocess
import sys
from swb.engine.environment import ShadowverseEnv
from swb.rl.three_tactics import decide


def encode(c):
    k=c.type.value
    if k=="choose":
        return {k:int(c.option_id.split(":")[1])}
    if k=="begin_fusion":return {k:c.fusion_entity_id}
    if k=="activate_amulet":return {k:c.amulet_id}
    if k=="attack":
        return {k:[c.attacker_id,c.target_id]}
    if k=="play_card":
        return {k if c.mode_id=="normal" else "play_mode":c.hand_index}
    if k in ("evolve","super_evolve"):
        return {k:c.unit_id}
    return k


from swb.engine.card_rules import RuleBook
RULES = RuleBook.from_directory("data/rules")

# Optional recorder for differential compiler tests. Only verified battles reach it.
record_verified = None

def check(seed, empty=False, structured=False, custom=None, played=None, triggers=None, *, swb2_vocab=None, expected_record=None, db="data/cards.sqlite3"):
    repo=CardRepository(db)
    if custom:
        classes, decks = custom
    else:
        classes = [1 + seed % 7, 1 + (seed // 7) % 7]
        decks = []
        for cl in classes:
            pool = repo.training_pool(class_id=cl)
            if structured and cl in (1, 3, 7):
                pool.append(repo.get({1:10612310, 3:10031310, 7:10571310}[cl]))
            decks.append((pool * 40)[:40])
    request=dict(structured=structured,seed=seed,classes=classes,decks=[[c.card_id for c in d] for d in decks],
                 mulligan=not empty,autoplay=not empty,actions=["end_turn"]*72 if empty else [])
    if structured and not custom:
        request["advice"]={"hand":{10954120:0.45}}
    if expected_record is not None:
        assert request == expected_record["request"], (seed, "fixture request mismatch")
    command = "battle-swb2" if swb2_vocab is not None else "battle"
    raw = subprocess.check_output([BIN/"swb", db, command],input=json.dumps(request).encode())
    if swb2_vocab is not None:
        from swb2_oracle import ROW, check_row
        line, rows = raw.split(b"\n", 1)
        raw = line + b"\n"
        assert len(rows) == expected_record["frames"] * ROW.size
    frames = json.loads(raw)
    if expected_record is not None:
        assert len(frames) == expected_record["frames"], (seed, "frame count", len(frames))
        assert hashlib.sha256(raw).hexdigest() == expected_record["digest"], (seed, "Rust replay digest")
    game=GameEngine(*decks,card_resolver=repo.get,rulebook=RULES if structured else None,class_a=classes[0],class_b=classes[1],
                    config=GameConfig(starting_player=None,enable_mulligan=not empty,validate_invariants=True))
    game.reset(seed=seed)
    env=ShadowverseEnv(*decks,class_a=classes[0],class_b=classes[1],rulebook=game.rulebook)
    env.core=game
    for n,frame in enumerate(frames):
        if triggers is not None:
            triggers.update(frame.get("triggers", []))
        state=game.state
        prev=frames[n-1]["action"] if n else None
        expected=snapshot(state)
        expected["winner"]=state.winner
        actual_emblems=[[(a["emblem_id"],a["entity_id"],a["countdown"]) for a in group] for group in frame["state"]["emblems"]]
        emblems=[[(a.emblem_id,a.entity_id,a.countdown) for a in p.emblems] for p in state.players]
        assert emblems==actual_emblems,(seed,n,prev,"emblems",emblems,actual_emblems)
        expected["destroyed_followers"]=[[r.definition.card_id for r in state.destroyed_followers if r.owner==i] for i in range(2)]
        expected["boards"]=[]
        for i,p in enumerate(state.players):
            for h in p.hand:
                boosts=frame["state"]["spellboosts"].get(str(h.entity_id),0)
                assert boosts==h.spellboost_count,(seed,n,prev,"spellboost",i,h.entity_id,boosts,h.spellboost_count)
            removed=[card.card_id for card in p.banished]
            actual_removed=[pair[0] for pair in frame["state"]["banished"][i]]
            assert removed==actual_removed,(seed,n,prev,"banished",i,removed,actual_removed)
            expected["players"][i].update(max_health=p.max_health,shadows=p.shadows,extra_pp_uses=p.extra_pp_uses,graveyard=[[c.definition.card_id,c.entity_id] for c in p.graveyard])
            expected["boards"].append([
                dict(card_id=u.definition.card_id,entity_id=u.entity_id,countdown=u.countdown,activated_turn=u.activated_turn,evidence_count=u.evidence_count,earth_sigil_count=u.earth_sigil_count)
                if hasattr(u,"countdown") else
                dict(card_id=u.definition.card_id,entity_id=u.entity_id,attack=u.attack,health=u.health,evolved=u.evolved,super_evolved=u.super_evolved)
                for u in p.board])
        for k,v in expected.items():
            actual=frame["state"][k]
            if k=="boards":
                actual=[[{key:u[key] for key in (("card_id","entity_id","countdown","activated_turn","evidence_count","earth_sigil_count") if u["amulet"] else ("card_id","entity_id","attack","health","evolved","super_evolved"))} for u in board] for board in actual]
            if k=="players":
                for i,p in enumerate(v):
                    for field,val in p.items():
                        assert val==actual[i][field], (seed,n,prev,i,field,val,actual[i][field])
            assert actual==v,(seed,n,prev,k,v,actual)
        cmds=game.legal_commands()
        if frame["state"]["mode_options"]:
            assert [c.option_id for c in cmds]==frame["state"]["mode_options"],(seed,n,"mode order")
        legal=([{"choose":j} for j in range(len(cmds))] if state.phase.value=="awaiting_choice" else list(map(encode,cmds)))
        assert legal==frame["legal"],(seed,n,prev,"legal",legal,frame["legal"])
        obs=env.observation()
        if swb2_vocab is not None:
            check_row(env, swb2_vocab, obs, rows[n*ROW.size:(n+1)*ROW.size], n)
        assert len(frame["obs"])==len(obs)
        for k,(x,y) in enumerate(zip(obs,frame["obs"])):
            assert x==y,(seed,n,prev,"obs",k,x,y)
        assert list(env.action_mask())==frame["mask"],(seed,n,"mask")
        if structured and not custom and state.phase.value=="main":
            pick, report=decide(env,env.action_mask(),request["advice"],{})
            for key in ("action","without","label"):
                assert frame["advice"][key]==report[key],(seed,n,key,frame["advice"][key],report[key])
            for key in ("risk","expected","score"):
                assert abs(frame["advice"]["chosen"][key]-report["chosen"][key])<1e-10,(seed,n,key)
        if frame["action"] is not None:
            cmd=cmds[legal.index(frame["action"])]
            assert env._encode_command(cmd)==frame["id"],(seed,n,cmd,env._encode_command(cmd),frame["id"])
            if played is not None and cmd.type.value=="play_card":
                played.add(state.players[state.active_player].hand[cmd.hand_index].card_id)
            step=env.step(frame["id"])
            assert step.reward==frame["reward"],(seed,n,cmd,step.reward,frame["reward"])
    assert game.terminated,(seed,len(frames))
    if record_verified is not None:
        record_verified(request, raw, len(frames), db)
    return len(frames)

if __name__=="__main__":
    print("Deck-out",check(0,True))
    count=int(sys.argv[1]) if len(sys.argv)>1 else 49
    print(count,"battles,",sum(check(seed) for seed in range(count)),"frames")

    print("Structured spell frames",sum(check(seed, structured=True) for seed in [0,2,6,14,16,20,42,44,48]))
