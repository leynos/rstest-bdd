"""Public-surface tests for the documentation example checker.

These exercise ``public_api_functions``: which names a crate root exports, how
globs and explicit re-exports compose, and how aliases, shadowing, and per-crate
namespaces are resolved. Re-export path resolution lives in
``test_check_doc_examples_resolution.py``.
"""

import typing as typ

import pytest
from doc_examples_resolution import public_api_functions
from doc_examples_test_support import write_tree

if typ.TYPE_CHECKING:
    from pathlib import Path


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

pub mod api;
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


@pytest.mark.parametrize(
    ("root_use", "api_use", "name"),
    [
        pytest.param(
            "pub use api::exported;",
            "pub use inner::original as exported;",
            "original",
            id="named",
        ),
        pytest.param("pub use api::*;", "pub use inner::f as renamed;", "f", id="glob"),
    ],
)
def test_public_api_functions_keeps_an_alias_distinct_from_the_root(
    tmp_path: Path, root_use: str, api_use: str, name: str
) -> None:
    """An aliased re-export is not dropped against a same-named root export."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                f"/// Root {name}, documented.\n"
                "///\n"
                "/// ```\n"
                f"/// demo::{name}();\n"
                "/// ```\n"
                f"pub fn {name}() {{}}\n\n"
                "pub mod api;\n"
                f"{root_use}\n"
            ),
            "crates/demo/src/api.rs": f"pub mod inner;\n{api_use}\n",
            "crates/demo/src/api/inner.rs": (
                f"/// Inner {name}, undocumented.\npub fn {name}() {{}}\n"
            ),
        },
    )

    items = public_api_functions(tmp_path)

    identities = sorted((item.path.name, item.name) for item in items)
    assert identities == [("inner.rs", name), ("lib.rs", name)], (
        "the aliased binding must reach the inner definition without colliding "
        f"with the root's documented {name}: {identities}"
    )


def test_public_api_functions_hidden_local_shadows_a_glob(tmp_path: Path) -> None:
    """A `#[doc(hidden)]` root fn still shadows a same-named glob import."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                "#[doc(hidden)]\npub fn exposed() {}\n\npub mod api;\npub use api::*;\n"
            ),
            "crates/demo/src/api.rs": "/// From api.\npub fn exposed() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    assert [item.path.name for item in items if item.name == "exposed"] == [], (
        "the hidden root fn shadows the glob, so exposed must not be checked: "
        f"{[(i.path.name, i.name) for i in items]}"
    )


def test_hidden_explicit_binding_shadows_a_glob(tmp_path: Path) -> None:
    """A hidden explicit re-export reserves its name ahead of a glob."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                "pub mod a;\npub mod b;\n"
                "#[doc(hidden)]\npub use a::run;\npub use b::*;\n"
            ),
            "crates/demo/src/a.rs": "/// From a.\npub fn run() {}\n",
            "crates/demo/src/b.rs": "/// From b.\npub fn run() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    assert [item.path.name for item in items if item.name == "run"] == [], (
        "the hidden explicit binding shadows the glob, so run is not checked: "
        f"{[(i.path.name, i.name) for i in items]}"
    )


def test_unresolved_named_reexport_blocks_a_glob(tmp_path: Path) -> None:
    """An explicit `use` naming an external item reserves the name before a glob."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": (
                "pub use external_crate::run;\npub mod local;\npub use local::*;\n"
            ),
            "crates/demo/src/local.rs": "/// Local.\npub fn run() {}\n",
        },
    )

    items = public_api_functions(tmp_path)

    assert [i.name for i in items if i.name == "run"] == [], (
        "the unresolved explicit `run` reserves the name; the glob must not "
        f"supply it: {[(i.path.name, i.name) for i in items]}"
    )


def test_cross_crate_reexport_is_checked(tmp_path: Path) -> None:
    """A workspace crate re-exported through another is part of the surface."""
    write_tree(
        tmp_path,
        {
            "crates/alpha/src/lib.rs": (
                "/// Documented.\n"
                "///\n"
                "/// ```\n"
                "/// alpha::documented();\n"
                "/// ```\n"
                "pub fn documented() {}\n\n"
                "/// Undocumented.\npub fn undocumented() {}\n"
            ),
            "crates/beta/src/lib.rs": (
                "pub use alpha::documented;\npub use alpha::undocumented;\n"
            ),
        },
    )

    items = public_api_functions(tmp_path)

    # Both crate roots contribute `undocumented`; beta's copy proves the
    # re-export was followed into alpha rather than only alpha's own root.
    undocumented = [i for i in items if i.name == "undocumented"]
    owners = sorted(i.path.parent.parent.name for i in undocumented)
    assert owners == ["alpha", "alpha"], (
        "both beta's re-export and alpha's own root must resolve to alpha's "
        f"definition, got {[(i.path, i.name) for i in items]}"
    )
    beta = [i for i in items if i.path == tmp_path / "crates/beta/src/lib.rs"]
    assert not beta, f"beta defines no functions itself, got {beta}"


def test_nested_module_crate_reexport_is_checked(tmp_path: Path) -> None:
    """A ``crate::`` re-export from a nested module reaches the crate root."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\npub use api::inner::item;\n",
            "crates/demo/src/api.rs": "pub mod inner;\n",
            "crates/demo/src/api/inner.rs": "pub use crate::implementation::item;\n",
            "crates/demo/src/implementation.rs": "/// Docs.\npub fn item() {}\n",
        },
    )

    items = public_api_functions(tmp_path)
    resolved = [(i.path.name, i.name) for i in items if i.name == "item"]

    assert resolved == [("implementation.rs", "item")], (
        f"the nested `crate::` re-export must resolve: {resolved}"
    )


def test_reexported_module_alias_resolves(tmp_path: Path) -> None:
    """A module re-exported as an alias resolves its members at the root."""
    write_tree(
        tmp_path,
        {
            "crates/alpha/src/lib.rs": "pub mod localization;\n",
            "crates/alpha/src/localization.rs": "/// L.\npub fn load() {}\n",
            "crates/beta/src/lib.rs": (
                "pub use alpha::localization;\npub use localization::load;\n"
            ),
        },
    )

    items = public_api_functions(tmp_path)

    assert [item.name for item in items if item.name == "load"] == ["load"], (
        "a re-exported module alias must resolve its member: "
        f"{[(i.path.name, i.name) for i in items]}"
    )
