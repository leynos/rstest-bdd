//! Tests for placeholder extraction logic.

use rstest::rstest;
use rstest_bdd::{
    PlaceholderError,
    StepPattern,
    StepPatternError,
    StepText,
    extract_placeholders,
    localization::{ScopedLocalization, strip_directional_isolates},
};
use unic_langid::langid;

mod support;
use support::{compiled, expect_placeholder_syntax};

#[rstest]
#[case("literal text", true)]
#[case("value {n:}", false)]
fn test_compile_patterns(#[case] pattern_string: &'static str, #[case] expected_ok: bool) {
    let pattern = StepPattern::from(pattern_string);

    // First compile attempt
    let first_result = pattern.compile();
    assert_eq!(
        first_result.is_ok(),
        expected_ok,
        "first compile for '{pattern_string}' should {} but {}",
        if expected_ok { "succeed" } else { "fail" },
        if first_result.is_ok() {
            "succeeded"
        } else {
            "failed"
        },
    );

    // Second compile verifies idempotence (success) or failure persistence
    let second_result = pattern.compile();
    assert_eq!(
        second_result.is_ok(),
        expected_ok,
        "second compile for '{pattern_string}' should {} but {}",
        if expected_ok {
            "succeed (idempotent)"
        } else {
            "continue to fail"
        },
        if second_result.is_ok() {
            "succeeded"
        } else {
            "failed"
        },
    );
}

#[test]
fn extract_placeholders_compiles_lazily_on_first_use() {
    // Verify extract_placeholders works with an uncompiled pattern (lazy compilation)
    let pattern = StepPattern::from("value {n:u32}");

    // First call should compile and extract successfully
    let Ok(caps) = extract_placeholders(&pattern, StepText::from("value 42")) else {
        panic!("first extraction should succeed");
    };
    assert_eq!(caps, vec!["42"]);

    // Subsequent calls reuse the cached compilation
    let Ok(caps2) = extract_placeholders(&pattern, StepText::from("value 99")) else {
        panic!("subsequent extraction should succeed");
    };
    assert_eq!(caps2, vec!["99"]);
}

#[test]
fn extract_placeholders_returns_error_for_invalid_pattern() {
    // Verify that invalid patterns produce errors, not panics
    let pattern = StepPattern::from("value {n:}");

    let Err(err) = extract_placeholders(&pattern, StepText::from("value 42")) else {
        panic!("invalid pattern should return an error");
    };

    // The error should be InvalidPlaceholder, not a panic
    assert!(
        matches!(err, PlaceholderError::InvalidPlaceholder(_)),
        "error should be InvalidPlaceholder, got: {err:?}",
    );
}

/// Assert that `pat` captures exactly `expected` from `text`.
fn assert_captures(pat: &StepPattern, text: &str, expected: &[&str]) {
    let Ok(caps) = extract_placeholders(pat, StepText::from(text)) else {
        panic!("match expected for {text}");
    };
    assert_eq!(caps, expected, "captures for {text}");
}

/// Assert that `pat` rejects `text`.
fn assert_rejects(pat: &StepPattern, text: &str) {
    assert!(
        extract_placeholders(pat, StepText::from(text)).is_err(),
        "{text} should not match",
    );
}

/// Assert that `pat` accepts every sample.
fn assert_accepts_all(pat: &StepPattern, samples: &[&str]) {
    for sample in samples {
        assert!(
            extract_placeholders(pat, StepText::from(*sample)).is_ok(),
            "{sample} should match",
        );
    }
}

#[test]
fn u32_hint_matches_positive_integers_only() {
    let pat = compiled("value {n:u32}");
    assert_captures(&pat, "value 42", &["42"]);
    assert_rejects(&pat, "value none");
}

#[test]
fn i32_hint_matches_negative_integers_but_not_floats() {
    let pat = compiled("value {n:i32}");
    assert_captures(&pat, "value -42", &["-42"]);
    assert_rejects(&pat, "value 42.5");
}

#[test]
fn isize_hint_matches_negative_integers() {
    assert_captures(&compiled("value {n:isize}"), "value -7", &["-7"]);
}

#[test]
fn f64_hint_matches_floating_point_forms() {
    let pat = compiled("value {n:f64}");
    assert_captures(&pat, "value 2.71828", &["2.71828"]);
    assert_rejects(&pat, "value none");
    assert_accepts_all(
        &pat,
        &[
            "value 1e-3",
            "value -0.001",
            "value .5",
            "value 42.",
            "value 1e3",
            "value -1E-9",
            "value -.5",
            "value +3.0",
            "value NaN",
            "value inf",
            "value Infinity",
        ],
    );
}

#[test]
fn f32_hint_matches_special_float_values() {
    assert_accepts_all(
        &compiled("value {n:f32}"),
        &["value NaN", "value inf", "value Infinity"],
    );
}

#[rstest]
#[case("value {n:foo}", "value anything", "anything")]
fn invalid_type_hint_is_generic(
    #[case] pattern: &'static str,
    #[case] input: &'static str,
    #[case] expected: &'static str,
) {
    // Unknown type hints fall back to a non-greedy match.
    let pat = compiled(pattern);
    let caps = extract_placeholders(&pat, StepText::from(input))
        .expect("invalid type hint should still capture");
    assert_eq!(caps, vec![expected]);
}

#[test]
fn malformed_type_hint_is_error() {
    // Empty type hint now yields a compilation error.
    let err = expect_placeholder_syntax(StepPattern::from("value {n:}"));
    assert_eq!(err.position, 6);
    assert_eq!(err.placeholder.as_deref(), Some("n"));

    // Whitespace between the name and colon also produces an error.
    expect_placeholder_syntax(StepPattern::from("value {n : f64}"));

    // Whitespace immediately after the colon is invalid.
    expect_placeholder_syntax(StepPattern::from("value {n: f64}"));

    // Trailing whitespace before the closing brace is invalid.
    expect_placeholder_syntax(StepPattern::from("value {n:f64 }"));

    // Whitespace on both sides of the type hint is invalid.
    expect_placeholder_syntax(StepPattern::from("value {n: f64 }"));
}

#[test]
fn whitespace_before_closing_brace_is_error() {
    for pattern in ["value {n }", "value {n   }"] {
        let err = expect_placeholder_syntax(StepPattern::from(pattern));
        assert_eq!(err.position, 6);
        assert_eq!(err.placeholder.as_deref(), Some("n"));
    }
}

/// Shapes the macro's legacy scanner rejected but the shared grammar accepts.
///
/// The macro now uses this same grammar, so these rows pin the run-time
/// matching the compile-pass fixture `step_pattern_shared_compiler.rs` relies
/// on.
#[rstest]
#[case("nested {outer {inner}} tail", "nested text tail", &["text"])]
#[case("literal { literal } text", "literal { literal } text", &[])]
#[case("digits {1x} and { 1x}", "digits {1x} and { 1x}", &[])]
#[case("body {name extra} tail", "body value tail", &["value"])]
#[case("body {name-extra} tail", "body value tail", &["value"])]
fn shared_grammar_accepts_formerly_rejected_shapes(
    #[case] pattern: &'static str,
    #[case] input: &'static str,
    #[case] expected: &[&str],
) {
    assert_captures(&compiled(pattern), input, expected);
}

#[test]
fn extraction_reports_invalid_placeholder_error() {
    let pat = StepPattern::from("value {n:}");
    let err = extract_placeholders(&pat, StepText::from("value 1"))
        .expect_err("placeholder error expected");
    assert!(matches!(err, PlaceholderError::InvalidPlaceholder(_)));
    assert_eq!(
        strip_directional_isolates(&err.to_string()),
        concat!(
            "invalid placeholder syntax: invalid placeholder in step pattern at byte 6 (zero-based) ",
            "for placeholder 'n'",
        ),
    );
}

#[test]
fn invalid_pattern_error_display() {
    #[expect(
        clippy::invalid_regex,
        reason = "deliberate invalid regex to test error display"
    )]
    let regex_err = regex::Regex::new("(").expect_err("invalid regex should error");
    let expected = format!("invalid step pattern: {regex_err}");
    let err: PlaceholderError = StepPatternError::from(regex_err).into();
    assert!(matches!(err, PlaceholderError::InvalidPattern(_)));
    assert_eq!(strip_directional_isolates(&err.to_string()), expected);
}

#[test]
fn placeholder_error_display_in_french() {
    let guard = match ScopedLocalization::new(&[langid!("fr")]) {
        Ok(guard) => guard,
        Err(error) => panic!("failed to scope French locale: {error}"),
    };
    let pat = StepPattern::from("value {n:}");
    let err = extract_placeholders(&pat, StepText::from("value 1"))
        .expect_err("placeholder error expected");
    let display = strip_directional_isolates(&err.to_string());
    assert!(display.contains("syntaxe de paramètre invalide"));
    drop(guard);
}

#[test]
fn string_hint_captures_quoted_values() {
    // :string hint matches double-quoted strings
    let pat = compiled("message is {text:string}");
    let text = StepText::from(r#"message is "hello world""#);
    let Ok(caps) = extract_placeholders(&pat, text) else {
        panic!("match expected for :string with double quotes");
    };
    // Captured value includes quotes (stripping happens in generated code)
    assert_eq!(caps, vec![r#""hello world""#]);

    // :string hint matches single-quoted strings
    let text = StepText::from("message is 'hello world'");
    let Ok(caps) = extract_placeholders(&pat, text) else {
        panic!("match expected for :string with single quotes");
    };
    assert_eq!(caps, vec!["'hello world'"]);

    // :string hint does not match unquoted text
    assert!(
        extract_placeholders(&pat, StepText::from("message is hello world")).is_err(),
        "unquoted text should not match :string",
    );

    // :string hint matches empty quoted strings
    let text = StepText::from(r#"message is """#);
    let Ok(caps) = extract_placeholders(&pat, text) else {
        panic!("match expected for :string with empty double quotes");
    };
    assert_eq!(caps, vec![r#""""#]);
}

#[test]
fn string_hint_with_multiple_placeholders() {
    // Mixed placeholders: :string and :u32
    let pat = compiled("user {name:string} has {count:u32} items");
    let text = StepText::from(r#"user "Alice" has 5 items"#);
    let Ok(caps) = extract_placeholders(&pat, text) else {
        panic!("match expected for mixed :string and :u32");
    };
    assert_eq!(caps, vec![r#""Alice""#, "5"]);

    // Verify type constraints are enforced for each placeholder
    assert!(
        extract_placeholders(&pat, StepText::from("user Alice has 5 items")).is_err(),
        "unquoted name should not match :string",
    );
    assert!(
        extract_placeholders(&pat, StepText::from(r#"user "Alice" has five items"#)).is_err(),
        "non-numeric count should not match :u32",
    );
}
