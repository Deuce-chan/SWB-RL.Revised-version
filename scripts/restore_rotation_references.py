"""Restore missing reference rows from the two saved local snapshots."""
import json
import sqlite3
from pathlib import Path


def main():
    backup = Path("data/backups")
    old = json.loads((backup / "pre_rotation_20261218/shadowverse_cards.json").read_text(encoding="utf8"))
    current = json.loads((backup / "portal_rotation_1218.json").read_text(encoding="utf8"))["cards"]
    with sqlite3.connect("data/cards.sqlite3") as db:
        names = {cid: json.loads(raw)["name_chs"] for cid, raw in db.execute("SELECT card_id, raw_json FROM cards")}
        links = {c["card_id"]: [r["card_id"] for r in c["references"]] for c in old}
        for cid, card in current.items():
            if "related_card_ids" in card:
                links[int(cid)] = card["related_card_ids"] or []
        rows = [(cid, n, ref, names[ref]) for cid, refs in links.items() if cid in names
                for n, ref in enumerate(refs)]
        existing = db.execute("SELECT * FROM card_references ORDER BY card_id, position").fetchall()
        if existing and existing != sorted(rows):
            raise ValueError("Existing references differ. Review before modifying.")
        if not existing:
            db.executemany("INSERT INTO card_references VALUES (?, ?, ?, ?)", rows)
        print(len(rows), "references")


if __name__ == "__main__":
    main()
