//! Model theorems T1 and T2 for the borrow-compatibility kernel.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};
use vstd::view::View;

use crate::kernel::{BorrowConflict, HarnessAccess};
use crate::kernel_lemmas::{
    lemma_compatible_push, lemma_counts_push, lemma_counts_take, lemma_prefix_monotone,
    lemma_prefix_nonneg,
};
use crate::spec::{
    compatible, exclusive_count, exclusive_prefix, initial_state, is_shared_option,
    kernel_contract, run,
    run_step, shared_count, shared_prefix,
};

verus! {

broadcast use {vstd::seq::group_seq_axioms, vstd::seq_lib::group_seq_properties};

/// One acquisition step is exactly one `run` step.
pub proof fn lemma_run_snoc(
    rs: Seq<Option<HarnessAccess>>,
    x: Option<HarnessAccess>,
)
    ensures
        run(rs.push(x)) == run_step(run(rs), x),
{
    assert((rs.push(x)).drop_last() == rs);
    assert((rs.push(x)).last() == x);
    assert((rs.push(x)).len() > 0);
}

/// T1: the fold succeeds exactly when the counting rule accepts the sequence,
/// and its final state reports the counts.
pub proof fn lemma_run_characterization(rs: Seq<Option<HarnessAccess>>)
    ensures
        (run(rs).is_some() == compatible(rs))
            && (match run(rs) {
                None => true,
                Some(st) => st.readers == shared_count(rs)
                    && st.writer == (exclusive_count(rs) == 1),
            }),
    decreases rs.len(),
{
    if rs.len() == 0 {
        assert(run(rs) == Some(initial_state()));
        assert(shared_count(rs) == 0);
        assert(exclusive_count(rs) == 0);
        assert(compatible(rs));
    } else {
        let rest = rs.drop_last();
        let x = rs.last();
        assert(rs == rest.push(x));
        lemma_run_characterization(rest);
        lemma_counts_push(rest, x);
        lemma_prefix_nonneg(rest, rest.len() as int);
        lemma_run_snoc(rest, x);
        lemma_compatible_push(rest, x);
        if compatible(rest) {
            let st = run(rest).unwrap();
            assert(st.readers == shared_count(rest));
            assert(st.writer == (exclusive_count(rest) == 1));
            match x {
                None => {
                    assert(run_step(Some(st), x) == Some(st));
                    assert(shared_count(rs) == shared_count(rest));
                    assert(exclusive_count(rs) == exclusive_count(rest));
                }
                Some(HarnessAccess::Shared) => {
                    assert(is_shared_option(x));
                    assert(exclusive_count(rs) == exclusive_count(rest));
                    assert(shared_count(rs) == shared_count(rest) + 1);
                    if st.writer {
                        assert(run_step(Some(st), x).is_none());
                        assert(exclusive_count(rest) == 1);
                        assert(!compatible(rs));
                    } else {
                        let st2 = run_step(Some(st), x).unwrap();
                        assert(st2.readers == shared_count(rest) + 1);
                        assert(shared_count(rs) == shared_count(rest) + 1);
                        assert(exclusive_count(rs) == 0);
                        assert(st2.writer == false);
                        assert(compatible(rs));
                    }
                }
                Some(HarnessAccess::Exclusive) => {
                    assert(!is_shared_option(x));
                    assert(exclusive_count(rs) == exclusive_count(rest) + 1);
                    assert(shared_count(rs) == shared_count(rest));
                    if st.writer || st.readers != 0 {
                        assert(run_step(Some(st), x).is_none());
                        assert(exclusive_count(rest) == 1 || shared_count(rest) != 0);
                        assert(!compatible(rs));
                    } else {
                        let st2 = run_step(Some(st), x).unwrap();
                        assert(exclusive_count(rest) == 0);
                        assert(shared_count(rest) == 0);
                        assert(st2.readers == 0);
                        assert(st2.writer);
                        assert(exclusive_count(rs) == 1);
                        assert(compatible(rs));
                    }
                }
            }
        } else {
            assert(run(rest).is_none());
            assert(run(rs) == run_step(run(rest), x));
            assert(!compatible(rest));
            assert(exclusive_count(rest) >= 1);
            match x {
                None => {
                    assert(shared_count(rs) == shared_count(rest));
                    assert(exclusive_count(rs) == exclusive_count(rest));
                }
                Some(HarnessAccess::Shared) => {
                    assert(shared_count(rs) == shared_count(rest) + 1);
                    assert(exclusive_count(rs) == exclusive_count(rest));
                }
                Some(HarnessAccess::Exclusive) => {
                    assert(shared_count(rs) == shared_count(rest));
                    assert(exclusive_count(rs) == exclusive_count(rest) + 1);
                }
            }
            assert(!compatible(rs));
        }
    }
}

/// T2: a failing prefix makes every extension fail.
pub proof fn lemma_prefix_closure(
    rs: Seq<Option<HarnessAccess>>,
    k: int,
)
    requires
        0 <= k <= rs.len(),
        !compatible(rs.take(k)),
    ensures
        !compatible(rs),
{
    lemma_counts_take(rs, k);
    lemma_prefix_monotone(rs, k, rs.len() as int);
    lemma_prefix_nonneg(rs, k);
    assert(exclusive_prefix(rs, k) >= 1);
    assert(exclusive_prefix(rs, k) <= exclusive_prefix(rs, rs.len() as int));
    assert(shared_prefix(rs, k) <= shared_prefix(rs, rs.len() as int));
}

/// A prefix of a compatible prefix is compatible.
pub proof fn lemma_compatible_prefix(
    rs: Seq<Option<HarnessAccess>>,
    k: int,
    j: int,
)
    requires
        0 <= j <= k <= rs.len(),
        compatible(rs.take(k)),
    ensures
        compatible(rs.take(j)),
{
    lemma_counts_take(rs, k);
    lemma_counts_take(rs, j);
    lemma_prefix_monotone(rs, j, k);
    lemma_prefix_nonneg(rs, j);
}

/// The unique earliest incompatible index: every earlier prefix agrees.
pub proof fn lemma_first_incompatibility_is_earliest(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    j: int,
)
    requires
        0 <= i < rs.len(),
        compatible(rs.take(i)),
        !compatible(rs.take(i + 1)),
        0 <= j < i + 1,
    ensures
        compatible(rs.take(j)),
{
    lemma_compatible_prefix(rs, i, j);
}

/// T2 corollary: earlier failing prefixes stay failing.
pub proof fn lemma_take_incompatible_monotone(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    j: int,
)
    requires
        0 <= i <= j <= rs.len(),
        !compatible(rs.take(i)),
    ensures
        !compatible(rs.take(j)),
{
    lemma_counts_take(rs.take(j), i);
    assert(rs.take(j).take(i) == rs.take(i));
    lemma_prefix_closure(rs.take(j), i);
}


/// The contract's request is exactly the first incompatible prefix boundary.
pub proof fn lemma_contract_request_is_boundary(
    a: Seq<Option<HarnessAccess>>,
    x: BorrowConflict,
    k: int,
)
    requires
        kernel_contract(a, Some(x)),
        0 <= k < a.len(),
        compatible(a.take(k)),
        !compatible(a.take(k + 1)),
    ensures
        k == x.request as int,
{
    if k < (x.request as int) {
        // `take(k + 1)` is a prefix of the compatible `take(x.request)`.
        assert(a.take(x.request as int).take(k + 1) =~= a.take(k + 1));
        lemma_compatible_prefix(a.take(x.request as int), x.request as int, k + 1);
        assert(compatible(a.take(k + 1)));
        assert(false);
    }
    if (x.request as int) < k {
        // `take(x.request + 1)` is an incompatible prefix of `take(k)`.
        assert(a.take(k).take(x.request as int + 1) =~= a.take(x.request as int + 1));
        lemma_prefix_closure(a.take(k), x.request as int + 1);
        assert(!compatible(a.take(k)));
        assert(false);
    }
}
}
