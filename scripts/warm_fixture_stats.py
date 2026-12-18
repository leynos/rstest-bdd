#!/usr/bin/env python3
"""Parse sccache JSON statistics and compute per-recipe deltas.

The warm-up driver snapshots ``sccache --show-stats --stats-format=json``
before and after each recipe and prints the numeric difference. Sccache's JSON
shape contains scalar counters and nested ``counts`` tables; the delta mirrors
that nested shape so a reader can attribute hits, misses and executed
compilations to a named recipe.
"""

import json
from pathlib import Path

from warm_fixture_errors import fail


def resolve_sccache(env: dict[str, str]) -> str:
    """Return the configured sccache executable for stats queries.

    The configured ``RUSTC_WRAPPER`` is preferred when it names sccache;
    otherwise ``sccache`` is resolved from the environment's ``PATH``.

    Returns
    -------
    str
        The sccache executable path or command name.
    """
    wrapper = env.get("RUSTC_WRAPPER", "")
    if wrapper and Path(wrapper).name in {"sccache", "sccache.exe"}:
        return wrapper
    return "sccache"


def parse_stats_json(text: str) -> dict[str, object]:
    """Parse ``sccache --show-stats --stats-format=json`` output.

    Parameters
    ----------
    text : str
        Captured standard output of the stats command.

    Returns
    -------
    dict[str, object]
        The ``stats`` mapping from the JSON payload.

    """
    try:
        payload = json.loads(text)
    except json.JSONDecodeError as error:
        fail(f"sccache stats output is not valid JSON: {error}")
    stats = payload.get("stats") if isinstance(payload, dict) else None
    if not isinstance(stats, dict):
        fail("sccache stats output lacks a numeric stats object")
    return stats


def _delta_value(before: object, after: object) -> object | None:
    """Return the numeric delta for one stats node, or ``None`` to omit it."""
    match before, after:
        case (bool(), _) | (_, bool()):
            return None
        case (int() | float(), int() | float()):
            return after - before
        case (dict(), _) | (_, dict()):
            left = before if isinstance(before, dict) else {}
            right = after if isinstance(after, dict) else {}
            result: dict[str, object] = {}
            for key in sorted(set(left) | set(right)):
                delta = _delta_value(left.get(key, 0), right.get(key, 0))
                if delta is not None:
                    result[str(key)] = delta
            return result
        case _:
            return None


def stats_delta(
    before: dict[str, object], after: dict[str, object]
) -> dict[str, object]:
    """Return a nested numeric delta from *before* to *after*."""
    result: dict[str, object] = {}
    for key in sorted(set(before) | set(after)):
        delta = _delta_value(before.get(key, 0), after.get(key, 0))
        if delta is not None:
            result[key] = delta
    return result


def format_report(name: str, elapsed_seconds: float, delta: dict[str, object]) -> str:
    """Render one recipe's report line as compact JSON."""
    payload = {
        "name": name,
        "elapsed_seconds": round(elapsed_seconds, 3),
        "stats_delta": delta,
    }
    return json.dumps(payload, sort_keys=True, separators=(",", ":"))
