//! Tests for the Gherkin expected-token normalizer.

use crate::{NormalizerInput, wrappers::normalize_gherkin_expected_tokens};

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
