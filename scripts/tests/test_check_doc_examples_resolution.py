"""Resolution and public-surface tests for the documentation example checker.

These tests cover re-export resolution across files and the crate-root surface
the checker collects. Parsing, masking, and fence detection live in
``test_check_doc_examples.py``.
"""

import typing as typ

import pytest
from doc_examples_resolution import find_definition, public_api_functions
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


def test_public_api_functions_terminates_on_cyclic_globs(tmp_path: Path) -> None:
    """A cyclic glob pair terminates and contributes each function once."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                "pub mod a;\npub mod b;\npub use crate::a::*;\npub use crate::b::*;\n"
            ),
            "crates/demo/src/a.rs": (
                "pub use crate::b::*;\n\n/// From a.\npub fn from_a() {}\n"
            ),
            "crates/demo/src/b.rs": (
                "pub use crate::a::*;\n\n/// From b.\npub fn from_b() {}\n"
            ),
        },
    )

    items = public_api_functions(tmp_path)

    assert sorted(item.name for item in items) == ["from_a", "from_b"], (
        f"the cyclic glob produced the wrong surface: {[item.name for item in items]}"
    )


def test_public_api_functions_prefers_a_local_definition_over_a_glob(
    tmp_path: Path,
) -> None:
    """A root definition shadows an undocumented glob of the same name."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": """\
/// Local.
///
/// ```
/// demo::shared();
/// ```
pub fn shared() {}

pub mod api;
pub use api::*;
""",
            "crates/demo/src/api.rs": (
                "/// Shadowed.\npub fn shared() {}\n\n/// Other.\npub fn other() {}\n"
            ),
        },
    )

    items = public_api_functions(tmp_path)

    assert [item.path.name for item in items if item.name == "shared"] == ["lib.rs"], (
        "the root definition must shadow the glob import: "
        f"{[(item.path.name, item.name) for item in items]}"
    )
    assert [item.name for item in items if item.name != "shared"] == ["other"], (
        "an unshadowed glob export must survive: "
        f"{[(item.path.name, item.name) for item in items]}"
    )


def test_public_api_functions_keeps_crate_namespaces_separate(tmp_path: Path) -> None:
    """Two crates that export the same name are both checked."""
    write_tree(
        tmp_path,
        {
            "crates/alpha/src/lib.rs": "/// Alpha.\npub fn run() {}\n",
            "crates/beta/src/lib.rs": "/// Beta.\npub fn run() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    assert sorted(item.path.parent.parent.name for item in items) == [
        "alpha",
        "beta",
    ], f"one crate's run hid the other's: {[(i.path, i.name) for i in items]}"


def test_public_api_functions_uses_a_root_alias_name(tmp_path: Path) -> None:
    """A root alias exports under the alias, not the definition's name."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": ("pub mod api;\npub use api::run as execute;\n"),
            "crates/demo/src/api.rs": "/// Run.\npub fn run() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    assert [item.name for item in items] == ["run"], (
        f"the aliased definition should be reached: {[i.name for i in items]}"
    )


def test_public_api_functions_prefers_an_explicit_reexport_over_a_glob(
    tmp_path: Path,
) -> None:
    """An explicit re-export outranks a glob of the same name, in any order."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                "pub mod api;\npub mod other;\n"
                "pub use api::*;\npub use other::shared;\n"
            ),
            "crates/demo/src/api.rs": "/// From api.\npub fn shared() {}\n",
            "crates/demo/src/other.rs": "/// From other.\npub fn shared() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    shared = [item for item in items if item.name == "shared"]
    assert len(shared) == 1, f"expected one shared, got {shared}"
    assert shared[0].path.name == "other.rs", (
        f"the explicit re-export must win over the glob: {shared[0].path}"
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


def test_public_api_functions_expands_glob_reexports(tmp_path: Path) -> None:
    """A local glob re-export contributes its module's visible functions."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\npub use api::*;\n",
            "crates/demo/src/api.rs": """\
/// Exposed.
pub fn exposed() {}

#[doc(hidden)]
pub fn hidden() {}
""",
        },
    )

    items = public_api_functions(tmp_path)

    assert {item.name for item in items} == {"exposed"}, (
        "a glob should contribute only visible functions: "
        f"{[item.name for item in items]}"
    )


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


def test_public_api_functions_collects_the_crate_root_surface(tmp_path: Path) -> None:
    """Local root functions and resolved re-exports are public API."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": """\
/// Documented.
///
/// ```
/// demo::documented();
/// ```
pub fn documented() {}

/// Undocumented.
pub fn undocumented() {}

#[doc(hidden)]
pub fn hidden() {}

pub use api::{documented_again, undocumented_reexport};
pub use external_crate::outside;
""",
            "crates/demo/src/api.rs": """\
/// Documented again.
///
/// ```ignore
/// demo::documented_again();
/// ```
pub fn documented_again() {}

/// Undocumented re-export.
pub fn undocumented_reexport() {}
""",
        },
    )

    items = public_api_functions(tmp_path)

    assert {item.name for item in items} == {
        "documented",
        "undocumented",
        "documented_again",
        "undocumented_reexport",
    }, f"unexpected public API surface: {sorted(item.name for item in items)}"
    assert all(item.name != "hidden" for item in items), (
        "doc(hidden) items must not be part of the checked surface"
    )
    assert all(item.name != "outside" for item in items), (
        "external re-exports must not be part of the checked surface"
    )


def test_public_api_functions_keeps_an_indirect_alias_distinct(
    tmp_path: Path,
) -> None:
    """A re-export through an alias is not dropped against the root's name."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                "/// Original.\n"
                "///\n"
                "/// ```\n"
                "/// demo::original();\n"
                "/// ```\n"
                "pub fn original() {}\n\n"
                "pub mod api;\n"
                "pub use api::exported;\n"
            ),
            "crates/demo/src/api.rs": (
                "pub mod inner;\npub use inner::original as exported;\n"
            ),
            "crates/demo/src/api/inner.rs": (
                "/// Inner, undocumented.\npub fn original() {}\n"
            ),
        },
    )

    items = public_api_functions(tmp_path)

    identities = sorted((item.path.name, item.name) for item in items)
    assert identities == [("inner.rs", "original"), ("lib.rs", "original")], (
        "the alias binding must keep the inner definition alongside the root's "
        f"documented original: {identities}"
    )
