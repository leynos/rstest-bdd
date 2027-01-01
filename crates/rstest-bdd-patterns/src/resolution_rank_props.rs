//! Property tests for specificity and candidate-rank ordering.
//!
//! These properties compare the executable score and rank comparisons with
//! an independent lexicographic oracle over generated score fields, and
//! exercise every field boundary of the regex score order.

use proptest::prelude::*;

use crate::{CandidateRank, SpecificityScore};

/// Independent lexicographic order over specificity facts.
pub(super) fn oracle_score_order(
    left: SpecificityScore,
    right: SpecificityScore,
) -> std::cmp::Ordering {
    left.literal_chars
        .cmp(&right.literal_chars)
        .then_with(|| right.placeholder_count.cmp(&left.placeholder_count))
        .then_with(|| {
            left.typed_placeholder_count
                .cmp(&right.typed_placeholder_count)
        })
}

fn score_strategy() -> impl Strategy<Value = SpecificityScore> {
    (0usize..5usize, 0usize..4usize, 0usize..4usize).prop_map(
        |(literal_chars, placeholder_count, typed_placeholder_count)| SpecificityScore {
            literal_chars,
            placeholder_count,
            typed_placeholder_count,
        },
    )
}

proptest! {
    #[test]
    fn score_order_matches_lexicographic_oracle(
        left in score_strategy(),
        right in score_strategy(),
    ) {
        prop_assert_eq!(
            left.cmp_score(&right),
            oracle_score_order(left, right),
            "score order must rank more literals, fewer placeholders and more typed placeholders first"
        );
        prop_assert_eq!(left.cmp(&right), oracle_score_order(left, right));
    }

    #[test]
    fn exact_rank_ignores_score_and_dominates_regex(
        exact_score in score_strategy(),
        second_exact_score in score_strategy(),
        other_score in score_strategy(),
    ) {
        let exact = CandidateRank::exact(exact_score);
        let regex = CandidateRank::regex(other_score);
        prop_assert_eq!(
            exact.cmp_rank(&exact),
            std::cmp::Ordering::Equal,
            "a rank compares equal with itself"
        );
        prop_assert_eq!(
            exact.cmp_rank(&CandidateRank::exact(second_exact_score)),
            std::cmp::Ordering::Equal,
            "two exact candidates compare equal regardless of score"
        );
        let regex_peer = CandidateRank::regex(second_exact_score);
        prop_assert_eq!(
            regex.cmp_rank(&regex_peer),
            oracle_score_order(other_score, second_exact_score),
            "regex candidates compare by the independent specificity oracle"
        );
        prop_assert_eq!(
            regex.cmp_rank(&regex_peer),
            other_score.cmp_score(&second_exact_score),
            "regex candidates compare by specificity score"
        );
        prop_assert_eq!(exact.cmp_rank(&regex), std::cmp::Ordering::Greater);
        prop_assert_eq!(regex.cmp_rank(&exact), std::cmp::Ordering::Less);
    }

    #[test]
    fn regex_rank_compares_every_score_field(
        literals in 0usize..3usize,
        placeholders in 0usize..3usize,
        typed in 0usize..3usize,
    ) {
        let score_of = |literal_count: usize, holders: usize, typed_hints: usize| {
            CandidateRank::regex(SpecificityScore {
                literal_chars: literal_count,
                placeholder_count: holders,
                typed_placeholder_count: typed_hints,
            })
        };
        let base = score_of(literals, placeholders, typed);
        let more_literals = score_of(literals + 1, placeholders, typed);
        let fewer_placeholders = if placeholders == 0 {
            base
        } else {
            score_of(literals, placeholders - 1, typed)
        };
        let more_typed = score_of(literals, placeholders, typed + 1);
        prop_assert_eq!(
            more_literals.cmp_rank(&base),
            std::cmp::Ordering::Greater,
            "more literal characters must rank greater when the other fields are equal"
        );
        if placeholders > 0 {
            prop_assert_eq!(
                fewer_placeholders.cmp_rank(&base),
                std::cmp::Ordering::Greater,
                "equal literals with fewer placeholders must rank greater"
            );
        }
        prop_assert_eq!(
            more_typed.cmp_rank(&base),
            std::cmp::Ordering::Greater,
            "equal literals and placeholders with more typed placeholders must rank greater"
        );
    }
}
