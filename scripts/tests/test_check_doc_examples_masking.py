"""Masking tests for the documentation example checker.

These tests pin how literals, character escapes, and comments are blanked
before block depth and item ownership are determined. Fence detection and
surface tests live in ``test_check_doc_examples.py``.
"""

import typing as typ

from doc_examples_masking import mask_source
from doc_examples_parsing import parse_source

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_mask_source_keeps_lifetime_braces() -> None:
    """A lifetime is not a character literal, so the body braces survive."""
    text = "fn f<'a>(x: &'a str) { body(); }"

    masked = mask_source(text)

    assert masked == text, "masking a lifetime-bearing signature changed it"


def test_mask_source_keeps_a_newline_inside_a_malformed_char_literal() -> None:
    """An escaped line break in a malformed literal does not vanish."""
    text = "'\\\n' pub fn after() {}"

    masked = mask_source(text)

    assert masked.count("\n") == text.count("\n"), (
        f"masking a malformed literal dropped a line break: {masked!r}"
    )
    assert "pub fn after" in masked, f"code after the literal was masked: {masked!r}"


def test_mask_source_handles_nested_block_comments() -> None:
    """Nested comment delimiters are consumed without leaking braces."""
    # The `{` after the inner `*/` must stay masked; if the masker stopped at
    # the inner terminator, that brace would leak and inflate the count.
    text = "/* outer /* inner */ { still */ pub fn f() {}"

    masked = mask_source(text)

    assert masked.count("{") == 1, f"comment braces leaked: {masked}"
    assert masked.count("}") == 1, f"comment braces leaked: {masked}"
    assert "pub fn f" in masked, f"code after the comment was masked: {masked}"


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
