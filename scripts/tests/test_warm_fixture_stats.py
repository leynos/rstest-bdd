"""Sccache statistics parsing, delta and report formatting tests."""

import json

import pytest
from warm_fixture_errors import WarmupError
from warm_fixture_stats import (
    format_report,
    parse_stats_json,
    resolve_sccache,
    stats_delta,
)


@pytest.mark.parametrize(
    ("env", "expected"),
    [
        ({"RUSTC_WRAPPER": "/opt/sccache"}, "/opt/sccache"),
        ({"RUSTC_WRAPPER": "/opt/sccache.exe"}, "/opt/sccache.exe"),
        ({"RUSTC_WRAPPER": "/opt/cargo-llvm-cov"}, "sccache"),
        ({}, "sccache"),
    ],
)
def test_resolve_sccache_uses_only_an_sccache_wrapper(
    env: dict[str, str], expected: str
) -> None:
    """The stats client prefers RUSTC_WRAPPER only when it is sccache."""
    assert resolve_sccache(env) == expected, "unexpected sccache executable choice"


def test_parse_stats_json_extracts_stats_and_rejects_bad_payloads() -> None:
    """Valid stats JSON is unwrapped, while malformed shapes are named errors."""
    payload = {"stats": {"compile_requests": 5, "cache_hits": 3}}
    assert parse_stats_json(json.dumps(payload)) == payload["stats"], (
        "the stats object must be returned"
    )
    with pytest.raises(WarmupError, match="not valid JSON"):
        parse_stats_json("not json")
    with pytest.raises(WarmupError, match="lacks a numeric stats object"):
        parse_stats_json(json.dumps({"version": "1"}))
    with pytest.raises(WarmupError, match="lacks a numeric stats object"):
        parse_stats_json(json.dumps([]))


def test_stats_delta_compares_nested_numbers_and_ignores_other_values() -> None:
    """Deltas mirror the stats shape while omitting booleans and strings."""
    before: dict[str, object] = {
        "compile_requests": 10,
        "cache_hits": 4,
        "counts": {"Rust": 7, "Link": 2, "gone": 3},
        "version": "1.2",
        "flag": True,
    }
    after: dict[str, object] = {
        "compile_requests": 15,
        "cache_hits": 9,
        "counts": {"Rust": 12, "Link": 2, "added": 1},
        "version": "1.3",
        "flag": False,
    }
    delta = stats_delta(before, after)
    expected_delta = {
        "cache_hits": 5,
        "compile_requests": 5,
        "counts": {"Rust": 5, "Link": 0, "added": 1, "gone": -3},
    }
    assert delta == expected_delta, "numeric leaves must produce nested differences"
    assert "version" not in delta, "string values must not produce deltas"
    assert "flag" not in delta, "boolean values must not produce deltas"
    assert stats_delta({"a": 1.5}, {"a": 2.0}) == {"a": 0.5}, (
        "floating point counters are supported"
    )
    assert not stats_delta({"x": "old"}, {"x": "new"}), (
        "string-only changes are ignored"
    )
    assert stats_delta({"nested": {"a": 1}}, {"nested": {"a": 2}}) == {
        "nested": {"a": 1}
    }, "nested numeric mappings must produce nested deltas"


def test_format_report_is_compact_sorted_json() -> None:
    """Each recipe report is one compact, sorted JSON line."""
    line = format_report("recipe-x", 1.23456, {"cache_hits": 2, "misses": 1})
    parsed = json.loads(line)
    expected = {
        "name": "recipe-x",
        "elapsed_seconds": 1.235,
        "stats_delta": {"cache_hits": 2, "misses": 1},
    }
    assert parsed == expected, (
        "report fields must carry the recipe timing and stats delta"
    )
    assert line == json.dumps(parsed, sort_keys=True, separators=(",", ":")), (
        "the line must be compact, sorted JSON"
    )
    assert "\n" not in line, "reports are one line each"
