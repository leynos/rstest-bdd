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
from release_metadata import parse_metadata, too_new_active

if typ.TYPE_CHECKING:
    import collections.abc as cabc


def _meta(packages: list[dict[str, object]], nodes: list[dict[str, object]]) -> str:
    """Render a ``cargo metadata`` document with a resolve section."""
    return json.dumps({
        "packages": packages,
        "resolve": {"root": packages[0]["id"] if packages else None, "nodes": nodes},
    })


def _pkg(
    name: str,
    version: str,
    rust_version: str | None = None,
    spec: dict[str, object] | None = None,
) -> dict[str, object]:
    """Build one package record.

    ``spec`` may carry ``optional`` dependency names and ``features`` in
    Cargo metadata's package feature table shape. Optional dependencies
    without an explicit ``dep:name`` entry get Cargo's implicit feature of the
    same name.

    Returns
    -------
    dict[str, object]
        The package record.
    """
    options = spec or {}
    raw_features = options.get("features")
    raw_optional = options.get("optional")
    features = (
        typ.cast("cabc.Mapping[str, cabc.Sequence[str]]", raw_features)
        if isinstance(raw_features, dict)
        else {}
    )
    optional = (
        typ.cast("cabc.Sequence[str]", raw_optional)
        if isinstance(raw_optional, (list, tuple, set, frozenset))
        else ()
    )
    table = {feature: list(items) for feature, items in features.items()}
    for dep in optional:
        if not any(f"dep:{dep}" in items for items in table.values()):
            table.setdefault(dep, []).append(f"dep:{dep}")
    return {
        "id": f"id:{name}@{version}",
        "name": name,
        "version": version,
        "rust_version": rust_version,
        "dependencies": [{"name": dep, "optional": True} for dep in optional],
        "features": table,
    }


def _node(
    name: str,
    version: str,
    deps: cabc.Sequence[tuple[str, cabc.Sequence[tuple[str | None, str | None]]]],
    spec: dict[str, object] | None = None,
) -> dict[str, object]:
    """Build one resolve node from ``(target package name, kinds)`` pairs."""
    options = spec or {}
    versions = options.get("versions")
    known: dict[str, str] = dict(versions) if isinstance(versions, dict) else {}
    features = options.get("features")
    feature_list = list(features) if isinstance(features, (list, tuple)) else []
    return {
        "id": f"id:{name}@{version}",
        "features": feature_list,
        "deps": [
            {
                "name": target,
                "pkg": f"id:{target}@{known.get(target, '0.7.0')}",
                "dep_kinds": [{"kind": kind, "target": cfg} for kind, cfg in kinds],
            }
            for target, kinds in deps
        ],
    }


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
