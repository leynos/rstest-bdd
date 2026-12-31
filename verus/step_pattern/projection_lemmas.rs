//! Projection lemmas for `placeholder_indices`.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecNeg, SpecOrd, SpecSub};
use vstd::seq::Seq;

use crate::spec::{as_ints, indices_ref, true_count};

verus! {

broadcast use vstd::seq::group_seq_axioms;

/// `as_ints` preserves length.
pub proof fn lemma_as_ints_len(s: Seq<usize>)
    ensures as_ints(s).len() == s.len(),
    decreases s.len(),
{
    if s.len() > 0 {
        let d = s.drop_last();
        lemma_as_ints_len(d);
        let full = as_ints(d).push(s.last() as int);
        assert(as_ints(s) == full);
    }
}

/// `as_ints` maps each element to its `int` value.
pub proof fn lemma_as_ints_index(s: Seq<usize>, j: int)
    requires 0 <= j < s.len(),
    ensures as_ints(s)[j] == s[j] as int,
    decreases s.len(),
{
    if s.len() > 0 {
        let d = s.drop_last();
        let prev = as_ints(d);
        let full = prev.push(s.last() as int);
        assert(full.len() == prev.len() + 1);
        assert(full.drop_last() == prev);
        assert(as_ints(s) == full);
        if j < d.len() {
            lemma_as_ints_index(d, j);
            lemma_as_ints_len(d);
            assert(j < prev.len());
            assert(full[j] == prev[j]);
            assert(d[j] == s[j]);
        } else {
            lemma_as_ints_len(d);
            assert(j == d.len());
            assert(j == prev.len());
            assert(full[j] == full.last());
            assert(full.last() == s.last() as int);
            assert(s.last() == s[j]);
        }
    }
}

/// `as_ints` commutes with appending one `usize`.
pub proof fn lemma_as_ints_push(s: Seq<usize>, x: usize)
    ensures as_ints(s.push(x)) == as_ints(s).push(x as int),
{
    let pushed = s.push(x);
    assert(pushed.drop_last() == s);
    assert(pushed.last() == x);
}

/// `indices_ref` for `upto + 1` when the last flag is `true` or `false`.
pub proof fn lemma_indices_ref_step(flags: Seq<bool>, upto: int)
    requires 0 <= upto < flags.len() as int,
    ensures
        flags[upto] ==> indices_ref(flags, upto + 1) == indices_ref(flags, upto).push(upto),
        !flags[upto] ==> indices_ref(flags, upto + 1) == indices_ref(flags, upto),
{}

/// `indices_ref(flags, upto)` has length `true_count(flags, upto)`.
pub proof fn lemma_indices_ref_len(flags: Seq<bool>, upto: int)
    requires
        0 <= upto <= flags.len() as int,
    ensures
        indices_ref(flags, upto).len() == true_count(flags, upto),
    decreases upto,
{
    if upto > 0 {
        lemma_indices_ref_len(flags, upto - 1);
    }
}

/// `indices_ref` points at `true` flags below `upto`, and is strictly
/// increasing.
pub proof fn lemma_indices_ref_sorted(flags: Seq<bool>, upto: int)
    requires
        0 <= upto <= flags.len() as int,
    ensures
        forall|j: int| #![trigger indices_ref(flags, upto)[j]]
            0 <= j < indices_ref(flags, upto).len()
            ==> ((indices_ref(flags, upto)[j] as int) < upto
                && flags[indices_ref(flags, upto)[j] as int]),
        forall|j: int| #![trigger indices_ref(flags, upto)[j]]
            0 <= j && j + 1 < indices_ref(flags, upto).len()
            ==> ((indices_ref(flags, upto)[j] as int)
                < (indices_ref(flags, upto)[j + 1] as int)),
    decreases upto,
{
    if upto > 0 {
        lemma_indices_ref_sorted(flags, upto - 1);
        let prev = indices_ref(flags, upto - 1);
        let full = indices_ref(flags, upto);
        if flags[upto - 1] {
            assert(full == prev.push(upto - 1));
            assert forall|j: int| #![trigger full[j]] 0 <= j < full.len() implies
                ((full[j] as int) < upto && flags[full[j] as int]) by {
                if j < prev.len() {
                    assert(full[j] == prev[j]);
                } else {
                    assert(j == prev.len());
                    assert(full[j] == upto - 1);
                }
            }
            assert forall|j: int| #![trigger full[j]]
                0 <= j && j + 1 < full.len() implies
                ((full[j] as int) < (full[j + 1] as int)) by {
                if j + 1 < prev.len() {
                    assert(full[j] == prev[j] && full[j + 1] == prev[j + 1]);
                    assert(prev[j] < prev[j + 1]);
                } else {
                    assert(j + 1 == prev.len());
                    assert(full[j + 1] == upto - 1);
                    assert(full[j] == prev[j]);
                    assert((prev[j] as int) < upto - 1);
                }
            }
        } else {
            assert(full == prev);
        }
    }
}

/// `indices_ref` contains every `true` flag below `upto`.
pub proof fn lemma_indices_ref_complete(flags: Seq<bool>, upto: int, i: int)
    requires
        0 <= i < upto <= flags.len() as int,
        flags[i],
    ensures
        exists|j: int| 0 <= j < indices_ref(flags, upto).len()
            && indices_ref(flags, upto)[j] == i,
    decreases upto,
{
    if i == upto - 1 {
        let full = indices_ref(flags, upto);
        let prev = indices_ref(flags, upto - 1);
        assert(full == prev.push(upto - 1));
        assert(full.len() > 0);
        assert(full[full.len() - 1] == i);
    } else {
        lemma_indices_ref_complete(flags, upto - 1, i);
        let prev = indices_ref(flags, upto - 1);
        let full = indices_ref(flags, upto);
        if flags[upto - 1] {
            assert(full == prev.push(upto - 1));
            let j = choose|j: int| 0 <= j < prev.len() && prev[j] == i;
            assert(0 <= j < full.len() && full[j] == i);
        } else {
            assert(full == prev);
        }
    }
}

}
