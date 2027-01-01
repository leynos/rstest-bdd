"""Doc-attribute decoding tests for the documentation example checker.

These cover how ``#[doc = ...]`` attributes (raw, escaped, block, indented) and
outer block doc comments are decoded into documentation lines. Scope,
shadowing, and fence tests live in ``test_check_doc_examples_docs.py``.
"""

import typing as typ

from doc_examples_fences import has_fenced_example
from doc_examples_parsing import parse_source

if typ.TYPE_CHECKING:
    from pathlib import Path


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


def test_parse_source_keeps_indent_on_multiline_raw_doc_continuations(
    tmp_path: Path,
) -> None:
    """A physically multi-line indented ``#[doc = r"..."]`` keeps its fences."""
    source = tmp_path / "lib.rs"
    source.write_text(
        '    #[doc = r" Exposed.\n```rust\nexposed();\n```"]\n    pub fn exposed() {}\n'
    )

    functions, _ = parse_source(source)

    assert has_fenced_example(functions[0].docs) is True, (
        f"continuation lines were stripped: {functions[0].docs}"
    )


def test_parse_source_rejects_a_four_slash_comment(tmp_path: Path) -> None:
    """``////`` is a plain comment, not documentation for the next item."""
    source = tmp_path / "lib.rs"
    source.write_text(
        r"""//// ```rust
//// f();
//// ```
pub fn undocumented() {}
"""
    )

    functions, _ = parse_source(source)

    assert functions[0].docs == (), (
        f"a `////` comment must not document the item: {functions[0].docs}"
    )
