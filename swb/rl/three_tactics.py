"""Public, approximate candidate evaluation. Never step a live or hidden-state clone."""
from dataclasses import dataclass, replace
from swb.engine.commands import Attack, Evolve, SuperEvolve, EndTurn, PlayCard, UseExtraPP
from swb.engine.state import Unit

LIVE, BUFF, GARO, IRAN = 10753310, 10803310, 10954120, 10544110
TETRA, SUBJECT, LOVE, SEPHY = 10834110, 10931110, 10932310, 10934110
STORM = {TETRA: (6, 5), GARO: (8, 8), 10644110: (7, 5), 11044110: (10, 8), 10924110: (7, 4)}


@dataclass(frozen=True)
class Body:
    key: int
    attack: int
    hp: int
    guard: bool = False
    hidden: bool = False
    evolved: bool = False
    shield: bool = False
    bane: bool = False
    drain: bool = False
    protected: bool = False
    card: int = 0
    ready: bool = False


@dataclass(frozen=True)
class Position:
    mine: tuple
    foes: tuple
    hp: int
    enemy_hp: int
    slots: int
    pp: int
    evo: int
    shadows: int
    hand: int = 0
    their_hand: int = 0
    mana: int = 0
    finisher: int = 0
    barrier: int = 0
    enemy_barrier: int = 0
    cap: int = 20
    face: int = 0
    spent: int = 0
    sephy: bool = False
    subjects: int = 0


def board(player, turn):
    return tuple(Body(u.entity_id, u.attack, u.health, u.has_guard,
                      u.has_intimidate or u.ambush_active, u.evolved,
                      u.barrier_charges > 0, u.has_keyword("必杀"), u.has_keyword("吸血"),
                      u.super_evolved_turn == turn, u.definition.card_id, u.can_attack_leader)
                 for u in player.board if isinstance(u, Unit))


def position(env, actor):
    core = env._core
    me, them = core.players[actor], core.players[1-actor]
    t = them.turns_started + 1
    epp = them.extra_pp_available or (actor == core.state.first_player and
                                      t == core.config.extra_pp_refresh_turn and
                                      them.extra_pp_uses == 1)
    evo = 0
    if them.super_evolution_points and t >= core._super_evolution_unlock_turn(1-actor):
        evo = 3
    elif them.evolution_points and t >= core._evolution_unlock_turn(1-actor):
        evo = 2
    finisher = max((STORM[c.card_id][1] for c in me.hand if c.card_id in STORM
                    and c.current_cost <= min(10, me.max_mana + 1)), default=0)
    return Position(board(me, core.state.turn), board(them, core.state.turn),
                    me.health, them.health, 5-len(them.board),
                    min(10, them.max_mana+1) + int(epp), evo, them.shadows,
                    len(me.hand), len(them.hand), me.mana, finisher,
                    me.leader_barrier_charges, them.leader_barrier_charges, me.max_health,
                    sephy=any(e.definition.source_card_id == SEPHY for e in them.emblems),
                    subjects=sum(e.type.value == "follower_summoned" and
                                 e.player_index == 1-actor and e.metadata.get("card_id") == SUBJECT
                                 for e in core.event_history))


def response_damage(p, cards):
    """Best modeled reply from a small threat set, with one evolution and PP budget."""
    best = 0
    guards = [u for u in p.mine if u.guard and not u.hidden]
    # A forced trade into a ward or a voluntary sacrifice may open a slot.
    possible = [(None, False)] if not guards else []
    for u in p.foes:
        targets = guards or [v for v in p.mine if not v.hidden]
        for v in targets:
            dies = not u.shield and (v.attack >= u.hp or (v.bane and v.attack > 0))
            removes = not v.shield and (u.attack >= v.hp or (u.bane and u.attack > 0))
            if (not guards and dies) or (len(guards) == 1 and removes):
                possible.append((u, dies))
                break
    burn = int(LIVE in cards and p.shadows >= 6 and p.pp >= 3) * 2
    # A surviving ward stops the modeled attacks, but not direct damage.
    if not possible:
        return burn if not p.barrier else 0
    for loss, opens in possible:
        units = [u for u in p.foes if u is not loss]
        free = p.slots + int(opens)
        lines = [(0, [])]
        if free:
            for c in cards:
                if c in STORM and not (c == GARO and p.enemy_hp <= 2):
                    cost, power = STORM[c]
                    lines.append((cost, [power]))
            if p.sephy and (SUBJECT in cards or LOVE in cards):
                power = 5 if p.subjects >= 5 else 2
                # Only the first subject gains Storm from the crest each turn.
                for c, pp, bonus in ((SUBJECT, 2, 0), (LOVE, 3, 1)):
                    if c in cards:
                        lines.append((pp, [power+bonus]))
                        if free >= 2 and TETRA in cards:
                            lines.append((pp+6, [5, power+bonus]))
        for cost, fresh in lines:
            if cost > p.pp:
                continue
            hits = [u.attack for u in units] + fresh
            bonus = p.evo if fresh or any(not u.evolved for u in units) else 0
            for buff in (0, 1) if BUFF in cards else (0,):
                remaining = p.pp - cost - 2*buff
                if remaining < 0:
                    continue
                values = sorted(x + buff for x in hits)
                if values:
                    values[-1] += bonus
                if burn and remaining >= 3:
                    values.append(burn)
                best = max(best, sum(sorted(values)[p.barrier:]))
    return best


def hypotheses(view, p):
    """Use the same independent Bernoulli approximation for every candidate."""
    cases = [((), 1.)]
    threats = (*STORM, LIVE, BUFF, SUBJECT, LOVE) if p.sephy else (*STORM, LIVE, BUFF)
    for card in threats:
        chance = view["hand"].get(card, 0.)
        if not chance:
            continue
        cases = [(cs + (card,), w*chance) for cs, w in cases] + [
            (cs, w*(1-chance)) for cs, w in cases if chance < 1]
    unknown = view.get("unknown", len(threats))
    known = view.get("known", {})
    cases = [(cs, w) for cs, w in cases if sum(c not in known for c in cs) <= unknown]
    total = sum(w for _, w in cases)
    return [(cs, w / total) for cs, w in cases]


def damage(u, hit, bane):
    if hit <= 0 or u.protected:
        return u
    if u.shield:
        return replace(u, shield=False)
    return replace(u, hp=0 if bane else u.hp-hit)


def project(p, cmd, hand):
    """First-order changes only. Trigger chains remain the engine's responsibility."""
    if isinstance(cmd, Attack):
        a = next(x for x in p.mine if x.key == cmd.attacker_id)
        mine = tuple(x for x in p.mine if x != a)
        if cmd.target_id is None:
            hit = 0 if p.enemy_barrier else a.attack
            return replace(p, mine=mine+(replace(a, ready=False, hidden=False),),
                           enemy_barrier=max(0, p.enemy_barrier-1),
                           enemy_hp=p.enemy_hp-hit, face=hit,
                           hp=min(p.cap, p.hp + hit) if a.drain else p.hp)
        b = next(x for x in p.foes if x.key == cmd.target_id)
        left = damage(replace(a, ready=False, hidden=False), b.attack, b.bane)
        right = damage(b, a.attack, a.bane)
        hit = 0 if b.shield or b.protected else a.attack
        return replace(p, mine=mine+((left,) if left.hp > 0 else ()),
                       foes=tuple(x for x in p.foes if x != b)+((right,) if right.hp > 0 else ()),
                       slots=p.slots+int(right.hp <= 0),
                       shadows=p.shadows+int(right.hp <= 0),
                       hp=min(p.cap, p.hp + hit) if a.drain else p.hp)
    if isinstance(cmd, (Evolve, SuperEvolve)):
        extra = 3 if isinstance(cmd, SuperEvolve) else 2
        def evolve(u):
            if u.key != cmd.unit_id:
                return u
            return replace(u, evolved=True, attack=u.attack+extra, hp=u.hp+extra,
                           guard=u.guard and u.card != IRAN, hidden=u.hidden or u.card == IRAN,
                           protected=extra == 3)
        return replace(p, mine=tuple(map(evolve, p.mine)))
    if isinstance(cmd, PlayCard):
        c = hand[cmd.hand_index]
        updates = dict(mana=max(0, p.mana-c.current_cost), hand=p.hand-1,
                       spent=c.current_cost)
        if c.attack is not None and cmd.mode_id == "normal":
            u = Body(-1, c.attack, c.life, c.has_keyword("守护"), c.has_keyword("威慑"),
                     card=c.card_id, ready=c.has_keyword("疾驰"))
            updates["mine"] = p.mine+(u,)
            if c.card_id in STORM:
                updates["finisher"] = max((STORM[x.card_id][1] for x in hand
                                          if x is not c and x.card_id in STORM), default=0)
        return replace(p, **updates)
    return p


def evaluate(p, cases, *, pp_weight=1.):
    """A utility, not a calibrated win probability. Discount lines that die on reply."""
    damage_cases = [(response_damage(p, cards), w) for cards, w in cases]
    expected = sum(d*w for d, w in damage_cases)
    risk = sum(w for d, w in damage_cases if d >= p.hp)
    ours = sum(u.attack for u in p.mine)
    theirs = sum(u.attack for u in p.foes)
    ready = sum(u.attack for u in p.mine if u.ready)
    end_hit = 8 * sum(u.card == IRAN and u.evolved for u in p.mine)
    if p.enemy_barrier:
        end_hit = 0
    future = ours + p.finisher + end_hit
    pressure = min(1., future/max(1, p.enemy_hp))
    tempo = (ours-theirs)*.19 + .09*sum(u.hp for u in p.mine) + .14*(p.hand-p.their_hand)
    attack_plan = pressure*2 + .45*end_hit + .85*p.face + .16*ready
    # If all options lose to a particular reply, optimize what survives the other replies.
    utility = ((1-risk)*(tempo + attack_plan + .12*(p.hp-expected)) - 9*risk
               + .12*p.spent*pp_weight)
    if risk >= 1-1e-9:
        # Preserve pressure even when the modeled reply would always kill.
        utility += .25*(tempo + attack_plan) - .05*expected
    if p.enemy_hp <= 0:
        utility = 100.
    x = [p.hp/20, p.enemy_hp/20, ours/20, theirs/20, len(p.mine)/5,
         len(p.foes)/5, p.slots/5, p.mana/10, p.pp/11, p.evo/3, p.hand/9,
         p.their_hand/9, p.finisher/10, risk, expected/20, pressure,
         float(any(u.guard for u in p.mine)), p.face/10, end_hit/10, ready/10]
    return dict(utility=utility, risk=risk, expected=expected, x=x, slots=p.slots,
                worst=max(d for d, w in damage_cases if w > 0))


def rank(p, actions, hand, view, prior, model=None, *, pp_weight=1.):
    cases = hypotheses(view, p)
    rows = {}
    for action, command in actions.items():
        q = project(p, command, hand)
        row = evaluate(q, cases, pp_weight=pp_weight)
        row["kind"] = command.type.value
        if isinstance(command, EndTurn):
            row["utility"] -= .13*p.mana*pp_weight + .25*sum(u.attack for u in p.mine if u.ready)
        if isinstance(command, UseExtraPP):
            row["utility"] -= .1
        row["prior"] = prior.get(action, 0.)
        rows[action] = row
    if model is not None:
        predictions = model([r["x"] for r in rows.values()])
        for row, (win, harm, surviving) in zip(rows.values(), predictions, strict=True):
            row["prediction"] = [win, harm, surviving]
            row["utility"] += 2*win - harm + surviving
    avoidable = any(r["risk"] < 1-1e-9 for r in rows.values())
    for row in rows.values():
        if avoidable and row["risk"] >= 1-1e-9 and row["utility"] < 90:
            row["utility"] -= 12
        row["score"] = row["utility"] + .32*max(-5., min(0., row["prior"]))
    return rows


def decide(env, mask, view, prior, model=None):
    actor = env.decision_player
    if env._core.state.pending_choice is not None:
        raise ValueError("Pending choices must be resolved by the base policy")
    p = position(env, actor)
    commands = {i: env._decode_action(i) for i, ok in enumerate(mask) if ok}
    rows = rank(p, commands, env._core.players[actor].hand, view, prior, model)
    pick = max(rows, key=lambda k: rows[k]["score"])
    neutral = rank(p, commands, env._core.players[actor].hand, {"hand": {}}, prior, model)
    without = max(neutral, key=lambda k: neutral[k]["score"])
    best = rows[pick]
    label = "tempo"
    if best["utility"] > 90:
        label = "lethal"
    elif best["risk"] >= .99999:
        label = "no_safe_reply"
    elif best["risk"] > min(r["risk"] for r in rows.values()) + .00001:
        label = "accept_risk"
    elif (p.slots == 0 and not best["slots"]
          and any(r["slots"] and r["expected"] > best["expected"] for r in rows.values())):
        label = "lock"
    elif best["risk"] < max(r["risk"] for r in rows.values()):
        label = "care"
    elif best["risk"] > 0:
        label = "residual_risk"
    return pick, dict(actor=actor, turn=env.turn, action=pick, without=without,
                      label=label, chosen=best, alternative=rows[without],
                      safest=min(r["risk"] for r in rows.values()),
                      threats={str(c): view["hand"][c] for c in (*STORM, LIVE, BUFF, SUBJECT, LOVE)
                               if view["hand"].get(c)})
