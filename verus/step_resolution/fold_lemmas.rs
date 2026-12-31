//! Lemmas for the best-candidate fold and the scan loop invariant.
//!
//! `all_below` records that the current best is at least every row seen so
//! far. The stronger/weaker lemmas extend that fact across one step; the
//! remaining lemmas show the scan's record `indices` is exactly `max_indices`.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;

use crate::order_lemmas::{
    lemma_rank_ge_from_not_gt, lemma_rank_ge_refl, lemma_rank_gt_trans,
};
use crate::resolution::CandidateRank;
use crate::spec::{all_below, is_maximal, loop_inv, max_indices, rank_eq, rank_ge, rank_gt};

verus! {

pub proof fn lemma_all_below_zero(rows: Seq<CandidateRank>, row: CandidateRank)
    ensures all_below(rows, row, 0)
{
}

pub proof fn lemma_all_below_one(rows: Seq<CandidateRank>, row: CandidateRank, n: int)
    requires all_below(rows, row, n), 0 <= n < rows.len(), row == rows[n]
    ensures all_below(rows, row, n + 1)
{
    lemma_rank_ge_refl(row);
    assert forall|k: int| 0 <= k < n + 1 implies rank_ge(row, rows[k]) by {
        if k == n {
        } else {
        }
    }
}

pub proof fn lemma_all_below_stronger(
    rows: Seq<CandidateRank>,
    current: CandidateRank,
    row: CandidateRank,
    n: int,
)
    requires
        0 <= n < rows.len(),
        row == rows[n],
        all_below(rows, current, n),
        rank_gt(row, current),
    ensures all_below(rows, row, n + 1)
{
    assert forall|k: int| 0 <= k < n + 1 implies rank_ge(row, rows[k]) by {
        if k == n {
            lemma_rank_ge_refl(row);
        } else {
            lemma_rank_gt_trans(row, current, rows[k]);
        }
    }
}

pub proof fn lemma_all_below_weaker(
    rows: Seq<CandidateRank>,
    current: CandidateRank,
    row: CandidateRank,
    n: int,
)
    requires
        0 <= n < rows.len(),
        row == rows[n],
        all_below(rows, current, n),
        !rank_gt(row, current),
    ensures all_below(rows, current, n + 1)
{
    lemma_rank_ge_from_not_gt(row, current);
    assert forall|k: int| 0 <= k < n + 1 implies rank_ge(current, rows[k]) by {
        if k == n {
        } else {
        }
    }
}

pub proof fn lemma_best_is_maximal(rows: Seq<CandidateRank>, best: CandidateRank, idx: int)
    requires
        0 <= idx < rows.len(),
        best == rows[idx],
        all_below(rows, best, rows.len() as int),
    ensures is_maximal(rows, idx)
{
    assert forall|k: int| 0 <= k < rows.len() implies rank_ge(rows[idx], rows[k]) by {
        assert(rows[idx] == best);
    }
}

pub proof fn lemma_best_complete(
    rows: Seq<CandidateRank>,
    best: CandidateRank,
    best_index: int,
)
    requires
        0 <= best_index < rows.len(),
        best == rows[best_index],
        all_below(rows, best, rows.len() as int),
    ensures is_maximal(rows, best_index)
{
    lemma_best_is_maximal(rows, best, best_index);
}

pub proof fn lemma_push_extends(rows: Seq<CandidateRank>, best: CandidateRank, indices: Seq<usize>, scan: int)
    requires
        0 <= scan < rows.len(),
        loop_inv(rows, best, indices, scan),
        rank_eq(best, rows[scan]),
    ensures loop_inv(rows, best, indices.push(scan as usize), scan + 1)
{
    assert(max_indices(rows, best, scan + 1) == indices.push(scan as usize));
}

pub proof fn lemma_skip_extends(rows: Seq<CandidateRank>, best: CandidateRank, indices: Seq<usize>, scan: int)
    requires
        0 <= scan < rows.len(),
        loop_inv(rows, best, indices, scan),
        !rank_eq(best, rows[scan]),
    ensures loop_inv(rows, best, indices, scan + 1)
{
    assert(max_indices(rows, best, scan + 1) == indices);
}

pub proof fn lemma_max_indices_len(rows: Seq<CandidateRank>, best: CandidateRank, n: int)
    requires 0 <= n <= rows.len()
    ensures
        max_indices(rows, best, n).len() >= 0,
        max_indices(rows, best, n).len() <= n,
        max_indices(rows, best, n).len() <= rows.len(),
    decreases n,
{
    if n > 0 {
        lemma_max_indices_len(rows, best, n - 1);
    }
}

pub proof fn lemma_push_facts(s: Seq<usize>, x: usize)
    ensures
        s.push(x).len() == s.len() + 1,
        s.push(x)[s.len() as int] == x,
        forall|i: int| 0 <= i < s.len() ==> s.push(x)[i] == s[i],
        forall|y: usize| s.push(x).contains(y) <==> s.contains(y) || y == x,
{
    assert(s.push(x).len() == s.len() + 1);
    assert(s.push(x)[s.len() as int] == x);
    assert forall|i: int| 0 <= i < s.len() implies s.push(x)[i] == s[i] by { }
    assert forall|y: usize| s.push(x).contains(y) <==> s.contains(y) || y == x by {
        if s.contains(y) {
            let q = s.index_of(y);
            assert(s.push(x)[q] == y);
        }
        if y == x {
            assert(s.push(x)[s.len() as int] == y);
        }
        if s.push(x).contains(y) {
            let q = s.push(x).index_of(y);
            if q < s.len() { } else { }
        }
    }
}

}

