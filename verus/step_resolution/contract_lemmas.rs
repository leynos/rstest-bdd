//! Assembly of the fold's postcondition `is_resolution_of`.
//!
//! `lemma_unique_contract` and `lemma_tied_contract` combine the soundness and
//! completeness facts of `max_indices` with maximality of the chosen best row
//! to establish the exact `CandidateResolution` result.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;
use crate::fold_lemmas::lemma_max_indices_len;
use crate::max_indices_lemmas::{lemma_eq_positions_exactly_indices, lemma_max_indices_sound};
use crate::order_lemmas::{lemma_rank_ge_trans, lemma_score_ge_antisym};
use crate::resolution::{CandidateRank, CandidateResolution};
use crate::spec::{
    is_maximal, is_resolution_of, loop_inv, rank_eq, rank_ge, rank_gt, score_ge,
};

verus! {

pub proof fn lemma_tied_contract(rows: Seq<CandidateRank>, best: CandidateRank, best_index: int, indices: Vec<usize>)
    requires
        0 <= best_index < rows.len(),
        rows.len() <= usize::MAX,
        is_maximal(rows, best_index),
        rows[best_index] == best,
        loop_inv(rows, best, indices@, rows.len() as int),
        indices@.len() > 1,
    ensures
        is_resolution_of(rows, CandidateResolution::Tied(indices)),
        rows.len() > 0,
        indices@.len() > 1,
        indices@.len() <= rows.len(),
        forall|j: int| 0 <= j < indices@.len()
            ==> 0 <= (indices@[j] as int) && (indices@[j] as int) < rows.len()
                && is_maximal(rows, indices@[j] as int),
        forall|k: int| 0 <= k < rows.len()
            ==> (is_maximal(rows, k) <==> indices@.contains(k as usize)),
        forall|j: int, l: int| 0 <= j < l < indices@.len() ==> indices@[j] < indices@[l]
{
    assert(rows.len() as int <= usize::MAX as int);
    lemma_max_indices_sound(rows, best, rows.len() as int);
    lemma_eq_positions_exactly_indices(rows, best, rows.len() as int);
    lemma_max_indices_len(rows, best, rows.len() as int);
    assert(indices@.len() > 1 && indices@.len() <= rows.len());
    assert forall|j: int| 0 <= j < indices@.len() implies
        (0 <= (indices@[j] as int) && (indices@[j] as int) < rows.len()
            && is_maximal(rows, indices@[j] as int)) by {
        let i = indices@[j] as int;
        assert(0 <= i && i < rows.len());
        assert(rank_eq(best, rows[i]));
        // rank_ge(best, rows[i]) holds via rank_eq; rank_ge(rows[i], best) too
        assert(rank_ge(rows[i], best));
        assert forall|k: int| 0 <= k < rows.len() implies rank_ge(rows[i], rows[k]) by {
            lemma_rank_ge_trans(rows[i], best, rows[k]);
        }
    };
    assert forall|k: int| 0 <= k < rows.len() implies (is_maximal(rows, k) <==> indices@.contains(k as usize)) by {
        if is_maximal(rows, k) {
            if rank_eq(best, rows[k]) {
                assert(indices@.contains(k as usize));
            } else {
                // rank_ge(rows[k], best) and not eq -> rank_gt; with is_maximal(best_index) gives rank_ge(best, rows[k]) -> contradiction
                assert(rank_gt(rows[k], best));
                assert(rank_ge(best, rows[k]));
                if !rows[k].is_exact && !best.is_exact {
                    assert(score_ge(rows[k].score, best.score));
                    assert(score_ge(best.score, rows[k].score));
                    lemma_score_ge_antisym(rows[k].score, best.score);
                    assert(rank_eq(rows[k], best));
                    assert(false);
                } else {
                    assert(false);
                }
            }
        } else {
            if indices@.contains(k as usize) {
                assert(rank_eq(best, rows[k]));
                assert(rank_ge(best, rows[k]));
                assert(rank_ge(rows[k], best));
                assert forall|q: int| 0 <= q < rows.len() implies rank_ge(rows[k], rows[q]) by {
                    lemma_rank_ge_trans(rows[k], best, rows[q]);
                }
                assert(false);
            }
        }
    };
    assert forall|j: int, l: int| 0 <= j < l < indices@.len() implies indices@[j] < indices@[l] by {
    };
}

pub proof fn lemma_unique_contract(rows: Seq<CandidateRank>, best: CandidateRank, best_index: int, indices: Seq<usize>)
    requires
        0 <= best_index < rows.len(),
        rows.len() <= usize::MAX,
        is_maximal(rows, best_index),
        rows[best_index] == best,
        loop_inv(rows, best, indices, rows.len() as int),
        indices.len() == 1,
    ensures is_resolution_of(rows, CandidateResolution::Unique(best_index as usize))
{
    assert(rows.len() as int <= usize::MAX as int);
    lemma_max_indices_sound(rows, best, rows.len() as int);
    lemma_eq_positions_exactly_indices(rows, best, rows.len() as int);
    assert(rank_eq(best, rows[best_index as int]));
    assert(indices.contains(best_index as usize));
    assert(indices[0] == best_index as usize);
    assert forall|k: int| 0 <= k < rows.len() && k != best_index as int
        implies rank_gt(rows[best_index as int], rows[k]) by {
        assert(rank_ge(best, rows[k]));
        if rank_eq(best, rows[k]) {
            assert(indices.contains(k as usize));
            let q = indices.index_of(k as usize);
            assert(0 <= q < indices.len());
            assert(q == 0);
            assert(indices[q] == k as usize);
            assert(indices[0] == best_index as usize);
            assert(k == best_index as int);
            assert(false);
        } else {
            assert(rank_gt(best, rows[k]));
        }
    }
}

}

