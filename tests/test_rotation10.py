import unittest
from tests.test_rotation09 import (
    RuleBook, CardRepository, _fresh, _play, _put_unit, _card, _choose_entity,
    _enable_evolution, Evolve, EndTurn, PlayCard, _put_hand,
)


class Rotation10(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.book = RuleBook.from_directory("data/rules")
        cls.db = CardRepository("data/cards.sqlite3")

    def setUp(self):
        self.g = _fresh(self.book, self.db)
        self.a, self.b = self.g.players

    def play(self, cid):
        return _play(self.g, self.db, cid)

    def hand(self):
        return [c.definition.card_id for c in self.a.hand]

    def evolve(self, u):
        _enable_evolution(self.g)
        self.g.apply(Evolve(0, u.entity_id))

    def test_11001110(self):
        self.assertTrue(self.play(11001110).has_keyword("突进"))
        self.assertEqual(self.hand(), [90001210])

    def test_11002110(self):
        target = _put_unit(self.g, 1, _card(99001, life=7))
        u = self.play(11002110)
        _choose_entity(self.g, target.entity_id)
        self.assertEqual(target.health, 5)
        self.evolve(u)
        _choose_entity(self.g, target.entity_id)
        self.assertEqual(target.health, 3)
        self.assertEqual(self.hand(), [90001210]*2)

    def test_11002110_empty(self):
        self.play(11002110)
        self.assertEqual(self.hand(), [90001210])

    def test_11002210(self):
        for n in (0, 1, 5):
            self.setUp()
            for j in range(n):
                _put_unit(self.g, 1, _card(99001+j))
            self.play(11002210)
            self.assertEqual(self.a.board[0].countdown, 3)
            self.g.apply(EndTurn(0))
            self.assertEqual(len(self.b.banished), int(n > 0))
            self.assertEqual(self.b.board[-1].definition.card_id, 90001210)
            self.assertEqual(self.b.board[-1].evidence_count, 1)

    def test_11003110(self):
        for i in range(2):
            _put_unit(self.g, 1, _card(99001+i, life=5))
        self.assertTrue(self.play(11003110).has_keyword("守护"))
        self.assertEqual([u.health for u in self.b.board], [3,3])
        self.assertEqual(self.hand(), [90001210]*2)

    def test_11011120(self):
        u = self.play(11011120)
        self.assertEqual(len(self.a.board), 3)
        self.evolve(u)
        self.assertEqual([v.definition.card_id for v in self.a.board], [11011120]*5)
        self.assertTrue(all(v.has_keyword("突进") for v in self.a.board))

    def test_11012120(self):
        self.play(11012120)
        self.g.apply(EndTurn(0))
        self.assertEqual(self.hand(), [90011310, 90011110])

    def test_last_words(self):
        for cid, count, keyword in [(11041110,1,"突进"), (11051120,0,None),
                                    (11061110,2,None), (11071110,2,"守护")]:
            with self.subTest(card_id=cid):
                self.setUp()
                u = self.play(cid)
                if keyword:
                    self.assertTrue(u.has_keyword(keyword))
                self.assertFalse(self.a.hand)
                u.health = 0
                self.g._stabilize()
                self.g._resolve_event_queue()
                self.assertNotIn(u, self.a.board)
                self.assertEqual(self.hand(), [90001210]*count)
                self.assertEqual(self.a.health, 18 if cid == 11051120 else 20)

    def test_11051310(self):
        self.play(11051310)
        self.assertEqual(self.hand(), [90051130])

    def test_11052310(self):
        self.play(11052310)
        self.assertEqual(self.a.board[0].evidence_count, 1)
        self.assertEqual(self.hand(), [90001210])

    def test_11061310(self):
        card = _put_hand(self.g, self.db.get(11061310))
        self.assertNotIn(PlayCard(0, self.a.hand.index(card)), self.g.legal_commands())
        u = _put_unit(self.g, 0, _card(99001))
        other = _put_unit(self.g, 0, _card(99002))
        self.g.apply(PlayCard(0, self.a.hand.index(card)))
        _choose_entity(self.g, u.entity_id)
        self.assertEqual((u.attack, u.health), (3,5))
        self.assertTrue(u.has_keyword("屏障"))
        self.assertFalse(other.has_keyword("屏障"))

    def test_11062110(self):
        u = self.play(11062110)
        self.assertEqual(self.hand(), [90061140])
        self.a.mana = 1
        self.evolve(u)
        self.assertEqual(self.a.mana, 2)

    def test_11062120(self):
        u = self.play(11062120)
        falcon = self.a.board[-1]
        self.assertEqual(falcon.definition.card_id, 90061110)
        self.evolve(u)
        self.assertEqual((falcon.attack, falcon.health),
                         (falcon.definition.attack+1, falcon.definition.life+1))

    def test_11071120(self):
        u = self.play(11071120)
        self.assertTrue(u.has_keyword("疾驰") and u.has_keyword("灵气"))

    def test_11072120(self):
        self.assertTrue(self.play(11072120).has_keyword("突进"))
        self.assertEqual([u.definition.card_id for u in self.a.board[1:]],
                         [90072110, 90071140])

    def test_11062310_and_rabbit(self):
        for pp, count in [(5,2), (8,4)]:
            self.setUp()
            self.a.mana = pp
            _play(self.g, self.db, 11062310, mode_id='normal' if pp == 5 else 'enhance_8')
            self.assertEqual(len(self.a.board), count)
            self.assertTrue(all(u.evolved and u.definition.card_id == 90061140
                                for u in self.a.board))
            self.a.board[0].health = 0
            self.g._stabilize()
            self.g._resolve_event_queue()
            self.assertEqual(self.b.health, 18)

    def test_rabbit_cost(self):
        for cid in [11071120, 90011110, 11001110]:
            _put_hand(self.g, self.db.get(cid))
        self.a.mana = 5
        self.play(11062310)
        self.assertEqual(self.hand(), [11071120])
        self.assertEqual([x.card_id for x in self.a.banished], [90011110,11001110])

    def test_11063110(self):
        _put_unit(self.g, 1, _card(99001))
        u = self.play(11063110)
        _choose_entity(self.g, self.b.board[0].entity_id)
        self.assertEqual(len(self.b.banished), 1)
        self.assertEqual([x.definition.card_id for x in self.a.board[1:]], [90061140]*2)
        from tests.test_rotation09 import _enable_super_evolution, SuperEvolve
        self.a.health = 12
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0, u.entity_id))
        self.assertEqual((self.a.health,len(self.a.hand)), (14,2))

    def test_spell_summons(self):
        for cid, pp, count, token, keyword in [
            (11011310,5,1,90011110,None), (11011310,6,3,90011110,None),
            (11021310,7,2,90021120,'屏障'), (11031310,7,3,90031110,None),
            (11031310,8,3,90031110,'疾驰')]:
            with self.subTest(card_id=cid, pp=pp):
                self.setUp()
                self.a.mana = pp
                mode = f'enhance_{pp}' if pp in (6,8) else 'normal'
                _play(self.g, self.db, cid, mode_id=mode)
                self.assertEqual([u.definition.card_id for u in self.a.board], [token]*count)
                for u in self.a.board:
                    self.assertEqual(u.evolved, token != 90031110)
                    if keyword:
                        self.assertTrue(u.has_keyword(keyword))
                    elif token == 90031110:
                        self.assertFalse(u.has_keyword('疾驰'))

    def test_11073310(self):
        for n in range(4):
            for occupied in (True, False):
                with self.subTest(stacks=n, occupied=occupied):
                    self.setUp()
                    for _ in range(n):
                        self.a.mana = 10
                        self.play(90001210)
                    if occupied:
                        weak = _put_unit(self.g, 1, _card(99001, attack=1))
                        _put_unit(self.g, 1, _card(99002, attack=5))
                    self.a.mana = 10
                    self.play(11073310)
                    self.assertEqual([a.evidence_count for a in self.a.board],
                                     [1] if n in (1,3) else [])
                    if occupied:
                        self.assertEqual(len(self.b.board), 1 if n >= 2 else 2)
                        self.assertIn(weak, self.b.board)
                    self.g.assert_invariants()

    def test_evidence_fusion(self):
        from tests.test_real_fusion_combo_cost_repose_sixteenth_batch import _fuse_all
        for cid in (11072310, 11073310):
            self.setUp()
            card = _put_hand(self.g, self.db.get(cid))
            material = _put_hand(self.g, self.db.get(11003210))
            self.a.health = 10
            _fuse_all(self.g, card, [material])
            self.assertEqual(self.a.board[0].evidence_count, 1)
            self.assertEqual(self.a.health, 12 if cid == 11073310 else 10)
            target = _put_unit(self.g, 1, _card(99001, life=10))
            self.g.apply(PlayCard(0,0))
            self.assertEqual(target.health, 2 if cid == 11072310 else 10)

    def test_11072310_base(self):
        target = _put_unit(self.g, 1, _card(99001, life=10))
        self.play(11072310)
        self.assertEqual(target.health, 6)

    def test_11051110(self):
        u = self.play(11051110)
        u.health = 0
        self.g._stabilize()
        self.g._resolve_event_queue()
        self.assertEqual(self.hand(), [90001210])
        self.assertEqual(self.a.board[0].evidence_count, 1)

    def test_11031110_11033110_11032110(self):
        from swb.engine.commands import ActivateAmulet
        aide = self.play(11033110)
        self.assertEqual(len(self.a.board), 2)
        servant = self.a.board[-1]
        self.assertEqual(servant.definition.card_id, 11031110)
        self.assertTrue(servant.has_keyword("守护"))
        self.a.mana = 1
        self.evolve(aide)
        self.assertEqual(self.a.mana, 2)
        self.a.mana = 10
        self.play(11032110)
        waiting = _put_hand(self.g, self.db.get(11032110))
        target = _put_unit(self.g, 1, _card(99001, life=9))
        self.a.health = 10
        self.g.apply(ActivateAmulet(0,self.a.board[-1].entity_id))
        self.assertEqual((target.health,self.a.health,waiting.current_cost), (4,11,3))
        self.assertEqual((servant.attack,servant.health),
                         (servant.definition.attack+1,servant.definition.life+1))
        self.setUp()
        self.play(11031110)
        self.assertEqual(self.a.board[-1].evidence_count,1)

    def test_11042110(self):
        for n in range(3):
            self.setUp()
            targets = [_put_unit(self.g,1,_card(99100+j)) for j in range(n)]
            self.play(11042110)
            for u in targets:
                _choose_entity(self.g,u.entity_id)
            self.assertFalse(self.b.board)
            self.assertEqual(self.hand(),[90001210]*2)

    def test_11041310(self):
        for pp in (6,7):
            self.setUp()
            self.a.health = 12
            self.a.max_mana = self.a.mana = pp
            self.play(11041310)
            self.assertEqual((self.a.health,len(self.a.hand),self.a.max_mana),
                             (13,1,6 if pp==6 else 8))

    def test_11041120(self):
        for pp in (6,7):
            self.setUp()
            target = _put_unit(self.g,1,_card(99001,life=12))
            self.a.mana = pp
            u = _play(self.g,self.db,11041120,mode_id="normal" if pp==6 else "enhance_7")
            self.assertEqual(target.health, 9 if pp==6 else 3)
            bonus = 5 if pp==7 else 0
            self.assertEqual((u.attack,u.health),(u.definition.attack+bonus,u.definition.life+bonus))

    def test_cost_one_cards(self):
        for cid in (11011110,11013110):
            for extra in (0,1):
                self.setUp()
                if extra:
                    self.play(90011110)
                self.a.health = 10
                u = self.play(cid)
                self.assertEqual(self.a.board[-1].evidence_count,1)
                self.evolve(u)
                if cid == 11011110:
                    self.assertEqual(self.a.health,10+extra*2)
                else:
                    self.assertTrue(u.has_keyword("疾驰"))
                    self.assertEqual(len(self.a.board),2+extra*2)
                    if extra:
                        mouse = self.a.board[-1]
                        self.assertEqual(mouse.definition.card_id,11012110)
                        self.assertTrue(mouse.has_keyword("突进"))
                        self.assertEqual((mouse.attack,mouse.health),
                                         (mouse.definition.attack+2,mouse.definition.life+1))

    def test_11014110(self):
        from tests.test_rotation09 import _enable_super_evolution, SuperEvolve
        u = self.play(11014110)
        dog, mouse = self.a.board[1:]
        self.assertEqual([dog.definition.card_id,mouse.definition.card_id],[11013110,11012110])
        self.assertEqual(mouse.attack,mouse.definition.attack)
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        for other in (dog,mouse):
            self.assertEqual(other.attack,other.definition.attack+2)

    def test_11022120(self):
        from tests.test_rotation09 import _enable_super_evolution, SuperEvolve
        x = _put_unit(self.g,1,_card(99001))
        u = self.play(11022120)
        self.assertTrue(u.has_keyword("守护"))
        self.assertIn(x,self.b.board)
        self.a.mana = 10
        self.play(90001210)
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        _choose_entity(self.g,x.entity_id)
        self.assertEqual(len(self.b.banished),1)

    def test_11074110(self):
        from tests.test_real_fusion_combo_cost_repose_sixteenth_batch import _fuse_all
        for fused in (False, True):
            self.setUp()
            self.b.max_health = self.b.health = 19
            card = _put_hand(self.g, self.db.get(11074110))
            if fused:
                _fuse_all(self.g, card, [_put_hand(self.g, self.db.get(11003210))])
                self.assertEqual(self.a.board[0].evidence_count,1)
            selected = _put_unit(self.g,1,self.db.get(90011110))
            _put_unit(self.g,1,self.db.get(90011110))
            other = _put_unit(self.g,1,self.db.get(90031110))
            self.g.apply(PlayCard(0,0))
            _choose_entity(self.g,selected.entity_id)
            self.assertEqual(self.b.board,[other])
            self.assertEqual((self.b.max_health,self.b.health),(10,10) if fused else (19,19))

    def test_11034120(self):
        from swb.engine.effects import EffectOperation,EffectKind,TargetKind
        op = EffectOperation(EffectKind.ADD_EARTH_SIGILS, TargetKind.OWN_LEADER, amount=5)
        self.g._start_effects(_card(99011), None, (op,), controller=0)
        self.g._resolve_event_queue()
        _put_unit(self.g,1,_card(99001,life=3))
        self.play(11034120)
        self.assertFalse(self.b.board)
        self.assertEqual(self.b.health,18)

    def test_11044120(self):
        from tests.test_rotation09 import _enable_super_evolution, SuperEvolve
        self.b.health = 12
        _put_unit(self.g,1,_card(99001,life=3))
        u = self.play(11044120)
        self.assertFalse(self.b.board)
        self.assertEqual(self.b.health,12)
        self.assertFalse(u.has_keyword("疾驰") or u.has_keyword("守护"))
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))
        self.assertTrue(u.has_keyword("疾驰") and u.has_keyword("守护"))

    def test_11053310(self):
        self.a.health = 9
        self.play(11002210)
        self.a.mana = 10
        self.play(90001210)
        self.play(11003210)
        target = _put_unit(self.g,1,_card(99001,life=5))
        self.a.mana = 10
        self.play(11053310)
        self.assertEqual(target.health,3)
        self.assertEqual([x.definition.card_id for x in self.a.board],[11002210])
        self.assertEqual(self.a.health,11)

    def test_act_history(self):
        from swb.engine.commands import ActivateAmulet
        for cid in (11022310,11023310,11032310):
            for acted in (False,True):
                with self.subTest(card_id=cid, acted=acted):
                    self.setUp()
                    if acted:
                        self.play(90001210)
                        self.g.apply(ActivateAmulet(0,self.a.board[0].entity_id))
                        self.assertFalse(self.a.board)
                    x = _put_unit(self.g,1,_card(99001,life=15))
                    self.play(cid)
                    if cid == 11022310:
                        _choose_entity(self.g,x.entity_id)
                        self.assertEqual(x.health,5 if acted else 10)
                    else:
                        self.assertEqual(self.a.board[0].evidence_count,1)
                        if cid == 11023310:
                            self.assertEqual(len(self.a.board),2 if acted else 1)
                        else:
                            self.assertEqual(x.health,12 if acted else 15)
                    self.g.apply(EndTurn(0))
                    self.assertFalse(self.a.amulet_acted_this_turn or self.a.evidence_acted_this_turn)

    def test_11043110(self):
        for evidence in (False,True):
            self.setUp()
            self.a.mana = self.a.max_mana = 7
            _put_hand(self.g,self.db.get(90011110))
            if evidence:
                _put_hand(self.g,self.db.get(90001210))
            u = self.play(11043110)
            self.assertEqual((self.hand(),self.a.max_mana),([90011110],8 if evidence else 7))
            x = _put_unit(self.g,1,_card(99001,life=6))
            self.evolve(u)
            _choose_entity(self.g,x.entity_id)
            self.assertEqual(x.health,2)

    def test_11042310(self):
        self.a.deck = [self.db.get(90011110),self.db.get(11071120),self.db.get(90011110)]
        _put_hand(self.g,self.db.get(11003210))
        _put_hand(self.g,self.db.get(90011110))
        x = _put_unit(self.g,1,_card(99001,life=6))
        self.play(11042310)
        self.assertEqual((x.health,self.hand()),(2,[90011110,11071120]))

    def choose(self,index):
        from swb.engine.commands import Choose
        self.g.apply(Choose(0,self.g.state.pending_choice.options[index].option_id))

    def test_11031120_11032120(self):
        self.play(11031120)
        self.choose(1)
        self.assertEqual(self.a.earth_sigils,2)
        x = _put_unit(self.g,1,_card(99001,life=10))
        self.a.mana = 10
        u = self.play(11032120)
        self.assertEqual((self.a.earth_sigils,x.health),(1,7))
        self.evolve(u)
        self.assertEqual((self.a.earth_sigils,x.health),(0,4))
        self.assertEqual([v.definition.card_id for v in self.a.board[-2:]],[90031120]*2)
        self.setUp()
        self.play(11031120)
        self.choose(1)
        x = _put_unit(self.g,1,_card(99001,life=10))
        self.play(11031120)
        self.choose(0)
        self.assertEqual((self.a.earth_sigils,x.health),(1,8))

    def test_11021120(self):
        self.play(11021120)
        self.assertEqual(self.hand(),[90021340])
        x = _put_unit(self.g,1,_card(99001,life=6))
        for _ in range(2):
            self.a.mana = 10
            self.play(11051310)
            self.assertEqual((x.health,self.b.health),(4,18))

    def test_11042120(self):
        from swb.engine.commands import Attack
        u = self.play(11042120)
        self.assertTrue(u.ambush_active)
        ally = _put_unit(self.g,0,_card(99001))
        u.can_attack = True
        u.summoned_this_turn = False
        self.g.apply(Attack(0,u.entity_id,None))
        self.assertTrue(ally.evolved)
        self.assertFalse(u.evolved)

    def test_11052120(self):
        from swb.engine.commands import Attack
        for shadows in (3,4):
            self.setUp()
            u = self.play(11052120)
            self.a.shadows = shadows
            x = _put_unit(self.g,1,_card(99001,life=20))
            y = _put_unit(self.g,1,_card(99002,life=8))
            self.g.apply(Attack(0,u.entity_id,x.entity_id))
            self.assertEqual(y.health,4 if shadows == 4 else 8)
            self.assertEqual(self.a.shadows,shadows%4)

    def test_11061120(self):
        from swb.engine.commands import Attack
        u = self.play(11061120)
        self.assertEqual(u.barrier_charges,0)
        x = _put_unit(self.g,1,_card(99001,life=30))
        for j in (1,2):
            self.g.apply(Attack(0,u.entity_id,x.entity_id))
            self.assertEqual((u.attack,u.health),(u.definition.attack+2*j,u.definition.life+2*j))
        self.assertEqual(u.attacks_remaining,0)

    def test_11071310(self):
        for seed in range(8):
            self.setUp()
            self.g.random.seed(seed)
            self.play(11071310)
            self.assertEqual(self.hand(),[90071120])
            self.g.apply(PlayCard(0,0))
            u = self.a.board[0]
            self.assertNotEqual(u.has_keyword('必杀'),u.has_keyword('守护'))

    def test_11072110_11073110(self):
        from tests.test_real_fusion_combo_cost_repose_sixteenth_batch import _fuse_all
        for cid in (11072110,11073110):
            self.setUp()
            self.a.health = 10
            u = self.play(cid)
            self.assertEqual(self.hand(),[90001210]*2)
            x = _put_unit(self.g,1,_card(99001,life=8))
            card = _put_hand(self.g,self.db.get(11072310))
            _fuse_all(self.g,card,[self.a.hand[0]])
            if cid == 11072110:
                self.assertEqual(x.health,7)
                self.a.deck = [self.db.get(i) for i in (90011110,11073310,90011110)]
                self.evolve(u)
                self.assertIn(11073310,self.hand())
            else:
                self.assertTrue(u.has_keyword('守护'))
                self.assertFalse(self.b.board)
                self.assertEqual(self.a.health,12)

    def test_swap_in_hand(self):
        from swb.engine.commands import ActivateAmulet
        cards = [_put_hand(self.g,self.db.get(i)) for i in (11021110,11022110,11023110,11024110)]
        for j in range(2):
            before = [(c.life+1,c.attack) for c in cards]
            self.a.mana = 10
            self.play(90001210)
            self.g.apply(ActivateAmulet(0,self.a.board[-1].entity_id))
            self.assertEqual([(c.attack,c.life) for c in cards],before)

    def test_11021110(self):
        self.a.mana = 4
        u = _play(self.g,self.db,11021110,mode_id='enhance_4')
        self.assertEqual([x.definition.card_id for x in self.a.board],[11021110]*2)
        self.assertTrue(u.has_keyword('突进'))
        u.health = 0
        self.g._stabilize()
        self.g._resolve_event_queue()
        self.assertEqual(self.a.board[-1].evidence_count,1)

    def test_11022110(self):
        x = _put_unit(self.g,1,_card(99001,life=9))
        u = self.play(11022110)
        _choose_entity(self.g,x.entity_id)
        self.assertEqual((x.health,self.a.board[-1].evidence_count),(9-u.attack,1))
        self.evolve(u)
        self.assertEqual(self.a.board[-1].definition.card_id,11021110)

    def test_11023110(self):
        u = self.play(11023110)
        self.assertEqual([(x.attack,x.health) for x in self.a.board[1:]],[(5,1)]*2)
        self.evolve(u)
        self.assertTrue(all(x.has_keyword('必杀') for x in self.a.board[1:]))
        self.assertFalse(u.has_keyword('必杀'))

    def test_11024110(self):
        from swb.engine.commands import ActivateAmulet
        for swap in (False,True):
            self.setUp()
            _put_hand(self.g,self.db.get(11024110))
            if swap:
                self.play(90001210)
                self.g.apply(ActivateAmulet(0,self.a.board[-1].entity_id))
            self.a.mana = 10
            self.g.apply(PlayCard(0,0))
            u, twin = self.a.board
            self.assertEqual((u.attack,u.health),(7,5) if swap else (5,6))
            self.assertEqual((u.attack,u.health),(twin.attack,twin.health))
            self.assertTrue(u.has_keyword('突进'))
            self.assertEqual((u.has_keyword('疾驰'),u.has_keyword('虹吸')),(swap,not swap))
            self.assertEqual((twin.has_keyword('守护'),twin.has_keyword('必杀')),(swap,not swap))

    def test_11013310(self):
        for extra in (False,True):
            self.setUp()
            if extra:
                self.play(90011110)
                self.play(90001210)
            x = _put_unit(self.g,1,_card(99001,life=8))
            self.play(11013310)
            self.assertEqual(x.health,3)
            self.assertEqual(self.hand(),[11012110])
            self.g.apply(PlayCard(0,0))
            self.assertEqual(self.a.board[-1].has_keyword('疾驰'),extra)

    def test_banish_listeners(self):
        for cid in (11052110,11053110,11054110):
            with self.subTest(card_id=cid):
                self.setUp()
                self.a.health = 10
                u = self.play(cid)
                ally = self.a.board[-1]
                if cid != 11052110:
                    self.assertTrue(ally.has_keyword('必杀'))
                self.a.mana = 10
                self.play(90001210)
                self.play(90001210)
                if cid == 11052110:
                    self.assertTrue(ally.has_keyword('突进'))
                    self.assertEqual((ally.attack,ally.health),(ally.definition.attack+2,ally.definition.life+2))
                    self.evolve(u)
                    self.assertEqual(self.a.board[-1].evidence_count,3)
                elif cid == 11053110:
                    self.assertEqual(self.a.health,12)
                    from tests.test_rotation09 import _enable_super_evolution, SuperEvolve
                    _enable_super_evolution(self.g)
                    self.g.apply(SuperEvolve(0,u.entity_id))
                    self.assertTrue(self.a.board[-1].has_keyword('必杀'))
                else:
                    skeleton = self.a.board[-1]
                    self.assertEqual((skeleton.attack,skeleton.health),(3,5))
                    self.assertTrue(skeleton.has_keyword('守护'))
                    self.evolve(u)
                    self.assertEqual(self.hand(),[11052310])

    def next_turn(self):
        self.g.apply(EndTurn(0))
        self.g.apply(EndTurn(1))

    def super_evolve(self,u):
        from tests.test_rotation09 import _enable_super_evolution, SuperEvolve
        _enable_super_evolution(self.g)
        self.g.apply(SuperEvolve(0,u.entity_id))

    def test_11014120(self):
        self.a.deck = [self.db.get(i) for i in (90011110,11013110,11051310,11011120)]
        u = self.play(11014120)
        self.assertEqual(self.hand(),[11051310])
        self.assertEqual([v.definition.card_id for v in self.a.board],[11014120,11011120])
        _put_unit(self.g,0,_card(99001))
        _put_unit(self.g,0,_card(99002))
        self.super_evolve(u)
        self.assertEqual(len(self.a.board),5)
        self.assertEqual(self.a.board[-1].definition.card_id,11013110)
        self.assertEqual(self.hand(),[11051310,90011110])

    def test_11012310(self):
        for _ in range(2):
            self.a.mana = 10
            self.play(11012310)
        self.assertEqual(len(self.a.emblems),1)
        self.assertEqual(self.a.board[0].evidence_count,2)
        for j in (1,2):
            self.next_turn()
            self.assertEqual([u.definition.card_id for u in self.a.board[1:]],[11012110]*j)
        self.assertFalse(self.a.emblems)

    def test_11034110(self):
        from swb.engine.commands import ActivateAmulet
        u = self.play(11034110)
        self.evolve(u)
        x = _put_unit(self.g,1,_card(99001,life=10))
        for j in (1,2):
            self.a.mana = 10
            if j == 2:
                self.play(90001210)
            self.a.mana = 4
            self.g.apply(ActivateAmulet(0,self.a.board[-1].entity_id))
            self.assertEqual((x.health,self.a.mana),(10-3*j,5-j))

    def test_11054120(self):
        u = self.play(11054120)
        self.assertTrue(u.has_keyword('守护'))
        self.evolve(u)
        self.a.shadows = 2
        u.health = 0
        self.g._stabilize()
        self.g._resolve_event_queue()
        self.assertEqual(len(self.a.hand),1)
        before = self.a.shadows
        self.g.apply(EndTurn(0))
        self.assertEqual(self.a.shadows,before+2)

    def test_11063310(self):
        self.a.health = 10
        x = _put_unit(self.g,1,_card(99001,life=7))
        self.play(11063310)
        self.choose(0)
        self.assertEqual(x.health,3)
        self.next_turn()
        self.assertEqual(self.a.health,11)
        self.assertIn(90001210,self.hand())
        self.setUp()
        self.play(11063310)
        self.choose(1)
        self.assertEqual(self.a.board[0].definition.card_id,90061140)

    def test_11064110(self):
        x = _put_unit(self.g,1,_card(99001))
        u = self.play(11064110)
        _choose_entity(self.g,x.entity_id)
        self.assertEqual(len(self.b.banished),1)
        self.assertEqual(self.a.board[-1].definition.card_id,90061140)
        self.super_evolve(u)
        self.assertEqual(self.a.emblems[0].countdown,2)
        self.next_turn()
        self.assertEqual([v.definition.card_id for v in self.a.board[1:]],[90061140]*2)

    def test_11024120(self):
        u = self.play(11024120)
        self.assertEqual(self.hand(),[90021350])
        self.super_evolve(u)
        self.assertEqual(self.a.emblems[0].countdown,4)
        for expected in [90021310,90021320]*2:
            self.g.apply(EndTurn(0))
            self.assertEqual((self.hand()[-1],self.a.hand[-1].current_cost),(expected,0))
            self.g.apply(EndTurn(1))

    def test_11033310(self):
        from swb.engine.commands import ActivateAmulet
        self.a.health = 12
        self.a.evolution_points = 0
        x = _put_unit(self.g,1,_card(99001,life=6))
        self.play(11033310)
        self.assertEqual(self.hand(),[90001210])
        for j in range(3):
            self.a.mana = 10
            self.play(90001210)
            self.g.apply(ActivateAmulet(0,self.a.board[-1].entity_id))
            self.assertEqual((x.health,self.a.health,self.a.evolution_points),
                             (3,12 if j==0 else 14,int(j==2)))
        self.assertFalse(self.a.emblems)

    def test_11074120(self):
        from tests.test_real_fusion_combo_cost_repose_sixteenth_batch import _fuse_all
        u = self.play(11074120)
        self.assertFalse(u.has_keyword('突进') or u.has_keyword('疾驰'))
        card = _put_hand(self.g,self.db.get(11072310))
        _fuse_all(self.g,card,[_put_hand(self.g,self.db.get(11003210))])
        self.assertTrue(u.has_keyword('突进'))
        self.super_evolve(u)
        self.assertTrue(u.has_keyword('疾驰'))
        u.health = 0
        self.g._stabilize()
        self.g._resolve_event_queue()
        self.assertEqual(self.a.emblems[0].countdown,2)
        self.next_turn()
        self.assertEqual(self.a.emblems[0].countdown,1)
        _fuse_all(self.g,card,[_put_hand(self.g,self.db.get(11003210))])
        self.assertFalse(self.a.emblems)
        self.assertIn(11074120,[v.definition.card_id for v in self.a.board])


    def test_11044110(self):
        for n in (0,1,2):
            self.setUp()
            self.a.deck = [self.db.get(i) for i in (90011110,11071120,11013110)]
            _put_hand(self.g,self.db.get(90011110))
            for cid in [90001210,11003210][:n]:
                _put_hand(self.g,self.db.get(cid))
            x = _put_unit(self.g,1,_card(99001,life=21))
            u = self.play(11044110)
            self.assertTrue(u.has_keyword('疾驰'))
            self.assertEqual([c.card_id for c in self.a.deck],[11071120])
            self.assertEqual(self.hand(),[90011110])
            self.assertEqual(x.health,21-8*n)

    def test_11004110(self):
        from swb.engine.commands import Attack
        target = _put_unit(self.g,1,_card(99001,life=11))
        u = self.play(11004110)
        _choose_entity(self.g,target.entity_id)
        self.assertEqual(target.health,2)
        self.super_evolve(u)
        self.a.mana = 10
        ally = self.play(11071120)
        self.assertNotIn(Attack(0,ally.entity_id,None),self.g.legal_commands())
        ally.health = 0
        self.g._stabilize()
        self.g._resolve_event_queue()
        self.assertEqual(self.a.board[-1].definition.card_id,11071120)
        self.assertNotEqual(self.a.board[-1].entity_id,ally.entity_id)
        self.assertFalse(self.a.board[-1].granted_last_words)

    def test_rezeal_ignores_crystallized_follower(self):
        target = _put_unit(self.g, 1, _card(99001, life=11))
        god = self.play(11004110)
        _choose_entity(self.g, target.entity_id)
        self.super_evolve(god)
        self.a.mana = 1
        start = len(self.g.event_history)
        amulet = _play(self.g, self.db, 10663110, mode_id="crystallize_1")
        self.assertEqual(amulet.play_mode_id, "crystallize_1")
        self.assertFalse(any(
            event.metadata.get("emblem_id") == "set10_4110"
            for event in list(self.g.event_history)[start:]
        ))
        self.g.assert_invariants()

    def test_rezeal_ignores_accelerated_follower(self):
        target = _put_unit(self.g, 1, _card(99001, life=12))
        god = self.play(11004110)
        _choose_entity(self.g, target.entity_id)
        self.super_evolve(god)
        self.a.mana = 1
        start = len(self.g.event_history)
        _play(self.g, self.db, 10901110, mode_id="accelerate_1")
        self.assertEqual(target.health, 1)
        self.assertFalse(any(
            event.metadata.get("emblem_id") == "set10_4110"
            for event in list(self.g.event_history)[start:]
        ))
        self.g.assert_invariants()

    def test_11064120(self):
        from swb.engine.commands import Attack
        target = _put_unit(self.g,1,self.db.get(11011120))
        u = self.play(11064120)
        self.evolve(u)
        _choose_entity(self.g,target.entity_id)
        self.assertEqual([v.definition.card_id for v in self.a.board],[11064120,11011120])
        self.assertTrue(u.has_keyword('威慑') and u.has_keyword('灵气'))
        self.next_turn()
        self.assertNotIn(Attack(0,u.entity_id,None),self.g.legal_commands())

    def test_11043310(self):
        allies = [_put_unit(self.g,0,_card(99001+j)) for j in range(3)]
        self.play(11043310)
        self.choose(0)
        self.choose(0)
        self.assertEqual([x.attack for x in allies],[2,2,1])
        self.assertEqual(self.a.board[-1].definition.card_id,11012110)
        self.setUp()
        x = _put_unit(self.g,1,_card(99001,life=7))
        self.play(11043310)
        self.choose(2)
        self.choose(2)
        self.assertEqual((self.hand(),x.health),([90001210]*3,3))

    def test_11022310_requires_enemy(self):
        _put_hand(self.g,self.db.get(11022310))
        self.assertNotIn(PlayCard(0,0),self.g.legal_commands())

    def test_11063310_final_tick(self):
        self.a.health = 10
        self.play(11063310)
        self.choose(0)
        self.next_turn()
        self.next_turn()
        self.assertEqual((self.a.health,self.hand().count(90001210)),(12,2))
        self.assertFalse(self.a.emblems)

    def test_11064110_final_tick(self):
        u = self.play(11064110)
        self.evolve(u)
        self.next_turn()
        self.assertEqual([v.definition.card_id for v in self.a.board[1:]],[90061140]*2)
        self.assertFalse(self.a.emblems)

    def test_base_cost_in_deck(self):
        from swb.engine.state import DeckCard, CostModifier
        for cid in (11042310,11044110):
            self.setUp()
            self.a.deck = [DeckCard(self.db.get(i),cost_modifiers=[
                CostModifier(j,'set',amount,'permanent')])
                for j,(i,amount) in enumerate([(90011110,6),(11071120,1)],1)]
            _put_hand(self.g,self.db.get(90001210))
            self.play(cid)
            if cid == 11042310:
                self.assertEqual(self.hand(),[11071120])
            else:
                self.assertEqual([x.card_id for x in self.a.deck],[11071120])

    def test_11072110_only_draws_fusion(self):
        for seed in range(5):
            self.setUp()
            self.g.random.seed(seed)
            self.a.deck = [self.db.get(i) for i in (90011110,11073310,90011110)]
            self.evolve(self.play(11072110))
            self.assertEqual(self.hand(),[90001210,90001210,11073310])

    def test_11042310_no_evidence(self):
        self.a.deck = [self.db.get(11071120)]
        x = _put_unit(self.g,1,_card(99001,life=6))
        self.play(11042310)
        self.assertEqual((x.health,self.hand(),len(self.a.deck)),(2,[],1))

    def test_11033310_empty_first_step(self):
        from swb.engine.commands import ActivateAmulet
        self.a.health = 10
        self.play(11033310)
        for hp in (10,12):
            self.a.mana = 10
            self.play(90001210)
            self.g.apply(ActivateAmulet(0,self.a.board[-1].entity_id))
            self.assertEqual(self.a.health,hp)

    def test_10001210_selects_before_11033110_damage(self):
        # Strengthened per handoff 0010 request #2: real engine events plus a
        # state observer that preserves execution establish that target
        # confirmation and Loupe resolution finish BEFORE the Opera Assistant's
        # damage begins. The default seed (7101) deterministically routes the
        # Assistant's random damage to the Rabbit, distinct from Loupe's
        # confirmed Ward target.
        from swb.engine.commands import ActivateAmulet, Choose
        from swb.engine.events import EventType

        self.play(11033110)
        self.play(10001210)
        lens = self.a.board[-1]
        colossus = _put_unit(self.g, 1, self.db.get(90031120))  # 守护, life 3
        rabbit = _put_unit(self.g, 1, self.db.get(90061140))    # life 1

        observations = {}
        original_record = self.g._record_event

        def observe(event):
            if (
                event.type is EventType.AMULET_ACTIVATED
                and event.source_id == lens.entity_id
                and "activated" not in observations
            ):
                observations["activated"] = {
                    "target_lost_guard": not colossus.has_guard,
                    "lens_left_board": lens not in self.a.board,
                    "choice_closed": self.g.state.pending_choice is None,
                    "rabbit_alive": (
                        rabbit.health > 0 and rabbit in self.b.board
                    ),
                }
            if (
                event.type is EventType.DAMAGE_APPLIED
                and "damage" not in observations
            ):
                observations["damage"] = {
                    "recipient": event.target_id,
                    "rabbit_health": rabbit.health,
                }
            original_record(event)

        self.g._record_event = observe

        mana_before = self.a.mana
        activate_transition = self.g.apply(
            ActivateAmulet(0, lens.entity_id)
        )
        # Before confirmation: no payment, no activation event, no used flag,
        # no destruction and no reaction; exactly one pending selection.
        self.assertEqual(self.a.mana, mana_before)
        self.assertFalse(any(
            event.type is EventType.AMULET_ACTIVATED
            for event in activate_transition.events
        ))
        self.assertIsNone(lens.activated_turn)
        self.assertFalse(self.a.amulet_acted_this_turn)
        self.assertIn(lens, self.a.board)
        self.assertTrue(colossus.has_guard)
        self.assertEqual(rabbit.health, rabbit.definition.life)
        self.assertIsNotNone(self.g.state.pending_choice)
        self.assertTrue(
            self.g.state.pending_choice.continuation_id.startswith(
                "amulet_activation:"
            )
        )
        self.assertEqual(
            {option.entity_id for option in self.g.state.pending_choice.options},
            {colossus.entity_id, rabbit.entity_id},
        )
        self.g.assert_invariants()

        choose_transition = self.g.apply(Choose(
            self.g.state.pending_choice.player_index,
            f"entity:{colossus.entity_id}",
        ))
        # Exactly one confirmation and no retargeting: the choice is closed
        # and no second selection was opened.
        self.assertIsNone(self.g.state.pending_choice)

        def first_index(predicate):
            return next(
                index
                for index, event in enumerate(choose_transition.events)
                if predicate(event)
            )

        lens_destroyed = first_index(
            lambda e: e.type is EventType.AMULET_DESTROYED
            and e.source_id == lens.entity_id
        )
        activated = first_index(
            lambda e: e.type is EventType.AMULET_ACTIVATED
            and e.source_id == lens.entity_id
        )
        listener = first_index(
            lambda e: e.type is EventType.CARD_LISTENER_TRIGGERED
        )
        damage = first_index(
            lambda e: e.type is EventType.DAMAGE_APPLIED
            and e.target_id == rabbit.entity_id
        )
        # Order: Loupe's own destruction (step 3) happens before the Act
        # announcement and the Assistant's reaction (step 4).
        self.assertLess(lens_destroyed, activated)
        self.assertLess(activated, listener)
        self.assertLess(listener, damage)

        # Observer snapshots at the key moments.
        self.assertTrue(observations["activated"]["target_lost_guard"])
        self.assertTrue(observations["activated"]["lens_left_board"])
        self.assertTrue(observations["activated"]["choice_closed"])
        self.assertTrue(observations["activated"]["rabbit_alive"])
        self.assertEqual(observations["damage"]["recipient"], rabbit.entity_id)
        self.assertEqual(observations["damage"]["rabbit_health"], 0)

        # The confirmed target lost Ward and survived; the Rabbit (the
        # Assistant's random recipient, distinct from Loupe's target) reached
        # zero from that hit.
        self.assertFalse(colossus.has_guard)
        self.assertEqual(colossus.health, colossus.definition.life)
        self.assertIn(colossus, self.b.board)
        self.assertNotIn(rabbit, self.b.board)
        self.assertNotIn(lens, self.a.board)
        self.g.assert_invariants()

    def test_10002210_guild_costs_only_on_confirmation(self):
        # Handoff 0010: a costed targeted Act verifies that PP is consumed
        # exactly once, at target confirmation — never before.
        from swb.engine.commands import ActivateAmulet, Choose
        from swb.engine.events import EventType

        self.play(10002210)
        guild = self.a.board[-1]
        ally = _put_unit(self.g, 0, _card(99010, life=5))
        mana_before = self.a.mana

        transition = self.g.apply(ActivateAmulet(0, guild.entity_id))
        self.assertEqual(self.a.mana, mana_before)
        self.assertFalse(any(
            event.type is EventType.AMULET_ACTIVATED
            for event in transition.events
        ))
        self.assertIsNone(guild.activated_turn)
        self.assertFalse(self.a.amulet_acted_this_turn)
        self.assertIn(guild, self.a.board)
        self.assertFalse(ally.has_keyword("突进"))
        self.assertIsNotNone(self.g.state.pending_choice)
        self.g.assert_invariants()

        self.g.apply(Choose(
            self.g.state.pending_choice.player_index,
            f"entity:{ally.entity_id}",
        ))
        self.assertEqual(self.a.mana, mana_before - 1)
        self.assertEqual(guild.activated_turn, self.g.turn)
        self.assertTrue(self.a.amulet_acted_this_turn)
        self.assertNotIn(guild, self.a.board)
        self.assertTrue(ally.has_keyword("突进"))
        self.g.assert_invariants()
