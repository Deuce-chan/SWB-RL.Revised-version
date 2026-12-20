import unittest
from tests.test_real_final_supported_completion_twentieth_batch import (
    _fresh, _play, _put_unit, _put_hand, _card, _choose_entity, _enable_evolution,
    _enable_super_evolution, Evolve, SuperEvolve, RuleBook, CardRepository, EndTurn,
)
from swb.engine.commands import PlayCard


class BalanceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.book = RuleBook.from_directory('data/rules')
        cls.db = CardRepository('data/cards.sqlite3')

    def setUp(self):
        self.g = _fresh(self.book, self.db)
        self.a, self.b = self.g.players

    def play(self, cid, mode='normal'):
        return _play(self.g, self.db, cid, mode_id=mode)

    def evolve(self,u,at_super=False):
        if at_super:
            _enable_super_evolution(self.g)
            self.g.apply(SuperEvolve(0,u.entity_id))
        else:
            _enable_evolution(self.g)
            self.g.apply(Evolve(0,u.entity_id))

    def test_amulets_allow_empty_fanfare_and_act(self):
        from swb.engine.commands import ActivateAmulet
        for cid in (10563210, 10763210, 10602210):
            with self.subTest(card_id=cid):
                self.setUp()
                self.play(cid)
                u = self.a.board[-1]
                self.assertIsNone(self.g.state.pending_choice)
                cmd = ActivateAmulet(0, u.entity_id)
                self.assertIn(cmd, self.g.legal_commands())
                self.g.apply(cmd)
                self.assertIsNone(self.g.state.pending_choice)
                self.assertEqual(u in self.a.board, cid == 10602210)

    def test_spells_need_manually_selected_targets(self):
        from swb.engine.resolution import IllegalCommand
        for cid in (10012310, 10021310, 10052310, 10642310, 10671310, 10711310, 10721310, 10733310):
            with self.subTest(card_id=cid):
                self.setUp()
                if cid in (10642310, 10711310):
                    _put_hand(self.g, _card(995001))
                source = _put_hand(self.g, self.db.get(cid))
                cmd = PlayCard(0, self.a.hand.index(source))
                before = self.g.deterministic_fingerprint()
                self.assertNotIn(cmd, self.g.legal_commands())
                with self.assertRaises(IllegalCommand):
                    self.g.apply(cmd)
                self.assertEqual(before, self.g.deterministic_fingerprint())
                if cid in (10021310, 10711310):
                    _put_hand(self.g, _card(995002))
                else:
                    _put_unit(self.g, int(cid not in (10012310, 10052310)), _card(995003))
                self.assertIn(PlayCard(0, self.a.hand.index(source)), self.g.legal_commands())

    def test_random_and_area_spells_allow_empty_enemy_board(self):
        for cid in (10933310, 10923310):
            with self.subTest(card_id=cid):
                self.setUp()
                self.play(cid)
                self.assertTrue(self.a.board)
                self.assertIsNone(self.g.state.pending_choice)

    def test_10514110(self):
        for sup in (False,True):
            self.setUp()
            self.b.deck=[_card(99001+i,cost=i) for i in range(6)]
            _put_hand(self.g,_card(98001))
            self.evolve(self.play(10514110),sup)
            self.assertEqual(sorted((c.card_id,c.cost) for c in self.a.hand),
                             [(99001+i,max(0,i-int(sup))) for i in range(6)])
            self.assertEqual([c.cost for c in self.b.deck],list(range(6)))

    def test_10533110(self):
        for sup in (False,True):
            self.setUp()
            _put_unit(self.g,0,_card(99501))
            u=self.play(10533110)
            self.assertFalse(u.has_keyword('疾驰'))
            golems=self.a.board[-2:]
            self.evolve(u,sup)
            if sup:
                self.assertEqual({x.entity_id for x in self.g.state.pending_choice.options},
                                 {x.entity_id for x in golems})
                _choose_entity(self.g,golems[0].entity_id)
            self.assertEqual([v.has_keyword('疾驰') for v in golems],[sup,False])

    def test_10544120(self):
        self.a.max_mana=self.a.mana=5
        c=_put_hand(self.g,_card(99501))
        self.evolve(self.play(10544120))
        _choose_entity(self.g,c.entity_id)
        self.assertEqual((self.a.max_mana,self.a.mana,len(self.a.hand)),(6,2,0))
        self.assertEqual(self.a.emblems[0].emblem_id,'yube_crestpetal')

    def test_10554120(self):
        self.a.mana=9
        for i in range(4):
            _put_hand(self.g,_card(99601+i,cost=1))
        self.play(10554120)
        self.assertEqual((self.a.mana,len(self.a.hand),self.b.health),(0,4,12))

    def test_10632310(self):
        c=_put_hand(self.g,self.db.get(10632310))
        self.assertNotIn(PlayCard(0,0),self.g.legal_commands())
        target=_put_unit(self.g,0,self.db.get(10631110))
        self.a.deck=[self.db.get(i) for i in (10921120,10931310)]
        self.g.apply(PlayCard(0,0))
        _choose_entity(self.g,target.entity_id)
        self.assertEqual([x.card_id for x in self.a.hand],[10931310,10921120])
        self.assertNotIn(target,self.a.board)

    def test_10633310(self):
        for pp in (3,4,5,6):
            self.setUp()
            self.a.mana=pp
            _put_hand(self.g,self.db.get(10633310))
            cmds=[x for x in self.g.legal_commands() if isinstance(x,PlayCard)]
            self.assertEqual([x.mode_id for x in cmds],[] if pp<4 else ['normal' if pp<6 else 'enhance_6'])
            if pp==6:
                self.g.apply(cmds[0])
                self.assertEqual(len(self.a.board),3)
                self.assertEqual([u.has_keyword('疾驰') for u in self.a.board],[True,False,False])

    def test_10734110(self):
        self.a.mana=6
        u=self.play(10734110)
        self.assertTrue(u.has_keyword('灵气'))
        self.assertEqual(self.a.mana,0)

    def test_10544120_empty_hand(self):
        for cap in (5,10):
            self.setUp()
            self.a.max_mana=self.a.mana=cap
            self.evolve(self.play(10544120))
            self.assertEqual((self.a.max_mana,self.a.mana),(min(10,cap+1),cap-3))
            self.assertEqual([x.emblem_id for x in self.a.emblems],['yube_crestpetal'])

    def test_follower_skip_discard(self):
        self.a.health=11
        self.play(10521110)
        self.assertEqual(self.a.health,14)
        self.setUp()
        self.play(10644110)
        self.assertEqual([x.card_id for x in self.a.hand],[10642310]*2)

    def test_discard_spell_requires_other_cards(self):
        for cid in (10642310,10531310,10521310,10572310,10942310,10972310):
            with self.subTest(cid=cid):
                self.setUp()
                _put_unit(self.g,1,_card(99101))
                _put_hand(self.g,self.db.get(cid))
                self.assertNotIn(PlayCard(0,0),self.g.legal_commands())
                _put_hand(self.g,_card(99102))
                if cid in (10942310,10521310):
                    self.assertNotIn(PlayCard(0,0),self.g.legal_commands())
                    _put_hand(self.g,self.db.get(10031320))
                self.assertIn(PlayCard(0,0),self.g.legal_commands())

    def test_10703210_empty_hand_act(self):
        from swb.engine.commands import ActivateAmulet
        u=self.play(10703210)
        mana=self.a.mana
        act=ActivateAmulet(0,u.entity_id)
        self.assertIn(act,self.g.legal_commands())
        self.g.apply(act)
        self.assertEqual((self.a.mana,u.countdown),(mana-1,2))

    def test_10521110_discard_branches(self):
        for cid,gain in [(10031320,6),(10911110,3)]:
            self.setUp()
            self.a.health=10
            c=_put_hand(self.g,self.db.get(cid))
            self.play(10521110)
            _choose_entity(self.g,c.entity_id)
            self.assertEqual(self.a.health,10+gain)
