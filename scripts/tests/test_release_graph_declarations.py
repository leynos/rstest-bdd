"""Dependency declaration matching for active-edge floor verdicts.

Cargo allows one dependency key to name several declarations and spells
renamed dependency edges with underscores. These tests pin that a required
declaration is never hidden by an optional one and that hyphenated renamed
aliases resolve to their declaration so their floor is judged.
"""

import typing as typ

from release_graph_support import _meta, _node, _pkg
from release_metadata import parse_metadata, too_new_active

if typ.TYPE_CHECKING:
    from release_graph import CargoGraph


def test_required_declaration_wins_over_optional_same_key() -> None:
    """A required dependency stays active when an optional same key follows."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "candidate",
                    "0.7.0",
                    "1.88",
                    {
                        "deps": [
                            {"name": "probe", "optional": False},
                            {
                                "name": "probe",
                                "optional": True,
                                "target": "cfg(any())",
                            },
                        ]
                    },
                ),
                _pkg("probe", "0.1.0", "1.90"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("candidate", [(None, None)])],
                    {"versions": {"candidate": "0.7.0"}},
                ),
                _node(
                    "candidate",
                    "0.7.0",
                    [("probe", [(None, None)])],
                    {"versions": {"probe": "0.1.0"}},
                ),
                _node("probe", "0.1.0", []),
            ],
        )
    )

    assert graph.active_paths("probe"), "the required declaration keeps the edge"
    assert [o["name"] for o in too_new_active(graph, "1.88")] == ["probe"], (
        "the required edge reports the too-new probe"
    )


def test_required_only_control_reports_probe() -> None:
    """Control: a required-only declaration reports the same offender."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "candidate",
                    "0.7.0",
                    "1.88",
                    {"deps": [{"name": "probe", "optional": False}]},
                ),
                _pkg("probe", "0.1.0", "1.90"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("candidate", [(None, None)])],
                    {"versions": {"candidate": "0.7.0"}},
                ),
                _node(
                    "candidate",
                    "0.7.0",
                    [("probe", [(None, None)])],
                    {"versions": {"probe": "0.1.0"}},
                ),
                _node("probe", "0.1.0", []),
            ],
        )
    )

    assert [o["name"] for o in too_new_active(graph, "1.88")] == ["probe"], (
        "the required-only control reports probe"
    )


def test_hyphenated_renamed_alias_stays_active() -> None:
    """Cargo's underscore edge name matches the hyphenated manifest alias."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "candidate",
                    "0.7.0",
                    "1.88",
                    {
                        "deps": [
                            {
                                "name": "helper",
                                "rename": "a-helper",
                                "optional": True,
                            },
                            {
                                "name": "helper",
                                "rename": "z-helper",
                                "optional": True,
                            },
                        ],
                        "features": {
                            "z-helper": ["dep:z-helper"],
                        },
                    },
                ),
                _pkg("helper", "0.1.0", "1.88"),
                _pkg("helper", "0.2.0", "1.90"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("candidate", [(None, None)])],
                    {"versions": {"candidate": "0.7.0"}},
                ),
                _node(
                    "candidate",
                    "0.7.0",
                    [("z_helper", "helper", [(None, None)])],
                    {
                        "features": ["z-helper"],
                        "versions": {"z_helper": "0.2.0"},
                    },
                ),
                _node("helper", "0.1.0", []),
                _node("helper", "0.2.0", []),
            ],
        )
    )

    assert graph.active_paths("helper"), "the enabled hyphenated alias is active"
    assert [o["name"] for o in too_new_active(graph, "1.88")] == ["helper"], (
        "the enabled alias reports the too-new helper"
    )


def _never_active_required_graph(enabled: list[str]) -> CargoGraph:
    """Build a graph with required ``cfg(any())`` and optional ``cfg(unix)``."""
    return parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "candidate",
                    "0.7.0",
                    "1.88",
                    {
                        "deps": [
                            {
                                "name": "probe",
                                "optional": False,
                                "target": "cfg(any())",
                            },
                            {
                                "name": "probe",
                                "optional": True,
                                "target": "cfg(unix)",
                            },
                        ],
                        "features": {"probe": ["dep:probe"]},
                    },
                ),
                _pkg("probe", "0.1.0", "1.90"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("candidate", [(None, None)])],
                    {"versions": {"candidate": "0.7.0"}},
                ),
                _node(
                    "candidate",
                    "0.7.0",
                    [("probe", [(None, "cfg(unix)")])],
                    {"features": enabled, "versions": {"probe": "0.1.0"}},
                ),
                _node("probe", "0.1.0", []),
            ],
        )
    )


def test_never_active_required_declaration_does_not_hide_optional_edge() -> None:
    """A required ``cfg(any())`` declaration never compiles, so it is ignored."""
    disabled = _never_active_required_graph([])
    assert not too_new_active(disabled, "1.88"), (
        "a disabled optional edge with a never-active required sibling is inactive"
    )

    enabled = _never_active_required_graph(["probe"])
    assert [o["name"] for o in too_new_active(enabled, "1.88")] == ["probe"], (
        "enabling the feature makes the probe edge active"
    )
