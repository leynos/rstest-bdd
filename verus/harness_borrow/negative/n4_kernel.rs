//! Seeded negative control N4: the most recent rather than the first request is reported

use vstd::prelude::{verus_spec, SpecSub};
use vstd::view::View;

pub use crate::real_kernel::{BorrowConflict, HarnessAccess};

/// the most recent rather than the first request is reported
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures crate::spec::kernel_contract(requests@, result),
))]
pub fn first_harness_conflict(requests: &[Option<HarnessAccess>]) -> Option<BorrowConflict> {
    let mut index: usize = 0;
    let mut result: Option<BorrowConflict> = None;
    let mut has_first = false;
    let mut latest_index: usize = 0;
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
                    // FAULT N4: the most recent request is reported instead
                    // of the first one, so the `earlier` witness is wrong.
                    if exclusive_seen {
                        result = Some(BorrowConflict {
                            request: index,
                            earlier: latest_index,
                        });
                    } else {
                        has_first = true;
                        latest_index = index;
                    }
                }
                Some(HarnessAccess::Exclusive) => {
                    if exclusive_seen || has_first {
                        result = Some(BorrowConflict {
                            request: index,
                            earlier: latest_index,
                        });
                    } else {
                        has_first = true;
                        latest_index = index;
                        exclusive_seen = true;
                    }
                }
            }
        }
        index = index + 1;
    }
    result

}
