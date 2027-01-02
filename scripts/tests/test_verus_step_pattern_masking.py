"""Regression tests for Rust literal masking in the step-pattern bridge."""

import pytest
from check_verus_step_pattern_bridge import BridgeError
from verus_step_pattern_masking import scan_code
from verus_step_pattern_statements import (
    PairLabels,
    check_statement_match,
    parse_functions,
)


def test_hashed_raw_string_blanks_quotes_braces_and_backslashes() -> None:
    """Quotes, braces and backslashes inside a hashed raw string are blanked."""
    source = 'fn scan_name() -> usize { let _ = r#"a" \\ } "#; 1 }\n'
    masked = scan_code(source)
    opener = masked.index('r#"') + 3
    closer = masked.index('"#', opener)
    interior = masked[opener:closer]
    assert interior, f"raw string interior should be non-empty, got {masked!r}"
    assert set(interior) == {" "}, (
        f"raw string interior should be blank, got {masked!r}"
    )
    assert masked.count("}") == 1, (
        f"only the function's closing brace should remain, got {masked!r}"
    )
    assert masked.endswith("; 1 }\n"), (
        f"body after the literal must survive: {masked!r}"
    )


def test_byte_raw_string_uses_the_same_masking() -> None:
    """A byte raw string (`br#...#`) is masked like a plain raw string."""
    source = 'fn f() -> usize { let _ = br#"a" } "#; 2 }\n'
    masked = scan_code(source)
    assert masked.count("}") == 1, f"only one brace should remain, got {masked!r}"
    assert masked.endswith("; 2 }\n"), (
        f"body after the literal must survive: {masked!r}"
    )


def test_hashed_raw_string_bodies_are_compared_separately() -> None:
    """Different statements after a hashed raw string are not hidden."""
    shipped = 'fn scan_name() -> usize { let _ = r#"a" } "#; 1 }\n'
    twin = 'fn scan_name() -> usize { let _ = r#"a" } "#; 2 }\n'
    shipped_body = parse_functions(shipped)["scan_name"]
    twin_body = parse_functions(twin)["scan_name"]
    assert any(line.endswith("; 1") for line in shipped_body.statements), (
        f"expected the shipped return: {shipped_body!r}"
    )
    assert any(line.endswith("; 2") for line in twin_body.statements), (
        f"expected the twin return: {twin_body!r}"
    )
    assert shipped_body.statements != twin_body.statements, "bodies should differ"
    with pytest.raises(BridgeError, match="executable statements differ"):
        check_statement_match(
            shipped, twin, PairLabels("shipped", "twin"), names=("scan_name",)
        )


def test_lifetime_is_not_masked_as_a_char_literal() -> None:
    """A lifetime apostrophe does not pair with a later byte literal."""
    source = (
        "fn scan_name(bytes: &'_ [u8]) -> usize {\n"
        "    let _ = b'}';\n"
        "    bytes.len()\n"
        "}\n"
    )
    masked = scan_code(source)
    assert "&'_ [u8]" in masked, f"the lifetime must stay intact, got {masked!r}"
    assert "b' '" in masked, (
        f"the byte literal interior should be blank, got {masked!r}"
    )
    functions = parse_functions(source)
    assert "scan_name" in functions, "function discovery must survive a lifetime"
    assert functions["scan_name"].params == "bytes: &'_ [u8]", (
        f"the parameter list must be kept, got {functions['scan_name'].params!r}"
    )


def test_char_and_byte_escape_forms_are_masked() -> None:
    """Unicode, hex and escaped-quote literals have their braces blanked."""
    source = "fn f() -> usize { let _ = ('\\u{7d}', '\\x7d', b'}', '\\''); 1 }\n"
    masked = scan_code(source)
    assert masked.count("{") == 1, (
        f"only the function's brace should remain: {masked!r}"
    )
    assert masked.count("}") == 1, (
        f"only the function's brace should remain: {masked!r}"
    )
    assert "\\u" not in masked, f"unicode escape should be blank: {masked!r}"
    assert "\\x" not in masked, f"hex escape should be blank: {masked!r}"
    functions = parse_functions(source)
    assert "f" in functions, "function discovery must survive escape forms"
