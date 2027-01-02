//! Non-vacuity witnesses for the resolution contracts.
//!
//! Each witness instantiates the specification predicate `is_resolution_of` on
//! a concrete row sequence and shows the only result it permits, covering the
//! empty, unique, tied and exact-over-regex classes. The negative assertions
//! show the specification refuses a plausible wrong result for each class, so
//! a passing proof cannot be vacuous.
//!
//! These witnesses exercise the specification directly; they do not call the
//! executable resolver. The connection to executable code is the production
//! contract proved in `resolution.rs` (with its supporting lemmas), which
//! establishes that the executable `resolve_candidates` returns exactly a
//! resolution satisfying `is_resolution_of`. The witnesses unfold
//! `max_indices` step by step because Verus's `compute` evaluator cannot
//! reduce a `Vec`'s view, and the tied witness takes its index vectors with
//! explicit view constraints so it can name the expected tie set without
//! `compute`.

use std::cmp::Ordering;

use vstd::prelude::{nat, verus};
use vstd::seq::{Seq, seq};
use vstd::view::View;

use crate::contract_lemmas::lemma_tied_contract;
use crate::resolution::{CandidateRank, CandidateResolution};
use crate::score::SpecificityScore;
use crate::spec::{is_resolution_of, max_indices, rank_eq, score_cmp};

verus! {

/// Construct a concrete regex-only rank row.
pub open spec fn regex_row(
    literal_chars: nat,
    placeholder_count: nat,
    typed_placeholder_count: nat,
) -> CandidateRank {
    CandidateRank {
        is_exact: false,
        score: SpecificityScore {
            literal_chars: literal_chars as usize,
            placeholder_count: placeholder_count as usize,
            typed_placeholder_count: typed_placeholder_count as usize,
        },
    }
}

/// Construct a concrete raw-exact rank row.
pub open spec fn exact_row(
    literal_chars: nat,
    placeholder_count: nat,
    typed_placeholder_count: nat,
) -> CandidateRank {
    CandidateRank {
        is_exact: true,
        score: SpecificityScore {
            literal_chars: literal_chars as usize,
            placeholder_count: placeholder_count as usize,
            typed_placeholder_count: typed_placeholder_count as usize,
        },
    }
}

/// An empty input resolves to `Missing`, and nothing else.
proof fn witness_empty() {
    let rows = Seq::<CandidateRank>::empty();
    assert(is_resolution_of(rows, CandidateResolution::Missing));
    assert(!is_resolution_of(rows, CandidateResolution::Unique(0)));
}

/// A single candidate is a unique maximum.
proof fn witness_unique_regex() {
    let rows = seq![regex_row(8, 1, 0)];
    assert(is_resolution_of(rows, CandidateResolution::Unique(0)));
    assert(!is_resolution_of(rows, CandidateResolution::Unique(1)));
    assert(!is_resolution_of(rows, CandidateResolution::Missing));
}

/// More literal characters outrank fewer placeholder or typed tie-breakers.
proof fn witness_unique_score_order() {
    assert(score_cmp(regex_row(8, 1, 0).score, regex_row(8, 1, 1).score) == Ordering::Less);
    assert(score_cmp(regex_row(8, 1, 1).score, regex_row(9, 1, 1).score) == Ordering::Less);
    assert(score_cmp(regex_row(9, 0, 0).score, regex_row(9, 1, 1).score) == Ordering::Greater);
    let generic = regex_row(8, 1, 0);
    let typed = regex_row(8, 1, 1);
    let rows = seq![generic, typed];
    assert(is_resolution_of(rows, CandidateResolution::Unique(1)));
    assert(!is_resolution_of(rows, CandidateResolution::Unique(0)));
}

/// Raw exact text outranks even a more specific regex-only candidate.
proof fn witness_exact_priority() {
    let exact = exact_row(0, 0, 0);
    let specific_regex = regex_row(100, 0, 0);
    let rows = seq![specific_regex, exact];
    assert(score_cmp(specific_regex.score, exact.score) == Ordering::Greater);
    assert(is_resolution_of(rows, CandidateResolution::Unique(1)));
    assert(!is_resolution_of(rows, CandidateResolution::Unique(0)));
}

/// Two equally ranked maxima are returned as a tie in input order.
///
/// The `indices` vector's view is constrained by the precondition so the
/// witness can name the expected tie set without `compute`. The contract is
/// then discharged through `lemma_tied_contract`, and the negative assertions
/// confirm a unique or reversed result is rejected.
proof fn witness_tied(indices: Vec<usize>, reversed: Vec<usize>)
    requires
        indices@ == seq![0usize, 2usize],
        reversed@ == seq![2usize, 0usize],
    ensures
        is_resolution_of(
            seq![regex_row(8, 1, 0), regex_row(7, 1, 0), regex_row(8, 1, 0)],
            CandidateResolution::Tied(indices),
        ),
        !is_resolution_of(
            seq![regex_row(8, 1, 0), regex_row(7, 1, 0), regex_row(8, 1, 0)],
            CandidateResolution::Unique(0),
        ),
        !is_resolution_of(
            seq![regex_row(8, 1, 0), regex_row(7, 1, 0), regex_row(8, 1, 0)],
            CandidateResolution::Tied(reversed),
        ),
{
    let rows = seq![regex_row(8, 1, 0), regex_row(7, 1, 0), regex_row(8, 1, 0)];
    let best = rows[0];
    assert(rank_eq(best, rows[0]));
    assert(!rank_eq(best, rows[1]));
    assert(rank_eq(best, rows[2]));
    assert(max_indices(rows, best, 0) == Seq::<usize>::empty());
    let one = max_indices(rows, best, 1);
    assert(one == Seq::<usize>::empty().push(0usize));
    let two = max_indices(rows, best, 2);
    assert(two == one);
    let three = max_indices(rows, best, 3);
    assert(three == two.push(2usize));
    assert(three == seq![0usize, 2usize]);
    assert(indices@ == three);
    lemma_tied_contract(rows, best, 0, indices);
    assert(!is_resolution_of(rows, CandidateResolution::Unique(0)));
    assert(!is_resolution_of(rows, CandidateResolution::Tied(reversed)));
}

}
