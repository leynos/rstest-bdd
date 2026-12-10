//! Seeded negative control N5: faulty borrow-state model.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::{Seq, seq};

pub use crate::real_spec::{
    compatible, exclusive_count, exclusive_prefix, initial_state, is_request, is_shared,
    is_shared_option, kernel_contract, pair_compatible, shared_count, shared_prefix, State,
};

use crate::kernel::HarnessAccess;

verus! {

/// Seeded fault N5: an exclusive request succeeds while shared readers are
/// held, so the transition model disagrees with `RefCell`.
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
            if st.writer {
                None
            } else {
                Some(State { readers: 0int, writer: true })
            }
        },
    }
}

/// Continue a fold using the faulty transition.
pub open spec fn run_step(prev: Option<State>, r: Option<HarnessAccess>) -> Option<State> {
    match prev {
        None => None,
        Some(st) => step(st, r),
    }
}

/// Fold with the faulty transition.
pub open spec fn run(rs: Seq<Option<HarnessAccess>>) -> Option<State>
    decreases rs.len(),
{
    if rs.len() == 0 {
        Some(initial_state())
    } else {
        run_step(run(rs.drop_last()), rs.last())
    }
}

}
