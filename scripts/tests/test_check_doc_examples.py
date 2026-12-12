"""Unit tests for the public-API documentation example checker.

The tests pin the pieces the command-line behaviour rests on: fenced-example
detection, ``use``-tree parsing, doc-block association, re-export resolution,
the public-API surface, and the allowlist integrity rule. The end-to-end exit
codes live in ``test_check_doc_examples_cli.py``.
"""

import typing as typ

import pytest
from check_doc_examples import check_allowlist_integrity, load_allowlist
from doc_examples_parsing import (
    find_definition,
    has_fenced_example,
    parse_source,
    public_api_functions,
)
from doc_examples_use_tree import UseTarget, parse_use_tree

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def write_tree(root: Path, files: cabc.Mapping[str, str]) -> None:
    """Write *files*, keyed by repository-relative path, beneath *root*."""
    for relative, content in files.items():
        target = root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")


@pytest.mark.parametrize(
    ("docs", "expected"),
    [
        pytest.param((" ```",), True, id="backtick-fence"),
        pytest.param((" ~~~rust",), True, id="tilde-fence"),
        pytest.param((" ```rust", " code", " ```"), True, id="multi-line"),
        pytest.param((" No example here.",), False, id="prose-only"),
        pytest.param((), False, id="empty-doc"),
        pytest.param((" `inline` is not a block",), False, id="inline-code"),
        pytest.param(
            (" ```value``` is returned.",),
            False,
            id="inline-triple-backtick-span",
        ),
    ],
)
def test_has_fenced_example(docs: cabc.Sequence[str], *, expected: bool) -> None:
    """Fenced blocks are detected and prose or inline code is rejected."""
    assert has_fenced_example(docs) is expected, (
        f"fenced-example detection disagreed for {docs!r}"
    )


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        pytest.param(
            "pattern::StepPattern",
            [UseTarget(module=("pattern",), name="StepPattern", alias=None)],
            id="plain",
        ),
        pytest.param(
            "registry::{lookup_step, find_step as find}",
            [
                UseTarget(module=("registry",), name="lookup_step", alias=None),
                UseTarget(module=("registry",), name="find_step", alias="find"),
            ],
            id="braced-with-alias",
        ),
        pytest.param(
            "outer::{inner::{deep}}",
            [UseTarget(module=("outer", "inner"), name="deep", alias=None)],
            id="nested-braces",
        ),
        pytest.param("", [], id="empty"),
    ],
)
def test_parse_use_tree(text: str, *, expected: list[UseTarget]) -> None:
    """A ``use`` tree is flattened into its module and item targets."""
    assert parse_use_tree(text) == expected, f"use-tree parse disagreed for {text!r}"


def test_parse_source_associates_docs_and_hidden_attributes(tmp_path: Path) -> None:
    """Docs stay with their own item, and ``#[doc(hidden)]`` is carried."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
/// First.
///
/// # Examples
/// ```
/// first();
/// ```
pub fn first() {}

/// Second.
pub fn second() {}

#[doc(hidden)]
pub fn hidden() {}

#[doc(hidden)]
pub use hidden_mod::{gone, also_gone};

pub use api::{
    visible,
    renamed as alias,
};
"""
    )

    functions, reexports = parse_source(source)

    by_name = {item.name: item for item in functions}
    assert set(by_name) == {"first", "second", "hidden"}, (
        f"unexpected functions: {sorted(by_name)}"
    )
    assert by_name["first"].docs[0] == " First.", (
        "the first function should keep its own doc block"
    )
    assert by_name["second"].docs == (" Second.",), (
        "the second function should not inherit the first function's docs"
    )
    assert by_name["hidden"].is_hidden is True, "doc(hidden) must be recorded"
    assert [item.target.name for item in reexports] == [
        "gone",
        "also_gone",
        "visible",
        "renamed",
    ], f"unexpected re-export targets: {reexports}"
    assert all(item.is_hidden for item in reexports[:2]), (
        "doc(hidden) on a use statement covers every name it re-exports"
    )
    assert not any(item.is_hidden for item in reexports[2:]), (
        "a visible use statement must not inherit hidden state"
    )


def test_parse_source_ignores_non_public_functions(tmp_path: Path) -> None:
    """``pub(crate)`` and private functions are not public API."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
pub(crate) fn crate_only() {}

fn private() {}
"""
    )

    functions, _ = parse_source(source)

    assert not functions, f"non-public functions were collected: {functions}"


def test_parse_source_only_collects_module_scope_functions(tmp_path: Path) -> None:
    """Functions inside inline modules, impl blocks, and bodies are excluded."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
pub fn root() {}

mod private {
    pub fn hidden_in_module() {}
}

impl Root {
    pub fn method(&self) {}
}

trait Visible {
    fn required(&self);
}

pub fn after() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["root", "after"], (
        "only module-scope functions belong to the surface: "
        f"{[item.name for item in functions]}"
    )


def test_parse_source_ignores_braces_in_literals_and_comments(tmp_path: Path) -> None:
    """Braces in strings, chars, and comments do not change block depth."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
const OPEN: char = '{';
const TEXT: &str = "a closing brace: }";
const RAW: &str = r#"a raw brace: {"#;
// A line comment with an opening brace: {
/* A block comment with a brace: } */
pub fn after() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["after"], (
        "literal braces must not hide module-scope functions: "
        f"{[item.name for item in functions]}"
    )


def test_find_definition_resolves_a_bare_self_reexport(tmp_path: Path) -> None:
    """``pub use self::name as alias`` resolves to the current file."""
    write_tree(
        tmp_path,
        {
            "crates/demo/src/lib.rs": "pub mod api;\n",
            "crates/demo/src/api.rs": """\
/// Original.
pub fn original() {}

pub use self::original as exported;
""",
        },
    )
    crate_src = tmp_path / "crates" / "demo" / "src"

    item = find_definition(crate_src, crate_src / "api.rs", "exported")

    assert item is not None, "a bare self re-export should resolve to its definition"
    assert item.name == "original", (
        f"the alias should resolve to the original name, got {item.name}"
    )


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


def test_load_allowlist_ignores_comments_and_blanks(tmp_path: Path) -> None:
    """Only item entries are returned from the allowlist file."""
    allowlist = tmp_path / "scripts" / "doc-examples-allowlist.txt"
    allowlist.parent.mkdir(parents=True)
    allowlist.write_text(
        """\
# A comment.
crates/demo/src/lib.rs:first

  crates/demo/src/lib.rs:second
""",
        encoding="utf-8",
    )

    entries = load_allowlist(tmp_path)

    assert entries == {
        "crates/demo/src/lib.rs:first",
        "crates/demo/src/lib.rs:second",
    }, f"unexpected allowlist entries: {entries}"


def test_check_allowlist_integrity_reports_stale_entries() -> None:
    """An entry that no longer matches a violation is stale."""
    stale = check_allowlist_integrity(
        {"crates/demo/src/lib.rs:first", "crates/demo/src/lib.rs:second"},
        {"crates/demo/src/lib.rs:first"},
    )

    assert stale == ["crates/demo/src/lib.rs:second"], (
        f"the gained example should make its entry stale: {stale}"
    )
