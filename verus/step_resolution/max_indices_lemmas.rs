//! Soundness and completeness of `max_indices`.
//!
//! Soundness shows every recorded index is an equal-ranked row in range and
//! strictly increasing; completeness shows every equal-ranked row is recorded.
//! Together they establish that the scan retains exactly the tied maxima.

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;

use crate::fold_lemmas::lemma_push_facts;
use crate::resolution::CandidateRank;
use crate::spec::{max_indices, rank_eq};

verus! {

/// Every index in `max_indices` is an equal-ranked row in range, in order.
pub proof fn lemma_max_indices_sound(rows: Seq<CandidateRank>, best: CandidateRank, n: int)
    requires 0 <= n <= rows.len(), n <= usize::MAX as int
    ensures
        forall|j: int| 0 <= j < max_indices(rows, best, n).len()
            ==> 0 <= #[trigger] max_indices(rows, best, n)[j] < n
                && rank_eq(best, rows[max_indices(rows, best, n)[j] as int]),
        forall|j: int, l: int| 0 <= j < l < max_indices(rows, best, n).len()
            ==> max_indices(rows, best, n)[j] < max_indices(rows, best, n)[l],
    decreases n,
{
    if n > 0 {
        lemma_max_indices_sound(rows, best, n - 1);
        let prev = max_indices(rows, best, n - 1);
        let cur = max_indices(rows, best, n);
        if rank_eq(best, rows[n - 1]) {
            let x = (n - 1) as usize;
            assert(x as int == n - 1);
            assert(cur == prev.push(x));
            lemma_push_facts(prev, x);
            let ext = prev.push(x);
            assert(ext.len() == prev.len() + 1);
            assert(ext[prev.len() as int] == x);
            assert forall|j: int| 0 <= j < prev.len() implies ext[j] == prev[j] by { };
            assert forall|j: int| 0 <= j < ext.len() implies
                0 <= ext[j] < n && rank_eq(best, rows[ext[j] as int]) by {
                if j < prev.len() {
                    assert(ext[j] == prev[j]);
                    assert(max_indices(rows, best, n - 1)[j] == prev[j]);
                    assert(0 <= max_indices(rows, best, n - 1)[j] < n - 1);
                    assert(rank_eq(best, rows[max_indices(rows, best, n - 1)[j] as int]));
                    assert(rank_eq(best, rows[prev[j] as int]));
                } else {
                    assert(j == prev.len());
                    assert(ext[j] == x);
                    assert(x as int == n - 1);
                    assert(rank_eq(best, rows[n - 1]));
                }
            };
            assert forall|j: int, l: int| 0 <= j < l < ext.len() implies ext[j] < ext[l] by {
                if l < prev.len() {
                    assert(max_indices(rows, best, n - 1)[j] < max_indices(rows, best, n - 1)[l]);
                    assert(max_indices(rows, best, n - 1)[j] == prev[j]);
                    assert(max_indices(rows, best, n - 1)[l] == prev[l]);
                    assert(ext[j] == prev[j] && ext[l] == prev[l]);
                } else {
                    assert(l == prev.len());
                    assert(j < prev.len());
                    assert(max_indices(rows, best, n - 1)[j] < n - 1);
                    assert(max_indices(rows, best, n - 1)[j] == prev[j]);
                    assert(ext[j] == prev[j]);
                    assert(ext[l] == x);
                    assert(x as int == n - 1);
                }
            };
            assert(cur == ext);
        } else {
            assert(cur == prev);
        }
    }
}

pub proof fn lemma_max_indices_complete(rows: Seq<CandidateRank>, best: CandidateRank, n: int, k: int)
    requires
        0 <= n <= rows.len(),
        n <= usize::MAX as int,
        0 <= k < n,
        rank_eq(best, rows[k]),
    ensures max_indices(rows, best, n).contains(k as usize),
    decreases n,
{
    if k == n - 1 {
        let prev = max_indices(rows, best, n - 1);
        let cur = max_indices(rows, best, n);
        assert(cur == prev.push(k as usize));
        lemma_push_facts(prev, k as usize);
        assert(cur.contains(k as usize));
    } else {
        lemma_max_indices_complete(rows, best, n - 1, k);
        let prev = max_indices(rows, best, n - 1);
        let cur = max_indices(rows, best, n);
        if rank_eq(best, rows[n - 1]) {
            assert(cur == prev.push((n - 1) as usize));
            lemma_push_facts(prev, (n - 1) as usize);
            assert(cur.contains(k as usize));
        } else {
            assert(cur == prev);
        }
    }
}

pub proof fn lemma_eq_positions_exactly_indices(rows: Seq<CandidateRank>, best: CandidateRank, n: int)
    requires 0 <= n <= rows.len(), n <= usize::MAX as int
    ensures
        forall|k: int| 0 <= k < n
            ==> (rank_eq(best, rows[k]) <==> max_indices(rows, best, n).contains(k as usize)),
{
    lemma_max_indices_sound(rows, best, n);
    assert forall|k: int| 0 <= k < n implies
        (rank_eq(best, rows[k]) <==> max_indices(rows, best, n).contains(k as usize)) by {
        if rank_eq(best, rows[k]) {
            lemma_max_indices_complete(rows, best, n, k);
            assert(max_indices(rows, best, n).contains(k as usize));
        }
        if max_indices(rows, best, n).contains(k as usize) {
            let q = max_indices(rows, best, n).index_of(k as usize);
            assert(0 <= q < max_indices(rows, best, n).len());
            assert(max_indices(rows, best, n)[q] == k as usize);
            assert(0 <= q < max_indices(rows, best, n).len()
                ==> 0 <= max_indices(rows, best, n)[q] < n
                    && rank_eq(best, rows[max_indices(rows, best, n)[q] as int]));
            assert(rank_eq(best, rows[k]));
        }
    };
}


}

