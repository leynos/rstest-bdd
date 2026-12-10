//! Seeded negative control N3: the scan stops at the first exclusive request

use vstd::prelude::{verus_spec, SpecSub};
use vstd::view::View;

pub use crate::real_kernel::{BorrowConflict, HarnessAccess};

/// the scan stops at the first exclusive request
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures crate::spec::kernel_contract(requests@, result),
))]
pub fn first_harness_conflict(requests: &[Option<HarnessAccess>]) -> Option<BorrowConflict> {
    let mut index: usize = 0;
    let mut result: Option<BorrowConflict> = None;
    let mut has_first = false;
    let mut first_index: usize = 0;
    let mut exclusive_seen = false;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant true,
        decreases requests.len() - index,
    ))]
    while index < requests.len() {
        if result.is_none() {
            match requests[index] {
                None => {}
                Some(HarnessAccess::Shared) => {
                    if exclusive_seen {
                        result = Some(BorrowConflict {
                            request: index,
                            earlier: first_index,
                        });
                    } else if !has_first {
                        has_first = true;
                        first_index = index;
                    }
                }
                Some(HarnessAccess::Exclusive) => {
                    if exclusive_seen || has_first {
                        result = Some(BorrowConflict {
                            request: index,
                            earlier: first_index,
                        });
                    } else {
                        has_first = true;
                        first_index = index;
                        exclusive_seen = true;
                        // FAULT N3: the scan stops at the first exclusive
                        // request, so a later second one is never reported.
                        break;
                    }
                }
            }
        }
        index = index + 1;
    }
    result

}
