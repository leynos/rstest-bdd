//! Tests and property checks for the Gherkin, caret, and size normalizers.

use proptest::prelude::*;

use crate::{
    NormalizerInput,
    wrappers::{
        normalize_caret_underline,
        normalize_gherkin_expected_tokens,
        normalize_source_size_limits,
    },
};

#[test]
fn sorts_the_rendered_set() {
    let input = "error: failed to parse feature file f.feature: Error at 6:1: {\"unknown keyword\", \"_\"}\n";
    let expected = "error: failed to parse feature file f.feature: Error at 6:1: {\"_\", \"unknown keyword\"}\n";
    assert_eq!(
        normalize_gherkin_expected_tokens(NormalizerInput::from(input)),
        expected,
        "the expected-token set must be rendered in sorted order"
    );
}

#[test]
fn keeps_escaped_tokens_whole() {
    let input =
        "error: failed to parse feature file f.feature: Error at 2:1: {\"c\", \"a\\\"b\"}\n";
    let expected =
        "error: failed to parse feature file f.feature: Error at 2:1: {\"a\\\"b\", \"c\"}\n";
    assert_eq!(
        normalize_gherkin_expected_tokens(NormalizerInput::from(input)),
        expected,
        "an escaped quote must not split the token"
    );
}

#[test]
fn leaves_other_lines_unchanged() {
    let input = "error: failed to parse feature file f.feature: unknown\n";
    assert_eq!(
        normalize_gherkin_expected_tokens(NormalizerInput::from(input)),
        input,
        "lines without a Gherkin parse error must be unchanged"
    );
}

#[test]
fn collapses_a_caret_underline_to_one_marker() {
    let input = "  |\n7 | #[scenario(path = \"x.feature\")]\n  | ^^^^^^^^^^^^^^^^^^^^^^^\n";
    let expected = "  |\n7 | #[scenario(path = \"x.feature\")]\n  | ^\n";
    assert_eq!(
        normalize_caret_underline(NormalizerInput::from(input)),
        expected,
        "a run of carets is a rendering width, not diagnostic content"
    );
}

#[test]
fn keeps_a_lone_caret_and_non_caret_text() {
    let input = "note: a ^ b and ^^ collapse to one\n  | ^\n";
    let expected = "note: a ^ b and ^ collapse to one\n  | ^\n";
    assert_eq!(
        normalize_caret_underline(NormalizerInput::from(input)),
        expected,
        "a run collapses wherever it appears; lone carets are unchanged"
    );
}

#[test]
fn redacts_source_size_diagnostic_counts() {
    let input = concat!(
        "error: failed to parse feature file f.feature: ",
        "source is too large: 1048577 bytes exceeds the raw limit 1048576\n",
        " --> tests/fixtures_macros/scenario_oversized.rs:7:1\n",
    );
    let expected = concat!(
        "error: failed to parse feature file f.feature: ",
        "source is too large: <len> bytes exceeds the raw limit <limit>\n",
        " --> tests/fixtures_macros/scenario_oversized.rs:7:1\n",
    );
    assert_eq!(
        normalize_source_size_limits(NormalizerInput::from(input)),
        expected,
        "source-size byte counts must be replaced by placeholders"
    );
}

#[test]
fn leaves_non_numeric_source_size_text_unchanged() {
    let input = concat!(
        "source is too large: many bytes exceeds the raw limit 10\n",
        "source is too large: 10 bytes exceeds the raw limit\n",
        "unrelated diagnostic\n",
    );
    assert_eq!(
        normalize_source_size_limits(NormalizerInput::from(input)),
        input,
        "lines that do not carry both numeric sizes must be unchanged"
    );
}

proptest! {
    #[test]
    fn never_leaves_adjacent_carets(input in any::<String>()) {
        let normalized = normalize_caret_underline(NormalizerInput::from(input.as_str()));
        prop_assert!(
            !normalized.contains("^^"),
            "a collapsed underline must not retain adjacent carets: {normalized:?}"
        );
    }

    #[test]
    fn preserves_non_caret_text(input in any::<String>()) {
        let normalized = normalize_caret_underline(NormalizerInput::from(input.as_str()));
        let expected: String = input.chars().filter(|character| *character != '^').collect();
        let actual: String = normalized
            .chars()
            .filter(|character| *character != '^')
            .collect();
        prop_assert_eq!(
            actual,
            expected,
            "normalization must preserve every non-caret character"
        );
    }

    #[test]
    fn is_idempotent(input in any::<String>()) {
        let once = normalize_caret_underline(NormalizerInput::from(input.as_str()));
        let twice = normalize_caret_underline(NormalizerInput::from(once.as_str()));
        prop_assert_eq!(
            twice,
            once,
            "applying the normalizer twice must equal applying it once"
        );
    }

    #[test]
    fn source_size_normalizer_is_idempotent(input in any::<String>()) {
        let once = normalize_source_size_limits(NormalizerInput::from(input.as_str()));
        let twice = normalize_source_size_limits(NormalizerInput::from(once.as_str()));
        prop_assert_eq!(
            twice,
            once,
            "applying the source-size normalizer twice must equal applying it once"
        );
    }
}
