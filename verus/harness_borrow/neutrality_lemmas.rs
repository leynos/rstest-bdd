//! Neutrality lemmas (T3) for the borrow-compatibility kernel.
//!
//! Ordinary parameters cannot create or hide a conflicting harness borrow.
//! `lemma_harness_only_compatible` proves the count-level equivalence, and
//! `lemma_insert_none_conflict_shift` proves that inserting an ordinary
//! parameter shifts the kernel's reported request by one exactly when the
//! insertion precedes it.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};
use vstd::view::View;

use crate::kernel::{BorrowConflict, HarnessAccess};
use crate::kernel_lemmas::{
    lemma_compatible_push, lemma_counts_push, lemma_counts_take, lemma_prefix_nonneg,
};
use crate::model_lemmas::{lemma_contract_request_is_boundary, lemma_prefix_closure};
use crate::spec::{
    compatible, exclusive_count, harness_only, insert_at, is_request, kernel_contract,
    shared_count,
};

verus! {

broadcast use {vstd::seq::group_seq_axioms, vstd::seq_lib::group_seq_properties};

/// Counts are additive over concatenation.
pub proof fn lemma_counts_append(
    a: Seq<Option<HarnessAccess>>,
    b: Seq<Option<HarnessAccess>>,
)
    ensures
        shared_count(a + b) == shared_count(a) + shared_count(b),
        exclusive_count(a + b) == exclusive_count(a) + exclusive_count(b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(b =~= Seq::<Option<HarnessAccess>>::empty());
        assert(a + b =~= a);
    } else {
        lemma_counts_append(a, b.drop_last());
        assert(b =~= b.drop_last().push(b.last()));
        assert(a + b =~= (a + b.drop_last()).push(b.last()));
        lemma_counts_push(a + b.drop_last(), b.last());
        lemma_counts_push(b.drop_last(), b.last());
    }
}

/// T3, first part: ordinary parameters are neutral for compatibility.
pub proof fn lemma_harness_only_counts(rs: Seq<Option<HarnessAccess>>)
    ensures
        shared_count(harness_only(rs)) == shared_count(rs),
        exclusive_count(harness_only(rs)) == exclusive_count(rs),
    decreases rs.len(),
{
    if rs.len() == 0 {
    } else {
        lemma_harness_only_counts(rs.drop_last());
        if is_request(rs.last()) {
            assert(rs =~= rs.drop_last().push(rs.last()));
            assert(harness_only(rs) =~= harness_only(rs.drop_last()).push(rs.last()));
            lemma_counts_push(harness_only(rs.drop_last()), rs.last());
            lemma_counts_push(rs.drop_last(), rs.last());
            assert(harness_only(rs)
                =~= harness_only(rs.drop_last()).push(rs.last()));
            assert(shared_count(harness_only(rs))
                == shared_count(harness_only(rs.drop_last()).push(rs.last())));
            assert(exclusive_count(harness_only(rs))
                == exclusive_count(harness_only(rs.drop_last()).push(rs.last())));
            assert(shared_count(rs) == shared_count(rs.drop_last().push(rs.last())));
            assert(exclusive_count(rs) == exclusive_count(rs.drop_last().push(rs.last())));
        } else {
            assert(harness_only(rs) =~= harness_only(rs.drop_last()));
            assert(rs =~= rs.drop_last().push(rs.last()));
            lemma_counts_push(rs.drop_last(), rs.last());
            assert(shared_count(rs) == shared_count(rs.drop_last()));
            assert(exclusive_count(rs) == exclusive_count(rs.drop_last()));
        }
    }
}

/// T3, first part: removing ordinary parameters preserves compatibility.
pub proof fn lemma_harness_only_compatible(rs: Seq<Option<HarnessAccess>>)
    ensures
        compatible(harness_only(rs)) == compatible(rs),
{
    lemma_harness_only_counts(rs);
}

/// T3, second part: inserting an ordinary parameter at `i` changes every
/// prefix's compatibility by exactly one position after the insertion point.
pub proof fn lemma_insert_none_prefix_compatible(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    m: int,
)
    requires
        0 <= i <= rs.len(),
        0 <= m <= rs.len() + 1,
    ensures
        compatible(insert_at(rs, i, None).take(m))
            == compatible(rs.take(if m <= i { m } else { m - 1 })),
{
    lemma_insert_none_prefix_counts(rs, i, m);
    lemma_counts_take(rs, if m <= i { m } else { m - 1 });
    lemma_compatible_counts_eq(
        insert_at(rs, i, None).take(m),
        rs.take(if m <= i { m } else { m - 1 }),
    );
}

/// Taking `m` elements through an insertion.
pub proof fn lemma_take_insert_at(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    x: Option<HarnessAccess>,
    m: int,
)
    requires
        0 <= i <= rs.len(),
        0 <= m <= rs.len() + 1,
    ensures
        insert_at(rs, i, x).take(m) =~= if m <= i {
            rs.take(m)
        } else {
            rs.take(i) + seq![x] + rs.subrange(i, m - 1)
        },
{
    if m <= i {
        assert(insert_at(rs, i, x).take(m) =~= rs.take(i).take(m));
        assert(rs.take(i).take(m) =~= rs.take(m));
    } else {
        assert(insert_at(rs, i, x).take(m)
            =~= rs.take(i) + (seq![x] + rs.subrange(i, rs.len() as int)).take(m - i));
        assert((seq![x] + rs.subrange(i, rs.len() as int)).take(m - i)
            =~= seq![x] + rs.subrange(i, m - 1));
    }
}

/// Prefix counts through an insertion of an ordinary parameter.
pub proof fn lemma_insert_none_prefix_counts(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    m: int,
)
    requires
        0 <= i <= rs.len(),
        0 <= m <= rs.len() + 1,
    ensures
        shared_count(insert_at(rs, i, None).take(m))
            == shared_count(rs.take(if m <= i { m } else { m - 1 })),
        exclusive_count(insert_at(rs, i, None).take(m))
            == exclusive_count(rs.take(if m <= i { m } else { m - 1 })),
{
    lemma_take_insert_at(rs, i, None, m);
    lemma_counts_push(Seq::<Option<HarnessAccess>>::empty(), None);
    if m <= i {
        assert(insert_at(rs, i, None).take(m) =~= rs.take(m));
        assert(shared_count(insert_at(rs, i, None).take(m)) == shared_count(rs.take(m)));
        assert(exclusive_count(insert_at(rs, i, None).take(m)) == exclusive_count(rs.take(m)));
    } else {
        lemma_counts_append(rs.take(i), seq![None]);
        lemma_counts_append(seq![None], rs.subrange(i, m - 1));
        lemma_counts_append(rs.take(i) + seq![None], rs.subrange(i, m - 1));
        lemma_counts_append(rs.take(i), rs.subrange(i, m - 1));
        assert(shared_count(seq![None]) == 0);
        assert(exclusive_count(seq![None]) == 0);
        assert(rs.take(i) + rs.subrange(i, m - 1) =~= rs.take(m - 1));
        assert(insert_at(rs, i, None).take(m)
            =~= rs.take(i) + seq![None] + rs.subrange(i, m - 1));
        assert(shared_count(insert_at(rs, i, None).take(m))
            == shared_count(rs.take(i)) + shared_count(rs.subrange(i, m - 1)));
        assert(shared_count(rs.take(i)) + shared_count(rs.subrange(i, m - 1))
            == shared_count(rs.take(m - 1)));
        assert(exclusive_count(insert_at(rs, i, None).take(m))
            == exclusive_count(rs.take(i)) + exclusive_count(rs.subrange(i, m - 1)));
        assert(exclusive_count(rs.take(i)) + exclusive_count(rs.subrange(i, m - 1))
            == exclusive_count(rs.take(m - 1)));
    }
}

/// Compatibility depends only on the two counts.
pub proof fn lemma_compatible_counts_eq(
    a: Seq<Option<HarnessAccess>>,
    b: Seq<Option<HarnessAccess>>,
)
    requires
        shared_count(a) == shared_count(b),
        exclusive_count(a) == exclusive_count(b),
    ensures
        compatible(a) == compatible(b),
{
}

/// T3, second part, in kernel terms: inserting an ordinary parameter before the
/// conflicting request shifts that request by one; inserting it after leaves
/// the request position unchanged.
#[verifier::rlimit(120)]
pub proof fn lemma_insert_none_conflict_shift(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    x: BorrowConflict,
    y: Option<BorrowConflict>,
)
    requires
        0 <= i <= rs.len(),
        kernel_contract(rs, Some(x)),
        kernel_contract(insert_at(rs, i, None), y),
    ensures
        y.is_some(),
        (y.unwrap().request as int) == (if (x.request as int) < i {
            x.request as int
        } else {
            x.request as int + 1
        }),
{
    let shifted: int = if (x.request as int) < i {
        x.request as int
    } else {
        x.request as int + 1
    };
    // Prefix compatibility transfers through the insertion.
    lemma_insert_none_prefix_compatible(rs, i, shifted);
    lemma_insert_none_prefix_compatible(rs, i, shifted + 1);
    // The insertion is compatible overall, and its first incompatibility is
    // exactly the shifted request, so the kernel must report it.
    assert(y.is_some()) by {
        if y.is_none() {
            assert(compatible(insert_at(rs, i, None)));
            assert(!compatible(insert_at(rs, i, None).take(shifted + 1)));
            lemma_prefix_closure(insert_at(rs, i, None), shifted + 1);
            assert(false);
        }
    }
    let z = y.unwrap();
    assert(shifted < insert_at(rs, i, None).len()) by {
        assert((x.request as int) < rs.len());
    }
    assert(compatible(insert_at(rs, i, None).take(shifted)));
    assert(!compatible(insert_at(rs, i, None).take(shifted + 1)));
    lemma_contract_request_is_boundary(insert_at(rs, i, None), z, shifted);
    assert(z.request as int == shifted);
}

}
