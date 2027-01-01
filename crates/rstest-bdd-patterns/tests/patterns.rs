//! Behavioural tests for the public pattern parsing surface.
#![expect(clippy::expect_used, reason = "test asserts conversion path")]

use regex::Regex;
use rstest::rstest;
use rstest_bdd_patterns::{
    build_regex_from_pattern,
    compile_regex_from_pattern,
    extract_captured_values,
    get_type_pattern,
    pattern::lexer::lex_pattern,
};

#[path = "support/pattern_props_ranges.rs"]
mod token_ranges;

#[test]
fn compile_regex_from_pattern_smoke_test() {
    let regex =
        compile_regex_from_pattern("Given {n:u32}").expect("pattern should compile into regex");
    assert!(regex.is_match("Given 12"));

    // Negative match assertions guard against false positives.
    assert!(
        !regex.is_match("Given twelve"),
        "Should not match non-numeric value"
    );
    assert!(!regex.is_match("Given"), "Should not match missing value");
    assert!(
        !regex.is_match("Given 12x"),
        "Should not match extra characters after number"
    );

    assert!(
        compile_regex_from_pattern("broken {").is_err(),
        "malformed pattern should fail to compile"
    );
}

#[test]
fn compile_regex_from_pattern_edge_cases() {
    // Multiple placeholders
    let regex = compile_regex_from_pattern("Add {a:u32} and {b:u32}").expect("should compile");
    assert!(regex.is_match("Add 1 and 2"));

    // Unsupported type falls back to a lazy capture
    let regex = compile_regex_from_pattern("Value is {x:unknown}")
        .expect("unknown type should fallback to lazy match");
    assert!(regex.is_match("Value is apples"));

    // Empty pattern
    let regex = compile_regex_from_pattern("").expect("empty pattern should compile");
    assert!(regex.is_match(""));

    // Special regex characters in pattern
    let price_pattern = format!(
        "Price is {symbol}{pattern}",
        symbol = '$',
        pattern = "{p:u32}"
    );
    let regex = compile_regex_from_pattern(&price_pattern).expect("should compile");
    let price_input = format!("Price is {symbol}{value}", symbol = '$', value = 42);
    assert!(regex.is_match(&price_input));

    // Placeholder at start and end
    let regex = compile_regex_from_pattern("{x:u32} plus {y:u32}").expect("should compile");
    assert!(regex.is_match("12 plus 34"));

    // Adjacent placeholders
    let regex = compile_regex_from_pattern("{x:u32}{y:u32}").expect("should compile");
    assert!(regex.is_match("1234"), "Should match two adjacent numbers");
    assert!(
        !regex.is_match("12 34"),
        "Should not match numbers separated by space"
    );
    assert!(
        !regex.is_match("abcd"),
        "Should not match non-numeric input"
    );

    // Pattern with only placeholder
    let regex = compile_regex_from_pattern("{x:u32}").expect("should compile");
    assert!(regex.is_match("99"));
}

#[test]
fn builds_regex_and_extracts_values() {
    let regex_src =
        build_regex_from_pattern("I have {count:u32} cukes").expect("pattern should compile");
    let regex = Regex::new(&regex_src).expect("regex should compile");
    let captures = extract_captured_values(&regex, "I have 12 cukes")
        .expect("expected captures for test step");
    assert_eq!(captures, vec!["12".to_owned()]);
}

#[test]
fn exposes_placeholder_error_details() {
    let Err(err) = build_regex_from_pattern("{value:}") else {
        panic!("expected placeholder error");
    };
    let info = match err {
        rstest_bdd_patterns::PatternError::Placeholder(info) => info,
        rstest_bdd_patterns::PatternError::Regex(other) => {
            panic!("expected placeholder error, got regex error {other}")
        }
    };
    assert_eq!(info.placeholder.as_deref(), Some("value"));
    assert!(info.to_string().contains("value"));
}

#[test]
fn maps_unknown_type_hint_to_lazy_match() {
    assert_eq!(get_type_pattern(Some("Custom")), r".+?");
    assert_eq!(get_type_pattern(None), r".+?");
}

#[test]
fn rejects_placeholder_hint_with_whitespace() {
    let Err(err) = build_regex_from_pattern("{value:bad hint}") else {
        panic!("expected placeholder error");
    };
    assert!(err.to_string().contains("invalid placeholder"));
}

#[test]
fn rejects_placeholder_hint_with_braces() {
    let Err(err) = build_regex_from_pattern("{value:Vec<{u32}>}") else {
        panic!("expected placeholder error");
    };
    assert!(err.to_string().contains("invalid placeholder"));
}

#[test]
fn string_hint_matches_double_quoted_strings() {
    let regex = compile_regex_from_pattern("CLI is parsed with {args:string}")
        .expect("string type hint should compile");

    assert!(
        regex.is_match(r#"CLI is parsed with "build --file foo.yml""#),
        "should match double-quoted string"
    );
    assert!(
        !regex.is_match("CLI is parsed with build --file foo.yml"),
        "should not match unquoted text"
    );
    assert!(
        !regex.is_match("CLI is parsed with"),
        "should not match missing value"
    );
}

/// Assert that a pattern matches or does not match the given test cases.
///
/// Each test case is a tuple of (input string, expected match result, description).
fn assert_pattern_matches(pattern: &str, test_cases: &[(&str, bool, &str)]) {
    let regex = compile_regex_from_pattern(pattern).expect("pattern should compile");
    for (input, expected, description) in test_cases {
        assert_eq!(regex.is_match(input), *expected, "{description}");
    }
}

#[test]
fn string_hint_matches_single_quoted_strings() {
    assert_pattern_matches(
        "name is {name:string}",
        &[
            ("name is 'Alice'", true, "should match single-quoted string"),
            (
                r#"name is "Bob""#,
                true,
                "should match double-quoted string",
            ),
        ],
    );
}

#[test]
fn string_hint_captures_include_quotes() {
    let regex_src =
        build_regex_from_pattern("value is {text:string}").expect("pattern should compile");
    let regex = Regex::new(&regex_src).expect("regex should compile");

    let captures = extract_captured_values(&regex, r#"value is "hello world""#)
        .expect("expected captures for quoted string");
    assert_eq!(
        captures,
        vec![r#""hello world""#.to_owned()],
        "captured value should include quotes (stripping happens in generated code)"
    );

    let captures = extract_captured_values(&regex, "value is 'single quoted'")
        .expect("expected captures for single-quoted string");
    assert_eq!(captures, vec!["'single quoted'".to_owned()]);
}

#[test]
fn string_hint_matches_empty_quoted_strings() {
    assert_pattern_matches(
        "value is {text:string}",
        &[
            (
                r#"value is """#,
                true,
                "should match empty double-quoted string",
            ),
            (
                "value is ''",
                true,
                "should match empty single-quoted string",
            ),
        ],
    );
}

#[rstest]
#[case::double_escaped_internal(r#"message is "Hello \"World\"""#, "escaped internal quotes")]
#[case::double_multiple_escaped(
    r#"message is "Say \"Hello\" to \"World\"""#,
    "multiple escaped quotes"
)]
#[case::double_escaped_backslash(r#"message is "Escaped backslash: \\""#, "escaped backslash")]
#[case::single_escaped_internal(r"message is 'Hello \'World\''", "escaped internal quotes")]
#[case::single_multiple_escaped(
    r"message is 'Say \'Hello\' to \'World\''",
    "multiple escaped quotes"
)]
#[case::single_escaped_backslash(r"message is 'Escaped backslash: \\'", "escaped backslash")]
fn string_hint_matches_escaped_quotes(#[case] input: &str, #[case] description: &str) {
    assert_pattern_matches("message is {text:string}", &[(input, true, description)]);
}

#[test]
fn string_hint_captures_escaped_quotes() {
    let regex = compile_regex_from_pattern("message is {text:string}")
        .expect("pattern with string hint should compile");

    // Double-quoted with escaped internal quotes
    let captures = extract_captured_values(&regex, r#"message is "Hello \"World\"""#)
        .expect("expected captures for escaped double quotes");
    assert_eq!(
        captures,
        vec![r#""Hello \"World\"""#.to_owned()],
        "captured value should include outer quotes and escaped internal quotes"
    );

    // Single-quoted with escaped internal quotes
    let captures = extract_captured_values(&regex, r"message is 'Hello \'World\''")
        .expect("expected captures for escaped single quotes");
    assert_eq!(
        captures,
        vec![r"'Hello \'World\''".to_owned()],
        "captured value should include outer quotes and escaped internal quotes"
    );
}

/// Token ranges tile the source, and the range model rejects a dropped token.
///
/// The pattern mixes a multibyte literal, escaped braces, an escaped
/// backslash, a doubled brace, a hint placeholder, a nested placeholder, a
/// stray balanced brace region and a trailing escape, so every lexer rule
/// contributes to the tiling.
#[test]
fn token_ranges_tile_the_source_and_reject_a_dropped_token() {
    use token_ranges::{RangeError, TokenCoverage, check_token_coverage};

    let source = "café \\{x\\} \\\\ {{y}} {outer {inner}} {n:u32} { lit } tail \\";
    let tokens = lex_pattern(source).expect("the pattern has valid placeholder syntax");
    let TokenCoverage { located, gaps } =
        check_token_coverage(source, &tokens).expect("the lexer's tokens should locate cleanly");
    assert!(
        gaps.is_empty(),
        "token ranges must tile the source with no gaps: {gaps:?}"
    );
    assert!(
        located.last().is_some_and(|last| last.end == source.len()),
        "the last token ends at the end of the source"
    );
    for pair in located.windows(2) {
        let [first, second] = pair else {
            continue;
        };
        assert_eq!(
            first.end, second.start,
            "tokens must be adjacent and in source order: {pair:?}"
        );
    }
    let mut missing = tokens;
    assert!(
        missing.len() > 2,
        "the sample pattern has several tokens to drop"
    );
    missing.remove(1);
    let detected = match check_token_coverage(source, &missing) {
        Ok(TokenCoverage { gaps, .. }) => !gaps.is_empty(),
        Err(RangeError::LiteralUnescaped { at, ch }) => at <= source.len() && ch != '\\',
        Err(RangeError::BadRange { start, end }) => start < end,
        Err(RangeError::BadBrace { index, found }) => index <= source.len() && found != Some(b'{'),
    };
    assert!(
        detected,
        "dropping a token must be reported as a gap, mismatch, or bad range"
    );
}

/// The range model rejects an unescaped brace carried inside literal text.
#[test]
fn token_ranges_reject_an_unescaped_brace_in_a_literal() {
    use rstest_bdd_patterns::pattern::lexer::Token;
    use token_ranges::{RangeError, check_token_coverage};

    let source = "{ 1 }";
    let misclassified = vec![Token::Literal(source.to_owned())];
    assert!(
        matches!(
            check_token_coverage(source, &misclassified),
            Err(RangeError::LiteralUnescaped { at: 0, ch: '{' })
        ),
        "a single unescaped opening brace must not locate inside a literal"
    );
    let misplaced_close = vec![
        Token::Literal(" 1 ".to_owned()),
        Token::CloseBrace { index: 4 },
    ];
    assert!(
        matches!(
            check_token_coverage(source, &misplaced_close),
            Err(RangeError::LiteralUnescaped { at: 0, ch: ' ' })
        ),
        "a leading literal that does not match the source must be rejected"
    );
}

/// The range model rejects a lone backslash before more source text.
#[test]
fn token_ranges_reject_a_non_trailing_backslash_in_a_literal() {
    use rstest_bdd_patterns::pattern::lexer::Token;
    use token_ranges::{RangeError, check_token_coverage};

    let source = r"\a}";
    let misclassified = vec![
        Token::Literal(r"\a".to_owned()),
        Token::CloseBrace { index: 2 },
    ];
    assert!(
        matches!(
            check_token_coverage(source, &misclassified),
            Err(RangeError::LiteralUnescaped { at: 0, ch: '\\' })
        ),
        "a lone backslash before more source text must not locate as a literal"
    );
}
