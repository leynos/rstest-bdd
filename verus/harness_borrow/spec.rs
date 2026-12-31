//! Specifications for the harness-borrow compatibility kernel.
//!
//! Three independent definitions live here. `compatible` is the counting rule
//! of record: a signature is accepted when it holds no exclusive harness
//! borrow, or exactly one and no shared borrow alongside it. `run` and `step`
//! model one `RefCell` as a transition system whose failure is absorbing.
//! `kernel_contract` is the postcondition the production scan must meet: it
//! decides acceptance, and when it reports a conflict it names the earliest
//! incompatible request and the first harness request that request conflicts
//! with.
//!
//! The model is not part of the trusted base: the proof relates `run` to the
//! counting rule, so a defect in either is caught by the theorem that connects
//! them (T1) as well as by the real-`RefCell` differential tests.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};
use vstd::view::View;

use crate::kernel::{BorrowConflict, HarnessAccess};

verus! {

/// Whether a harness access is shared.
pub open spec fn is_shared(a: HarnessAccess) -> bool {
    match a {
        HarnessAccess::Shared => true,
        HarnessAccess::Exclusive => false,
    }
}

/// Whether an optional harness access is a shared request.
pub open spec fn is_shared_option(r: Option<HarnessAccess>) -> bool {
    match r {
        Some(a) => is_shared(a),
        None => false,
    }
}

/// Whether an optional harness access is a harness request.
pub open spec fn is_request(r: Option<HarnessAccess>) -> bool {
    match r {
        Some(_) => true,
        None => false,
    }
}

/// Number of shared requests in the first `n` entries.
pub open spec fn shared_prefix(rs: Seq<Option<HarnessAccess>>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        shared_prefix(rs, n - 1)
            + (if n <= rs.len() && is_shared_option(rs[n - 1]) { 1int } else { 0int })
    }
}

/// Number of exclusive requests in the first `n` entries.
pub open spec fn exclusive_prefix(rs: Seq<Option<HarnessAccess>>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        exclusive_prefix(rs, n - 1)
            + (if n <= rs.len() && is_request(rs[n - 1])
                && !is_shared_option(rs[n - 1]) { 1int } else { 0int })
    }
}

/// Number of shared requests in a sequence.
pub open spec fn shared_count(rs: Seq<Option<HarnessAccess>>) -> int {
    shared_prefix(rs, rs.len() as int)
}

/// Number of exclusive requests in a sequence.
pub open spec fn exclusive_count(rs: Seq<Option<HarnessAccess>>) -> int {
    exclusive_prefix(rs, rs.len() as int)
}

/// The counting rule: at most one exclusive borrow and no shared borrows
/// alongside it.
pub open spec fn compatible(rs: Seq<Option<HarnessAccess>>) -> bool {
    exclusive_count(rs) == 0 || (exclusive_count(rs) == 1 && shared_count(rs) == 0)
}

/// A borrow state of the modelled cell.
pub struct State {
    /// Number of outstanding shared borrows.
    pub readers: int,
    /// Whether an exclusive borrow is outstanding.
    pub writer: bool,
}

/// The cell's state before any acquisition.
pub open spec fn initial_state() -> State {
    State { readers: 0int, writer: false }
}

/// One acquisition attempt on the modelled cell.
pub open spec fn step(st: State, r: Option<HarnessAccess>) -> Option<State> {
    match r {
        None => Some(st),
        Some(a) => if is_shared(a) {
            if st.writer {
                None
            } else {
                Some(State { readers: st.readers + 1int, writer: st.writer })
            }
        } else {
            if st.writer || st.readers != 0 {
                None
            } else {
                Some(State { readers: 0int, writer: true })
            }
        },
    }
}

/// Continue a fold from an optional state; a prior failure is absorbing.
pub open spec fn run_step(prev: Option<State>, r: Option<HarnessAccess>) -> Option<State> {
    match prev {
        None => None,
        Some(st) => step(st, r),
    }
}

/// Fold a sequence of acquisitions left to right; `None` is absorbing failure.
pub open spec fn run(rs: Seq<Option<HarnessAccess>>) -> Option<State>
    decreases rs.len()
{
    if rs.len() == 0 {
        Some(initial_state())
    } else {
        run_step(run(rs.drop_last()), rs.last())
    }
}

/// Remove every ordinary parameter, keeping harness requests in order.
pub open spec fn harness_only(rs: Seq<Option<HarnessAccess>>) -> Seq<Option<HarnessAccess>>
    decreases rs.len(),
{
    if rs.len() == 0 {
        rs
    } else if is_request(rs.last()) {
        harness_only(rs.drop_last()).push(rs.last())
    } else {
        harness_only(rs.drop_last())
    }
}

/// Insert one parameter request at position `i`.
pub open spec fn insert_at(
    rs: Seq<Option<HarnessAccess>>,
    i: int,
    x: Option<HarnessAccess>,
) -> Seq<Option<HarnessAccess>> {
    rs.take(i) + seq![x] + rs.subrange(i, rs.len() as int)
}

/// Whether two requests can be held together: both shared.
pub open spec fn pair_compatible(a: Option<HarnessAccess>, b: Option<HarnessAccess>) -> bool {
    is_shared_option(a) && is_shared_option(b)
}

/// The full contract the kernel must satisfy.
pub open spec fn kernel_contract(
    rs: Seq<Option<HarnessAccess>>,
    result: Option<BorrowConflict>,
) -> bool {
    match result {
        None => compatible(rs),
        Some(c) => {
            &&& 0 <= c.request < rs.len()
            &&& compatible(rs.take(c.request as int))
            &&& !compatible(rs.take(c.request as int + 1))
            &&& 0 <= c.earlier < c.request
            &&& is_request(rs[c.earlier as int])
            &&& forall|k: int| 0 <= k < c.earlier as int
                ==> #[trigger] rs[k].is_none()
            &&& !pair_compatible(rs[c.earlier as int], rs[c.request as int])
            &&& (is_shared_option(rs[c.request as int])
                ==> !is_shared_option(rs[c.earlier as int]))
        }
    }
}


}
