//! Seeded negative control N2: only adjacent parameters are compared

use vstd::prelude::{verus_spec, SpecSub};
use vstd::view::View;

pub use crate::real_kernel::{BorrowConflict, HarnessAccess};

/// only adjacent parameters are compared
// @codescene(disable:"Deep, Nested Complexity") Seeded negative control N2
// copies the kernel's nested scan so its planted fault is the intended one;
// flattening it would stop it mirroring the code it seeds (2026-12-10).
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures crate::spec::kernel_contract(requests@, result),
))]
pub fn first_harness_conflict(requests: &[Option<HarnessAccess>]) -> Option<BorrowConflict> {
    let mut index: usize = 0;
    let mut result: Option<BorrowConflict> = None;
    let mut previous: Option<Option<HarnessAccess>> = None;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant true,
        decreases requests.len() - index,
    ))]
    while index < requests.len() {
        if result.is_none() {
            // FAULT N2: each request is compared only with the parameter
            // before it, so a conflict separated by an ordinary parameter is
            // missed.
            if let Some(prev) = previous {
                if let (Some(a), Some(b)) = (prev, requests[index]) {
                    if !(matches!(a, HarnessAccess::Shared)
                        && matches!(b, HarnessAccess::Shared))
                    {
                        result = Some(BorrowConflict {
                            request: index,
                            earlier: if index > 0 { index - 1 } else { 0 },
                        });
                    }
                }
            }
            previous = Some(requests[index]);
        }
        index = index + 1;
    }
    result

}
