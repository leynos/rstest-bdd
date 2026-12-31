"""Graph contract: library graphs avoid the CLI; the CLI graph includes it.

Active reachability decides the floor verdict. A library or adapter graph must
never reach ``cargo-bdd`` or ``ortho_config``, while the CLI graph must reach
``ortho_config`` and the harness. Optional unactivated dependencies (``dep:``
without an enabled feature) and the never-active ``cfg(any())`` requirements
are resolved into the lockfile but are not compiled, so they are not active.
"""

import json
import typing as typ

from release_graph import CargoGraph
from release_graph_support import _meta, _node, _pkg
from release_metadata import parse_metadata, too_new_active

if typ.TYPE_CHECKING:
    import collections.abc as cabc


def _compressor_graph(enabled: cabc.Sequence[str]) -> CargoGraph:
    """Build a graph where *enabled* selects features of an optional dep."""
    return parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "compressor",
                    "1.2.0",
                    "1.80",
                    {
                        "optional": ("sirocco",),
                        "features": {
                            "sirocco": ["dep:sirocco"],
                            "runtime_detection": ["sirocco?/std"],
                        },
                    },
                ),
                _pkg("sirocco", "0.4.3", "1.89"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("compressor", [(None, None)])],
                    {"versions": {"compressor": "1.2.0"}},
                ),
                _node(
                    "compressor",
                    "1.2.0",
                    [("sirocco", [(None, None)])],
                    {"features": list(enabled), "versions": {"sirocco": "0.4.3"}},
                ),
                _node("sirocco", "0.4.3", []),
            ],
        )
    )


def test_weak_feature_item_does_not_activate_optional_dependency() -> None:
    """A weak ``key?/feature`` item only forwards once *key* is active."""
    weak_only = _compressor_graph(["runtime_detection"])
    assert not weak_only.active_paths("sirocco"), (
        "a weak feature item alone must not compile the dependency"
    )
    assert not too_new_active(weak_only, "1.88"), "no offender from a weak item"

    strong = _compressor_graph(["sirocco", "runtime_detection"])
    assert strong.active_paths("sirocco"), "dep:sirocco activates the dependency"
    assert [o["name"] for o in too_new_active(strong, "1.88")] == ["sirocco"], (
        "the strongly activated dependency is reported"
    )


def test_library_graph_never_reaches_cli_or_ortho_config() -> None:
    """A library consumer graph excludes cargo-bdd and ortho_config."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("lib-case", "0.0.0", "1.88"),
                _pkg("rstest-bdd", "0.7.0", "1.88"),
                _pkg("rstest-bdd-harness", "0.7.0", "1.88"),
            ],
            [
                _node(
                    "lib-case",
                    "0.0.0",
                    [
                        ("rstest-bdd", [(None, None)]),
                        ("rstest-bdd-harness", [(None, None)]),
                    ],
                ),
                _node("rstest-bdd", "0.7.0", [("rstest-bdd-harness", [(None, None)])]),
                _node("rstest-bdd-harness", "0.7.0", []),
            ],
        )
    )

    assert not graph.active_paths("cargo-bdd"), "library graph must not reach cargo-bdd"
    assert not graph.active_paths("ortho_config"), (
        "library graph must not reach ortho_config"
    )
    assert graph.active_paths("rstest-bdd"), "the library root is reachable"


def test_cli_graph_includes_ortho_config_and_harness() -> None:
    """The CLI graph reaches its real configuration dependency."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("cargo-bdd", "0.7.0", "1.89"),
                _pkg("ortho_config", "0.12.0", "1.75"),
                _pkg("rstest-bdd-harness", "0.7.0", "1.88"),
            ],
            [
                _node(
                    "cargo-bdd",
                    "0.7.0",
                    [
                        ("ortho_config", [(None, None)]),
                        ("rstest-bdd-harness", [(None, None)]),
                    ],
                    {
                        "versions": {
                            "ortho_config": "0.12.0",
                            "rstest-bdd-harness": "0.7.0",
                        }
                    },
                ),
                _node("ortho_config", "0.12.0", []),
                _node("rstest-bdd-harness", "0.7.0", []),
            ],
        ),
        root_name="cargo-bdd",
    )

    assert graph.active_paths("ortho_config"), "CLI graph must include ortho_config"
    assert graph.active_paths("rstest-bdd-harness"), (
        "CLI graph must include the harness"
    )


def test_never_active_cfg_dependency_adds_no_compiled_edge() -> None:
    """A ``cfg(any())`` requirement constrains resolution but is not active."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg("candidate", "0.7.0", "1.88"),
                _pkg("cargo-platform", "0.3.2", "1.82"),
                _pkg("cargo-platform-new", "0.3.5", "1.97"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [
                        ("candidate", [(None, None)]),
                    ],
                ),
                _node(
                    "candidate",
                    "0.7.0",
                    [
                        ("cargo-platform", [(None, "cfg(any())")]),
                        ("cargo-platform-new", [(None, "cfg(any())")]),
                    ],
                    {
                        "versions": {
                            "cargo-platform": "0.3.2",
                            "cargo-platform-new": "0.3.5",
                        }
                    },
                ),
                _node("cargo-platform", "0.3.2", []),
                _node("cargo-platform-new", "0.3.5", []),
            ],
        )
    )

    assert graph.active_paths("cargo-platform") == [], (
        "never-active edge is not reachable"
    )
    assert not too_new_active(graph, "1.88"), (
        "a never-active too-new package is not an offender"
    )


def test_inactive_optional_dependency_is_not_an_offender() -> None:
    """Resolved optional dependency without its feature is not compiled."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "compressor",
                    "1.2.0",
                    "1.80",
                    {
                        "optional": ("sirocco",),
                        "features": {"with_sirocco": ["dep:sirocco"]},
                    },
                ),
                _pkg("sirocco", "0.4.3", "1.89"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("compressor", [(None, None)])],
                    {"versions": {"compressor": "1.2.0"}},
                ),
                _node(
                    "compressor",
                    "1.2.0",
                    [("sirocco", [(None, None)])],
                    {"features": ["any_impl"], "versions": {"sirocco": "0.4.3"}},
                ),
                _node("sirocco", "0.4.3", []),
            ],
        )
    )

    assert graph.active_paths("compressor"), "the non-optional root edge is active"
    assert not too_new_active(graph, "1.88"), "inactive optional dep is not active"


def test_enabled_optional_dependency_becomes_an_offender() -> None:
    """The same optional dependency is an offender once its feature is enabled."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg(
                    "compressor",
                    "1.2.0",
                    "1.80",
                    {
                        "optional": ("sirocco",),
                        "features": {"with_sirocco": ["dep:sirocco"]},
                    },
                ),
                _pkg("sirocco", "0.4.3", "1.89"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("compressor", [(None, None)])],
                    {"versions": {"compressor": "1.2.0"}},
                ),
                _node(
                    "compressor",
                    "1.2.0",
                    [("sirocco", [(None, None)])],
                    {"features": ["with_sirocco"], "versions": {"sirocco": "0.4.3"}},
                ),
                _node("sirocco", "0.4.3", []),
            ],
        )
    )

    offenders = too_new_active(graph, "1.88")
    assert [o["name"] for o in offenders] == ["sirocco"], offenders
    assert offenders[0]["path"][-1] == "sirocco 0.4.3", offenders[0]["path"]


def test_implicit_optional_dependency_feature_is_enabled_by_name() -> None:
    """Cargo's implicit ``name`` feature enables an optional dependency."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg("compressor", "1.2.0", "1.80", {"optional": ("sirocco",)}),
                _pkg("sirocco", "0.4.3", "1.89"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [("compressor", [(None, None)])],
                    {"versions": {"compressor": "1.2.0"}},
                ),
                _node(
                    "compressor",
                    "1.2.0",
                    [("sirocco", [(None, None)])],
                    {"features": ["sirocco"], "versions": {"sirocco": "0.4.3"}},
                ),
                _node("sirocco", "0.4.3", []),
            ],
        )
    )

    offenders = too_new_active(graph, "1.88")
    assert [o["name"] for o in offenders] == ["sirocco"], offenders


def test_build_dependency_edge_is_active_but_dev_edge_is_not() -> None:
    """Build scripts are compiled; dev-dependencies are not."""
    graph = parse_metadata(
        _meta(
            [
                _pkg("root", "0.0.0", "1.88"),
                _pkg("builder", "0.7.0", "1.88"),
                _pkg("devtool", "0.7.0", "1.99"),
            ],
            [
                _node(
                    "root",
                    "0.0.0",
                    [
                        ("builder", [("build", None)]),
                        ("devtool", [("dev", None)]),
                    ],
                    {
                        "versions": {
                            "builder": "0.7.0",
                            "devtool": "0.7.0",
                        }
                    },
                ),
                _node("builder", "0.7.0", []),
                _node("devtool", "0.7.0", []),
            ],
        )
    )

    assert graph.active_paths("builder"), "build-dependency edges are compiled"
    assert not graph.active_paths("devtool"), "dev-dependency edges are excluded"
    assert not too_new_active(graph, "1.88"), "dev-only offender is ignored"


def test_virtual_workspace_root_resolves_by_name() -> None:
    """A virtual workspace's null ``resolve.root`` is resolved from *root_name*."""
    packages = [_pkg("cargo-bdd", "0.7.0", "1.89"), _pkg("ortho_config", "0.12.0")]
    nodes = [
        _node("cargo-bdd", "0.7.0", [("ortho_config", [(None, None)])]),
        _node("ortho_config", "0.12.0", []),
    ]
    document = json.dumps({
        "packages": packages,
        "resolve": {"root": None, "nodes": nodes},
    })

    graph = parse_metadata(document, "cargo-bdd")

    assert isinstance(graph, CargoGraph), "a graph is returned"
    assert graph.packages[graph.root].name == "cargo-bdd", graph.root
