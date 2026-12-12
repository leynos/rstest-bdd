//! Unit and property tests for placeholder substitution.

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
    let header_count = headers.len();
    let placeholder_values = proptest::sample::select(headers).prop_map(|name| format!("<{name}>"));
    proptest::collection::vec(
        prop_oneof![any::<String>(), placeholder_values],
        header_count,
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
        "[^<>]{0,8}".prop_map(Segment::Literal),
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
                let Some(header) = headers.get(*index) else {
                    panic!("placeholder index must name a header");
                };
                let Some(value) = row.get(*index) else {
                    panic!("placeholder index must name a row value");
                };
                text.push('<');
                text.push_str(header);
                text.push('>');
                expected.push_str(value);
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
        let Some(first_header) = headers.first() else {
            panic!("generated headers must not be empty");
        };
        let text = format!("<{first_header}> <{missing}>");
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
