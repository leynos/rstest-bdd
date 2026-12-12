"""Unit tests for the public-API documentation example checker.

The tests pin the pieces the command-line behaviour rests on: fenced-example
detection, ``use``-tree parsing, doc-block association, re-export resolution,
the public-API surface, and the allowlist integrity rule. The end-to-end exit
codes live in ``test_check_doc_examples_cli.py``.
"""

import typing as typ

import pytest
from check_doc_examples import check_allowlist_integrity, load_allowlist
from doc_examples_masking import mask_source
from doc_examples_parsing import has_fenced_example, parse_source
from doc_examples_use_tree import UseTarget, parse_use_tree

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


@pytest.mark.parametrize(
    ("docs", "expected"),
    [
        pytest.param((" ```", " ```"), True, id="backtick-fence"),
        pytest.param((" ~~~rust", " ~~~"), True, id="tilde-fence"),
        pytest.param((" ```rust", " code", " ```"), True, id="multi-line"),
        pytest.param((" No example here.",), False, id="prose-only"),
        pytest.param((), False, id="empty-doc"),
        pytest.param((" `inline` is not a block",), False, id="inline-code"),
        pytest.param(
            (" ```value``` is returned.",),
            False,
            id="inline-triple-backtick-span",
        ),
        pytest.param((" ```rust",), False, id="unterminated-fence"),
        pytest.param(
            (" ````rust", " ```", " ```"),
            False,
            id="shorter-fence-is-content",
        ),
        pytest.param((" ```rust", " ```"), True, id="empty-fence-block"),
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
        pytest.param(
            "api ::{exposed}",
            [UseTarget(module=("api",), name="exposed", alias=None)],
            id="space-before-separator",
        ),
        pytest.param(
            "api::exposed\tas\texported",
            [UseTarget(module=("api",), name="exposed", alias="exported")],
            id="tabbed-alias",
        ),
        pytest.param(
            "api::exposed   as   exported",
            [UseTarget(module=("api",), name="exposed", alias="exported")],
            id="repeated-space-alias",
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
pub extern "C" fn with_abi() {}
pub extern fn without_abi() {}
pub const fn constant() {}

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

    assert [item.name for item in functions] == [
        "root",
        "with_abi",
        "without_abi",
        "constant",
        "after",
    ], (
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


def test_parse_source_ignores_doc_comments_inside_block_comments(
    tmp_path: Path,
) -> None:
    """A ``///`` inside an ordinary block comment is not item documentation."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
/*
/// ```
/// example();
/// ```
*/
pub fn exposed() {}
"""
    )

    functions, _ = parse_source(source)

    assert len(functions) == 1, f"expected one function, got: {functions}"
    assert functions[0].docs == (), (
        "block-comment content must not attach to the following function"
    )


def test_parse_source_records_an_item_after_a_same_line_attribute(
    tmp_path: Path,
) -> None:
    """An attribute and its item on one line still yields the function."""
    source = tmp_path / "lib.rs"
    source.write_text("#[inline] pub fn exposed() {}\n")

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["exposed"], (
        "a same-line attribute should not hide the item: "
        f"{[item.name for item in functions]}"
    )


def test_parse_source_ignores_attributes_inside_raw_strings(
    tmp_path: Path,
) -> None:
    """Attribute-looking text inside a raw string does not start a collection."""
    source = tmp_path / "lib.rs"
    source.write_text(
        'const TEXT: &str = r#"\n#[derive(Debug)]\n"#;\npub fn after() {}\n'
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["after"], (
        "a raw-string attribute lookalike must not consume the rest of the file: "
        f"{[item.name for item in functions]}"
    )


def test_parse_source_preserves_raw_identifiers(tmp_path: Path) -> None:
    """A raw identifier is captured whole, so it cannot collide with its stem."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
/// Documented.
pub fn r#type() {}

/// Undocumented.
pub fn r() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["r#type", "r"], (
        f"raw identifiers must keep their prefix: {[item.name for item in functions]}"
    )


def test_parse_source_masks_escaped_literals(tmp_path: Path) -> None:
    """Escaped quotes and string continuations keep block depth and lines."""
    source = tmp_path / "lib.rs"
    text = (
        "const MARKERS: [char; 2] = ['\\'', '{'];\n"
        'const TEXT: &str = "before\\\nafter";\n'
        "pub fn after() {}\n"
        "pub fn later() {}\n"
    )
    source.write_text(text)

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["after", "later"], (
        "escaped literals must not hide module-scope functions: "
        f"{[item.name for item in functions]}"
    )
    assert mask_source(text).count("\n") == text.count("\n"), (
        "masking must preserve the source line count"
    )


def test_parse_source_marks_multiline_hidden_attributes(tmp_path: Path) -> None:
    """A multi-line ``#[doc(hidden)]`` covers its function and re-export."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
#[doc(
    hidden
)]
pub fn hidden_function() {}

#[doc(
    hidden
)]
pub use hidden_mod::hidden_export;

pub fn visible() {}
"""
    )

    functions, reexports = parse_source(source)

    by_name = {item.name: item for item in functions}
    assert by_name["hidden_function"].is_hidden is True, (
        "a multi-line doc(hidden) must cover the function"
    )
    assert by_name["visible"].is_hidden is False, (
        "a visible function must not inherit hidden state"
    )
    hidden_reexports = [
        item for item in reexports if item.target.name == "hidden_export"
    ]
    assert len(hidden_reexports) == 1, (
        f"expected one hidden re-export, got: {hidden_reexports}"
    )
    assert hidden_reexports[0].is_hidden is True, (
        "a multi-line doc(hidden) must cover the re-export"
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
