"""Read the same structural contract embedded by the Rust rule compiler.

Engine-specific semantic checks (such as binding scope) remain in the parsers.
Rule directories next to cards.sqlite3 also enforce database references.
"""
from __future__ import annotations

import json
import sqlite3
from contextlib import closing
from pathlib import Path
from typing import Any

CONTRACT = json.loads(Path(__file__).with_name("rule_contract.json").read_text(encoding="utf-8"))
if CONTRACT["version"] != 1:
    raise ValueError("unsupported rule contract version")

CardIds = frozenset[int] | None


def sibling_card_ids(directory: Path) -> CardIds:
    db = directory.parent / "cards.sqlite3"
    if not db.is_file():
        return None
    with closing(sqlite3.connect(db.resolve().as_uri() + "?mode=ro", uri=True)) as conn:
        return frozenset(row[0] for row in conn.execute("SELECT card_id FROM cards"))


class UnsafeShape(ValueError):
    """Reject malformed entry points before invoking recursive semantic parsers."""


def validate_document(payload: Any, source: str, cards: CardIds = None) -> None:
    if isinstance(payload, list):
        payload = {"rules": payload}
    if not isinstance(payload, dict) or not isinstance(payload.get("rules", []), list):
        raise UnsafeShape(f"{source}: expected a rules array or section object")
    for i, rule in enumerate(payload.get("rules", [])):
        if not isinstance(rule, dict) or not {"card_id", "trigger"} <= rule.keys():
            raise UnsafeShape(f"{source}/rules[{i}]: card_id and trigger required")
        if not isinstance(rule.get("operations", []), list):
            raise UnsafeShape(f"{source}/rules[{i}]/operations: expected array")
    _validate(payload, "root", source, cards, 0, 0)


def _validate(value: Any, kind: str, path: str, cards: CardIds,
              depth: int, effects: int) -> None:
    if depth > CONTRACT["max_depth"]:
        raise UnsafeShape(f"{path}: rule nesting exceeds maximum depth")
    if kind.endswith("[]"):
        if not isinstance(value, list):
            raise ValueError(f"{path}: expected array")
        for i, item in enumerate(value):
            _validate(item, kind[:-2], f"{path}[{i}]", cards, depth + 1, effects)
        return
    if kind == "number":
        kind = "expression" if isinstance(value, dict) else "int"
    if kind in CONTRACT["fields"]:
        if not isinstance(value, dict):
            raise ValueError(f"{path}: expected {kind} object")
        if kind == "operation":
            if effects > CONTRACT["max_effect_depth"]:
                raise UnsafeShape(f"{path}: nested effect depth exceeds maximum of 16")
            effects += 1
            for alias, (effect, direct) in CONTRACT["aliases"].items():
                if alias in value and (value.get("kind") != effect or direct in value):
                    raise ValueError(f"{path}/{alias}: requires {effect} without {direct}")
            if "target" not in value and value.get("kind") not in CONTRACT["optional_target"]:
                raise ValueError(f"{path}/target: required")
        for key in CONTRACT["required"].get(kind, ()):
            if key not in value:
                raise ValueError(f"{path}/{key}: required")
        fields = CONTRACT["fields"][kind]
        for name, item in value.items():
            if name not in fields:
                raise ValueError(f"{path}/{name}: unknown field for {kind}")
            _validate(item, fields[name], f"{path}/{name}", cards, depth + 1, effects)
        for lo, hi in CONTRACT["ranges"]:
            if lo in value and hi in value and value[lo] > value[hi]:
                raise ValueError(f"{path}/{lo}: exceeds {hi}")
        return

    if kind in CONTRACT["enums"]:
        valid = value in CONTRACT["enums"][kind]
    elif kind == "bool":
        valid = type(value) is bool
    elif kind == "string":
        valid = isinstance(value, str)
    else:
        lower = {"int": -(2**31), "nat": 0, "positive": 1, "card": 1, "source": 1}[kind]
        valid = type(value) is int and lower <= value < 2**31
        if valid and kind in ("source", "card") and cards is not None and value not in cards:
            if kind != "source" or value not in CONTRACT["demo_sources"]:
                raise ValueError(f"{path}: unknown card reference {value}")
    if not valid:
        raise ValueError(f"{path}: invalid {kind} value {value!r}")
