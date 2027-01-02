"""The qualification report records Cargo versions and the complete graph.

Admission judges the report, so the evidence it consumes must itself be
recorded: both toolchain binaries per floor and every resolved package and
edge, including the inactive optional and dev edges that the verdict excludes.
"""

import typing as typ

from release_candidate_support import release_candidate_dir
from release_cases import case_by_name, required_cases
from release_consumer import AS_CONSUMER
from release_graph_support import _meta, _node, _pkg
from release_inventory import inspect_package_dir
from release_metadata import parse_metadata
from release_report import (
    ReportHeader,
    build_report,
    load_report,
    write_report,
)
from release_result import CaseExecution, RunResult
from release_verdict import GraphInputs, judge_graph

if typ.TYPE_CHECKING:
    from pathlib import Path

CRATES_IO = "sparse+https://index.crates.io/"
TOOLCHAINS = {
    "1.88": "rustc 1.88.0 (6b00bc388 2025-06-23)",
    "1.89": "rustc 1.89.0 (29483883e 2025-08-04)",
    "1.100": "rustc 1.100.0 (0ef1bc386 2026-11-09)",
}
CARGO_VERSIONS = {
    "1.88": "cargo 1.88.0 (729d660f5 2025-06-23)",
    "1.89": "cargo 1.89.0 (e275c1e22 2025-08-04)",
    "1.100": "cargo 1.100.0 (3acc79c0c 2026-11-05)",
}


def _root_edges(graph: dict[str, object]) -> dict[str, dict[str, object]]:
    """Return the root node's recorded edges keyed by dependency name."""
    nodes = typ.cast("list[dict[str, object]]", graph["nodes"])
    root = next(node for node in nodes if node["id"] == "id:root@0.0.0")
    edges = typ.cast("list[dict[str, object]]", root["edges"])
    return {typ.cast("str", edge["name"]): edge for edge in edges}


def test_verdict_records_complete_graph_with_edge_kinds() -> None:
    """The graph evidence keeps inactive edges and records their kinds."""
    graph = parse_metadata(
        _meta(
            [
                _pkg(
                    "root",
                    "0.0.0",
                    "1.88",
                    {
                        "deps": [
                            {"name": "active"},
                            {"name": "disabled", "optional": True},
                            {"name": "devtool", "kind": "dev"},
                        ]
                    },
                ),
                _pkg("active", "1.0.0", "1.80", {"source": CRATES_IO}),
                _pkg("disabled", "1.0.0", "1.70", {"source": CRATES_IO}),
                _pkg("devtool", "1.0.0", "1.70", {"source": CRATES_IO}),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [
                        ("active", [(None, None)]),
                        ("disabled", [(None, None)]),
                        ("devtool", [("dev", None)]),
                    ],
                    {
                        "versions": {
                            "active": "1.0.0",
                            "disabled": "1.0.0",
                            "devtool": "1.0.0",
                        }
                    },
                ),
                _node("active", "1.0.0", []),
                _node("disabled", "1.0.0", []),
                _node("devtool", "1.0.0", []),
            ],
        )
    )

    result, evidence = judge_graph(
        graph,
        case_by_name("library-scenario"),
        AS_CONSUMER,
        GraphInputs(archives={}, repository="", expect_candidate=False),
    )

    assert result.status == "pass", result.message
    assert result.graph == evidence.graph, "the result carries the evidence graph"
    recorded = typ.cast("dict[str, object]", result.graph)
    assert recorded["root"] == "id:root@0.0.0", recorded["root"]
    packages = typ.cast("list[dict[str, object]]", recorded["packages"])
    names = [typ.cast("str", package["name"]) for package in packages]
    assert names == ["active", "devtool", "disabled", "root"], names
    edges = _root_edges(recorded)
    assert edges["active"]["active"] is True, edges["active"]
    assert edges["disabled"]["active"] is False, edges["disabled"]
    assert edges["disabled"]["kinds"] == [{"kind": None, "target": None}], edges[
        "disabled"
    ]
    assert edges["devtool"]["active"] is False, edges["devtool"]
    assert edges["devtool"]["kinds"] == [{"kind": "dev", "target": None}], edges[
        "devtool"
    ]


def test_report_records_cargo_versions_and_graph_round_trip(tmp_path: Path) -> None:
    """The written report keeps Cargo versions and each verdict's graph."""
    package_dir = release_candidate_dir(tmp_path / "repo", tmp_path / "package")
    candidate = inspect_package_dir(tmp_path / "repo", package_dir)
    graph = typ.cast(
        "dict[str, object]",
        judge_graph(
            parse_metadata(
                _meta(
                    [_pkg("root", "0.0.0", "1.88")],
                    [_node("root", "0.0.0", [])],
                )
            ),
            case_by_name("library-scenario"),
            AS_CONSUMER,
            GraphInputs(archives={}, repository="", expect_candidate=False),
        )[0].graph,
    )
    executions = {
        case.name: CaseExecution(
            verdict=RunResult(
                case=case.name,
                mode="2",
                policy="allow",
                floor=case.floor,
                status="pass",
                graph=graph,
            ),
            control=RunResult(
                case=case.name,
                mode="3",
                policy="fallback",
                floor=case.floor,
                status="pass",
                stage="graph-only",
            ),
        )
        for case in required_cases()
    }
    report = build_report(
        candidate,
        executions,
        ReportHeader(
            revision="abc123",
            target="x86_64-unknown-linux-gnu",
            rustc_versions=TOOLCHAINS,
            cargo_versions=CARGO_VERSIONS,
        ),
    )

    document = report.to_json()

    assert document["cargo_versions"] == CARGO_VERSIONS, document["cargo_versions"]
    cases = typ.cast("list[dict[str, object]]", document["cases"])
    verdict = typ.cast("dict[str, object]", cases[0]["verdict"])
    assert verdict["graph"] == graph, "the verdict's complete graph is serialized"
    path = tmp_path / "report.json"
    write_report(path, report)
    assert load_report(path) == document, "the report round-trips through JSON"
