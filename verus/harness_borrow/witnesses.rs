//! Non-vacuity witnesses for the borrow-compatibility kernel and specifications.
//!
//! Each witness instantiates the kernel's verified postcondition on a concrete
//! signature and shows that the only result it permits is the expected one.
//! The specification classes are evaluated directly with `compute`.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};
use vstd::view::View;

use crate::kernel::{BorrowConflict, HarnessAccess};
use crate::model_lemmas::lemma_contract_request_is_boundary;
use crate::spec::{compatible, is_request, kernel_contract, run};

verus! {

/// The compatible classes are non-empty.
proof fn witness_compatible_classes() {
    assert(compatible(seq![Option::<HarnessAccess>::None])) by (compute);
    assert(compatible(seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Shared),
    ])) by (compute);
    assert(compatible(seq![
        None,
        Some(HarnessAccess::Exclusive),
        None,
    ])) by (compute);
    assert(compatible(Seq::<Option<HarnessAccess>>::empty())) by (compute);
}

/// The incompatible classes are non-empty.
proof fn witness_incompatible_classes() {
    assert(!compatible(seq![
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Shared),
    ])) by (compute);
    assert(!compatible(seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Exclusive),
    ])) by (compute);
    assert(!compatible(seq![
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Exclusive),
    ])) by (compute);
}

/// The fold succeeds and fails on the same classes.
proof fn witness_run_classes() {
    assert(run(seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Shared),
    ]).is_some()) by (compute);
    assert(run(seq![
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Shared),
    ]).is_none()) by (compute);
}

/// Any result the kernel returns for `[]` is `None`.
proof fn witness_empty(result: Option<BorrowConflict>)
    requires
        kernel_contract(Seq::<Option<HarnessAccess>>::empty(), result),
    ensures
        result.is_none(),
{
    if result.is_some() {
        assert(false);
    }
}

/// Any result the kernel returns for `[None]` is `None`.
proof fn witness_only_none(result: Option<BorrowConflict>)
    requires
        kernel_contract(seq![Option::<HarnessAccess>::None], result),
    ensures
        result.is_none(),
{
    if result.is_some() {
        let c = result.unwrap();
        assert((c.request as int) < 1);
        assert(c.request == 0) by {
            assert((c.request as int) == 0);
        }
        assert(seq![Option::<HarnessAccess>::None].take(1)
            =~= seq![Option::<HarnessAccess>::None]);
        assert(compatible(seq![Option::<HarnessAccess>::None])) by (compute);
        assert(false);
    }
}

/// Any result for `[Exclusive, Shared]` reports request 1 and earlier 0.
proof fn witness_exclusive_then_shared(result: Option<BorrowConflict>)
    requires
        kernel_contract(
            seq![Some(HarnessAccess::Exclusive), Some(HarnessAccess::Shared)],
            result,
        ),
    ensures
        result.is_some(),
        result.unwrap().request == 1,
        result.unwrap().earlier == 0,
{
    let rs = seq![Some(HarnessAccess::Exclusive), Some(HarnessAccess::Shared)];
    assert(!compatible(seq![
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Shared),
    ])) by (compute);
    if result.is_none() {
        assert(false);
    }
    let c = result.unwrap();
    assert((c.request as int) < 2);
    assert(rs.take(1) =~= seq![Some(HarnessAccess::Exclusive)]);
    assert(rs.take(2) =~= seq![
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Shared),
    ]);
    assert(compatible(seq![Some(HarnessAccess::Exclusive)])) by (compute);
    assert(!compatible(seq![
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Shared),
    ])) by (compute);
    lemma_contract_request_is_boundary(rs, c, 1);
    assert(c.request == 1);
    assert((c.earlier as int) < 1);
    assert(c.earlier == 0) by {
        assert((c.earlier as int) == 0);
    }
}

/// Any result for `[Shared, None, Exclusive]` reports request 2 and earlier 0.
proof fn witness_shared_none_exclusive(result: Option<BorrowConflict>)
    requires
        kernel_contract(
            seq![
                Some(HarnessAccess::Shared),
                None,
                Some(HarnessAccess::Exclusive),
            ],
            result,
        ),
    ensures
        result.is_some(),
        result.unwrap().request == 2,
        result.unwrap().earlier == 0,
{
    let rs = seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Exclusive),
    ];
    assert(!compatible(seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Exclusive),
    ])) by (compute);
    if result.is_none() {
        assert(false);
    }
    let c = result.unwrap();
    assert((c.request as int) < 3);
    assert(rs.take(1) =~= seq![Some(HarnessAccess::Shared)]);
    assert(rs.take(2) =~= seq![Some(HarnessAccess::Shared), None]);
    assert(rs.take(3) =~= seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Exclusive),
    ]);
    assert(compatible(seq![Some(HarnessAccess::Shared)])) by (compute);
    assert(compatible(seq![Some(HarnessAccess::Shared), None])) by (compute);
    assert(!compatible(seq![
        Some(HarnessAccess::Shared),
        None,
        Some(HarnessAccess::Exclusive),
    ])) by (compute);
    lemma_contract_request_is_boundary(rs, c, 2);
    assert(c.request == 2);
    assert((c.earlier as int) < 2);
    // `earlier` is the first harness request: only position 0 qualifies.
    assert(!is_request(Option::<HarnessAccess>::None)) by (compute);
    assert(c.earlier == 0) by {
        assert((c.earlier as int) == 0);
    }
}

/// Any result for `[None, Shared, Exclusive, Exclusive]` reports request 2 and
/// earlier 1.
proof fn witness_none_shared_exclusive_exclusive(result: Option<BorrowConflict>)
    requires
        kernel_contract(
            seq![
                None,
                Some(HarnessAccess::Shared),
                Some(HarnessAccess::Exclusive),
                Some(HarnessAccess::Exclusive),
            ],
            result,
        ),
    ensures
        result.is_some(),
        result.unwrap().request == 2,
        result.unwrap().earlier == 1,
{
    let rs = seq![
        None,
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Exclusive),
    ];
    assert(!compatible(seq![
        None,
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Exclusive),
        Some(HarnessAccess::Exclusive),
    ])) by (compute);
    if result.is_none() {
        assert(false);
    }
    let c = result.unwrap();
    assert((c.request as int) < 4);
    assert(rs.take(2) =~= seq![None, Some(HarnessAccess::Shared)]);
    assert(rs.take(3) =~= seq![
        None,
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Exclusive),
    ]);
    assert(compatible(seq![None, Some(HarnessAccess::Shared)])) by (compute);
    assert(!compatible(seq![
        None,
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Exclusive),
    ])) by (compute);
    lemma_contract_request_is_boundary(rs, c, 2);
    assert(c.request == 2);
    assert((c.earlier as int) < 2);
    assert(!is_request(Option::<HarnessAccess>::None)) by (compute);
    assert(is_request(Some(HarnessAccess::Shared))) by (compute);
    assert(c.earlier == 1) by {
        assert((c.earlier as int) == 1);
    }
}

}
