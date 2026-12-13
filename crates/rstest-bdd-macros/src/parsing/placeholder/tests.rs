//! Unit and property tests for placeholder substitution.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// Build owned strings from borrowed test data.
fn owned(values: &[&str]) -> Vec<String> { values.iter().map(|&value| value.to_owned()).collect() }

#[rstest]
#[case::single("I have <count> items", &["count"], &["5"], "I have 5 items")]
#[case::several("I have <count> <item>", &["count", "item"], &["5", "apples"], "I have 5 apples")]
#[case::repeated(
    "<val> plus <val> equals double <val>",
    &["val"],
    &["3"],
    "3 plus 3 equals double 3"
)]
#[case::no_placeholders("I have 5 items", &["count"], &["10"], "I have 5 items")]
#[case::empty_value("I have <count> items", &["count"], &[""], "I have  items")]
#[case::value_names_later_column("<a> <b>", &["a", "b"], &["<b>", "x"], "<b> x")]
#[case::value_names_earlier_column("<b> then <a>", &["a", "b"], &["x", "<a>"], "<a> then x")]
#[case::value_names_itself("<a><a>", &["a"], &["<a>"], "<a><a>")]
#[case::underscores(
    "The <user_name> has <item_count> items",
    &["user_name", "item_count"],
    &["Alice", "42"],
    "The Alice has 42 items"
)]
#[case::spaces_and_hyphens(
    "The <start count> includes <item-id>",
    &["start count", "item-id"],
    &["3", "apples"],
    "The 3 includes apples"
)]
fn declared_placeholders_are_substituted_once(
    #[case] text: &str,
    #[case] headers: &[&str],
    #[case] row: &[&str],
    #[case] expected: &str,
) {
    assert_eq!(
        substitute_placeholders(text, &owned(headers), &owned(row)),
        expected,
        "substituted text should match the expected text"
    );
}

#[rstest]
#[case::undeclared_token("I have <undefined> items", &["count"], &["5"], "I have <undefined> items")]
#[case::xml_around_placeholder(
    "<message><item><label></item></message>",
    &["label"],
    &["apples"],
    "<message><item>apples</item></message>"
)]
#[case::xml_attributes(
    r#"<item id="<id>" kind="fruit"/>"#,
    &["id"],
    &["7"],
    r#"<item id="7" kind="fruit"/>"#
)]
#[case::generic_type("a Vec<String> of <count>", &["count"], &["2"], "a Vec<String> of 2")]
#[case::unclosed_bracket_before_placeholder(
    "if x <y then <count>",
    &["count"],
    &["2"],
    "if x <y then 2"
)]
#[case::nested_brackets("<<count>>", &["count"], &["2"], "<2>")]
#[case::case_sensitive("<Count> <count>", &["count"], &["2"], "<Count> 2")]
#[case::padded_name_is_literal("< count> <count >", &["count"], &["2"], "< count> <count >")]
#[case::empty_name_is_literal("<> <count>", &["", "count"], &["x", "2"], "<> 2")]
#[case::lone_brackets("1 < 2 > 0", &["count"], &["2"], "1 < 2 > 0")]
#[case::trailing_open_bracket("<count> <", &["count"], &["2"], "2 <")]
fn undeclared_angle_bracket_text_is_literal(
    #[case] text: &str,
    #[case] headers: &[&str],
    #[case] row: &[&str],
    #[case] expected: &str,
) {
    assert_eq!(
        substitute_placeholders(text, &owned(headers), &owned(row)),
        expected,
        "only declared Examples columns should be substituted"
    );
}

#[test]
#[should_panic(expected = "row length must match headers length")]
fn short_row_is_a_parsing_bug() {
    let _ = substitute_placeholders("<a> <b>", &owned(&["a", "b"]), &owned(&["x"]));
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
    /// Literal text that holds no angle brackets.
    Literal(String),
    /// A placeholder naming the header at this index.
    Placeholder(usize),
    /// An angle-bracket token that names no header.
    ///
    /// Headers are lower case, so an upper-case name can never be declared.
    Undeclared(String),
}

/// Generates one literal, placeholder, or undeclared-token segment.
fn segment(header_count: usize) -> impl Strategy<Value = Segment> {
    prop_oneof![
        "[^<>]{0,8}".prop_map(Segment::Literal),
        (0..header_count).prop_map(Segment::Placeholder),
        "/?[A-Z][A-Z0-9 =\"-]{0,7}".prop_map(Segment::Undeclared),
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
                let token = format!("<{header}>");
                text.push_str(&token);
                expected.push_str(value);
            }
            Segment::Undeclared(name) => {
                let token = format!("<{name}>");
                text.push_str(&token);
                expected.push_str(&token);
            }
        }
    }
    (text, expected)
}

proptest! {
    /// Every declared placeholder is replaced from the original text, inserted
    /// values are never treated as placeholders themselves, and tokens that
    /// name no header are copied unchanged.
    #[test]
    fn substitution_is_single_pass_and_header_directed(
        case in unique_headers().prop_flat_map(|headers| {
            let row = row_values(headers.clone());
            let segments = proptest::collection::vec(segment(headers.len()), 0..8);
            (Just(headers), row, segments)
        }),
    ) {
        let (headers, row, segments) = case;
        let (text, expected) = render(&segments, &headers, &row);
        prop_assert_eq!(
            substitute_placeholders(&text, &headers, &row),
            expected,
            "declared placeholders are substituted once; all other text is literal"
        );
    }

    /// Text is returned unchanged when no Examples column is declared.
    #[test]
    fn text_without_declared_columns_is_unchanged(text in any::<String>()) {
        prop_assert_eq!(
            substitute_placeholders(&text, &[], &[]),
            text,
            "nothing can be substituted without declared columns"
        );
    }
}

#[test]
fn contains_placeholders_returns_true() {
    assert!(
        contains_placeholders("I have <count> items"),
        "a single token should be detected"
    );
    assert!(
        contains_placeholders("<a> and <b>"),
        "several tokens should be detected"
    );
}

#[test]
fn contains_placeholders_returns_false() {
    assert!(
        !contains_placeholders("I have 5 items"),
        "plain text holds no token"
    );
    assert!(
        !contains_placeholders("Angle brackets < > without names"),
        "a padded, empty bracket pair is not token-shaped"
    );
}

#[test]
fn extract_placeholder_names_finds_all() {
    let names = extract_placeholder_names("I have <count> <item> and <count> more");
    assert_eq!(
        names,
        vec!["count", "item", "count"],
        "every token-shaped name should be listed in order"
    );
}

#[test]
fn extract_placeholder_names_empty_when_none() {
    let names = extract_placeholder_names("No placeholders here");
    assert_eq!(
        names,
        Vec::<String>::new(),
        "text without tokens should list no names"
    );
}
