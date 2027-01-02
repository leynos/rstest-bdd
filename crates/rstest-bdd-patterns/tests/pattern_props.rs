//! Property tests comparing the shared pattern projection to a grammar oracle.
//!
//! The oracle is an independent, test-only tree interpreter. A generated tree
//! of pattern segments (literals, escapes including escaped braces, doubled
//! braces, valid and malformed placeholders, nested placeholder bodies, stray
//! braces and unmatched braces) is rendered to a pattern string and separately
//! evaluated to expected tokens, placeholders, spans, specificity and regex
//! source. The production `CompiledPattern` and `lex_pattern` must agree with
//! that model. Captures are checked through the real `regex` engine against the
//! ordered occurrence model.

#[path = "support/pattern_props_oracle.rs"]
mod support;

use std::fmt::Write as _;

use proptest::prelude::*;
use rstest::rstest;
use rstest_bdd_patterns::{
    CompiledPattern,
    PatternError,
    pattern::lexer::{Token, lex_pattern},
};
use support::{
    Coverage,
    TokenCoverage,
    check_token_coverage,
    evaluate,
    pattern_tree,
    placeholder_details,
    placeholder_name,
};

/// Assert that the lexer's tokens locate on the source and tile it in order.
fn assert_token_coverage(source: &str, tokens: &[Token]) -> Result<(), TestCaseError> {
    let TokenCoverage { located, gaps } = check_token_coverage(source, tokens)
        .map_err(|err| TestCaseError::fail(format!("{err:?} for {source:?}")))?;
    prop_assert!(
        gaps.is_empty(),
        "token ranges must tile {:?} with no gaps; found {:?}",
        source,
        gaps
    );
    prop_assert!(
        located.last().is_some_and(|last| last.end == source.len()),
        "the last token ends at the end of {:?}",
        source
    );
    for pair in located.windows(2) {
        let [first, second] = pair else {
            continue;
        };
        prop_assert_eq!(
            first.end,
            second.start,
            "tokens are adjacent and in source order for {:?}",
            source
        );
    }
    Ok(())
}

proptest! {
    /// The production projection matches the grammar oracle for every tree.
    #[test]
    fn projection_matches_grammar_oracle(tree in pattern_tree()) {
        let oracle = evaluate(&tree);
        if let Some(kind) = oracle.error {
            prop_assert!(
                CompiledPattern::compile(&oracle.source).is_err(),
                "oracle reported {kind} for {:?}",
                oracle.source
            );
            // Lexable error patterns (unmatched braces reach the compiler) still
            // expose a token stream, so their ranges are checked too.
            if let Ok(tokens) = lex_pattern(&oracle.source) {
                assert_token_coverage(&oracle.source, &tokens)?;
            }
            return Ok(());
        }
        let compiled = CompiledPattern::compile(&oracle.source)
            .map_err(|err| TestCaseError::fail(format!("{:?}: {err}", oracle.source)))?;
        prop_assert_eq!(compiled.regex().as_str(), oracle.regex.as_str());
        let occurrences: Vec<_> = compiled
            .occurrences()
            .iter()
            .map(|o| (o.name.clone(), o.hint.clone()))
            .collect();
        prop_assert_eq!(occurrences, oracle.placeholders.clone());
        let spans: Vec<_> = compiled
            .occurrences()
            .iter()
            .map(|o| (o.start, o.end))
            .collect();
        prop_assert_eq!(spans, oracle.spans.clone());
        prop_assert_eq!(compiled.occurrence_count(), oracle.placeholders.len());
        let mut distinct = Vec::new();
        for (name, _) in &oracle.placeholders {
            if !distinct.contains(name) {
                distinct.push(name.clone());
            }
        }
        let actual_distinct: Vec<String> =
            compiled.distinct_names().map(str::to_owned).collect();
        prop_assert_eq!(actual_distinct, distinct);

        let tokens = lex_pattern(&oracle.source)
            .map_err(|err| TestCaseError::fail(format!("{:?}: {err}", oracle.source)))?;
        let details = placeholder_details(&tokens);
        let expected: Vec<_> = oracle
            .placeholders
            .iter()
            .zip(&oracle.spans)
            .map(|((name, hint), (start, end))| {
                (name.clone(), hint.clone(), *start, *end)
            })
            .collect();
        prop_assert_eq!(&details, &expected);
        for (_, _, start, end) in &details {
            prop_assert!(*start < *end, "placeholder span is non-empty");
            prop_assert!(
                oracle.source.is_char_boundary(*start),
                "placeholder starts on a character boundary"
            );
            prop_assert!(
                oracle.source.is_char_boundary(*end),
                "placeholder ends on a character boundary"
            );
            let span = oracle
                .source
                .get(*start..*end)
                .ok_or_else(|| TestCaseError::fail("placeholder span is not a valid slice"))?;
            prop_assert!(
                span.starts_with('{') && span.ends_with('}'),
                "placeholder span covers its braces"
            );
        }
        for pair in details.windows(2) {
            let [first, second] = pair else {
                continue;
            };
            prop_assert!(
                first.3 <= second.2,
                "placeholder spans are in source order and do not overlap"
            );
        }
        for token in &tokens {
            match token {
                Token::Placeholder { start, end, .. } => {
                    prop_assert!(oracle.source.is_char_boundary(*start));
                    prop_assert!(oracle.source.is_char_boundary(*end));
                }
                Token::OpenBrace { index } | Token::CloseBrace { index } => {
                    prop_assert!(*index < oracle.source.len());
                    prop_assert!(
                        oracle.source.is_char_boundary(*index),
                        "brace index is on a character boundary"
                    );
                }
                Token::Literal(_) => {}
            }
        }
        assert_token_coverage(&oracle.source, &tokens)?;
    }

    /// Equal distinct-name sets with different multiplicities stay distinct.
    #[test]
    fn distinct_names_do_not_hide_multiplicity(
        a in placeholder_name(),
        b in placeholder_name(),
        repeats in 2usize..4,
    ) {
        prop_assume!(a != b);
        let once = format!("{{{a}}} and {{{b}}}");
        let repeated = format!("{} and {{{b}}}", format!("{{{a}}} ").repeat(repeats));
        let once_compiled = CompiledPattern::compile(&once)
            .map_err(|err| TestCaseError::fail(format!("{once}: {err}")))?;
        let repeated_compiled = CompiledPattern::compile(&repeated)
            .map_err(|err| TestCaseError::fail(format!("{repeated}: {err}")))?;
        let mut once_names: Vec<_> = once_compiled.distinct_names().map(str::to_owned).collect();
        let mut repeated_names: Vec<_> =
            repeated_compiled.distinct_names().map(str::to_owned).collect();
        once_names.sort();
        repeated_names.sort();
        prop_assert_eq!(once_names, repeated_names);
        prop_assert_ne!(
            once_compiled.occurrence_count(),
            repeated_compiled.occurrence_count()
        );
    }

    /// Captures follow the ordered occurrence model for valid generated trees.
    #[test]
    fn captures_follow_ordered_occurrences(
        literals in proptest::collection::vec("[a-d]{1,4}", 0..5),
        names in proptest::collection::vec(placeholder_name(), 1..4),
    ) {
        let mut source = String::new();
        let mut expected = Vec::new();
        for (index, name) in names.iter().enumerate() {
            // The prefix literal is emitted only when the generator produced
            // one for this occurrence; the rendered text mirrors that choice.
            if let Some(literal) = literals.get(index) {
                source.push_str(literal);
                source.push(' ');
            }
            source.push('{');
            source.push_str(name);
            source.push('}');
            // A separator keeps adjacent placeholders distinguishable under the
            // lazy capture pattern this grammar emits.
            if index + 1 < names.len() {
                source.push(' ');
            }
            let value = format!("v{index}");
            expected.push(value.clone());
        }
        let compiled = CompiledPattern::compile(&source)
            .map_err(|err| TestCaseError::fail(format!("capture-order source {source:?}: {err}")))?;
        let mut text = String::new();
        for index in 0..names.len() {
            if let Some(literal) = literals.get(index) {
                text.push_str(literal);
                text.push(' ');
            }
            let _ = write!(text, "v{index}");
            if index + 1 < names.len() {
                text.push(' ');
            }
        }
        let captures = rstest_bdd_patterns::extract_captured_values(compiled.regex(), &text);
        prop_assert_eq!(captures, Some(expected));
    }
}

/// Malformed hint and separator shapes are rejected.
#[rstest]
#[case("{n:}", "empty hint")]
#[case("{n: u32}", "leading hint space")]
#[case("{n:u32 }", "trailing hint space")]
#[case("{n:u32 extra}", "inner hint space")]
#[case(r"{n:\}", "escaped closing brace in hint")]
#[case(r"{n:\{}", "escaped opening brace in hint")]
#[case("{n:{u32}}", "nested brace in hint")]
#[case("{n :u32}", "space before colon")]
#[case("{n }", "space before close")]
fn malformed_hint_patterns_are_rejected(#[case] pattern: &str, #[case] reason: &str) {
    let result = CompiledPattern::compile(pattern);
    assert!(
        result.is_err(),
        "expected {pattern:?} to be rejected ({reason})"
    );
}

/// Escaped braces are literal text, not placeholder delimiters.
#[test]
fn escaped_braces_are_literal_text() {
    let compiled = CompiledPattern::compile(r"prefix \{x\} suffix")
        .expect("escaped braces should compile as literal text");
    assert_eq!(
        compiled.occurrence_count(),
        0,
        "escaped braces must not create a placeholder"
    );
    assert!(
        compiled.regex().is_match("prefix {x} suffix"),
        "the escaped braces match literal braces"
    );
}

/// A nested balanced body keeps the outer placeholder name and has no hint.
#[test]
fn nested_placeholder_uses_outer_name() {
    let compiled =
        CompiledPattern::compile("{outer {inner}}").expect("a balanced nested body should compile");
    assert_eq!(
        compiled.occurrence_count(),
        1,
        "the nested body is part of one placeholder"
    );
    let occurrence = compiled
        .occurrences()
        .first()
        .expect("the nested placeholder occurrence is recorded");
    assert_eq!(occurrence.name, "outer", "the outer name is used");
    assert_eq!(occurrence.hint, None, "the nested body is not a hint");
    assert_eq!(
        (occurrence.start, occurrence.end),
        (0, 15),
        "the span covers the whole nested placeholder"
    );
}

/// Duplicate names keep separate occurrences with their own spans and hints.
#[test]
fn duplicate_occurrences_preserve_spans() {
    let compiled =
        CompiledPattern::compile("{x} and {x:u32}").expect("duplicate names should compile");
    let occurrences = compiled.occurrences();
    assert_eq!(occurrences.len(), 2, "both occurrences are kept");
    let first = occurrences.first().expect("first occurrence is kept");
    assert_eq!(
        (
            first.name.as_str(),
            first.hint.as_deref(),
            first.start,
            first.end,
        ),
        ("x", None, 0, 3),
        "the first occurrence keeps its span and hint"
    );
    let second = occurrences.get(1).expect("second occurrence is kept");
    assert_eq!(
        (
            second.name.as_str(),
            second.hint.as_deref(),
            second.start,
            second.end,
        ),
        ("x", Some("u32"), 8, 15),
        "the second occurrence keeps its span and hint"
    );
    assert_eq!(
        compiled.distinct_names().collect::<Vec<_>>(),
        vec!["x"],
        "the distinct names collapse the duplicate"
    );
}

/// The generator reaches every segment and outcome class within its budget.
#[test]
fn generator_covers_each_segment_class() {
    use proptest::{
        strategy::ValueTree,
        test_runner::{Config, RngSeed, TestRunner},
    };

    let mut runner = TestRunner::new(Config {
        rng_seed: RngSeed::Fixed(0x1135),
        failure_persistence: None,
        ..Config::default()
    });
    let strategy = pattern_tree();
    let mut coverage = Coverage::default();
    for _ in 0..4096 {
        let tree = strategy
            .new_tree(&mut runner)
            .expect("pattern tree generation should succeed")
            .current();
        let oracle = evaluate(&tree);
        coverage.record(&tree, &oracle);
    }
    let missing = coverage.missing();
    assert!(
        missing.is_empty(),
        "generator did not reach classes: {missing:?}"
    );
}

#[test]
fn regex_error_is_reported_for_oversized_pattern() {
    let heavy = format!("prefix {}", "{value:f64}".repeat(20_000));
    let err = CompiledPattern::compile(&heavy).expect_err("pattern should be too large");
    assert!(
        matches!(err, PatternError::Regex(regex::Error::CompiledTooBig(_))),
        "expected CompiledTooBig, got {err}"
    );
}
