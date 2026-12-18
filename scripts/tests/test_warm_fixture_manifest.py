"""Trybuild manifest-generation and validation contract tests."""

import tomllib
import typing as typ
from pathlib import Path

import pytest
from warm_fixture_errors import WarmupError
from warm_fixture_manifest import (
    MAIN_RS_BYTES,
    TrybuildInput,
    load_manifest,
    render_trybuild_manifest,
)
from warm_fixture_manifest_validation import validate_generated_manifest
from warm_fixture_recipes_trybuild import TRYBUILD_PACKAGES, trybuild_inputs

if typ.TYPE_CHECKING:
    import collections.abc as cabc

REPO_ROOT = Path(__file__).resolve().parents[2]
_TRYBUILD_DEPENDENCY = '[dependencies.trybuild]\nversion = "1"\n\n[dependencies.serde]'
_RELATIVE_LOCAL = '[dependencies.local]\npath = "relative/'
_TARGET_DEV_DEPENDENCY = (
    '[target."cfg(unix)".dev-dependencies.extra]\nversion = "1"\n\n[workspace]'
)
_EXPECTED_PACKAGE = {
    "name": "demo-tests",
    "version": "0.0.0",
    "edition": "2021",
    "publish": False,
}


def _dict(value: object) -> dict[str, object]:
    """Narrow a parsed TOML value to a string-keyed mapping."""
    assert isinstance(value, dict), f"expected a mapping, got {value!r}"
    return {str(key): item for key, item in value.items()}


def _nested(value: object) -> dict[str, dict[str, object]]:
    """Narrow a mapping whose values are dependency mappings."""
    return {key: _dict(item) for key, item in _dict(value).items()}


def _write_synthetic_workspace(root: Path) -> TrybuildInput:
    """Write a workspace and source manifest exercising every rule."""
    source_dir = root / "crates" / "demo"
    source_dir.mkdir(parents=True)
    workspace = root / "Cargo.toml"
    workspace.write_text(
        "\n".join([
            "[workspace]",
            'members = ["crates/demo"]',
            "[workspace.package]",
            'edition = "2021"',
            "[workspace.dependencies]",
            'foo = { version = "1", path = "vendor/foo" }',
            'unused = { version = "1", path = "vendor/unused" }',
            'tused = { version = "1", path = "vendor/tused" }',
            "[workspace.dependencies.trybuild]",
            'version = "1"',
            "[patch.crates-io]",
            'bar = { path = "vendor/bar" }',
            'trybuild = { path = "vendor/trybuild" }',
            "[replace]",
            'baz = { path = "vendor/baz" }',
            'trybuild = { path = "vendor/trybuild" }',
        ]),
        encoding="utf-8",
    )
    manifest = source_dir / "Cargo.toml"
    manifest.write_text(
        "\n".join([
            "[package]",
            'name = "demo"',
            'version = "0.1.0"',
            "edition.workspace = true",
            "[features]",
            'default = ["dep:serde"]',
            'extra = ["dep:serde", "plain"]',
            "[dependencies]",
            'serde = { version = "1", optional = true }',
            'foo = { workspace = true, features = ["x"] }',
            'local = { path = "../local" }',
            'trybuild = "1"',
            "[dev-dependencies]",
            'foo = { workspace = true, features = ["dev"] }',
            "[target.'cfg(unix)'.dependencies]",
            'targetdep = { version = "1", optional = true }',
            "tused = { workspace = true }",
            "[target.'cfg(unix)'.dev-dependencies]",
            'targetdev = { path = "../tdev" }',
        ]),
        encoding="utf-8",
    )
    return TrybuildInput(
        workspace_manifest=workspace,
        source_manifest=manifest,
        source_dir=source_dir,
        project_name="demo-tests",
        has_lib=True,
    )


def test_synthetic_manifest_applies_trybuild_rules(tmp_path: Path) -> None:
    """Dependencies, features, target tables, patches and workspace filter."""
    inputs = _write_synthetic_workspace(tmp_path)
    text = render_trybuild_manifest(inputs)
    validate_generated_manifest(inputs, text)
    generated = tomllib.loads(text)
    assert generated["package"] == _EXPECTED_PACKAGE, (
        "package identity must be generated with the workspace edition"
    )
    assert generated["features"] == {
        "default": ["demo/default", "dep:serde"],
        "extra": ["demo/extra", "dep:serde"],
    }, "only optional dep enables survive and the self prefix is prepended"
    dependencies = _dict(generated["dependencies"])
    assert "trybuild" not in dependencies, "trybuild must be removed"
    assert dependencies["foo"] == {
        "workspace": True,
        "features": ["dev"],
    }, "dev-dependencies override ordinary dependencies"
    assert dependencies["local"] == {
        "path": f"{tmp_path / 'crates' / 'demo' / '..' / 'local'}/",
    }, "relative path dependencies keep the lexical join with a trailing slash"
    assert dependencies["demo"] == {
        "path": f"{tmp_path / 'crates' / 'demo'}/",
        "default-features": False,
    }, "the self library dependency overrides any dev dependency and is absolute"
    targets = _dict(_dict(generated["target"])["cfg(unix)"])
    target_deps = _nested(targets["dependencies"])
    assert target_deps["targetdev"]["path"] == (
        f"{tmp_path / 'crates' / 'demo' / '..' / 'tdev'}/"
    ), "target dev-dependencies merge into target dependencies"
    assert "dev-dependencies" not in targets, "target dev-dependencies must not remain"
    generated_workspace = _dict(generated["workspace"])
    workspace_deps = _nested(generated_workspace["dependencies"])
    assert set(workspace_deps) == {"foo", "tused"}, (
        "workspace dependencies are filtered to inherited uses and drop trybuild"
    )
    assert workspace_deps["foo"]["path"] == f"{tmp_path / 'vendor' / 'foo'}/", (
        "workspace dependency paths are fixed as directories"
    )
    patch = _nested(_dict(generated["patch"])["crates-io"])
    assert "trybuild" not in patch, "workspace patches must drop trybuild"
    assert patch["bar"]["path"] == str(tmp_path / "vendor" / "bar"), (
        "workspace patch paths use a plain join without trailing slash"
    )
    replace = _nested(generated["replace"])
    assert set(replace) == {"baz"}, "workspace replacements must drop trybuild"
    assert replace["baz"]["path"] == str(tmp_path / "vendor" / "baz"), (
        "workspace replacement paths use a plain join"
    )


@pytest.mark.parametrize("family", list(TRYBUILD_PACKAGES))
def test_real_family_manifest_matches_source_shape(family: str) -> None:
    """Every real trybuild family generates and validates a cache-parity manifest."""
    inputs = trybuild_inputs(REPO_ROOT, family)
    text = render_trybuild_manifest(inputs)
    validate_generated_manifest(inputs, text)
    generated = tomllib.loads(text)
    source = load_manifest(inputs.source_manifest)
    package = _dict(generated["package"])
    assert package["name"] == inputs.project_name, "project name must match inputs"
    assert generated["bin"] == [{"name": inputs.project_name, "path": "main.rs"}], (
        "trybuild projects carry only the inert bin"
    )
    dependencies = _dict(generated["dependencies"])
    source_name = str(_dict(source["package"])["name"])
    assert source_name in dependencies, "the self library dependency must be present"
    self_dep = _dict(dependencies[source_name])
    assert self_dep["default-features"] is False, (
        "the self dependency must disable default features"
    )
    path = str(self_dep["path"])
    assert Path(path).is_absolute(), "path dependencies must be absolute"
    assert path.endswith("/"), "path dependencies must end with a trailing slash"
    assert "trybuild" not in dependencies, "the generated project never uses trybuild"
    assert set(_dict(generated.get("features") or {})) == set(
        _dict(source.get("features") or {})
    ), "every source feature key must survive"
    assert "dev-dependencies" not in generated, (
        "dev-dependencies are merged into dependencies"
    )
    assert MAIN_RS_BYTES == (
        b"#![allow(unused_crate_dependencies, missing_docs)]\nfn main() {}\n"
    ), "the inert main bytes must match trybuild exactly"


def _valid_rendered(tmp_path: Path) -> tuple[TrybuildInput, str]:
    """Return synthetic inputs and a valid rendered manifest."""
    inputs = _write_synthetic_workspace(tmp_path)
    return inputs, render_trybuild_manifest(inputs)


@pytest.mark.parametrize(
    ("mutation", "message"),
    [
        (
            lambda text: text.replace("[dependencies.serde]", _TRYBUILD_DEPENDENCY),
            "still depends on trybuild",
        ),
        (
            lambda text: text.replace(
                '[dependencies.local]\npath = "', _RELATIVE_LOCAL
            ),
            "non-absolute path",
        ),
        (
            lambda text: text.replace('extra = ["demo/extra", "dep:serde"]\n', ""),
            "feature set does not match",
        ),
        (
            lambda text: text.replace(
                '[dependencies.demo]\npath = "', '[dependencies.other]\npath = "'
            ),
            "lacks the self library dependency",
        ),
        (
            lambda text: text.replace(
                '[dependencies.demo]\npath = "',
                '[dependencies.demo]\npath = "',
            ).replace("default-features = false", "default-features = true"),
            "must disable default features",
        ),
        (
            lambda text: text.replace(
                'path = "main.rs"',
                'path = "main.rs"\n\n[[bin]]\nname = "extra"\npath = "extra.rs"',
            ),
            "only the inert bin",
        ),
        (
            lambda text: text.replace("[workspace]", _TARGET_DEV_DEPENDENCY),
            "still has dev-dependencies",
        ),
        (
            lambda text: text.replace('version = "0.0.0"', 'version = "0.1.0"'),
            "identity does not match",
        ),
    ],
)
def test_validator_rejects_broken_manifests(
    tmp_path: Path,
    mutation: cabc.Callable[[str], str],
    message: str,
) -> None:
    """Each broken manifest shape is rejected for its specific reason."""
    inputs, valid = _valid_rendered(tmp_path)
    broken = mutation(valid)
    assert broken != valid, "the mutation must alter the rendered manifest"
    validate_generated_manifest(inputs, valid)
    with pytest.raises(WarmupError, match=message):
        validate_generated_manifest(inputs, broken)


def test_validator_rejects_non_toml_text(tmp_path: Path) -> None:
    """Malformed TOML is reported as a warm-up error, not a traceback."""
    inputs, _ = _valid_rendered(tmp_path)
    with pytest.raises(WarmupError, match="invalid TOML"):
        validate_generated_manifest(inputs, "not = [toml")


def test_missing_source_manifest_and_package_are_named(tmp_path: Path) -> None:
    """Manifest read and extraction failures identify the problem."""
    with pytest.raises(WarmupError, match="cannot read manifest"):
        load_manifest(tmp_path / "missing.toml")
    root = tmp_path / "repo"
    (root / "crates" / "bad").mkdir(parents=True)
    (root / "Cargo.toml").write_text("[workspace]\nmembers = []\n", encoding="utf-8")
    manifest = root / "crates" / "bad" / "Cargo.toml"
    manifest.write_text('[library]\nname = "no-package"\n', encoding="utf-8")
    inputs = TrybuildInput(
        workspace_manifest=root / "Cargo.toml",
        source_manifest=manifest,
        source_dir=manifest.parent,
        project_name="bad-tests",
        has_lib=True,
    )
    with pytest.raises(WarmupError, match="has no \\[package\\] table"):
        render_trybuild_manifest(inputs)
