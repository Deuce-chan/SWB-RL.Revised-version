"""Compare production Python and Rust on the same frozen replay inputs."""
import argparse
from concurrent.futures import ProcessPoolExecutor
from contextlib import closing
import json
from pathlib import Path
import sqlite3
from tempfile import TemporaryDirectory

FIXTURES = Path("tests/fixtures/rust_replay")
DB = "data/cards.sqlite3"


def initialize(binary_dir, historical_db):
    import verify
    verify.BIN = binary_dir
    import battles
    global catalogs, vocab
    catalogs = {
        historical: (db, {c.card_id: c for c in battles.CardRepository(db).all_cards()})
        for historical, db in [(False, DB), (True, historical_db)]
    }


    vocab = {cid: i for i, cid in enumerate(sorted(catalogs[False][1]), 1)}


def compare(case):
    import battles
    suite, index, record = case
    request = record["request"]
    db, cards = catalogs[record["historical"]]
    decks = [[cards[cid] for cid in deck] for deck in request["decks"]]
    try:
        frames = battles.check(request["seed"], structured=True,
                               custom=(request["classes"], decks), db=db,
                               expected_record=record, swb2_vocab=vocab)
        return frames, None
    except Exception as error:
        return 0, f"{suite}[{index}] seed={request['seed']} {type(error).__name__}: {str(error)[:600]}"


def cases():
    # Apply only approved expected-output changes, keyed by the original digest.
    changes = {}
    for suite, i, old, frames, digest in json.loads((FIXTURES / "spellboost-v2/deltas.json").read_bytes()):
        assert (suite, i) not in changes, (suite, i, "duplicate delta")
        changes[suite, i] = old, frames, digest
    for suite in ("seeds", "interactions", "10001", "10002", "10003", "10004"):
        records = json.loads((FIXTURES / f"{suite}.json").read_bytes())
        if suite == "seeds":
            assert [r["request"]["seed"] for r in records[76:]] == list(range(392))
        for i, record in enumerate(records):
            change = changes.pop((suite, i), None)
            if change:
                old, frames, digest = change
                assert record["digest"] == old, (suite, i, "incorrect base digest")
                record = dict(record, frames=frames, digest=digest)
            yield suite, i, record
    assert not changes, "unmatched replay deltas"


def main():
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--bin-dir", type=Path, default=Path("rust/target/native/release"))
    args = parser.parse_args()
    inputs = list(cases())
    assert len(inputs) == 920
    assert sum(record["frames"] for _, _, record in inputs) == 92863
    with TemporaryDirectory() as folder:
        historical = str(Path(folder) / "cards.sqlite3")
        with closing(sqlite3.connect(f"file:{DB}?mode=ro", uri=True)) as src, closing(sqlite3.connect(historical)) as dst:
            src.backup(dst)
            dst.execute("UPDATE card_sets SET is_collectible=1 WHERE id BETWEEN 10001 AND 10004")
            dst.commit()
        with ProcessPoolExecutor(args.workers, initializer=initialize,
                                 initargs=(args.bin_dir, historical)) as pool:
            total = failures = 0
            for count, (frames, error) in enumerate(pool.map(compare, inputs), 1):
                total += frames
                if error:
                    failures += 1
                    print(error, flush=True)
                if count % 100 == 0 or count == len(inputs):
                    print(f"cases={count} frames={total} failures={failures}", flush=True)
    return int(failures > 0)


if __name__ == "__main__":
    raise SystemExit(main())
