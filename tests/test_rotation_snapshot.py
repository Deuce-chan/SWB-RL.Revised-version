import unittest,sqlite3
from scripts.rotation_snapshot import select_sets
class PackTests(unittest.TestCase):
 def test_switch(self):
  with sqlite3.connect(':memory:') as db:
   db.execute('create table card_sets(id integer,is_collectible integer)')
   db.executemany('insert into card_sets values(?,1)',[(10000,),(10009,),(10010,),(90000,)])
   for packs in ([0,9],[0,10],[9,10]):
    select_sets(db,packs)
    self.assertEqual({x[0]-10000 for x in db.execute('select id from card_sets where is_collectible')},set(packs))
   for packs in ([],[11],[80000]):
    with self.assertRaises(ValueError):select_sets(db,packs)
