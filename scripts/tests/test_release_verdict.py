"""Graph verdicts for library, adapter and CLI cases.

These tests exercise the decisions the runners make before compiling: first-
party source and version mismatches, the forbidden-package contract, the CLI's
required packages and the floor verdict. The pre-fix graphs (unbounded
``cargo-platform`` and the CLI missing ``ortho_config``) are the negative
controls that show the same code rejects them by name.
"""

import typing as typ

import pytest
from release_archives import inspect_archive
from release_candidate_support import ManifestSpec, write_crate
from release_cases import case_by_name, cli_case
from release_consumer import AS_CONSUMER, CONTROL
from release_graph_support import _meta, _node, _pkg
from release_metadata import parse_metadata
from release_verdict import GraphInputs, judge_cli_graph, judge_graph

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_archives import ArchiveRecord
    from release_graph import CargoGraph

CRATES_IO = "sparse+https://index.crates.io/"
CANDIDATE_REPO = "git+file:///candidates#0123456789abcdef"


def _inputs(
    *,
    archives: cabc.Mapping[str, ArchiveRecord] | None = None,
    repository: str = "",
    expect_candidate: bool = False,
    control: bool = False,
) -> GraphInputs:
    """Return graph inputs with the test's defaults."""
    return GraphInputs(
        archives=archives or {},
        repository=repository,
        expect_candidate=expect_candidate,
        control=control,
    )


def _archive(tmp_path: Path, name: str, version: str = "0.7.0") -> ArchiveRecord:
    """Return an archive record for *name* at *version*."""
    directory = tmp_path / f"archives-{name}-{version}"
    return inspect_archive(write_crate(directory, ManifestSpec(name, version)))


def _library_graph(
    packages: list[dict[str, object]],
    nodes: list[dict[str, object]],
    root_name: str | None = None,
) -> CargoGraph:
    """Parse a synthetic metadata document."""
    return parse_metadata(_meta(packages, nodes), root_name)


@pytest.mark.parametrize(
    ("resolved_version", "expected_status", "expected_message"),
    [
        ("0.7.1", "fail", "rstest-bdd resolved to 0.7.1"),
        ("0.7.0", "pass", ""),
    ],
    ids=["later-version", "exact-version"],
)
def test_registry_mode_requires_exact_first_party_version(
    tmp_path: Path,
    resolved_version: str,
    expected_status: str,
    expected_message: str,
) -> None:
    """A registry resolve must select the exact qualified first-party version."""
    graph = _library_graph(
        [
            _pkg("library-scenario", "0.0.0", "1.88"),
            _pkg("rstest-bdd", resolved_version, "1.88", {"source": CRATES_IO}),
        ],
        [
            _node(
                "library-scenario",
                "0.0.0",
                [("rstest-bdd", [(None, None)])],
                {"versions": {"rstest-bdd": resolved_version}},
            ),
            _node("rstest-bdd", resolved_version, []),
        ],
    )
    archives = {"rstest-bdd": _archive(tmp_path, "rstest-bdd")}

    result, _ = judge_graph(
        graph,
        case_by_name("library-scenario"),
        AS_CONSUMER,
        _inputs(archives=archives),
    )

    assert result.status == expected_status, result.message
    if expected_message:
        assert expected_message in result.message, result.message
        assert "qualified version is 0.7.0" in result.message, result.message


def test_pre_fix_graph_is_rejected_naming_cargo_platform(tmp_path: Path) -> None:
    """The pre-fix resolver-2 graph with cargo-platform 0.3.5 is rejected."""
    graph = _library_graph(
        [
            _pkg("library-scenario", "0.0.0", "1.88"),
            _pkg("rstest-bdd", "0.7.0", "1.88", {"source": CANDIDATE_REPO}),
            _pkg("rstest", "0.26.1", "1.80", {"source": CRATES_IO}),
            _pkg("cargo-platform", "0.3.5", "1.97", {"source": CRATES_IO}),
        ],
        [
            _node(
                "library-scenario",
                "0.0.0",
                [
                    ("rstest-bdd", [(None, None)]),
                    ("rstest", [(None, None)]),
                ],
                {"versions": {"rstest-bdd": "0.7.0", "rstest": "0.26.1"}},
            ),
            _node(
                "rstest-bdd",
                "0.7.0",
                [("rstest", [(None, None)])],
                {"versions": {"rstest": "0.26.1"}},
            ),
            _node(
                "rstest",
                "0.26.1",
                [("cargo-platform", [(None, None)])],
                {"versions": {"cargo-platform": "0.3.5"}},
            ),
            _node("cargo-platform", "0.3.5", []),
        ],
    )
    archives = {"rstest-bdd": _archive(tmp_path, "rstest-bdd")}

    result, _ = judge_graph(
        graph,
        case_by_name("library-scenario"),
        AS_CONSUMER,
        _inputs(
            archives=archives, repository="file:///candidates", expect_candidate=True
        ),
    )

    assert result.status == "fail", result
    assert "cargo-platform 0.3.5 (1.97)" in result.message, result.message
    assert "rstest 0.26.1 -> cargo-platform 0.3.5" in result.message, result.message


def test_control_skips_only_the_floor_verdict(tmp_path: Path) -> None:
    """The resolver-3 control passes with graph-only stage despite a high floor."""
    graph = _library_graph(
        [
            _pkg("library-scenario", "0.0.0", "1.88"),
            _pkg("rstest-bdd", "0.7.0", "1.88", {"source": CRATES_IO}),
            _pkg("gherkin", "0.14.0", "1.99", {"source": CRATES_IO}),
        ],
        [
            _node(
                "library-scenario",
                "0.0.0",
                [("rstest-bdd", [(None, None)])],
                {"versions": {"rstest-bdd": "0.7.0"}},
            ),
            _node(
                "rstest-bdd",
                "0.7.0",
                [("gherkin", [(None, None)])],
                {"versions": {"gherkin": "0.14.0"}},
            ),
            _node("gherkin", "0.14.0", []),
        ],
    )
    archives = {"rstest-bdd": _archive(tmp_path, "rstest-bdd")}

    verdict, _ = judge_graph(
        graph,
        case_by_name("library-scenario"),
        AS_CONSUMER,
        _inputs(archives=archives),
    )
    control, _ = judge_graph(
        graph,
        case_by_name("library-scenario"),
        CONTROL,
        _inputs(archives=archives, control=True),
    )

    assert verdict.status == "fail", verdict.message
    assert control.status == "pass", control.message
    assert control.stage == "graph-only", control.stage


def _cli_graph(package_names: tuple[str, ...]) -> CargoGraph:
    """Return a CLI graph rooted at ``cargo-bdd`` reaching *package_names*."""
    packages = [_pkg("cargo-bdd", "0.7.0", "1.89")]
    packages.extend(_pkg(name, "0.7.0", "1.88") for name in package_names)
    nodes = [
        _node(
            "cargo-bdd",
            "0.7.0",
            [(name, [(None, None)]) for name in package_names],
            {"versions": dict.fromkeys(package_names, "0.7.0")},
        ),
        *(_node(name, "0.7.0", []) for name in package_names),
    ]
    return _library_graph(packages, nodes, root_name="cargo-bdd")


def test_cli_graph_missing_ortho_config_is_rejected() -> None:
    """The CLI graph must reach ``ortho_config`` as well as the harness."""
    graph = _cli_graph(("rstest-bdd-harness",))

    result, _ = judge_cli_graph(
        graph,
        cli_case(),
        AS_CONSUMER,
        _inputs(),
    )

    assert result.status == "fail", result
    assert "misses required packages: ortho_config" in result.message, result.message


def test_cli_graph_including_ortho_config_passes() -> None:
    """A CLI graph reaching both required packages passes the check."""
    graph = _cli_graph(("ortho_config", "rstest-bdd-harness"))

    result, _ = judge_cli_graph(
        graph,
        cli_case(),
        AS_CONSUMER,
        _inputs(),
    )

    assert result.status == "pass", result.message
