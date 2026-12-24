from __future__ import annotations



def _parse_optional_int(raw, source_path: str, card_id: int) -> int:
    if raw is None or isinstance(raw, dict):
        return 0
    if isinstance(raw, bool):
        raise ValueError(
            f"{source_path} card {card_id}: expected an integer, got boolean"
        )
    if not isinstance(raw, int) and not isinstance(raw, str):
        raise ValueError(
            f"{source_path} card {card_id}: expected an integer, got {type(raw).__name__}"
        )
    try:
        result = int(raw)
    except (TypeError, ValueError) as exc:
        raise ValueError(
            f"{source_path} card {card_id}: expected an integer, got {raw!r}"
        ) from exc
    if isinstance(raw, str) and str(result) != raw.strip():
        raise ValueError(
            f"{source_path} card {card_id}: expected an integer, got string {raw!r}"
        )
    return result


def _parse_non_negative_int(raw, source_path: str, card_id: int) -> int:
    if isinstance(raw, bool) or not isinstance(raw, int):
        raise ValueError(
            f"{source_path} card {card_id}: expected an integer, "
            f"got {type(raw).__name__} ({raw!r})"
        )
    if raw < 0:
        raise ValueError(
            f"{source_path} card {card_id}: must be non-negative, got {raw}"
        )
    return raw
