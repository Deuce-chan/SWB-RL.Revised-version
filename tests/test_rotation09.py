"""Behavior checks for the supplied rotation workbook. Run at repository root."""
import unittest
from swb.engine.commands import PlayCard, Choose
from tests.test_real_final_supported_completion_twentieth_batch import (
    _fresh, _play, _put_unit, _put_hand, _card, _choose_entity, _enable_evolution,
    _enable_super_evolution, Evolve, SuperEvolve, RuleBook, CardRepository, EndTurn,
)


class Rotation09(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.book = RuleBook.from_directory("data/rules")
        cls.db = CardRepository("data/cards.sqlite3")

    def setUp(self):
        self.g = _fresh(self.book, self.db)
        self.a, self.b = self.g.players

    def play(self, cid, mode="normal"):
        return _play(self.g, self.db, cid, mode_id=mode)

    def evolve(self, unit):
        _enable_evolution(self.g)
        self.g.apply(Evolve(0, unit.entity_id))

    def test_10623110_empty_enhance(self):
        self.a.mana = 6
        self.play(10623110, "enhance_6")
        self.assertEqual(self.a.mana, 3)
        self.assertEqual([c.definition.card_id for c in self.a.hand], [10621110])

    def test_10714110_empty_combo(self):
        self.assertEqual(self.a.cards_played_this_turn, 0)
        self.play(10714110)
        self.assertEqual(self.a.cards_played_this_turn, 2)

    def test_10902110(self):
        allies = [_put_unit(self.g, 0, _card(i)) for i in (99101, 99102)]
        unit = self.play(10902110)
        for ally in allies:
            _choose_entity(self.g, ally.entity_id)
        self.assertEqual([(u.attack,u.health) for u in allies], [(4,6)]*2)
        self.assertEqual(unit.attack, unit.definition.attack)

    def test_10911110(self):
        for prior in (1, 2):
            self.setUp()
            self.a.cards_played_this_turn = prior
            u = self.play(10911110)
            self.assertTrue(u.has_keyword("突进"))
            self.assertEqual(len(self.a.hand), int(prior == 2))

    def test_10911120(self):
        self.assertTrue(self.play(10911120).has_keyword("威慑"))

    def test_10912120(self):
        _put_hand(self.g, _card(99005), owner=1)
        u = self.play(10912120)
        self.assertEqual(len(self.a.hand), 1)
        self.evolve(u)
        self.assertEqual([c.definition.card_id for c in self.a.hand], [99005]*2)
        self.assertEqual(len(self.b.hand), 1)

    def test_10921110(self):
        u = self.play(10921110)
        flag = self.a.board[-1]
        self.assertEqual((flag.definition.card_id, flag.countdown), (90021210,7))
        self.evolve(u)
        self.assertEqual(self.a.hand[0].definition.card_id, 90021330)
        self.play(10031320)
        self.assertEqual(flag.countdown, 6)
        flag.countdown = 1
        self.play(10031320)
        self.assertNotIn(flag, self.a.board)
        self.assertEqual(self.b.health,18)

    def test_10921120(self):
        u = self.play(10921120)
        self.assertTrue(u.has_keyword("突进") and u.has_keyword("守护"))

    def test_10922110(self):
        u = self.play(10922110)
        self.assertTrue(u.has_keyword("突进"))
        self.assertEqual(self.a.board[-1].definition.card_id, 90021210)
        self.assertEqual(self.a.hand[0].definition.card_id, 90021320)

    def test_10931310(self):
        self.play(10931310)
        self.assertEqual([x.definition.card_id for x in self.a.hand], [10031320]*3)

    def test_10932120(self):
        for i in range(3):
            _put_hand(self.g, _card(99100+i))
        before = len(self.a.deck)
        self.play(10932120)
        self.assertEqual((len(self.a.deck),len(self.a.hand)),(before,3))
        self.assertTrue(set(range(99100,99103)) & {x.card_id for x in self.a.deck})

    def test_10934120(self):
        c = _put_hand(self.g, self.db.get(10934120))
        self.play(10031320)
        self.assertEqual(self.g.effective_play_cost(c,None), c.definition.cost-1)
        self.a.mana = 10
        self.a.hand.clear()
        self.a.hand_entity_ids.clear()
        u = self.play(10934120)
        for k in ("毁灭","守护","灵气"):
            self.assertTrue(u.has_keyword(k))

    def test_10941120(self):
        for mana in (6,7):
            self.setUp()
            self.a.mana = self.a.max_mana = mana
            u = self.play(10941120)
            self.assertTrue(u.has_keyword("潜行"))
            self.assertEqual(u.evolved, mana == 7)

    def test_10942120(self):
        self.a.health = 12
        ally = _put_unit(self.g,0,_card(99100))
        self.evolve(self.play(10942120))
        self.assertEqual((self.a.health,self.a.mana),(15,5))
        _choose_entity(self.g,ally.entity_id)
        self.assertEqual((ally.attack,ally.health),(4,6))

    def test_10951110(self):
        self.play(10951110)
        self.assertEqual((self.a.health,self.b.health),(18,18))

    def test_10952120(self):
        enemy = _put_unit(self.g,1,_card(99101))
        self.play(10952120)
        _choose_entity(self.g,enemy.entity_id)
        self.assertNotIn(enemy,self.b.board)
        self.assertEqual(self.b.health,18)

    def test_10953110(self):
        enemy = _put_unit(self.g,1,_card(99101,life=5))
        u = self.play(10953110)
        self.assertEqual((enemy.health,self.a.health,self.b.health),(2,17,17))
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        self.assertEqual((len(self.a.hand),self.a.health,self.b.health),(2,16,16))

    def test_10961120(self):
        self.play(10961120)
        self.assertEqual([x.definition.card_id for x in self.a.board],[10961120]*3)
        self.assertTrue(all(u.has_keyword("突进") for u in self.a.board))

    def test_10971110(self):
        enemy = _put_unit(self.g,1,_card(99101,life=6))
        u = self.play(10971110)
        _choose_entity(self.g,enemy.entity_id)
        self.assertEqual(enemy.health,1)
        self.assertTrue(u.has_keyword("突进"))

    def test_10971120(self):
        self.evolve(self.play(10971120))
        self.assertEqual([x.definition.card_id for x in self.a.board[1:]],[90071130]*2)
        self.assertEqual(len(self.a.hand),2)

    def test_10972110(self):
        self.a.health = 11
        enemy = _put_unit(self.g,1,_card(99101,life=6))
        u = self.play(10972110)
        _choose_entity(self.g,enemy.entity_id)
        self.assertEqual((enemy.health,self.a.health),(2,15))
        self.assertTrue(u.has_keyword("守护"))

    def test_10973110(self):
        for duplicate in (False,True):
            self.setUp()
            if duplicate:
                self.a.deck.append(self.a.deck[0])
            enemy = _put_unit(self.g,1,_card(99101))
            u = self.play(10973110)
            _choose_entity(self.g,enemy.entity_id)
            self.assertNotIn(enemy,self.b.board)
            self.assertEqual(u.has_keyword("疾驰"),not duplicate)

    def pick(self, i):
        request = self.g.state.pending_choice
        self.g.apply(Choose(0,request.options[i].option_id))

    def test_10911210(self):
        self.play(10911210)
        self.g.apply(EndTurn(0))
        _put_hand(self.g, _card(99010), owner=1)
        self.g.apply(PlayCard(1,len(self.b.hand)-1))
        self.assertFalse(self.b.board)
        self.assertFalse(self.a.board)

    def test_10912110(self):
        for prior in (1,2):
            self.setUp()
            self.a.cards_played_this_turn = prior
            u = self.play(10912110)
            self.assertFalse(u.has_keyword("必杀"))
            self.assertEqual(self.a.hand[0].definition.card_id,90011110)
            self.g.apply(PlayCard(0,0))
            self.assertEqual(self.a.board[-1].has_keyword("必杀"),prior==2)

    def test_10913110(self):
        self.a.cards_played_this_turn = 2
        ally = _put_unit(self.g,0,_card(99102))
        u = self.play(10913110)
        self.assertEqual(len(self.a.hand),2)
        self.assertFalse(u.has_keyword("突进"))
        self.evolve(u)
        _choose_entity(self.g,ally.entity_id)
        self.assertEqual((ally.attack,ally.health),(2,4))
        self.assertTrue(ally.has_keyword("突进"))

    def test_10913310(self):
        self.a.cards_played_this_turn = 3
        c = _put_hand(self.g,self.db.get(10913310))
        self.g.apply(EndTurn(0))
        self.assertEqual(c.cost,3)
        self.setUp()
        enemy = _put_unit(self.g,1,_card(99101))
        self.play(10913310)
        _choose_entity(self.g,enemy.entity_id)
        self.assertFalse(self.b.board)
        self.assertEqual(len(self.a.hand),1)

    def test_10914110(self):
        for prior in (0,2):
            self.setUp()
            self.a.cards_played_this_turn = prior
            x,y = [_put_unit(self.g,1,_card(i,life=6)) for i in (99001,99002)]
            u = self.play(10914110)
            if prior==0:
                _choose_entity(self.g,x.entity_id)
            self.assertEqual((x.health,y.health),(2,2 if prior else 6))
            self.assertFalse(u.has_keyword("疾驰"))
            _enable_super_evolution(self.g)
            self.g.apply(SuperEvolve(0,u.entity_id))
            self.assertTrue(u.has_keyword("疾驰"))

    def test_10921310(self):
        for mode,n in (("normal",1),("enhance_6",5)):
            self.setUp()
            self.play(10921310,mode)
            self.assertEqual([u.definition.card_id for u in self.a.board],[90021120]*n)
            self.assertTrue(all(u.has_keyword("守护") for u in self.a.board))

    def test_10922310(self):
        x,y = [_put_unit(self.g,1,_card(i,life=6)) for i in (99001,99002)]
        self.play(10922310)
        _choose_entity(self.g,x.entity_id)
        self.assertEqual((x.health,self.a.hand[0].cost),(1,1))
        self.g.apply(PlayCard(0,0))
        _choose_entity(self.g,y.entity_id)
        self.assertEqual(y.health,1)
        self.assertFalse(self.a.hand)

    def test_10923310(self):
        for mode,n in (("normal",1),("enhance_6",2)):
            self.setUp()
            enemy = _put_unit(self.g,1,_card(99102,life=6))
            self.play(10923310,mode)
            self.assertEqual(enemy.health,6-2*n)
            self.assertEqual([x.definition.card_id for x in self.a.board],[90021210]*n)
            self.assertEqual([x.countdown for x in self.a.board],[7]*n)

    def test_10924110(self):
        self.play(10921110)
        u = self.play(10924110)
        self.assertTrue(u.has_keyword("疾驰"))
        self.assertEqual([x.countdown for x in self.a.board if x.definition.card_id==90021210],[2,2])

    def test_10924120(self):
        u = self.play(10924120)
        self.assertEqual(u.attacks_per_turn,3)
        for k in ("疾驰","毁灭","守护","灵气"):
            self.assertTrue(u.has_keyword(k))

    def test_10931110(self):
        for i in range(6):
            self.a.mana = 10
            u = self.play(10931110)
            delta = 3 if i==5 else 0
            self.assertEqual((u.attack,u.health),(u.definition.attack+delta,u.definition.life+delta))
            self.a.board.remove(u)

    def test_10932310(self):
        self.play(10932310)
        self.assertEqual(self.a.board[0].definition.card_id,10931110)
        self.assertEqual(self.a.hand[0].definition.card_id,10931110)
        self.g.apply(PlayCard(0,0))
        for u in self.a.board:
            self.assertEqual(u.attack,u.definition.attack+1)

    def test_10933310(self):
        enemy = _put_unit(self.g,1,_card(99102,life=15))
        self.play(10933310)
        self.assertEqual(self.a.board[0].definition.card_id,10931110)
        self.assertEqual(enemy.health,1)

    def test_10944120(self):
        enemy = _put_unit(self.g,1,_card(99102,life=6))
        self.a.health = 10
        u = self.play(10944120)
        self.pick(0)
        self.assertTrue(u.has_keyword("守护"))
        self.assertEqual((len(self.a.hand),self.a.health),(1,13))
        self.evolve(u)
        self.pick(1)
        self.assertEqual(enemy.health,2)

    def test_10952310(self):
        for mode,n in (("normal",1),("enhance_4",2)):
            self.setUp()
            enemy = _put_unit(self.g,1,_card(99102,life=8))
            self.play(10952310,mode)
            self.assertEqual((enemy.health,self.a.health,self.b.health),(8-3*n,20-n,20-n))

    def test_10961110(self):
        self.a.health = 12
        u = self.play(10961110)
        self.assertTrue(u.has_keyword("守护"))
        self.assertFalse(u.evolved)
        self.play(90021320)
        self.assertTrue(u.evolved)

    def test_10962110(self):
        self.a.health = 14
        u = self.play(10962110)
        self.assertTrue(u.has_keyword("潜行"))
        self.g.apply(EndTurn(0))
        self.assertEqual(self.a.health,15)
        self.g.apply(EndTurn(1))
        self.assertFalse(u.has_keyword("潜行"))
        self.assertEqual(self.a.health,15)

    def test_10963110(self):
        self.a.health = 11
        _put_unit(self.g,1,_card(99102))
        u = self.play(10963110)
        self.assertEqual((len(self.b.board),self.a.health),(0,13))
        self.assertTrue(u.has_keyword("守护"))
        _put_unit(self.g,1,_card(99103))
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        self.assertEqual((len(self.b.board),self.a.health),(0,15))

    def test_10971310(self):
        for i in (0,1):
            self.setUp()
            enemy = _put_unit(self.g,1,_card(99102,life=6))
            self.play(10971310)
            self.pick(i)
            self.assertEqual(enemy.health,6 if i else 1)
            self.assertEqual([u.definition.card_id for u in self.a.board],[90071150]*(2*i))

    def test_10973310(self):
        for duplicate in (True,False):
            self.setUp()
            if duplicate:
                self.a.deck.append(self.a.deck[0])
            x,y = [_put_unit(self.g,1,_card(i)) for i in (99001,99002)]
            self.play(10973310)
            if duplicate:
                _choose_entity(self.g,x.entity_id)
            self.assertEqual(self.b.board,[y] if duplicate else [])

    def test_entry_vs_fanfare(self):
        from swb.engine.effects import EffectOperation, EffectKind as K, TargetKind as T, DeckFilter
        from swb.engine.state import DeathCause, DestroyedFollowerRecord
        for cid in (10313110,10951110,10971120,10931110):
            for route in ("hand","deck","reanimate","summon"):
                with self.subTest(card=cid,route=route):
                    self.setUp()
                    c = self.db.get(cid)
                    if cid == 10931110:
                        for _ in range(5):
                            self.a.mana = 10
                            self.a.board.remove(self.play(cid))
                    if route=="hand":
                        h = _put_hand(self.g,c)
                        op = EffectOperation(K.SUMMON_FROM_HAND,T.OWN_HAND)
                    elif route=="deck":
                        self.a.deck = [c]
                        op = EffectOperation(K.SUMMON_FROM_DECK,T.OWN_LEADER,amount=1,
                                             deck_filter=DeckFilter(card_type="随从"))
                    elif route=="reanimate":
                        self.g.state.destroyed_followers.append(
                            DestroyedFollowerRecord(c,0,1,next(iter(DeathCause))))
                        op = EffectOperation(K.REANIMATE,T.OWN_LEADER,amount=c.cost)
                    else:
                        op = EffectOperation(K.SUMMON,T.OWN_LEADER,card_id=cid)
                    count = self.a.cards_played_this_turn
                    self.g._queue_effects(_card(99040),None,(op,),controller=0)
                    self.g._continue_effects()
                    if self.g.state.pending_choice:
                        _choose_entity(self.g,h.entity_id)
                    self.g._resolve_event_queue()
                    self.g._stabilize()
                    self.assertEqual(self.a.cards_played_this_turn,count)
                    self.assertEqual((self.a.health,self.b.health),(20,20))
                    self.assertEqual([u.definition.card_id for u in self.a.board],
                                     [cid]*(5 if cid==10313110 else 1))
                    if cid==10313110:
                        self.assertEqual([u.health for u in self.a.board],[6,5,4,3,2])
                    if cid==10931110:
                        self.assertEqual(self.a.board[0].attack,c.attack+3)

    def kill(self,u):
        u.health=0
        self.g._stabilize()
        self.g._resolve_event_queue()

    def activate(self,u):
        from swb.engine.commands import ActivateAmulet
        self.g.apply(ActivateAmulet(0,u.entity_id))

    def test_10912310(self):
        for prior in (0,2):
            self.setUp()
            self.a.cards_played_this_turn=prior
            x=_put_unit(self.g,1,_card(99008,life=6))
            self.play(10912310)
            if prior==0:
                self.pick(0)
            self.assertEqual(x.health,2)
            self.assertEqual([c.card_id for c in self.a.hand],[90011310,90011110] if prior else [])

    def test_10914120(self):
        c=_put_hand(self.g,self.db.get(10914120))
        self.play(10911110)
        self.assertEqual(c.cost,8)
        x=_put_unit(self.g,1,_card(99008,life=6))
        self.g.apply(PlayCard(0,0))
        _choose_entity(self.g,x.entity_id)
        self.assertEqual(x.health,2)
        self.kill(self.a.board[-1])
        self.assertEqual(self.a.board[-1].definition.card_id,10914120)
        self.assertEqual(x.health,2)

    def test_10922120(self):
        for mode,b in (("normal",False),("enhance_7",True)):
            self.setUp()
            self.play(10922120,mode)
            self.assertEqual([u.definition.card_id for u in self.a.board],[10922120,90021120,90021120])
            for u in self.a.board:
                self.assertEqual(u.has_keyword("突进"),b)
                self.assertEqual(u.attack,u.definition.attack+3*b)

    def test_10923110(self):
        x=_put_unit(self.g,1,_card(99008,life=9))
        u=self.play(10923110)
        _choose_entity(self.g,x.entity_id)
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        _choose_entity(self.g,x.entity_id)
        self.assertEqual(x.health,3)
        self.assertEqual([v.definition.card_id for v in self.a.board[1:]],[90021210]*2)
        self.assertEqual(sorted((c.card_id,c.cost) for c in self.a.hand),[(90021310,0),(90021340,0)])

    def test_10931120(self):
        x=_put_unit(self.g,1,_card(99008,life=9))
        c=_put_hand(self.g,self.db.get(10934120))
        u=self.play(10931120)
        _choose_entity(self.g,x.entity_id)
        self.assertEqual((x.health,self.b.health),(2,16))
        self.evolve(u)
        _choose_entity(self.g,c.entity_id)
        self.assertEqual(c.spellboost_count,4)

    def test_10932110(self):
        for mode,n in (("normal",2),("enhance_8",3)):
            self.setUp()
            u=self.play(10932110,mode)
            self.assertEqual([v.definition.card_id for v in self.a.board[1:]],[10931110]*n)
            self.assertTrue(all(v.has_keyword("守护")== (n==3) for v in self.a.board[1:]))
            self.assertFalse(u.has_keyword("守护") or u.has_keyword("毁灭"))
            self.evolve(u)
            self.assertNotIn(u.entity_id,[o.entity_id for o in self.g.state.pending_choice.options])
            _choose_entity(self.g,self.a.board[1].entity_id)
            self.assertTrue(self.a.board[1].has_keyword("毁灭"))

    def test_10941310(self):
        for mode,hp in (("normal",6),("enhance_3",3)):
            self.setUp()
            x=_put_unit(self.g,1,_card(99008,life=6))
            self.play(10941310,mode)
            self.assertEqual(self.a.board[0].definition.card_id,90041110)
            self.assertEqual(x.health,hp)

    def test_10942310(self):
        x=_put_unit(self.g,1,_card(99008,life=6))
        cards=[_put_hand(self.g,_card(i)) for i in (99005,99006)]
        self.play(10942310)
        for c in cards:
            _choose_entity(self.g,c.entity_id)
        self.assertEqual((len(self.a.hand),x.health,self.b.health),(0,3,17))

    def test_10951120(self):
        u=self.play(10951120)
        self.assertFalse(u.has_keyword("突进"))
        self.kill(u)
        v=self.a.board[0]
        self.assertTrue(v.has_keyword("突进"))
        self.assertEqual(v.attack,u.attack+1)
        self.kill(v)
        self.assertFalse(self.a.board)

    def test_10951310(self):
        self.play(10951310)
        self.assertEqual([x.definition.card_id for x in self.a.board],[90051130,90051140])
        self.g.apply(EndTurn(0))
        self.assertEqual([x.definition.card_id for x in self.a.board],[90051140])

    def test_10952110(self):
        self.a.health=11
        _put_unit(self.g,1,_card(99008))
        u=self.play(10952110)
        self.assertTrue(u.has_keyword("守护"))
        self.kill(u)
        self.assertEqual((self.a.health,len(self.b.board)),(13,0))
        self.setUp()
        self.a.mana=2
        a=self.play(10952110,"crystallize_2")
        self.assertEqual(a.countdown,4)
        a.countdown=1
        self.g.apply(EndTurn(0))
        self.g.apply(EndTurn(1))
        self.assertTrue(self.a.board[0].has_keyword("守护"))

    def test_10954120(self):
        c=_put_hand(self.g,self.db.get(10954120))
        self.a.health=12
        self.g.apply(EndTurn(0))
        self.assertEqual(c.cost,7)
        for i in (0,1):
            self.setUp()
            x=_put_unit(self.g,1,_card(99008,life=10))
            u=self.play(10954120)
            self.pick(i)
            self.assertEqual((u.has_keyword("疾驰"),u.has_keyword("守护")),(i==0,i==1))
            self.assertEqual((self.a.health,x.health),(18,10) if i==0 else (20,2))

    def test_10961210(self):
        x=_put_unit(self.g,1,_card(99008,life=6))
        a=self.play(10961210)
        self.assertEqual(a.countdown,3)
        self.activate(a)
        self.assertEqual((self.a.mana,x.health,self.a.board[0].definition.card_id),(5,2,90061120))

    def test_crystallize_activation_coverage(self):
        for mode, mana in (("normal", 10), ("crystallize_1", 2)):
            with self.subTest(mode=mode):
                self.setUp()
                self.a.mana = mana
                self.play(10962120, mode)
                self.assertEqual(list(self.g.placeholder_ability_events), [])

    def test_10962120(self):
        self.assertTrue(self.play(10962120).has_keyword("疾驰"))
        self.setUp()
        self.a.mana=2
        a=self.play(10962120,"crystallize_1")
        self.assertEqual(a.countdown,3)
        self.activate(a)
        self.assertEqual((a.countdown,self.a.mana),(2,0))
        a.countdown=1
        self.g.apply(EndTurn(0))
        self.g.apply(EndTurn(1))
        self.assertTrue(self.a.board[0].has_keyword("疾驰"))

    def test_10962310(self):
        for cost in (5,6):
            self.setUp()
            self.a.health=10
            _put_unit(self.g,0,_card(99007,cost=cost))
            x=_put_unit(self.g,1,_card(99008,life=6))
            self.play(10962310)
            if cost==5:
                self.pick(1)
            self.assertEqual((self.a.health,x.health),(12,6 if cost==5 else 3))

    def test_10963210(self):
        self.a.health=10
        for owner in (0,1):
            _put_unit(self.g,owner,_card(99008))
        a=self.play(10963210)
        self.assertEqual((len(self.a.board),len(self.b.board)),(1,0))
        self.activate(a)
        self.assertEqual((len(self.a.board),self.a.health,len(self.a.hand),self.a.mana),(0,11,1,3))

    def test_10972120(self):
        self.play(10972120)
        self.assertEqual([u.definition.card_id for u in self.a.board[1:]],[90071120,90071110])
        self.assertEqual(self.b.health,18)

    def test_10974120(self):
        self.a.health=12
        for i in (99001,99002):
            _put_unit(self.g,1,_card(i))
        u=self.play(10974120)
        self.assertEqual(len(self.b.board),1)
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        self.assertFalse(self.b.board)
        self.assertEqual([v.definition.card_id for v in self.a.board[1:]],[90074150]*2)
        self.assertTrue(all(v.has_keyword("守护") for v in self.a.board[1:]))
        self.kill(self.a.board[-1])
        self.assertEqual(self.a.health,14)

    def test_10972310(self):
        discard=_put_hand(self.g,_card(99001))
        self.a.deck=[self.db.get(10934120),self.db.get(10974110),self.db.get(10972310)]
        self.play(10972310)
        _choose_entity(self.g,discard.entity_id)
        self.assertEqual(self.a.hand[0].card_id,10974110)
        self.assertEqual(len(self.a.hand),3)
        self.assertEqual(len(self.a.deck),0)

    def test_10974110(self):
        self.a.deck=[self.db.get(10974110)]*2+[_card(99002)]
        self.evolve(self.play(10974110))
        self.assertEqual(self.a.hand[0].card_id,10974110)
        self.assertEqual(len(self.a.emblems),1)
        self.a.mana=10
        first=self.play(10971110)
        self.play(10971110)
        second=self.a.board[-1]
        self.assertTrue(first.evolved)
        self.assertFalse(second.evolved)

    def test_10964110(self):
        x=_put_unit(self.g,1,_card(99008))
        self.a.health=11
        u=self.play(10964110)
        _choose_entity(self.g,x.entity_id)
        self.assertFalse(self.b.board)
        self.evolve(u)
        self.assertEqual(len(self.a.emblems),1)
        _put_unit(self.g,0,_card(99009,cost=6))
        self.g.apply(EndTurn(0))
        self.assertEqual((self.a.health,self.b.health),(12,19))

    def test_activation_cycle_validation_and_unbounded_count(self):
        from dataclasses import replace
        listener = self.book.listeners_for(10964120)[0]
        self.assertEqual([listener.activation_step(n) for n in (3, 4, 7)], [3, 1, 1])
        self.assertEqual(replace(listener, activation_cycle_length=None).activation_step(7), 7)
        for bad in (0, -1, True, 2.5):
            with self.assertRaises(ValueError):
                replace(listener, activation_cycle_length=bad)

    def test_10964120_repeats_after_three_destructions(self):
        self.a.health = 10
        targets = [_put_unit(self.g, 1, _card(i, life=15)) for i in (99007, 99008)]
        self.play(10964120)
        for count in range(1, 8):
            self.a.mana = 10
            self.play(10911210)
            self.g._destroy_amulet(self.a.board[-1])
            self.g._resolve_event_queue()
            with self.subTest(destruction=count):
                self.assertEqual([x.health for x in targets], [15 - 3 * ((count + 2) // 3)] * 2)
                self.assertEqual(self.a.health, 10 + 2 * ((count + 1) // 3))
                self.assertEqual(sum(x.definition.card_id == 90061110 for x in self.a.board), count // 3)

    def test_10763210_empty_field_act(self):
        enemy = _put_unit(self.g, 1, _card(99007, life=4))
        self.play(10763210)
        _choose_entity(self.g, enemy.entity_id)
        self.assertFalse(self.b.board)
        trident = self.a.board[-1]
        self.activate(trident)
        self.assertNotIn(trident, self.a.board)
        self.assertIsNone(self.g.state.pending_choice)
        self.g.assert_invariants()

    def test_10964120_waits_for_trident_act(self):
        for life in (5, 10):
            with self.subTest(starting_health=life):
                self.setUp()
                self.play(10964120)
                enemy = _put_unit(self.g, 1, _card(99007, life=life))
                self.play(10763210)
                _choose_entity(self.g, enemy.entity_id)
                trident = self.a.board[-1]
                self.activate(trident)
                self.assertIn(trident, self.a.board)
                self.assertEqual(enemy.health, life - 4)
                self.g.assert_invariants()
                _choose_entity(self.g, enemy.entity_id)
                self.assertNotIn(trident, self.a.board)
                self.assertIsNone(self.g.state.pending_choice)
                if life == 5:
                    self.assertNotIn(enemy, self.b.board)
                else:
                    self.assertEqual(enemy.health, 1)
                self.assertFalse(self.g._listener_batches)
                self.g.assert_invariants()

    def test_10761210_waits_for_selection_with_ormerio(self):
        # Handoff 0010 ordering: the Eardrops activation must open the
        # return-to-deck selection before any commitment, so Ormerio's
        # amulet_destroyed listener fires only after the confirmed Act.
        self.play(10964120)
        enemies = [_put_unit(self.g, 1, _card(i, life=15)) for i in (99007, 99008)]
        _put_hand(self.g, _card(7510))
        _put_hand(self.g, _card(7511))
        earrings = self.play(10761210)
        self.assertIsNotNone(self.g.state.pending_choice)
        _choose_entity(self.g, self.a.hand[0].entity_id)
        self.g.assert_invariants()
        self.activate(earrings)
        self.assertIsNotNone(self.g.state.pending_choice)
        self.assertIn(earrings, self.a.board)
        self.assertEqual([e.health for e in enemies], [15, 15])
        _choose_entity(self.g, self.g.state.pending_choice.options[0].entity_id)
        self.assertNotIn(earrings, self.a.board)
        self.assertEqual([e.health for e in enemies], [12, 12])
        self.assertIsNone(self.g.state.pending_choice)
        self.g.assert_invariants()

    def test_10964120(self):
        self.a.health=12
        x,y=[_put_unit(self.g,1,_card(i,life=7)) for i in (99007,99008)]
        u=self.play(10964120)
        self.a.mana=10
        for _ in range(3):
            self.play(10911210)
        self.evolve(u)
        self.assertEqual((x.health,y.health,self.a.health),(4,4,14))
        self.assertEqual([v.definition.card_id for v in self.a.board],[10964120,90061110])

    def test_10933110(self):
        from tests.test_real_fusion_combo_cost_repose_sixteenth_batch import _fuse_all
        c=_put_hand(self.g,self.db.get(10933110))
        material=_put_hand(self.g,_card(99007))
        _fuse_all(self.g,c,[material])
        self.g.apply(PlayCard(0,0))
        u,sample=self.a.board
        self.assertEqual((len(self.a.hand),sample.definition.card_id),(2,10931110))
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        _choose_entity(self.g,sample.entity_id)
        self.assertTrue(sample.has_keyword("虹吸"))

    def test_10953310(self):
        u=self.play(10951110)
        self.play(10953310)
        _choose_entity(self.g,u.entity_id)
        self.kill(u)
        self.assertEqual([v.definition.card_id for v in self.a.board],[10951110])
        self.assertEqual((self.a.health,self.b.health),(18,18))

    def test_10954110(self):
        from swb.engine.state import DeathCause,DestroyedFollowerRecord
        self.g.state.destroyed_followers.append(
            DestroyedFollowerRecord(self.db.get(10951120),0,1,next(iter(DeathCause))))
        x=_put_unit(self.g,1,_card(99001,life=7))
        self.g.state._next_death_sequence=2
        u=self.play(10954110)
        self.assertEqual((len(self.a.board),x.health),(4,5))
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        self.assertEqual(len(self.a.emblems),1)
        self.g.apply(EndTurn(0))
        self.assertFalse(self.b.board)
        self.assertIn(u,self.a.board)

    def test_10901110(self):
        x,y=[_put_unit(self.g,1,_card(i,life=9)) for i in (99001,99002)]
        u=self.play(10901110)
        _choose_entity(self.g,x.entity_id)
        self.assertTrue(u.has_keyword("守护"))
        self.assertEqual((x.health,y.health),(3,7))
        self.setUp()
        self.a.mana=1
        x=_put_unit(self.g,1,_card(99001))
        self.play(10901110,"accelerate_1")
        self.assertFalse(self.a.board)
        self.assertEqual(x.health,1)

    def test_10901310(self):
        for cid in (10951110,10901110):
            self.kill(_put_unit(self.g,0,self.db.get(cid)))
        self.a.deck=[]
        self.play(10901310)
        self.assertEqual([c.card_id for c in self.a.hand],[10901110])

    def test_10903110(self):
        _put_hand(self.g,self.db.get(10901110))
        _put_hand(self.g,self.db.get(10951110))
        for i in range(3):
            _put_unit(self.g,1,_card(99000+i,life=5))
        u=self.play(10903110)
        self.assertEqual(sorted(x.health for x in self.b.board),[3,3,5])
        self.assertEqual(self.a.hand[-1].card_id,10901110)
        self.evolve(u)
        self.assertEqual(self.a.mana,6)

    def test_10903210(self):
        self.a.played_base_costs.update(range(1,8))
        for cid in (10951110,10951110,10901110,10921120,10961120):
            self.kill(_put_unit(self.g,0,self.db.get(cid)))
        self.play(10903210)
        self.g.apply(EndTurn(0))
        self.assertEqual({u.definition.card_id for u in self.a.board},
                         {10951110,10901110,10921120,10961120})
        self.assertEqual(len(self.a.board),4)
        for u in self.a.board:
            self.assertEqual((u.attack,u.health),(u.definition.attack+3,u.definition.life+3))

    def test_10904110(self):
        for n in (7,8):
            self.setUp()
            self.a.deck=[self.db.get(10904110)]*2
            x=_put_unit(self.g,1,_card(99100,life=12))
            self.a.played_base_costs.update(range(1,n+1))
            self.g.apply(EndTurn(0))
            self.assertEqual(len(self.a.board),int(n==8))
            self.assertEqual(x.health,12)
            self.assertIsNone(self.g.state.pending_choice)
        self.setUp()
        x=_put_unit(self.g,1,_card(99100,life=12))
        u=self.play(10904110)
        _choose_entity(self.g,x.entity_id)
        self.assertTrue(u.has_keyword("威慑"))
        self.assertEqual(x.health,3)

    def test_10934110(self):
        from tests.test_real_fusion_combo_cost_repose_sixteenth_batch import _fuse_all
        for pp in (0,1,2,3):
            self.setUp()
            self.a.mana=pp
            c=_put_hand(self.g,self.db.get(10934110))
            _fuse_all(self.g,c,[_put_hand(self.g,_card(99100))])
            self.assertEqual(len(self.a.hand),1)
            self.assertEqual((self.a.mana,len(self.a.board)),(pp if pp<2 else pp-2,int(pp>=2)))
        self.setUp()
        u=self.play(10934110)
        self.assertEqual(len(self.a.board),3)
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        self.assertEqual(len(self.a.emblems),1)
        self.a.mana=10
        self.play(10931110)
        self.play(10931110)
        self.assertTrue(self.a.board[-2].has_keyword("疾驰"))
        self.assertFalse(self.a.board[-1].has_keyword("疾驰"))

    def previous_attack(self,face):
        from swb.engine.commands import Attack
        u=self.play(10942110)
        x=None if face else _put_unit(self.g,1,_card(99050,life=1))
        self.g.apply(Attack(0,u.entity_id,None if face else x.entity_id))
        self.g.apply(EndTurn(0))
        self.g.apply(EndTurn(1))
        self.a.mana=self.a.max_mana=10
        self.assertEqual(self.a.attacked_leader_last_turn,face)

    def test_10941110(self):
        for face in (False,True):
            self.setUp()
            self.previous_attack(face)
            u=self.play(10941110)
            self.assertEqual(u.has_keyword("疾驰"),face)
            self.kill(u)
            idx=next(i for i,x in enumerate(self.a.hand) if x.card_id==10941110)
            self.g.apply(PlayCard(0,idx))
            self.kill(self.a.board[-1])
            self.assertNotIn(10941110,[x.card_id for x in self.a.hand])

    def test_10942110(self):
        from swb.engine.commands import Attack
        self.previous_attack(True)
        u=self.a.board[0]
        self.assertEqual(u.attack,1)
        self.g.apply(Attack(0,u.entity_id,None))
        self.assertEqual((u.attack,self.b.health),(2,17))
        self.g.apply(EndTurn(0))
        self.assertEqual(u.attack,1)

    def test_10943110(self):
        for face in (False,True):
            self.setUp()
            self.previous_attack(face)
            x=_put_unit(self.g,1,_card(99003,life=10))
            u=self.play(10943110)
            self.assertEqual(x.health,2 if face else 6)
            self.evolve(u)
            self.assertEqual(self.a.board[-1].definition.card_id,10943110)
            self.assertEqual(x.health,2 if face else 6)

    def test_10943310(self):
        for face in (False,True):
            self.setUp()
            self.previous_attack(face)
            x=_put_unit(self.g,1,_card(99003,life=10))
            self.play(10943310)
            self.assertEqual(x.health,4 if face else 7)

    def test_10944110(self):
        from swb.engine.commands import Attack
        self.previous_attack(True)
        _put_unit(self.g,1,self.db.get(10921120))
        u=self.play(10944110)
        self.assertTrue(u.has_keyword("突进"))
        self.assertFalse(u.has_keyword("守护"))
        self.assertTrue(u.has_keyword("疾驰"))
        self.g.apply(Attack(0,u.entity_id,None))
        self.assertEqual(self.b.health,13)

