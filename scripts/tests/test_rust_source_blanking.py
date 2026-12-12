"""Unit tests for blanking comments and literals in Rust source."""

import pytest
from hypothesis import given
from hypothesis import strategies as st
from rust_source_blanking import code_only


@pytest.mark.parametrize(
    ("source", "hidden", "kept"),
    [
        ("// rstest_bdd::prelude::*;\nuse kept;", "prelude", "use kept;"),
        ("/* rstest_bdd::prelude */ use kept;", "prelude", "use kept;"),
        ("/* outer /* prelude */ still */ use kept;", "prelude", "use kept;"),
        ('let s = "rstest_bdd::prelude"; use kept;', "prelude", "use kept;"),
        ('let s = r#"rstest_bdd::prelude"#; use kept;', "prelude", "use kept;"),
        ('let s = br#"rstest_bdd::prelude"#; use kept;', "prelude", "use kept;"),
        ('let s = cr#"a " rstest_bdd::prelude "#; use kept;', "prelude", "use kept;"),
        ("let c = '\"'; use kept;", "prelude", "use kept;"),
        (
            "fn f<'a>(value: &'a str) { let s = \"rstest_bdd::prelude\"; } use kept;",
            "prelude",
            "use kept;",
        ),
        (
            'fn f(value: &\'_ str) { let s = "rstest_bdd::prelude"; } use kept;',
            "prelude",
            "use kept;",
        ),
        (
            "let c = '\\''; let s = \"rstest_bdd::prelude\"; use kept;",
            "prelude",
            "use kept;",
        ),
        (
            "let c = '\\\\'; let s = \"rstest_bdd::prelude\"; use kept;",
            "prelude",
            "use kept;",
        ),
        (
            'let c = b\'"\'; let s = "rstest_bdd::prelude"; use kept;',
            "prelude",
            "use kept;",
        ),
        (
            'let s = r##"rstest_bdd::prelude"##; use kept;',
            "prelude",
            "use kept;",
        ),
    ],
    ids=[
        "line-comment",
        "block-comment",
        "nested-block-comment",
        "string",
        "raw-string",
        "raw-byte-string",
        "raw-c-string",
        "char-literal",
        "lifetime-then-string",
        "anonymous-lifetime",
        "escaped-quote-char",
        "escaped-backslash-char",
        "byte-char",
        "raw-string-hashes",
    ],
)
def test_code_only_hides_non_code(source: str, hidden: str, kept: str) -> None:
    """Comments and literals are blanked without touching surrounding code."""
    result = code_only(source)

    assert hidden not in result, "the non-code text should be blanked"
    assert kept in result, "the surrounding code should be preserved"


def test_code_only_preserves_lifetimes() -> None:
    """A lifetime is code, not a character literal."""
    source = "fn f<'a>(value: &'a str) -> &'a str { value }"

    assert code_only(source) == source, "lifetimes should survive sanitization"


def test_code_only_preserves_comments_newlines() -> None:
    """Blanked comments keep one line per input line."""
    source = "a // comment\nb\n/* x\ny */ c"

    assert code_only(source).count("\n") == source.count("\n"), (
        "line structure should be preserved"
    )


@given(source=st.text(max_size=200))
def test_code_only_preserves_length_newlines_and_is_idempotent(
    source: str,
) -> None:
    """Blanking keeps length and line structure and is idempotent."""
    result = code_only(source)

    assert len(result) == len(source), "blanking must preserve length"
    assert [i for i, char in enumerate(result) if char == "\n"] == [
        i for i, char in enumerate(source) if char == "\n"
    ], "newline positions must be preserved"
    assert code_only(result) == result, "blanking must be idempotent"
