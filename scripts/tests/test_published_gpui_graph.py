"""Unit tests for the pure published-GPUI component graph query."""

import copy

import pytest
from published_gpui_graph import component_graph_violations


def _package(
    name: str,
    version: str,
    source: str | None = "registry+https://github.com/rust-lang/crates.io-index",
) -> dict[str, object]:
    """Build one minimal metadata package record."""
    return {
        "id": f"{name}@{version}",
        "name": name,
        "version": version,
        "source": source,
    }


def _metadata() -> dict[str, object]:
    """Build a valid component consumer metadata document."""
    packages = [
        _package("published-gpui-e2e-fixture", "0.0.0", None),
        _package("rstest-bdd-harness-gpui", "0.7.0", None),
        _package("gpui-component", "1.0.0"),
        _package("gpui", "0.3.0"),
        _package("gpui-base", "1.2.0"),
    ]
    resolve = {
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
            package[field] = value
    violations = component_graph_violations(metadata)
    assert any(expected in v for v in violations), violations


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
