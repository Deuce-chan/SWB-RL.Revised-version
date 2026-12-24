"""Read one rule file before applying the engine-specific semantic checks."""
from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from swb.engine.rule_validation import CardIds, UnsafeShape, validate_document


def read_document(
    file_path: Path, known_cards: CardIds
) -> tuple[dict[str, Any] | list[dict[str, Any]], ValueError | None]:
    """Preserve specific legacy diagnostics. The caller must raise a deferred error."""
    try:
        payload = json.loads(file_path.read_text(encoding="utf-8"))
    except RecursionError as exc:
        raise ValueError(f"{file_path.name}: too deeply nested") from exc
    try:
        validate_document(payload, file_path.name, known_cards)
    except UnsafeShape:
        raise
    except ValueError as exc:
        return payload, exc
    return payload, None
