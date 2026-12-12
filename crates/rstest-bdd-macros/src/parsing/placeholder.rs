//! Placeholder substitution for Scenario Outline step text.
//!
//! This module provides utilities for substituting `<placeholder>` tokens in
//! Gherkin step text with values from an Examples table row. This enables the
//! cucumber-rs-style parameterization where `Given I have <count> items` with
//! an Examples row `| count | = | 5 |` becomes `Given I have 5 items`.

use std::sync::LazyLock;

use regex::Regex;
use thiserror::Error;

/// Regex pattern matching `<placeholder>` tokens in step text.
///
/// Captures the placeholder name without the angle brackets, including spaces
/// and punctuation commonly used in Gherkin Examples headers.
pub(crate) static PLACEHOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    // Safe: The regex pattern is a compile-time constant and is valid.
    let Ok(regex) = Regex::new(r"<([^>\s][^>]*)>") else {
        unreachable!("placeholder regex is valid");
    };
    regex
});

/// Error returned when a placeholder references a non-existent column.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "Placeholder '<{placeholder}>' not found in Examples table. Available columns: [{available_columns_display}]"
)]
pub struct PlaceholderError {
    /// The placeholder name that was not found.
    pub placeholder: String,
    /// The available column headers in the Examples table.
    pub available_columns: Vec<String>,
    /// Stores the internal `available_columns_display` value.
    available_columns_display: String,
}

/// Substitutes `<placeholder>` tokens in text with values from an Examples row.
///
/// Each placeholder token (e.g., `<count>`) is replaced with the corresponding
/// value from the row, matched by column header name. Placeholders are found
/// in the original text only and each value is inserted once, never rescanned,
/// so a substituted value that itself looks like a placeholder (for example a
/// cell holding `<b>`) is kept verbatim rather than being substituted again.
///
/// # Arguments
///
/// * `text` - The text containing placeholders to substitute
/// * `headers` - Column headers from the Examples table
/// * `row` - Values for the current row, aligned with headers
///
/// # Returns
///
/// The text with all placeholders substituted, or an error if any placeholder
/// references a column that doesn't exist in the headers.
///
/// # Examples
///
/// ```ignore
/// let text = "I have <count> <item>";
/// let headers = vec!["count".to_string(), "item".to_string()];
/// let row = vec!["5".to_string(), "apples".to_string()];
/// let result = substitute_placeholders(text, &headers, &row);
/// assert_eq!(
///     result.unwrap(),
///     "I have 5 apples",
///     "the placeholders should be substituted",
/// );
/// ```
pub fn substitute_placeholders(
    text: &str,
    headers: &[String],
    row: &[String],
) -> Result<String, PlaceholderError> {
    // Resolve every value first so an unknown placeholder still fails
    // before anything is substituted.
    let values = PLACEHOLDER_RE
        .captures_iter(text)
        .map(|cap| example_value(&cap[1], headers, row))
        .collect::<Result<Vec<_>, _>>()?;

    // `replace_all` visits the same matches in the same order and never
    // rescans the values it inserts.
    let mut values = values.into_iter();
    let result = PLACEHOLDER_RE
        .replace_all(text, |_: &regex::Captures<'_>| {
            values.next().unwrap_or_default()
        })
        .into_owned();

    Ok(result)
}

/// Looks up the row value for the Examples column named `placeholder`.
///
/// Scope: private to this module and called only by
/// [`substitute_placeholders`]. It assumes `row` is aligned with `headers`, an
/// invariant the outline parser guarantees, so other callers should go
/// through `substitute_placeholders` rather than reuse it directly.
///
/// # Examples
///
/// ```ignore
/// let headers = vec!["count".to_string()];
/// let row = vec!["5".to_string()];
/// assert_eq!(
///     example_value("count", &headers, &row).unwrap(),
///     "5",
///     "the count column should return its row value",
/// );
/// assert!(
///     example_value("missing", &headers, &row).is_err(),
///     "an unknown column should be an error",
/// );
/// ```
fn example_value<'a>(
    placeholder: &str,
    headers: &[String],
    row: &'a [String],
) -> Result<&'a str, PlaceholderError> {
    let idx = headers
        .iter()
        .position(|h| h == placeholder)
        .ok_or_else(|| PlaceholderError {
            placeholder: placeholder.to_owned(),
            available_columns: headers.to_vec(),
            available_columns_display: headers.join(", "),
        })?;

    // Invariant: headers and row must have equal length; panic if violated.
    let Some(value) = row.get(idx) else {
        panic!("row length must match headers length; this indicates a parsing bug");
    };
    Ok(value)
}

/// Checks if a text contains any placeholder tokens.
///
/// Returns `true` if the text contains at least one `<placeholder>` pattern.
pub fn contains_placeholders(text: &str) -> bool { PLACEHOLDER_RE.is_match(text) }

/// Extracts all placeholder names from a text.
///
/// Returns a vector of placeholder names (without angle brackets) found in the
/// text, preserving the order of first occurrence.
#[cfg(test)]
fn extract_placeholder_names(text: &str) -> Vec<String> {
    PLACEHOLDER_RE
        .captures_iter(text)
        .map(|cap| cap[1].to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    //! Unit tests for parsing placeholder syntax.

    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(
        "I have <count> items",
        vec!["count".to_owned()],
        vec!["5".to_owned()],
        "I have 5 items"
    )]
    #[case(
        "I have <count> <item>",
        vec!["count".to_owned(), "item".to_owned()],
        vec!["5".to_owned(), "apples".to_owned()],
        "I have 5 apples"
    )]
    #[case(
        "<val> plus <val> equals double <val>",
        vec!["val".to_owned()],
        vec!["3".to_owned()],
        "3 plus 3 equals double 3"
    )]
    #[case(
        "I have 5 items",
        vec!["count".to_owned()],
        vec!["10".to_owned()],
        "I have 5 items"
    )]
    #[case(
        "I have <count> items",
        vec!["count".to_owned()],
        vec![String::new()],
        "I have  items"
    )]
    #[case(
        "<a> <b>",
        vec!["a".to_owned(), "b".to_owned()],
        vec!["<b>".to_owned(), "x".to_owned()],
        "<b> x"
    )]
    #[case(
        "<b> then <a>",
        vec!["a".to_owned(), "b".to_owned()],
        vec!["x".to_owned(), "<a>".to_owned()],
        "<a> then x"
    )]
    fn substitute_placeholders_cases(
        #[case] text: &str,
        #[case] headers: Vec<String>,
        #[case] row: Vec<String>,
        #[case] expected: &str,
    ) {
        let Ok(result) = substitute_placeholders(text, &headers, &row) else {
            panic!("placeholder substitution should succeed");
        };
        assert_eq!(
            result, expected,
            "substituted text should match the expected text"
        );
    }

    /// Generates a distinct sequence of placeholder names in a stable order.
    fn unique_headers() -> impl Strategy<Value = Vec<String>> {
        proptest::collection::vec("[a-z][a-z0-9_]{0,7}", 1..4).prop_map(|names| {
            let mut unique: Vec<String> = Vec::new();
            for name in names {
                if !unique.contains(&name) {
                    unique.push(name);
                }
            }
            unique
        })
    }

    /// Generates one row value per header, sometimes placeholder-like.
    fn row_values(headers: Vec<String>) -> impl Strategy<Value = Vec<String>> {
        let placeholder_values =
            proptest::sample::select(headers.clone()).prop_map(|name| format!("<{name}>"));
        proptest::collection::vec(
            prop_oneof![any::<String>(), placeholder_values],
            headers.len(),
        )
    }

    /// One segment of the generated step text.
    #[derive(Clone, Debug)]
    enum Segment {
        /// Literal text that the placeholder scanner ignores.
        Literal(String),
        /// A placeholder naming the header at this index.
        Placeholder(usize),
    }

    /// Generates one literal or placeholder segment.
    fn segment(header_count: usize) -> impl Strategy<Value = Segment> {
        prop_oneof![
            "[^<>]{0,8}".prop_map(|literal| Segment::Literal(literal.to_owned())),
            (0..header_count).prop_map(Segment::Placeholder),
        ]
    }

    /// Renders the step text and the independently computed expected output.
    fn render(segments: &[Segment], headers: &[String], row: &[String]) -> (String, String) {
        let mut text = String::new();
        let mut expected = String::new();
        for segment in segments {
            match segment {
                Segment::Literal(literal) => {
                    text.push_str(literal);
                    expected.push_str(literal);
                }
                Segment::Placeholder(index) => {
                    text.push('<');
                    text.push_str(&headers[*index]);
                    text.push('>');
                    expected.push_str(&row[*index]);
                }
            }
        }
        (text, expected)
    }

    proptest! {
        /// Every placeholder is replaced from the original text, and inserted
        /// values are never treated as placeholders themselves.
        #[test]
        fn substitution_never_rescans_inserted_values(
            case in unique_headers().prop_flat_map(|headers| {
                let row = row_values(headers.clone());
                let segments = proptest::collection::vec(segment(headers.len()), 0..8);
                (Just(headers), row, segments)
            }),
        ) {
            let (headers, row, segments) = case;
            let (text, expected) = render(&segments, &headers, &row);
            let result = substitute_placeholders(&text, &headers, &row)
                .expect("generated headers must resolve every placeholder");
            prop_assert_eq!(
                result,
                expected,
                "inserted values must not be rescanned"
            );
        }

        /// An unknown placeholder fails before any substitution happens.
        #[test]
        fn unknown_placeholder_errors_before_substitution(
            case in unique_headers().prop_flat_map(|headers| {
                let row = row_values(headers.clone());
                (Just(headers), row)
            }),
            missing in "[a-z][a-z0-9_]{8,12}",
        ) {
            let (headers, row) = case;
            let text = format!("<{}> <{missing}>", headers[0]);
            let error = substitute_placeholders(&text, &headers, &row)
                .expect_err("an unknown placeholder must fail substitution");
            prop_assert_eq!(
                error.placeholder,
                missing,
                "the error should name the unknown placeholder"
            );
            prop_assert_eq!(
                error.available_columns,
                headers,
                "the error should list the available columns"
            );
        }
    }

    #[test]
    fn error_on_undefined_placeholder() {
        let text = "I have <undefined> items";
        let headers = vec!["count".to_owned()];
        let row = vec!["5".to_owned()];

        let Err(err) = substitute_placeholders(text, &headers, &row) else {
            panic!("undefined placeholder should fail substitution");
        };
        assert_eq!(err.placeholder, "undefined");
        assert_eq!(err.available_columns, vec!["count".to_owned()]);
    }

    #[test]
    fn placeholder_with_underscores() {
        let text = "The <user_name> has <item_count> items";
        let headers = vec!["user_name".to_owned(), "item_count".to_owned()];
        let row = vec!["Alice".to_owned(), "42".to_owned()];

        let Ok(result) = substitute_placeholders(text, &headers, &row) else {
            panic!("placeholder substitution should succeed");
        };
        assert_eq!(result, "The Alice has 42 items");
    }

    #[test]
    fn placeholder_with_spaces_and_hyphens() {
        let text = "The <start count> includes <item-id>";
        let headers = vec!["start count".to_owned(), "item-id".to_owned()];
        let row = vec!["3".to_owned(), "apples".to_owned()];

        let Ok(result) = substitute_placeholders(text, &headers, &row) else {
            panic!("placeholder substitution should succeed");
        };
        assert_eq!(result, "The 3 includes apples");
    }

    #[test]
    fn contains_placeholders_returns_true() {
        assert!(contains_placeholders("I have <count> items"));
        assert!(contains_placeholders("<a> and <b>"));
    }

    #[test]
    fn contains_placeholders_returns_false() {
        assert!(!contains_placeholders("I have 5 items"));
        assert!(!contains_placeholders("No placeholders here"));
        assert!(!contains_placeholders("Angle brackets < > without names"));
    }

    #[test]
    fn extract_placeholder_names_finds_all() {
        let names = extract_placeholder_names("I have <count> <item> and <count> more");
        assert_eq!(names, vec!["count", "item", "count"]);
    }

    #[test]
    fn extract_placeholder_names_empty_when_none() {
        let names = extract_placeholder_names("No placeholders here");
        assert_eq!(names, Vec::<String>::new());
    }
}
