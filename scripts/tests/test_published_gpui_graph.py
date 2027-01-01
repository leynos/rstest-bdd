"""Unit tests for the pure published-GPUI component graph query."""

import copy
import itertools
import typing as typ

import pytest
from hypothesis import given
from hypothesis import strategies as st
from published_gpui_graph import component_graph_violations

CRATES_IO_SOURCE = "registry+https://github.com/rust-lang/crates.io-index"
GPUI_PACKAGE_ID = "gpui@0.3.0"
COMPONENT_PACKAGE_ID = "gpui-component@1.0.0"
FORBIDDEN_CHAIN = (
    "stacker",
    "stacksafe",
    "stacksafe-macro",
    "proc-macro-error2",
    "proc-macro-error-attr2",
)


def _component_version(major: int, minor: int) -> str:
    """Render a GPUI component version at or above the 1.0.0 floor."""
    return f"1.{major}.{minor}"


GPUI_03_VERSION = st.from_regex(r"0\.3\.[0-9]+", fullmatch=True)
GPUI_OTHER_VERSION = st.sampled_from(["0.2.2", "0.4.0", "1.0.0"])
GPUI_SOURCE = st.sampled_from([
    CRATES_IO_SOURCE,
    "git+https://example.invalid/gpui",
    None,
])
COMPONENT_VERSION = st.builds(
    _component_version,
    st.integers(min_value=0, max_value=9),
    st.integers(min_value=0, max_value=9),
)
COMPONENT_BELOW_FLOOR = st.sampled_from(["0.9.0", "0.0.1", "0.99.99"])


class PackageRecord(typ.TypedDict):
    """One minimal package record in a synthetic metadata document."""

    id: str
    name: str
    version: str
    source: str | None


class DependencyRecord(typ.TypedDict):
    """One resolved dependency edge in a synthetic metadata document."""

    name: str
    pkg: str


class ResolveNodeRecord(typ.TypedDict, total=False):
    """One resolve node in a synthetic metadata document."""

    id: str
    deps: list[DependencyRecord]
    features: list[str]


class ResolveRecord(typ.TypedDict):
    """The resolve object of a synthetic metadata document."""

    root: str
    nodes: list[ResolveNodeRecord]


class MetadataRecord(typ.TypedDict):
    """A synthetic metadata document shaped like `cargo metadata` output."""

    packages: list[PackageRecord]
    resolve: ResolveRecord


def _package(
    name: str,
    version: str,
    source: str | None = CRATES_IO_SOURCE,
) -> PackageRecord:
    """Build one minimal metadata package record."""
    return {
        "id": f"{name}@{version}",
        "name": name,
        "version": version,
        "source": source,
    }


def _metadata() -> MetadataRecord:
    """Build a valid component consumer metadata document."""
    packages: list[PackageRecord] = [
        _package("published-gpui-e2e-fixture", "0.0.0", None),
        _package("rstest-bdd-harness-gpui", "0.7.0", None),
        _package("gpui-component", "1.0.0"),
        _package("gpui", "0.3.0"),
        _package("gpui-base", "1.2.0"),
    ]
    resolve: ResolveRecord = {
        "root": "published-gpui-e2e-fixture@0.0.0",
        "nodes": [
            {
                "id": "published-gpui-e2e-fixture@0.0.0",
                "deps": [
                    {
                        "name": "rstest-bdd-harness-gpui",
                        "pkg": "rstest-bdd-harness-gpui@0.7.0",
                    },
                    {"name": "gpui-component", "pkg": "gpui-component@1.0.0"},
                ],
            },
            {
                "id": "rstest-bdd-harness-gpui@0.7.0",
                "deps": [{"name": "gpui", "pkg": "gpui@0.3.0"}],
            },
            {
                "id": "gpui-component@1.0.0",
                "deps": [
                    {"name": "gpui", "pkg": "gpui@0.3.0"},
                    {"name": "gpui-base", "pkg": "gpui-base@1.2.0"},
                ],
            },
            {"id": "gpui@0.3.0", "deps": [], "features": ["default", "test-support"]},
            {"id": "gpui-base@1.2.0", "deps": []},
        ],
    }
    return {"packages": packages, "resolve": resolve}


def test_valid_component_graph_has_no_violations() -> None:
    """The baseline component graph satisfies every contract."""
    violations = component_graph_violations(_metadata())
    assert not violations, f"the baseline component graph failed: {violations}"


def test_duplicate_gpui_node_is_rejected() -> None:
    """A second GPUI node is reported with both versions."""
    metadata = _metadata()
    metadata["packages"].append(_package("gpui", "0.2.2", None))
    violations = component_graph_violations(metadata)
    assert any("expected one `gpui` package" in v for v in violations), violations


def test_legacy_chain_is_rejected() -> None:
    """A stacksafe dependency is reported as forbidden."""
    metadata = _metadata()
    metadata["packages"].append(_package("stacksafe", "1.0.0"))
    violations = component_graph_violations(metadata)
    assert any("stacksafe" in v for v in violations), violations


def test_gpui_without_test_support_is_rejected() -> None:
    """The GPUI node must enable test-support."""
    metadata = _metadata()
    for node in metadata["resolve"]["nodes"]:
        if node["id"] == "gpui@0.3.0":
            node["features"] = ["default"]
    violations = component_graph_violations(metadata)
    assert any("test-support" in v for v in violations), violations


def test_gpui_with_stacker_is_rejected() -> None:
    """The GPUI node must not enable stacker."""
    metadata = _metadata()
    for node in metadata["resolve"]["nodes"]:
        if node["id"] == "gpui@0.3.0":
            node["features"] = ["default", "test-support", "stacker"]
    violations = component_graph_violations(metadata)
    assert any("stacker" in v for v in violations), violations


def test_component_not_reaching_gpui_is_rejected() -> None:
    """The component must reach the single GPUI node."""
    metadata = copy.deepcopy(_metadata())
    for node in metadata["resolve"]["nodes"]:
        if node["id"] == "gpui-component@1.0.0":
            node["deps"] = [{"name": "gpui-base", "pkg": "gpui-base@1.2.0"}]
    violations = component_graph_violations(metadata)
    assert any("component does not reach" in v for v in violations), violations


def test_non_07_harness_is_rejected() -> None:
    """A stale staged harness version is reported."""
    metadata = _metadata()
    for package in metadata["packages"]:
        if package["name"] == "rstest-bdd-harness-gpui":
            package["version"] = "0.6.1"
    violations = component_graph_violations(metadata)
    assert any("staged harness must be 0.7.0" in v for v in violations), violations


@pytest.mark.parametrize(
    ("field", "value", "expected"),
    [
        ("version", "0.2.2", "gpui must be 0.3.x"),
        ("source", "git+https://example.invalid/gpui", "gpui must come from crates.io"),
    ],
)
def test_bad_gpui_node_is_rejected(field: str, value: str, expected: str) -> None:
    """A non-0.3 or non-registry GPUI node fails validation."""
    metadata = _metadata()
    for package in metadata["packages"]:
        if package["name"] == "gpui":
            if field == "version":
                package["version"] = value
            else:
                package["source"] = value
    violations = component_graph_violations(metadata)
    assert any(expected in v for v in violations), violations


def test_component_from_alternate_registry_is_rejected() -> None:
    """An alternate-registry component source is not crates.io."""
    metadata = _metadata()
    for package in metadata["packages"]:
        if package["name"] == "gpui-component":
            package["source"] = "registry+https://example.invalid/alternate-index"
    violations = component_graph_violations(metadata)
    assert any("gpui-component must come from crates.io" in v for v in violations), (
        violations
    )


def _with_component_version(version: str) -> MetadataRecord:
    """Return valid metadata whose component package carries *version*."""
    metadata = _metadata()
    for package in metadata["packages"]:
        if package["name"] == "gpui-component":
            package["version"] = version
    return metadata


def test_component_below_version_floor_is_rejected() -> None:
    """A pre-1.0 component version is reported."""
    violations = component_graph_violations(_with_component_version("0.9.0"))
    assert any("gpui-component must be >= 1.0.0" in v for v in violations), violations


def test_fixture_not_reaching_gpui_is_rejected() -> None:
    """The fixture must reach the single GPUI node through the harness."""
    metadata = copy.deepcopy(_metadata())
    for node in metadata["resolve"]["nodes"]:
        if node["id"] == "published-gpui-e2e-fixture@0.0.0":
            node["deps"] = []
    violations = component_graph_violations(metadata)
    assert any("fixture does not reach" in v for v in violations), violations


def test_stacker_package_is_rejected() -> None:
    """A resolved stacker package is forbidden."""
    metadata = _metadata()
    metadata["packages"].append(_package("stacker", "0.1.0"))
    violations = component_graph_violations(metadata)
    assert any("`stacker`" in v for v in violations), violations


def test_malformed_packages_array_is_rejected() -> None:
    """Metadata without a packages array is reported."""
    violations = component_graph_violations({"packages": {}})
    assert violations == ["metadata must contain a packages array"], violations


def _set_gpui_identity(
    metadata: MetadataRecord, version: str, source: str | None
) -> None:
    """Rewrite the GPUI package record and its matching resolve node id."""
    new_id = f"gpui@{version}"
    for package in metadata["packages"]:
        if package["name"] == "gpui":
            package["id"] = new_id
            package["version"] = version
            package["source"] = source
    _rewire_gpui_node(metadata, new_id)


def _rewire_gpui_node(metadata: MetadataRecord, new_id: str) -> None:
    """Point the GPUI resolve node and its incoming edges at *new_id*."""
    for node in metadata["resolve"]["nodes"]:
        if node.get("id") == GPUI_PACKAGE_ID:
            node["id"] = new_id
        _rewire_gpui_dependency(node, new_id)


def _rewire_gpui_dependency(node: ResolveNodeRecord, new_id: str) -> None:
    """Rewrite a dependency edge that targets the original GPUI id."""
    for dep in node.get("deps", []):
        if dep["pkg"] == GPUI_PACKAGE_ID:
            dep["pkg"] = new_id


@given(version=GPUI_03_VERSION, source=GPUI_SOURCE)
def test_generated_gpui_version_and_source_only_pass_for_03_crates_io(
    version: str, source: str | None
) -> None:
    """Only crates.io-sourced GPUI 0.3.x versions satisfy the identity contract."""
    metadata = _metadata()
    _set_gpui_identity(metadata, version, source)
    violations = component_graph_violations(metadata)

    if source == CRATES_IO_SOURCE:
        assert not violations, (
            f"crates.io gpui {version} should satisfy the graph contract: {violations}"
        )
    else:
        assert any("must come from crates.io" in v for v in violations), violations


@given(version=GPUI_OTHER_VERSION, source=GPUI_SOURCE)
def test_generated_non_03_gpui_versions_are_rejected(
    version: str, source: str | None
) -> None:
    """A generated GPUI version outside 0.3.x is always reported."""
    metadata = _metadata()
    _set_gpui_identity(metadata, version, source)
    violations = component_graph_violations(metadata)

    assert any("gpui must be 0.3.x" in v for v in violations), violations


@given(version=COMPONENT_VERSION)
def test_generated_component_versions_above_the_floor_are_accepted(
    version: str,
) -> None:
    """Any 1.x component version meets the 1.0.0 floor."""
    violations = component_graph_violations(_with_component_version(version))

    assert not violations, f"component {version} should be accepted: {violations}"


@given(version=COMPONENT_BELOW_FLOOR)
def test_generated_component_versions_below_the_floor_are_rejected(
    version: str,
) -> None:
    """A pre-1.0 or pre-release component version fails the floor."""
    violations = component_graph_violations(_with_component_version(version))

    assert any("gpui-component must be >= 1.0.0" in v for v in violations), violations


def _chain_metadata(chain: list[str]) -> MetadataRecord:
    """Build a component-to-GPUI chain through generated intermediate names."""
    metadata = copy.deepcopy(_metadata())
    ids = [
        COMPONENT_PACKAGE_ID,
        *(f"{name}@1.0.0" for name in chain),
        GPUI_PACKAGE_ID,
    ]
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    for name in chain:
        metadata["packages"].append(_package(name, "1.0.0"))
        nodes[f"{name}@1.0.0"] = {"id": f"{name}@1.0.0", "deps": []}
    for start, end in itertools.pairwise(ids):
        nodes[start]["deps"] = [{"name": end.rpartition("@")[0], "pkg": end}]
    metadata["resolve"]["nodes"] = list(nodes.values())
    return metadata


CHAIN_NAMES = st.lists(
    st.sampled_from(["aux-a", "aux-b", "aux-c"]),
    min_size=1,
    max_size=3,
    unique=True,
)


@given(chain=CHAIN_NAMES)
def test_generated_chain_without_forbidden_packages_is_accepted(
    chain: list[str],
) -> None:
    """A generated intermediate chain keeps the graph valid and reachable."""
    violations = component_graph_violations(_chain_metadata(chain))

    assert not violations, f"chain {chain} should be accepted: {violations}"


@given(
    chain=CHAIN_NAMES,
    forbidden=st.sampled_from(FORBIDDEN_CHAIN),
    position=st.integers(min_value=0, max_value=4),
)
def test_generated_reachable_forbidden_package_is_named(
    chain: list[str], forbidden: str, position: int
) -> None:
    """A forbidden package inserted on a reachable chain is named."""
    mutated = list(chain)
    mutated[position % len(mutated)] = forbidden
    violations = component_graph_violations(_chain_metadata(mutated))

    assert any(f"`{forbidden}`" in v for v in violations), violations
