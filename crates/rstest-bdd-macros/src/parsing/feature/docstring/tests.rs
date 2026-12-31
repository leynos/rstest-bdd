//! Unit tests for source-level docstring normalization.

use proptest::prelude::*;
use rstest::rstest;

#[path = "tests/support.rs"]
mod support;

use support::{
    BACKGROUND_SOURCE,
    BODY,
    COMMENT_SOURCE,
    CRLF_SOURCE,
    DESCRIPTION_SOURCE,
    DocstringCase,
    FirstLine,
    INVALID_TOKEN_CHARS,
    Parameters,
    RULE_SOURCE,
    SameLineCase,
    Separator,
    Source,
    SourceCase,
    TAB_ONLY_BODY,
    Token,
    all_step_docstrings,
    assert_annotation_removed,
    parse_docstring,
    rewrite_and_compare,
};

use super::strip_media_type_from_source;

#[rstest]
#[case::json(DocstringCase { delimiter_line: "\"\"\"json", body: Some(BODY) })]
#[case::mime(DocstringCase { delimiter_line: "\"\"\"application/vnd.api+json", body: Some(BODY) })]
#[case::json_without_body(DocstringCase { delimiter_line: "\"\"\"json", body: Some("") })]
#[case::parameterized(DocstringCase {
    delimiter_line: "\"\"\"application/json; charset=utf-8",
    body: Some(BODY),
})]
#[case::tab_only_whitespace_line(DocstringCase {
    delimiter_line: "\"\"\"json",
    body: Some(TAB_ONLY_BODY),
})]
#[case::padded_before(DocstringCase {
    delimiter_line: "\"\"\" json",
    body: Some(BODY),
})]
#[case::padded_after(DocstringCase {
    delimiter_line: "\"\"\"json ",
    body: Some(BODY),
})]
#[case::padded_parameterized(DocstringCase {
    delimiter_line: "\"\"\" application/json ; charset=utf-8",
    body: Some(BODY),
})]
fn annotated_docstrings_match_bare_ones(
    #[case] case: DocstringCase<'static>,
) -> Result<(), String> {
    let bare = parse_docstring(DocstringCase {
        delimiter_line: "\"\"\"",
        body: case.body,
    })?;
    let annotated = parse_docstring(case)?;
    assert!(
        bare.starts_with('\n') && bare.ends_with('\n'),
        "the bare form must start and end with a newline: {bare:?}"
    );
    assert_eq!(
        annotated, bare,
        concat!(
            "the {} form must parse to the bare form: ",
            "annotated={:?}, bare={:?}"
        ),
        case.delimiter_line, annotated, bare
    );
    Ok(())
}

#[test]
fn bare_docstrings_are_unchanged() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let rewritten = strip_media_type_from_source(source).expect("a bare feature must parse");
    assert_eq!(
        rewritten, source,
        "a bare docstring source must be returned unchanged"
    );
}

#[rstest]
#[case::prose(FirstLine("not a token\n"))]
#[case::punctuated(FirstLine("{\"inline\": true}\n"))]
#[case::parameters_without_media_type(FirstLine("; charset=utf-8\n"))]
#[case::leading_dash(FirstLine("-json\n"))]
#[case::leading_dot(FirstLine(".hidden\n"))]
#[case::leading_plus(FirstLine("+1\n"))]
#[case::leading_underscore(FirstLine("_x\n"))]
#[case::leading_slash(FirstLine("/a\n"))]
fn other_first_lines_are_kept(#[case] first_line: FirstLine<'static>) {
    let source = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"{}",
            "      body\n",
            "      \"\"\"\n",
        ),
        first_line.0,
    );
    let rewritten =
        strip_media_type_from_source(&source).expect("the generated feature must parse");
    assert_eq!(
        rewritten, source,
        "a non-media-type first line must be preserved: {:?}",
        first_line.0
    );
}

#[rstest]
#[case::word(SameLineCase { delimiter_line: "\"\"\"hello\"\"\"", expected: "hello" })]
#[case::token(SameLineCase { delimiter_line: "\"\"\"json\"\"\"", expected: "json" })]
#[case::number(SameLineCase { delimiter_line: "\"\"\"42\"\"\"", expected: "42" })]
#[case::empty(SameLineCase { delimiter_line: "\"\"\"\"\"\"", expected: "" })]
fn same_line_docstrings_keep_their_content(
    #[case] case: SameLineCase<'static>,
) -> Result<(), String> {
    let parsed = parse_docstring(DocstringCase {
        delimiter_line: case.delimiter_line,
        body: None,
    })?;
    assert_eq!(
        parsed, case.expected,
        concat!(
            "a same-line docstring is content, not an annotation: ",
            "line={:?}, parsed={:?}, expected={:?}"
        ),
        case.delimiter_line, parsed, case.expected
    );
    Ok(())
}

#[rstest]
#[case::blank_line(Separator("\n"))]
#[case::comment_line(Separator("      # note\n"))]
fn lines_between_a_step_and_its_opener_are_skipped(
    #[case] separator: Separator<'static>,
) -> Result<(), String> {
    let annotated = format!(
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "{}",
            "      \"\"\"json\n",
            "      body\n",
            "      \"\"\"\n",
        ),
        separator.0,
    );
    let bare = annotated.replace("\"\"\"json", "\"\"\"");
    let annotated_docstrings = all_step_docstrings(Source(&annotated))?;
    assert_eq!(
        annotated_docstrings,
        vec![Some("\nbody\n".to_owned())],
        concat!(
            "the step must carry the dedented body after a {:?} separator: ",
            "docstrings={:?}"
        ),
        separator.0,
        annotated_docstrings
    );
    assert_eq!(
        annotated_docstrings,
        all_step_docstrings(Source(&bare))?,
        "the annotated opener must rewrite to the bare form"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A generated media-type annotation parses to the bare form.
    #[test]
    fn generated_annotations_match_the_bare_form(
        token in "[A-Za-z0-9][A-Za-z0-9.+/_-]{0,16}".prop_map(Token),
        parameters in "[A-Za-z0-9=._-]{0,12}".prop_map(Parameters),
    ) {
        let delimiter_line = if parameters.0.is_empty() {
            format!("\"\"\"{}", token.0)
        } else {
            format!("\"\"\"{}; {}", token.0, parameters.0)
        };
        let bare = parse_docstring(DocstringCase {
            delimiter_line: "\"\"\"",
            body: Some(BODY),
        })
        .expect("the bare form must parse");
        let annotated = parse_docstring(DocstringCase {
            delimiter_line: &delimiter_line,
            body: Some(BODY),
        })
        .expect("the annotated form must parse");
        prop_assert_eq!(
            annotated,
            bare,
            "the {} form must parse to the bare form",
            delimiter_line
        );
    }

    /// A suffix outside the token grammar is left in the source.
    #[test]
    fn out_of_grammar_first_lines_are_unchanged(
        first in "[A-Za-z0-9]".prop_map(Token),
        middle in "[A-Za-z0-9.+/_-]{0,8}".prop_map(Token),
        invalid in prop::sample::select(INVALID_TOKEN_CHARS.to_vec()),
        leading in prop::sample::select(vec!['-', '.', '+', '_', '/']),
        at_start in any::<bool>(),
    ) {
        let token = if at_start {
            format!("{leading}{}", middle.0)
        } else {
            format!("{}{}{invalid}tail", first.0, middle.0)
        };
        let source = format!(
            "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"{token}\n      body\n      \"\"\"\n"
        );
        let rewritten = strip_media_type_from_source(&source)
            .expect("the generated feature must parse");
        prop_assert_eq!(
            rewritten,
            source.clone(),
            "a suffix outside the media-type grammar must be preserved"
        );
    }
}

#[rstest]
#[case::comment(SourceCase { annotated: COMMENT_SOURCE, kept: None })]
#[case::description(SourceCase {
    annotated: DESCRIPTION_SOURCE,
    kept: Some("  \"\"\"example\n"),
})]
#[case::crlf(SourceCase {
    annotated: CRLF_SOURCE,
    kept: Some("      \"\"\"\r\n"),
})]
#[case::background(SourceCase { annotated: BACKGROUND_SOURCE, kept: None })]
#[case::rule(SourceCase { annotated: RULE_SOURCE, kept: None })]
fn source_edges_rewrite_to_the_bare_form(#[case] case: SourceCase<'static>) -> Result<(), String> {
    let rewritten = rewrite_and_compare(case.annotated)?;
    if let Some(kept) = case.kept {
        assert!(
            rewritten.contains(kept),
            "the rewritten source must keep {kept:?}: {rewritten:?}"
        );
    }
    assert_annotation_removed(&rewritten);
    Ok(())
}

#[test]
fn unparsable_source_reports_the_parser_error() {
    let error = strip_media_type_from_source("not a feature")
        .expect_err("an unparsable source must return the parser error");
    assert!(
        !error.to_string().is_empty(),
        "the parser error must carry a diagnostic: {error:?}"
    );
}

#[test]
fn an_unchanged_source_is_parsed_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("ordinary.feature");
    std::fs::write(
        &path,
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature");
    crate::parsing::feature::clear_feature_cache();
    let (feature, calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the ordinary feature loads")
    });
    assert_eq!(
        calls, 1,
        "an unchanged feature must be parsed exactly once, not reparsed after a no-op rewrite"
    );
    assert!(
        feature.source().contains("\"\"\"\n"),
        "an unchanged feature's snapshot keeps the authored bare fence: {:?}",
        feature.source()
    );
    let Some(scenario) = feature.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    assert_eq!(
        step.docstring.as_deref(),
        Some("\nbody\n"),
        "the bare body keeps its leading newline"
    );
}

#[test]
fn an_annotated_source_is_parsed_twice_and_cached() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("annotated.feature");
    std::fs::write(
        &path,
        concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given a step\n",
            "      \"\"\"json\n",
            "      {\n",
            "        \"a\": 1\n",
            "      }\n",
            "      \"\"\"\n",
        ),
    )
    .expect("write feature");
    crate::parsing::feature::clear_feature_cache();
    let (first_entry, first_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the annotated feature loads")
    });
    assert_eq!(
        first_calls, 2,
        "an annotated source parses once, rewrites, and parses again"
    );
    assert!(
        first_entry.source().contains("\"\"\"\n") && !first_entry.source().contains("\"\"\"json"),
        "the cached snapshot is the rewritten text the AST's spans refer to: {:?}",
        first_entry.source()
    );
    let (second_entry, second_calls) = crate::parsing::feature::count_parser_calls(|| {
        crate::parsing::feature::parse_and_load_feature(&path).expect("the cached feature loads")
    });
    assert_eq!(second_calls, 0, "a cache hit must not parse again");
    assert!(
        std::sync::Arc::ptr_eq(&first_entry.feature, &second_entry.feature),
        "a cache hit must reuse the first parse's AST"
    );
    let Some(scenario) = first_entry.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    assert_eq!(
        step.docstring.as_deref(),
        Some("\n{\n  \"a\": 1\n}\n"),
        "the annotation is removed before gherkin dedents the body"
    );
}

#[test]
fn a_missing_closer_is_not_recovered_from_a_later_step() {
    // The first step's DocString is unclosed before the second step begins;
    // the parser itself refuses it, and no rewrite or repair may bridge the
    // step boundary to the second step's closing fence.
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      unclosed body\n",
        "    And another step\n",
        "      \"\"\"\n",
        "      other body\n",
        "      \"\"\"\n",
    );
    let error = strip_media_type_from_source(source)
        .expect_err("the unclosed annotated DocString must not parse");
    assert!(
        !error.to_string().is_empty(),
        "the parser error must carry a diagnostic: {error:?}"
    );
}

/// Time one parse-and-rewrite of a feature `repeats` times, returning the
/// median of three runs in microseconds.
fn median_rewrite_micros(source: &str, repeats: usize) -> u128 {
    use std::time::Instant;
    let mut samples: Vec<u128> = (0..3)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..repeats {
                // Mirror the loader: parse once, and parse the rewritten
                // buffer only when an annotation was removed.
                let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
                    .expect("the benchmark fixture parses");
                if let Some(rewritten) = super::rewrite_source_if_needed(source, &feature) {
                    let _ = gherkin::Feature::parse(&rewritten, gherkin::GherkinEnv::default())
                        .expect("the rewritten fixture parses");
                }
            }
            start.elapsed().as_micros()
        })
        .collect();
    samples.sort_unstable();
    samples[1]
}

#[test]
fn annotated_and_ordinary_features_parse_at_comparable_cost() {
    let repeats = 200;
    let ordinary = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"\n",
        "      body\n",
        "      \"\"\"\n",
    );
    let annotated = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      \"\"\"\n",
    );
    // The loader benchmark: one parse for the ordinary feature, two for the
    // annotated one. The timings are printed for the execution record; the
    // assertion only guards against a quadratic or repeated-parse regression.
    let _ = median_rewrite_micros(ordinary, 20);
    let ordinary_micros = median_rewrite_micros(ordinary, repeats);
    let annotated_micros = median_rewrite_micros(annotated, repeats);
    eprintln!(
        "parser benchmark: {repeats} ordinary loads {ordinary_micros} us, \
         {repeats} annotated loads {annotated_micros} us"
    );
    let ordinary_rewritten = super::rewrite_source_if_needed(
        ordinary,
        &gherkin::Feature::parse(ordinary, gherkin::GherkinEnv::default())
            .expect("the ordinary fixture parses"),
    );
    let annotated_rewritten = super::rewrite_source_if_needed(
        annotated,
        &gherkin::Feature::parse(annotated, gherkin::GherkinEnv::default())
            .expect("the annotated fixture parses"),
    );
    assert_eq!(
        ordinary_rewritten, None,
        "an ordinary feature allocates no rewritten buffer"
    );
    assert_eq!(
        annotated_rewritten.as_deref(),
        Some(ordinary),
        "an annotated feature rewrites to the bare form"
    );
    // The timing bound is deliberately loose: a rewrite is one linear pass
    // and one re-parse, never an extra parse per step.
    assert!(
        annotated_micros
            <= ordinary_micros
                .saturating_mul(16)
                .max(ordinary_micros + 5000),
        "an annotated feature must not parse disproportionately more than an \
         ordinary one: ordinary={ordinary_micros} us, annotated={annotated_micros} us"
    );
}
