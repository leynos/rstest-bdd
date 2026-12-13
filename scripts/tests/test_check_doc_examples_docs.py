"""Documentation-form and shadowing tests for the example checker.

Rust treats ``///``, ``/** ... */``, and ``#[doc = "..."]`` as the same
documentation, and a crate root's own item shadows a glob import of the same
name. These tests pin that the checker understands both rules; fence
detection and surface collection live in ``test_check_doc_examples.py`` and
``test_check_doc_examples_resolution.py``.
"""

import typing as typ

from doc_examples_parsing import has_fenced_example, parse_source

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
