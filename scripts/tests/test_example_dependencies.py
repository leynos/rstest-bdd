"""Unit tests for manifest dependency resolution."""

import typing as typ

import pytest
from example_dependencies import (
    declared_dependencies,
    dependency_aliases,
    dependency_keys,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

MACROS_WORKSPACE_MANIFEST = """\
[workspace.dependencies]
macros = { package = "rstest-bdd-macros", version = "0.7.0" }
harness = { package = "rstest-bdd-harness", version = "0.7.0" }
"""

INHERITED_MACROS_MANIFEST = """\
[package]
name = "inherited-example"
version = "0.1.0"

[dev-dependencies]
macros.workspace = true
"""

INHERITED_HARMLESS_MANIFEST = """\
[package]
name = "inherited-harmless-example"
version = "0.1.0"

[dev-dependencies]
harness.workspace = true
"""


def write(path: Path, text: str) -> Path:
    """Write *text* to *path* and return *path*."""
    path.write_text(text, encoding="utf-8")
    return path


def test_resolves_an_inherited_alias(tmp_path: Path) -> None:
    """An inherited entry declares the crate the workspace names."""
    write(tmp_path / "Cargo.toml", MACROS_WORKSPACE_MANIFEST)
    manifest = write(tmp_path / "inherited.toml", INHERITED_MACROS_MANIFEST)

    declared = declared_dependencies(manifest, dependency_aliases(tmp_path))

    assert "rstest-bdd-macros" in declared, (
        "`macros.workspace = true` names the macro crate once the workspace says so"
    )


def test_does_not_convict_every_inherited_entry(tmp_path: Path) -> None:
    """Resolving inheritance must report only the crate actually named."""
    write(tmp_path / "Cargo.toml", MACROS_WORKSPACE_MANIFEST)
    manifest = write(tmp_path / "inherited.toml", INHERITED_HARMLESS_MANIFEST)

    declared = declared_dependencies(manifest, dependency_aliases(tmp_path))

    assert "rstest-bdd-harness" in declared, "the harness alias should resolve"
    assert "rstest-bdd-macros" not in declared, (
        "a sibling workspace alias must not be attributed to this manifest"
    )


def test_keeps_the_local_key_without_an_alias(tmp_path: Path) -> None:
    """An inheritance the workspace does not resolve falls back to the key."""
    write(tmp_path / "Cargo.toml", "[workspace]\n")
    manifest = write(tmp_path / "inherited.toml", INHERITED_MACROS_MANIFEST)

    declared = declared_dependencies(manifest, dependency_aliases(tmp_path))

    assert declared == {"macros"}, (
        "with no workspace alias, the local key is all that is known"
    )


RENAMED_FACADE_MANIFEST = """\
[package]
name = "renamed-example"
version = "0.1.0"

[dev-dependencies]
bdd = { package = "rstest-bdd", version = "0.7.0" }
"""


def test_finds_the_local_key_of_a_renamed_crate(tmp_path: Path) -> None:
    """A renamed dependency is found under its local key, not the crate."""
    write(tmp_path / "Cargo.toml", "[workspace]\n")
    manifest = write(tmp_path / "renamed.toml", RENAMED_FACADE_MANIFEST)

    keys = dependency_keys(manifest, "rstest-bdd", dependency_aliases(tmp_path))

    assert keys == {"bdd"}, "the local key should be reported, not the crate"


def test_propagates_an_unreadable_workspace_manifest(tmp_path: Path) -> None:
    """An unreadable workspace manifest is reported, not hidden."""
    (tmp_path / "Cargo.toml").write_bytes(b"\xff\xfe")

    with pytest.raises(UnicodeDecodeError):
        dependency_aliases(tmp_path)
