//! Unit tests for the pure candidate resolution fold.

use rstest::rstest;

use crate::{CandidateRank, CandidateResolution, SpecificityScore, resolve_candidates};

const fn score(literals: usize, placeholders: usize, typed: usize) -> SpecificityScore {
    SpecificityScore {
        literal_chars: literals,
        placeholder_count: placeholders,
        typed_placeholder_count: typed,
    }
}

/// Distinct specificity rows with one unique maximum.
const UNIQUE_MAXIMUM_ROWS: [CandidateRank; 3] = [
    CandidateRank::regex(score(3, 1, 0)),
    CandidateRank::regex(score(5, 1, 0)),
    CandidateRank::regex(score(4, 2, 1)),
];

/// Distinct specificity rows with two equal maxima.
const TIED_MAXIMA_ROWS: [CandidateRank; 3] = [
    CandidateRank::regex(score(3, 1, 1)),
    CandidateRank::regex(score(2, 0, 0)),
    CandidateRank::regex(score(3, 1, 1)),
];

fn assert_resolution(rows: &[CandidateRank], expected: &CandidateResolution, why: &str) {
    let actual = resolve_candidates(rows);
    assert_eq!(actual, *expected, "{why}");
}

#[test]
fn empty_candidates_are_missing() {
    assert_resolution(
        &[],
        &CandidateResolution::Missing,
        "no eligible candidates must resolve as missing",
    );
}

#[test]
fn single_candidate_is_unique() {
    assert_resolution(
        &[CandidateRank::regex(score(3, 1, 0))],
        &CandidateResolution::Unique(0),
        "single eligible candidate must be unique",
    );
}

#[test]
fn exact_beats_higher_specificity_regex() {
    let rows = [
        CandidateRank::regex(score(100, 0, 0)),
        CandidateRank::exact(score(0, 9, 0)),
    ];
    assert_resolution(
        &rows,
        &CandidateResolution::Unique(1),
        "raw exact candidate must win over regex-only specificity",
    );
}

#[test]
fn distinct_exact_candidates_tie() {
    let rows = [
        CandidateRank::exact(score(1, 0, 0)),
        CandidateRank::exact(score(9, 9, 9)),
    ];
    assert_resolution(
        &rows,
        &CandidateResolution::Tied(vec![0, 1]),
        "distinct exact identities tie as one exact class regardless of score",
    );
}

#[rstest]
#[case::highest_specificity_wins(
    &UNIQUE_MAXIMUM_ROWS,
    &CandidateResolution::Unique(1),
    "maximal specificity candidate must win",
)]
#[case::equal_maximal_ties(
    &TIED_MAXIMA_ROWS,
    &CandidateResolution::Tied(vec![0, 2]),
    "all equal maxima must be retained",
)]
fn specificity_order_resolves_regex_candidates(
    #[case] rows: &[CandidateRank],
    #[case] expected: &CandidateResolution,
    #[case] why: &str,
) {
    assert_resolution(rows, expected, why);
}
