//! Count and sequence lemmas for the kernel proof.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};
use vstd::view::View;

use crate::kernel::{BorrowConflict, HarnessAccess};
use crate::spec::{
    compatible, exclusive_count, exclusive_prefix, is_request, is_shared_option,
    kernel_contract, shared_count, shared_prefix,
};

verus! {

broadcast use vstd::seq::group_seq_axioms;

/// The counts of a prefix are the prefix counts.
pub proof fn lemma_counts_take(rs: Seq<Option<HarnessAccess>>, n: int)
    requires
        0 <= n <= rs.len(),
    ensures
        shared_count(rs.take(n)) == shared_prefix(rs, n),
        exclusive_count(rs.take(n)) == exclusive_prefix(rs, n),
    decreases n,
{
    if n > 0 {
        lemma_counts_take(rs, n - 1);
        lemma_take_snoc(rs, n - 1);
        lemma_counts_push(rs.take(n - 1), rs[n - 1]);
    }
}

/// The prefix of length `i + 1` is the prefix of length `i` plus element `i`.
pub proof fn lemma_take_snoc(rs: Seq<Option<HarnessAccess>>, i: int)
    requires
        0 <= i < rs.len(),
    ensures
        rs.take(i + 1) == rs.take(i).push(rs[i]),
{
}

/// Taking the whole length is the identity.
pub proof fn lemma_take_len(rs: Seq<Option<HarnessAccess>>)
    ensures
        rs.take(rs.len() as int) == rs,
{
}

/// Prefix counts ignore entries past the prefix.
pub proof fn lemma_prefix_push_below(
    rs: Seq<Option<HarnessAccess>>,
    x: Option<HarnessAccess>,
    n: int,
)
    requires
        0 <= n <= rs.len(),
    ensures
        shared_prefix(rs.push(x), n) == shared_prefix(rs, n),
        exclusive_prefix(rs.push(x), n) == exclusive_prefix(rs, n),
    decreases n,
{
    if n > 0 {
        lemma_prefix_push_below(rs, x, n - 1);
    }
}

/// Pushing one element adds exactly its contribution to each count.
pub proof fn lemma_counts_push(rs: Seq<Option<HarnessAccess>>, x: Option<HarnessAccess>)
    ensures
        shared_count(rs.push(x))
            == shared_count(rs) + (if is_shared_option(x) { 1int } else { 0int }),
        exclusive_count(rs.push(x))
            == exclusive_count(rs)
                + (if is_request(x) && !is_shared_option(x) { 1int } else { 0int }),
{
    lemma_prefix_push_below(rs, x, rs.len() as int);
}

/// Prefix counts are never negative.
pub proof fn lemma_prefix_nonneg(rs: Seq<Option<HarnessAccess>>, n: int)
    requires
        0 <= n <= rs.len(),
    ensures
        shared_prefix(rs, n) >= 0,
        exclusive_prefix(rs, n) >= 0,
    decreases n,
{
    if n > 0 {
        lemma_prefix_nonneg(rs, n - 1);
    }
}

/// Prefix counts are monotone in the prefix length.
pub proof fn lemma_prefix_monotone(rs: Seq<Option<HarnessAccess>>, n: int, m: int)
    requires
        0 <= n <= m <= rs.len(),
    ensures
        shared_prefix(rs, n) <= shared_prefix(rs, m),
        exclusive_prefix(rs, n) <= exclusive_prefix(rs, m),
    decreases m - n,
{
    if n < m {
        lemma_prefix_monotone(rs, n, m - 1);
        lemma_prefix_nonneg(rs, m - 1);
    }
}

/// A shared request inside a prefix contributes at least one to its count.
pub proof fn lemma_shared_prefix_positive(
    rs: Seq<Option<HarnessAccess>>,
    j: int,
    n: int,
)
    requires
        0 <= j < n <= rs.len(),
        is_shared_option(rs[j]),
    ensures
        shared_prefix(rs, n) >= 1,
    decreases n,
{
    if n - 1 == j {
        lemma_prefix_nonneg(rs, n - 1);
    } else {
        lemma_shared_prefix_positive(rs, j, n - 1);
    }
}

/// An exclusive request inside a prefix contributes at least one to its count.
pub proof fn lemma_exclusive_prefix_positive(
    rs: Seq<Option<HarnessAccess>>,
    j: int,
    n: int,
)
    requires
        0 <= j < n <= rs.len(),
        is_request(rs[j]),
        !is_shared_option(rs[j]),
    ensures
        exclusive_prefix(rs, n) >= 1,
    decreases n,
{
    if n - 1 == j {
        lemma_prefix_nonneg(rs, n - 1);
    } else {
        lemma_exclusive_prefix_positive(rs, j, n - 1);
    }
}

/// A prefix of only `None` entries has zero counts.
pub proof fn lemma_all_none_counts(rs: Seq<Option<HarnessAccess>>, n: int)
    requires
        0 <= n <= rs.len(),
        forall|k: int| 0 <= k < n ==> #[trigger] rs[k].is_none(),
    ensures
        shared_prefix(rs, n) == 0,
        exclusive_prefix(rs, n) == 0,
    decreases n,
{
    if n > 0 {
        lemma_all_none_counts(rs, n - 1);
        assert(rs[n - 1].is_none());
    }
}

/// Appending one request preserves compatibility exactly when the counting
/// rule admits it.
pub proof fn lemma_compatible_push(
    rs: Seq<Option<HarnessAccess>>,
    x: Option<HarnessAccess>,
)
    ensures
        compatible(rs.push(x)) == (match x {
            None => compatible(rs),
            Some(HarnessAccess::Shared) => exclusive_count(rs) == 0,
            Some(HarnessAccess::Exclusive) =>
                exclusive_count(rs) == 0 && shared_count(rs) == 0,
        }),
{
    lemma_counts_push(rs, x);
    lemma_prefix_nonneg(rs, rs.len() as int);
    match x {
        None => {}
        Some(HarnessAccess::Shared) => {
            assert(shared_count(rs) + 1int != 0);
        }
        Some(HarnessAccess::Exclusive) => {}
    }
}

/// The scan's conflict at `index` discharges the kernel contract.
///
/// The caller is inside the scan loop, so the loop invariant supplies the
/// facts this proof needs: the prefix before `index` is compatible, the first
/// request sits at `first_index` with `None` before it, and `exclusive_seen`
/// records whether the exclusive request has already been taken. The
/// conclusion is exactly the postcondition the shipped scan promises.
pub proof fn lemma_conflict_contract(
    rs: Seq<Option<HarnessAccess>>,
    index: usize,
    first_index: usize,
    exclusive_seen: bool,
)
    requires
        0 <= index as int,
        (index as int) < rs.len(),
        0 <= first_index as int,
        (first_index as int) < (index as int),
        compatible(rs.take(index as int)),
        is_request(rs[index as int]),
        is_request(rs[first_index as int]),
        forall|k: int| 0 <= k < first_index as int ==> #[trigger] rs[k].is_none(),
        exclusive_seen ==> exclusive_count(rs.take(index as int)) == 1,
        exclusive_seen ==> !is_shared_option(rs[first_index as int]),
        !exclusive_seen ==> is_shared_option(rs[first_index as int]),
        is_shared_option(rs[index as int]) ==> exclusive_seen,
    ensures
        kernel_contract(
            rs,
            Some(BorrowConflict { request: index, earlier: first_index }),
        ),
{
    lemma_take_snoc(rs, index as int);
    lemma_counts_take(rs, index as int);
    lemma_compatible_push(rs.take(index as int), rs[index as int]);
    if is_shared_option(rs[index as int]) {
        assert(rs[index as int] == Some(HarnessAccess::Shared));
        assert(exclusive_seen);
        assert(exclusive_count(rs.take(index as int)) == 1);
        assert(!compatible(rs.take(index as int).push(rs[index as int])));
    } else {
        assert(rs[index as int] == Some(HarnessAccess::Exclusive));
        if exclusive_seen {
            assert(exclusive_count(rs.take(index as int)) == 1);
        } else {
            lemma_shared_prefix_positive(rs, first_index as int, index as int);
            assert(shared_count(rs.take(index as int)) >= 1);
        }
        assert(!compatible(rs.take(index as int).push(rs[index as int])));
    }
    assert(!compatible(rs.take(index as int + 1)));
}

}
