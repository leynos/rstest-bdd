"""Documentation-form and shadowing tests for the example checker.

Rust treats ``///``, ``/** ... */``, and ``#[doc = "..."]`` as the same
documentation, and a crate root's own item shadows a glob import of the same
name. These tests pin that the checker understands both rules; fence
detection and surface collection live in ``test_check_doc_examples.py`` and
``test_check_doc_examples_resolution.py``.
"""

import typing as typ

import pytest
from doc_examples_fences import has_fenced_example
from doc_examples_parsing import parse_source

if typ.TYPE_CHECKING:
    from pathlib import Path


def assert_leading_item_has_no_docs(root: Path, text: str) -> None:
    """Write *text* as ``lib.rs`` and assert its first item has no docs."""
    source = root / "lib.rs"
    source.write_text(text)

    functions, _ = parse_source(source)

    assert len(functions) == 1, f"expected one item, got {[f.name for f in functions]}"
    assert functions[0].docs == (), (
        f"comment content must not document the item: {functions[0].docs}"
    )


def test_parse_source_reads_a_doc_block_attribute(tmp_path: Path) -> None:
    """A ``#[doc = "..."]`` attribute supplies its escaped text lines."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
#[doc = " Exposed."]
#[doc = " ```rust"]
#[doc = " exposed();"]
#[doc = " ```"]
pub fn exposed() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.docs for item in functions] == [
        (" Exposed.", " ```rust", " exposed();", " ```")
    ], f"the doc attribute text was not collected: {functions[0].docs}"
    assert has_fenced_example(functions[0].docs) is True, (
        "an example in a doc attribute must count as documentation"
    )


def test_parse_source_decodes_a_multiline_doc_attribute(tmp_path: Path) -> None:
    r"""A ``\n`` escape inside one doc attribute splits into source lines."""
    source = tmp_path / "lib.rs"
    source.write_text(
        '#[doc = " Exposed.\\n\\n ```rust\\n exposed();\\n ```"]\npub fn exposed() {}\n'
    )

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"the escaped example did not survive decoding: {functions[0].docs}"
    )


def test_parse_source_reads_an_outer_block_doc(tmp_path: Path) -> None:
    """A ``/** ... */`` comment contributes its margin-stripped lines."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
/**
 * Exposed.
 *
 * ```rust
 * exposed();
 * ```
 */
pub fn exposed() {}
"""
    )

    functions, _ = parse_source(source)

    assert functions[0].docs == (
        "Exposed.",
        "",
        "```rust",
        "exposed();",
        "```",
    ), f"the block doc was not collected: {functions[0].docs}"
    assert has_fenced_example(functions[0].docs) is True, (
        "an example in a block doc comment must count as documentation"
    )


def test_parse_source_ignores_doc_lookalikes_inside_a_raw_string(
    tmp_path: Path,
) -> None:
    """A ``///`` line inside a raw string is not documentation."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
pub const DOC: &str = r#"
/// ```rust
/// let value = 1;
/// ```
/// "#;
pub fn undocumented() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["undocumented"], (
        f"unexpected functions: {[item.name for item in functions]}"
    )
    assert functions[0].docs == (), (
        f"literal text must not become item documentation: {functions[0].docs}"
    )


def test_parse_source_keeps_raw_doc_attribute_backslashes(tmp_path: Path) -> None:
    """A raw doc attribute keeps its literal backslashes, so no fake fence."""
    source = tmp_path / "lib.rs"
    source.write_text('#[doc = r"~~~\\nf();\\n~~~"]\npub fn exposed() {}\n')

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is False, (
        f"a raw backslash-n must not become a fence: {functions[0].docs}"
    )


def test_parse_source_decodes_hex_escapes_in_a_doc_attribute(
    tmp_path: Path,
) -> None:
    r"""A ``\x60`` escape decodes to a backtick before fence detection."""
    source = tmp_path / "lib.rs"
    source.write_text(
        '#[doc = " \\x60\\x60\\x60rust"]\n'
        '#[doc = " exposed();"]\n'
        '#[doc = " \\x60\\x60\\x60"]\n'
        "pub fn exposed() {}\n"
    )

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"hex-escaped backticks must still form a fence: {functions[0].docs}"
    )


def test_parse_source_handles_a_nested_block_comment_in_a_block_doc(
    tmp_path: Path,
) -> None:
    """A nested ``/* */`` inside a block doc does not end the doc early."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
/**
 * Exposed. /* a note */
 *
 * ```rust
 * exposed();
 * ```
 */
pub fn exposed() {}
"""
    )

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"a nested comment truncated the block doc: {functions[0].docs}"
    )


@pytest.mark.parametrize(
    "text",
    [
        pytest.param(
            "/***\n * ```\n * undocumented();\n * ```\n */\npub fn undocumented() {}\n",
            id="triple-star",
        ),
        pytest.param(
            "/* an ordinary comment\n/**\n * ```\n * undocumented();\n"
            " * ```\n */\n*/\npub fn undocumented() {}\n",
            id="nested-lookalike",
        ),
    ],
)
def test_parse_source_ignores_a_comment_doc_lookalike(
    tmp_path: Path, text: str
) -> None:
    """A comment's doc lookalike is not documentation for the following item."""
    assert_leading_item_has_no_docs(tmp_path, text)


def test_parse_source_scans_an_item_after_a_block_doc_close(
    tmp_path: Path,
) -> None:
    """A function sharing a line with a block doc's close is still scanned."""
    source = tmp_path / "lib.rs"
    source.write_text("/** Summary. */ pub fn exposed() {}\n")

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["exposed"], (
        f"the item after the close was skipped: {[i.name for i in functions]}"
    )


def test_parse_source_reads_an_indented_doc_attribute(tmp_path: Path) -> None:
    """An indented ``#[doc]`` attribute keeps its documentation."""
    source = tmp_path / "lib.rs"
    source.write_text(
        '    #[doc = " ```rust"]\n'
        '    #[doc = " exposed();"]\n'
        '    #[doc = " ```"]\n'
        "    pub fn exposed() {}\n"
    )

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"indentation broke the doc attribute: {functions[0].docs}"
    )


def test_parse_source_finds_the_bracket_outside_a_string(
    tmp_path: Path,
) -> None:
    """A ``]`` inside an attribute string is not the attribute's end."""
    source = tmp_path / "lib.rs"
    source.write_text('#[deprecated(note = "]")] pub fn exposed() {}\n')

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["exposed"], (
        f"a string bracket hid the item: {[i.name for i in functions]}"
    )


def test_parse_source_keeps_depth_from_masked_inline_item(
    tmp_path: Path,
) -> None:
    """A brace in an inline function's string body does not open a block."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
#[inline] pub fn label() -> &'static str { "{" }

pub fn after() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["label", "after"], (
        f"a literal brace changed the block depth: {[item.name for item in functions]}"
    )


def test_parse_source_keeps_an_item_after_a_multiline_block_doc(
    tmp_path: Path,
) -> None:
    """The item after a block doc comment is still at module scope."""
    source = tmp_path / "lib.rs"
    source.write_text(
        """\
/**
 * Documented.
 */
pub fn documented() {}

pub fn later() {}
"""
    )

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["documented", "later"], (
        f"the block doc changed the module surface: {[item.name for item in functions]}"
    )
    assert functions[1].docs == (), (
        "the block doc must not attach to the following item"
    )


def test_parse_source_ignores_quoted_text_in_a_doc_attribute_comment(
    tmp_path: Path,
) -> None:
    """A quoted run inside a comment in a doc attribute is not documentation."""
    source = tmp_path / "lib.rs"
    source.write_text(r"""#[doc = "Summary." /* "~~~ f(); ~~~" */]
pub fn f() {}
""")

    functions, _ = parse_source(source)

    assert functions[0].docs == ("Summary.",), (
        f"comment content entered the docs: {functions[0].docs}"
    )


def test_parse_source_collects_the_doc_attribute_after_another(
    tmp_path: Path,
) -> None:
    """A ``#[doc]`` sharing a line with ``#[inline]`` is still collected."""
    source = tmp_path / "lib.rs"
    source.write_text(r"""#[inline] #[doc = "~~~\nf();\n~~~"] pub fn f() {}
""")

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"the second attribute's example was lost: {functions[0].docs}"
    )


def test_parse_source_spans_an_inner_bracket_in_a_doc_attribute(
    tmp_path: Path,
) -> None:
    """An inner ``]`` such as ``stringify!([x])`` does not end the attribute."""
    source = tmp_path / "lib.rs"
    source.write_text(r"""#[doc = concat!("~~~\n", stringify!([header]), "\nf();\n~~~")]
pub fn f() {}
""")

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"an inner bracket truncated the attribute: {functions[0].docs}"
    )


def test_parse_source_survives_an_out_of_range_unicode_escape(
    tmp_path: Path,
) -> None:
    r"""An out-of-range ``\u{...}`` escape does not crash the parser."""
    source = tmp_path / "lib.rs"
    source.write_text(r"""#[doc = "\u{110000}"]
pub fn f() {}
""")

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["f"], (
        f"an out-of-range escape must not stop the scan: {functions}"
    )


def test_parse_source_keeps_a_doc_example_with_a_line_comment(
    tmp_path: Path,
) -> None:
    """A ``//`` inside a doc string is example text, not a source comment."""
    source = tmp_path / "lib.rs"
    source.write_text(
        r"""#[doc = "```rust\n// Example\nlet n = 1;\n```"]
pub fn f() {}
"""
    )

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"a line comment inside the example dropped it: {functions[0].docs}"
    )


def test_parse_source_joins_concat_fragments_without_newlines(
    tmp_path: Path,
) -> None:
    """``concat!`` joins its fragments, so no false fence is produced."""
    source = tmp_path / "lib.rs"
    source.write_text('#[doc = concat!("```", "text", "```")]\npub fn f() {}\n')

    functions, _ = parse_source(source)

    assert functions[0].docs == ("```text```",), (
        f"concat fragments must join into one line: {functions[0].docs}"
    )


def test_parse_source_records_a_split_pub_fn(tmp_path: Path) -> None:
    """A ``pub`` and ``fn`` on separate lines still records the function."""
    source = tmp_path / "lib.rs"
    source.write_text("/// Documented.\npub\nfn exposed() {}\npub fn after() {}\n")

    functions, _ = parse_source(source)

    assert [item.name for item in functions] == ["exposed", "after"], (
        f"a newline between pub and fn hid the function: {functions}"
    )
