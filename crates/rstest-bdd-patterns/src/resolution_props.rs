//! Property tests for the pure candidate-resolution fold.
//!
//! An independent filter-and-sort oracle models scoped candidate multisets.
//! Each generated definition has an identity, an owning library, a keyword,
//! a rank (exactness plus score), and a match flag. The oracle filters
//! eligible identities, sorts by rank descending then identity, and names the
//! winner or the tied set. The fold is compared with this oracle and checked
//! for permutation invariance, repeated-library idempotence and invariance
//! under insertion of an ineligible or strictly worse candidate.

use std::collections::BTreeSet;

use proptest::prelude::*;

use crate::{CandidateRank, CandidateResolution, SpecificityScore, resolve_candidates};

/// One generated scoped definition identity.
#[derive(Clone, Debug)]
struct Definition {
    /// Stable identity label.
    id: usize,
    /// Owning library label.
    library: usize,
    /// Whether the keyword matches the scenario step.
    keyword_matches: bool,
    /// Rank facts supplied by the adapter.
    rank: CandidateRank,
    /// Whether the definition matches the step text.
    matches: bool,
}

/// Rank facts for one generated definition.
#[derive(Clone, Debug)]
struct RankFacts {
    is_exact: bool,
    literals: usize,
    placeholders: usize,
    typed: usize,
}

fn rank_strategy() -> impl Strategy<Value = RankFacts> {
    (
        any::<bool>(),
        0usize..4usize,
        0usize..3usize,
        0usize..3usize,
    )
        .prop_map(|(is_exact, literals, placeholders, typed)| RankFacts {
            is_exact,
            literals,
            placeholders,
            typed,
        })
}

/// A scope whose library entries are distinct and each labelled selected or
/// unselected, so membership never depends on which duplicate comes first.
fn scope_strategy() -> impl Strategy<Value = Vec<(usize, bool)>> {
    prop::collection::vec((0usize..3usize, any::<bool>()), 0..4).prop_map(|entries| {
        let mut unique: Vec<(usize, bool)> = Vec::new();
        for (library, is_selected) in entries {
            if unique.iter().any(|(existing, _)| *existing == library) {
                continue;
            }
            unique.push((library, is_selected));
        }
        unique
    })
}

fn definition_strategy() -> impl Strategy<Value = Definition> {
    (
        0usize..3usize,
        any::<bool>(),
        rank_strategy(),
        any::<bool>(),
    )
        .prop_map(|(library, keyword_matches, facts, matches)| Definition {
            id: 0,
            library,
            keyword_matches,
            rank: if facts.is_exact {
                CandidateRank::exact(SpecificityScore {
                    literal_chars: facts.literals,
                    placeholder_count: facts.placeholders,
                    typed_placeholder_count: facts.typed,
                })
            } else {
                CandidateRank::regex(SpecificityScore {
                    literal_chars: facts.literals,
                    placeholder_count: facts.placeholders,
                    typed_placeholder_count: facts.typed,
                })
            },
            matches,
        })
}

fn definitions_strategy() -> impl Strategy<Value = Vec<Definition>> {
    // IDs are assigned positionally so every generated definition has a
    // distinct identity; a repeated label could hide a wrong identity pick.
    prop::collection::vec(definition_strategy(), 0..12).prop_map(|rows| {
        rows.into_iter()
            .enumerate()
            .map(|(id, mut definition)| {
                definition.id = id;
                definition
            })
            .collect()
    })
}

/// Apply keyword and scope eligibility, deduplicating repeated library
/// references so a repeated library contributes its definitions once.
fn eligible(definitions: &[Definition], scope: &[(usize, bool)]) -> Vec<Definition> {
    let mut selected: BTreeSet<usize> = BTreeSet::new();
    for (library, is_selected) in scope {
        if *is_selected {
            selected.insert(*library);
        }
    }
    definitions
        .iter()
        .filter(|definition| definition.keyword_matches && definition.matches)
        .filter(|definition| selected.contains(&definition.library))
        .cloned()
        .collect()
}

/// Compare two candidate ranks independently of `CandidateRank::cmp_rank`.
///
/// The oracle spells the documented rule directly: the exact class is one top
/// class, and regex candidates compare by the lexicographic score oracle.
fn oracle_rank_order(left: CandidateRank, right: CandidateRank) -> std::cmp::Ordering {
    match (left.is_exact, right.is_exact) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => oracle_score_order(left.score, right.score),
    }
}

/// Independent filter-and-sort oracle returning winner or tied identities.
fn oracle(definitions: &[Definition], scope: &[(usize, bool)]) -> OracleOutcome {
    let mut rows = eligible(definitions, scope);
    if rows.is_empty() {
        return OracleOutcome::Missing;
    }
    rows.sort_by(|left, right| {
        oracle_rank_order(right.rank, left.rank).then_with(|| left.id.cmp(&right.id))
    });
    let Some(top) = rows.first().map(|row| row.rank) else {
        return OracleOutcome::Missing;
    };
    let tied: Vec<usize> = rows
        .iter()
        .take_while(|row| oracle_rank_order(row.rank, top) == std::cmp::Ordering::Equal)
        .map(|row| row.id)
        .collect();
    if tied.len() == 1 {
        match tied.first() {
            Some(&id) => OracleOutcome::Unique(id),
            None => unreachable!("a one-element tie has a first identity"),
        }
    } else {
        OracleOutcome::Tied(tied.into_iter().collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum OracleOutcome {
    Missing,
    Unique(usize),
    Tied(Vec<usize>),
}

/// Project the oracle's result through the shared fold over eligible rows.
fn resolve(definitions: &[Definition], scope: &[(usize, bool)]) -> (OracleOutcome, Vec<usize>) {
    let rows = eligible(definitions, scope);
    let ranks: Vec<CandidateRank> = rows.iter().map(|row| row.rank).collect();
    let identities: Vec<usize> = rows.iter().map(|row| row.id).collect();
    match resolve_candidates(&ranks) {
        CandidateResolution::Missing => (OracleOutcome::Missing, Vec::new()),
        CandidateResolution::Unique(index) => {
            let identity = identity_at(&identities, index);
            (OracleOutcome::Unique(identity), Vec::new())
        }
        CandidateResolution::Tied(indices) => {
            let ids: Vec<usize> = indices
                .iter()
                .map(|index| identity_at(&identities, *index))
                .collect();
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            (OracleOutcome::Tied(sorted), ids)
        }
    }
}

/// Return the identity row named by a fold index.
fn identity_at(identities: &[usize], index: usize) -> usize {
    match identities.get(index) {
        Some(&identity) => identity,
        None => unreachable!(
            "fold index {index} out of range for {} rows",
            identities.len()
        ),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn fold_matches_independent_oracle(
        definitions in definitions_strategy(),
        scope in scope_strategy(),
    ) {
        let (outcome, _) = resolve(&definitions, &scope);
        let expected = oracle(&definitions, &scope);
        prop_assert_eq!(outcome, expected);
    }

    #[test]
    fn permutation_invariance_of_winner_or_tied_set(
        definitions in definitions_strategy(),
        scope in scope_strategy(),
    ) {
        let (base, _) = resolve(&definitions, &scope);
        let mut reversed = definitions.clone();
        reversed.reverse();
        let (other, _) = resolve(&reversed, &scope);
        prop_assert_eq!(&base, &other);
        let mut reversed_scope = scope.clone();
        reversed_scope.reverse();
        let (scope_other, _) = resolve(&definitions, &reversed_scope);
        prop_assert_eq!(&base, &scope_other);
    }

    #[test]
    fn repeated_library_selection_is_idempotent(
        definitions in definitions_strategy(),
        scope in scope_strategy(),
    ) {
        let (base, _) = resolve(&definitions, &scope);
        let mut repeated = scope.clone();
        repeated.extend(scope.iter().copied());
        let (other, _) = resolve(&definitions, &repeated);
        prop_assert_eq!(base, other);
    }

    #[test]
    fn ineligible_or_strictly_worse_insertion_is_invariant(
        definitions in definitions_strategy(),
        scope in scope_strategy(),
    ) {
        let rows = eligible(&definitions, &scope);
        prop_assume!(!rows.is_empty());
        let (base, _) = resolve(&definitions, &scope);
        let selected_library = rows
            .first()
            .map_or_else(|| unreachable!("prop_assume! rejected empty rows"), |row| row.library);
        let new_id = definitions
            .iter()
            .map(|definition| definition.id)
            .max()
            .map_or(0, |id| id + 1);
        let mut extended = definitions.clone();
        // Ineligible: wrong keyword, even with the highest exact rank.
        extended.push(Definition {
            id: new_id,
            library: selected_library,
            keyword_matches: false,
            rank: CandidateRank::exact(SpecificityScore {
                literal_chars: 99,
                placeholder_count: 0,
                typed_placeholder_count: 0,
            }),
            matches: true,
        });
        // Eligible but strictly worse than every generated candidate, since
        // generated literals are at most 3 and placeholders at most 2.
        extended.push(Definition {
            id: new_id + 1,
            library: selected_library,
            keyword_matches: true,
            rank: CandidateRank::regex(SpecificityScore {
                literal_chars: 0,
                placeholder_count: 100,
                typed_placeholder_count: 0,
            }),
            matches: true,
        });
        let (other, _) = resolve(&extended, &scope);
        prop_assert_eq!(base, other);
    }
}

/// Independent lexicographic order over specificity facts.
fn oracle_score_order(left: SpecificityScore, right: SpecificityScore) -> std::cmp::Ordering {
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
