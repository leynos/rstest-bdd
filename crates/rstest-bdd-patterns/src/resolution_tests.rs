//! Unit tests for the pure candidate resolution fold.

use crate::{CandidateRank, CandidateResolution, SpecificityScore, resolve_candidates};

fn score(literals: usize, placeholders: usize, typed: usize) -> SpecificityScore {
    SpecificityScore {
        literal_chars: literals,
        placeholder_count: placeholders,
        typed_placeholder_count: typed,
    }
}

#[test]
fn empty_candidates_are_missing() {
    assert_eq!(
        resolve_candidates(&[]),
        CandidateResolution::Missing,
        "no eligible candidates must resolve as missing"
    );
}

#[test]
fn single_candidate_is_unique() {
    let rows = [CandidateRank::regex(score(3, 1, 0))];
    assert_eq!(
        resolve_candidates(&rows),
        CandidateResolution::Unique(0),
        "single eligible candidate must be unique"
    );
}

#[test]
fn exact_beats_higher_specificity_regex() {
    let rows = [
        CandidateRank::regex(score(100, 0, 0)),
        CandidateRank::exact(score(0, 9, 0)),
    ];
    assert_eq!(
        resolve_candidates(&rows),
        CandidateResolution::Unique(1),
        "raw exact candidate must win over regex-only specificity"
    );
}

#[test]
fn distinct_exact_candidates_tie() {
    let rows = [
        CandidateRank::exact(score(1, 0, 0)),
        CandidateRank::exact(score(9, 9, 9)),
    ];
    assert_eq!(
        resolve_candidates(&rows),
        CandidateResolution::Tied(vec![0, 1]),
        "distinct exact identities tie as one exact class regardless of score"
    );
}

#[test]
fn highest_specificity_candidate_wins() {
    let rows = [
        CandidateRank::regex(score(3, 1, 0)),
        CandidateRank::regex(score(5, 1, 0)),
        CandidateRank::regex(score(4, 2, 1)),
    ];
    assert_eq!(
        resolve_candidates(&rows),
        CandidateResolution::Unique(1),
        "maximal specificity candidate must win"
    );
}

#[test]
fn equal_maximal_specificity_retains_all_ties() {
    let rows = [
        CandidateRank::regex(score(3, 1, 1)),
        CandidateRank::regex(score(2, 0, 0)),
        CandidateRank::regex(score(3, 1, 1)),
    ];
    assert_eq!(
        resolve_candidates(&rows),
        CandidateResolution::Tied(vec![0, 2]),
        "all equal maxima must be retained"
    );
}
