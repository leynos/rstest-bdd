//! Property tests for diagnostic Examples-pair rendering.
//!
//! `format_example_pairs` renders header/value pairs for failure context; these
//! cases prove the single-line escaping, header ordering and round-trip
//! properties over arbitrary cell strings.

use proptest::prelude::*;

use super::format_example_pairs;

/// Generate a single-line Examples header without pair-separator characters.
///
/// Excluding `,`, `=` and `"` keeps the rendered pairs unambiguous for the
/// round-trip parser below while still covering arbitrary printable header
/// text. Headers with control characters are covered by the escaping property.
fn header_strategy() -> impl Strategy<Value = String> {
    any::<String>().prop_filter(
        "header must be a single line without pair delimiters",
        |header| {
            !header
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, ',' | '=' | '"'))
        },
    )
}

/// Find the end of a Rust string literal at the start of `text`.
fn debug_literal_end(text: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut escaped = false;
    for (index, ch) in chars {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => return Some(index + 1),
            _ => {}
        }
    }
    None
}

/// Parse the rendered `header = "value"` pairs and unescape each value.
fn parse_example_pairs(
    rendered: &str,
    headers: &[String],
    pair_count: usize,
) -> Result<Vec<String>, String> {
    let mut rest = rendered;
    let mut values = Vec::with_capacity(pair_count);
    for (index, header) in headers.iter().take(pair_count).enumerate() {
        let after_header = rest
            .strip_prefix(header.as_str())
            .ok_or_else(|| format!("expected header {header:?}, got {rest:?}"))?;
        let after_separator = after_header.strip_prefix(" = ").ok_or_else(|| {
            format!("expected ` = ` after header {header:?}, got {after_header:?}")
        })?;
        let end = debug_literal_end(after_separator).ok_or_else(|| {
            format!("expected quoted value after header {header:?}: {after_separator:?}")
        })?;
        let literal = after_separator.get(..end).ok_or_else(|| {
            format!("literal boundary must be a character boundary: {after_separator:?}")
        })?;
        let parsed: syn::LitStr = syn::parse_str(literal)
            .map_err(|error| format!("invalid quoted value for header {header:?}: {error}"))?;
        values.push(parsed.value());
        rest = after_separator.get(end..).ok_or_else(|| {
            format!("remaining output must start at a character boundary: {after_separator:?}")
        })?;
        if index + 1 < pair_count {
            rest = rest
                .strip_prefix(", ")
                .ok_or_else(|| format!("expected `, ` between pairs: {rest:?}"))?;
        }
    }
    if rest.is_empty() {
        Ok(values)
    } else {
        Err(format!(
            "unexpected trailing output after {pair_count} pairs: {rest:?}"
        ))
    }
}

proptest! {
    /// Rendered example pairs stay single-line, follow header order, and
    /// round-trip every arbitrary cell value through its quoted literal.
    #[test]
    fn example_pairs_are_single_line_ordered_and_round_trip(
        headers in proptest::collection::vec(header_strategy(), 0..8),
        cells in proptest::collection::vec(any::<String>(), 0..8),
    ) {
        let rendered = format_example_pairs(&headers, &cells);
        prop_assert!(
            !rendered.chars().any(char::is_control),
            "example pairs must not contain raw control characters: {:?}",
            rendered
        );
        let pair_count = headers.len().min(cells.len());
        let parsed = parse_example_pairs(&rendered, &headers, pair_count)
            .map_err(TestCaseError::fail)?;
        prop_assert_eq!(
            parsed.len(),
            pair_count,
            "rendered output must contain one pair per shared header and cell"
        );
        for (index, (actual, expected)) in parsed.iter().zip(&cells).enumerate() {
            prop_assert_eq!(
                actual,
                expected,
                "value {} must round-trip through its quoted literal",
                index
            );
        }
    }

    /// Control characters in arbitrary headers are escaped, so the rendered
    /// pairs never emit raw control characters.
    #[test]
    fn example_pairs_escape_control_characters_in_headers(
        headers in proptest::collection::vec(any::<String>(), 0..8),
        cells in proptest::collection::vec(any::<String>(), 0..8),
    ) {
        let rendered = format_example_pairs(&headers, &cells);
        prop_assert!(
            !rendered.chars().any(char::is_control),
            "example pairs must not contain raw control characters from headers or values: {:?}",
            rendered
        );
    }
}
