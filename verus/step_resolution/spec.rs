//! Specification of the shared step-candidate selection rule.
//!
//! `score_cmp` restates the documented specificity order over the score's
//! fields, independently of the production `cmp_score` implementation it
//! governs. `rank_ge`, `rank_eq` and `rank_gt` extend that order to
//! `CandidateRank`, placing every raw-exact row above every regex-only row.
//! `max_indices` is the record model of the tie set: the indices of rows equal
//! to a maximal row. `is_resolution_of` is the postcondition the production
//! fold must meet: `Missing` exactly for an empty input, `Unique` for a single
//! maximum, and `Tied` with every maximal index in input order when several
//! share the maximum.

use std::cmp::Ordering;

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;

use crate::resolution::{CandidateRank, CandidateResolution};
use crate::score::SpecificityScore;

verus! {

pub open spec fn score_cmp(a: SpecificityScore, b: SpecificityScore) -> Ordering {
    if a.literal_chars != b.literal_chars {
        if a.literal_chars < b.literal_chars { Ordering::Less } else { Ordering::Greater }
    } else if a.placeholder_count != b.placeholder_count {
        if a.placeholder_count > b.placeholder_count { Ordering::Less } else { Ordering::Greater }
    } else if a.typed_placeholder_count != b.typed_placeholder_count {
        if a.typed_placeholder_count < b.typed_placeholder_count { Ordering::Less } else { Ordering::Greater }
    } else {
        Ordering::Equal
    }
}

pub open spec fn score_ge(a: SpecificityScore, b: SpecificityScore) -> bool {
    score_cmp(a, b) != Ordering::Less
}

pub open spec fn score_eq(a: SpecificityScore, b: SpecificityScore) -> bool {
    score_cmp(a, b) == Ordering::Equal
}

pub open spec fn rank_ge(a: CandidateRank, b: CandidateRank) -> bool {
    (a.is_exact && b.is_exact)
        || (a.is_exact && !b.is_exact)
        || (!a.is_exact && !b.is_exact && score_ge(a.score, b.score))
}

pub open spec fn rank_eq(a: CandidateRank, b: CandidateRank) -> bool {
    (a.is_exact && b.is_exact)
        || (!a.is_exact && !b.is_exact && score_eq(a.score, b.score))
}

pub open spec fn rank_gt(a: CandidateRank, b: CandidateRank) -> bool {
    rank_ge(a, b) && !rank_eq(a, b)
}

pub proof fn lemma_rank_for_gt(a: CandidateRank, b: CandidateRank)
    ensures (rank_for(a, b) == Ordering::Greater) ==> rank_gt(a, b), (rank_for(a, b) != Ordering::Greater) ==> !rank_gt(a, b)
{}

pub open spec fn rank_for(a: CandidateRank, b: CandidateRank) -> Ordering {
    if a.is_exact {
        if b.is_exact { Ordering::Equal } else { Ordering::Greater }
    } else {
        if b.is_exact { Ordering::Less } else { score_cmp(a.score, b.score) }
    }
}

pub open spec fn cmp_contract(a: CandidateRank, b: CandidateRank, result: Ordering) -> bool {
    &&& ((result == Ordering::Greater) <==> rank_gt(a, b))
    &&& ((result == Ordering::Equal) <==> rank_eq(a, b))
}

pub open spec fn all_below(rows: Seq<CandidateRank>, best: CandidateRank, n: int) -> bool {
    forall|k: int| 0 <= k < n ==> rank_ge(best, rows[k])
}

pub open spec fn is_maximal(rows: Seq<CandidateRank>, idx: int) -> bool {
    0 <= idx < rows.len()
        && forall|k: int| 0 <= k < rows.len() ==> #[trigger] rank_ge(rows[idx], rows[k])
}

pub open spec fn max_indices(rows: Seq<CandidateRank>, best: CandidateRank, n: int) -> Seq<usize>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else {
        let prev = max_indices(rows, best, n - 1);
        if rank_eq(best, rows[n - 1]) {
            prev.push((n - 1) as usize)
        } else {
            prev
        }
    }
}

pub open spec fn loop_inv(
    rows: Seq<CandidateRank>,
    best: CandidateRank,
    indices: Seq<usize>,
    scan: int,
) -> bool {
    &&& 0 <= scan <= rows.len()
    &&& indices == max_indices(rows, best, scan)
}

pub open spec fn is_resolution_of(rows: Seq<CandidateRank>, result: CandidateResolution) -> bool {
    match result {
        CandidateResolution::Missing => rows.len() == 0,
        CandidateResolution::Unique(idx) => {
            let i = idx as int;
            0 <= i < rows.len()
                && is_maximal(rows, i)
                && forall|k: int| 0 <= k < rows.len() && k != i
                    ==> rank_gt(rows[i], rows[k])
        },
        CandidateResolution::Tied(indices) => {
            rows.len() > 0
                && indices@.len() > 1
                && indices@.len() <= rows.len()
                && forall|j: int| 0 <= j < indices@.len()
                    ==> 0 <= #[trigger] indices@[j] < rows.len()
                        && is_maximal(rows, indices@[j] as int)
                && forall|k: int| 0 <= k < rows.len()
                    ==> (is_maximal(rows, k) <==> indices@.contains(k as usize))
                && forall|j: int, l: int| 0 <= j < l < indices@.len()
                    ==> indices@[j] < indices@[l]
        },
    }
}

}

