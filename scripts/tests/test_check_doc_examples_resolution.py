"""Resolution and public-surface tests for the documentation example checker.

These tests cover re-export resolution across files and the crate-root surface
the checker collects. Parsing, masking, and fence detection live in
``test_check_doc_examples.py``.
"""

import typing as typ

import pytest
from doc_examples_resolution import find_definition
from doc_examples_test_support import write_tree

if typ.TYPE_CHECKING:
    from pathlib import Path


@pytest.mark.parametrize(
    "alias_statement",
    [
        "pub use self::original as exported;",
        "pub use {original as exported};",
    ],
    ids=["self", "unprefixed"],
)
def test_find_definition_resolves_a_local_alias(
    tmp_path: Path, alias_statement: str
) -> None:
    """A local alias resolves to the original item in the current file."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\n",
            "crates/demo/src/api.rs": (
                "/// Original.\npub fn original() {}\n\n" + alias_statement + "\n"
            ),
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"

    item = find_definition(crate_src, crate_src / "api.rs", "exported")

    assert item is not None, "a local alias should resolve to its definition"
    assert item.name == "original", (
        f"the alias should resolve to the original name, got {item.name}"
    )


def test_find_definition_resolves_a_super_reexport(tmp_path: Path) -> None:
    """A nested module's ``super`` re-export reaches its parent module."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\n",
            "crates/demo/src/api.rs": (
                "pub mod child;\n\n/// Parent.\npub fn parent() {}\n"
            ),
            "crates/demo/src/api/child.rs": "pub use super::parent;\n",
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"
    child = crate_src / "api" / "child.rs"

    item = find_definition(crate_src, child, "parent")

    assert item is not None, "a super re-export should resolve to its definition"
    assert item.path == crate_src / "api.rs", (
        f"the super re-export resolved to the wrong file: {item.path}"
    )


def test_find_definition_ignores_comments_in_use_trees(tmp_path: Path) -> None:
    """A comment, even one containing a semicolon, is whitespace in a use tree."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": """\
pub mod api;
pub use api::{
    // exports; the semicolon must not end the statement
    exposed,
};
""",
            "crates/demo/src/api.rs": "/// Exposed.\npub fn exposed() {}\n",
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"

    item = find_definition(crate_src, crate_src / "lib.rs", "exposed")

    assert item is not None, "a commented use tree should still resolve its item"
    assert item.name == "exposed", f"resolved to the wrong item: {item.name}"


def test_find_definition_follows_a_named_reexport_through_a_glob(
    tmp_path: Path,
) -> None:
    """A named re-export can resolve through a glob in its module."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\npub use api::exposed;\n",
            "crates/demo/src/api.rs": (
                "pub mod implementation;\npub use implementation::*;\n"
            ),
            "crates/demo/src/api/implementation.rs": (
                "/// Exposed.\npub fn exposed() {}\n"
            ),
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"

    item = find_definition(crate_src, crate_src / "lib.rs", "exposed")

    assert item is not None, "the glob should resolve the requested name"
    assert item.name == "exposed", f"resolved to the wrong item: {item.name}"


def test_find_definition_follows_reexports(tmp_path: Path) -> None:
    """A re-export chain resolves to the item's defining source file."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod registry;\n",
            "crates/demo/src/registry/mod.rs": (
                "pub use projection_lookup::{find as find_it, lookup};\n"
            ),
            "crates/demo/src/registry/projection_lookup.rs": """\
/// Look up a step.
pub fn lookup() {}

/// Find a step.
pub fn find() {}
""",
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"
    registry = crate_src / "registry" / "mod.rs"

    item = find_definition(crate_src, registry, "lookup")
    aliased = find_definition(crate_src, registry, "find_it")

    assert item is not None, "the re-export should resolve to its definition"
    assert item.path == crate_src / "registry" / "projection_lookup.rs", (
        f"resolved to the wrong file: {item.path}"
    )
    assert item.name == "lookup", f"resolved to the wrong item: {item.name}"
    assert aliased is not None, "an aliased re-export should resolve"
    assert aliased.name == "find", (
        f"aliased re-export resolved to {aliased.name}, expected find"
    )


def test_find_definition_ignores_external_reexports(tmp_path: Path) -> None:
    """A re-export of another crate resolves to nothing local."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\n",
            "crates/demo/src/api.rs": "pub use external_crate::outside;\n",
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"

    item = find_definition(crate_src, crate_src / "api.rs", "outside")

    assert item is None, "external re-exports must be skipped"
