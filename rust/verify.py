"""Differential tests. Run from SWB-RL after cargo build."""
import json
import sqlite3
import subprocess
import sys
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path.cwd()))
from swb.db.import_cards import import_cards
from swb.db.repository import CardRepository
from swb.engine.commands import Choose, EndTurn, UseExtraPP
from swb.engine.resolution import GameEngine, GameConfig
from swb.rl.fixed_decks import get_fixed_training_deck

BIN = Path("rust/target/debug")
SOURCE = Path("shadowverse_cards.json")


def rebuild():
    with TemporaryDirectory() as folder:
        a, b = (Path(folder) / name for name in ("old.db", "native.db"))
        count = import_cards(SOURCE, a)
        cmd = [BIN / "import_cards", "--database", b]
        subprocess.run(cmd, check=True)
        with closing(sqlite3.connect(a)) as left, closing(sqlite3.connect(b)) as right:
            schema = "SELECT type, name, sql FROM sqlite_master ORDER BY name"
            assert list(left.execute(schema)) == list(right.execute(schema))
            tables = [t for kind, t, _ in left.execute(schema)
                      if kind == "table" and not t.startswith("sqlite_")]
            total = 0
            for t in tables:
                sql = f"SELECT * FROM {t} ORDER BY rowid"
                for i, (x, y) in enumerate(zip(left.execute(sql), right.execute(sql), strict=True)):
                    total += 1
                    for col, (v, w) in enumerate(zip(x, y, strict=True)):
                        assert v == w, (t, i, col, str(v)[:90], str(w)[:90])
            assert not list(right.execute("PRAGMA foreign_key_check"))
            assert right.execute("PRAGMA integrity_check").fetchone() == ("ok",)
            print(f"Matched {len(tables)} tables, {total} rows and schema")
            right.execute("INSERT INTO source_imports(source_url,fetched_at,sha256,card_count) VALUES ('fixture','today','hash',?)", (count,))
            right.commit()
            card = json.loads(SOURCE.read_text(encoding="utf8"))[0]
            card["flavor_jpn"] = "テスト用の説明文"
            bad = Path(folder) / "test.json"
            bad.write_text(json.dumps([card, card]), encoding="utf8")
            assert subprocess.run(cmd + ["--source", bad], capture_output=True).returncode != 0
            assert right.execute("SELECT count(*) FROM cards").fetchone()[0] == count
            bad.write_text(json.dumps([card]), encoding="utf8")
            subprocess.run(cmd + ["--source", bad], check=True)
            assert right.execute("SELECT text_jpn FROM flavor_texts").fetchone() == (card["flavor_jpn"],)
            assert right.execute("SELECT sha256 FROM source_imports").fetchone() == ("hash",)
            print("Rollback, reimport, flavor text and history passed")


def snapshot(state):
    keys = "class_id mana max_mana turns_started extra_pp_available extra_pp_pending extra_pp_uses shadows max_health health evolution_points super_evolution_points".split()
    return dict(winner=state.winner,first_player=state.first_player, active_player=state.active_player,
                turn=state.turn, phase=state.phase.value, next_entity_id=state.next_entity_id,
                mulligan_completed=list(state.mulligan_completed),
                players=[dict(graveyard=[[c.definition.card_id,c.entity_id] for c in p.graveyard],deck=[c.card_id for c in p.deck],
                              hand=[[c.definition.card_id, c.entity_id] for c in p.hand],
                              **{k: getattr(p, k) for k in keys}) for p in state.players])


def openings():
    db = "data/cards.sqlite3"
    cards = {c.card_id: c for c in CardRepository(db).all_cards()}
    for seed in range(28):
        classes = [seed % 7 + 1, (seed + 2) % 7 + 1]
        decks = [get_fixed_training_deck(f"rotation_1218_class_{i}").card_ids for i in classes]
        game = GameEngine(*[[cards[i] for i in d] for d in decks],
                          class_a=classes[0], class_b=classes[1],
                          config=GameConfig(starting_player=None, enable_mulligan=True))
        game.reset(seed=seed)
        actual = json.loads(subprocess.check_output([BIN / "swb", db, "opening"],
                            input=json.dumps(dict(seed=seed, classes=classes, decks=decks)).encode()))
        assert len(actual) == 6
        for n, step in enumerate([None, 5, 0, EndTurn, UseExtraPP, EndTurn]):
            if step is not None:
                player = game.state.active_player
                game.apply(Choose(player, f"mulligan:{step}") if isinstance(step, int) else step(player))
            expected = snapshot(game.state)
            for k, v in expected.items():
                assert v == actual[n][k], (seed, n, k, v, actual[n][k])
    print("Matched 28 seeded openings, 168 frames")


if __name__ == "__main__":
    rebuild()
    openings()

def catalog_check():
    from swb.rl.catalog import TrainableCardCatalog
    import random
    db = "data/cards.sqlite3"
    expected = TrainableCardCatalog.from_repository(CardRepository(db))
    data = json.loads(subprocess.check_output([BIN / "swb", db, "catalog", "19"]))
    for k, val in data["catalog"].items():
        reference = getattr(expected, k)
        if isinstance(reference, tuple):
            reference = list(reference)
        assert reference == val, (k, reference, val)
    rng = random.Random(19)
    for i in range(7):
        deck = expected.sample_deck(i + 1, rng)
        assert data["samples"][i] == [c.card_id for c in deck]
    print("Matched catalog hashes, eligibility, exclusions and seven decks")


if __name__ == "__main__":
    catalog_check()
