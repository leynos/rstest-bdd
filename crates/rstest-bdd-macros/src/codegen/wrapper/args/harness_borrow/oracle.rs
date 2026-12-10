//! The real-`RefCell` oracle shared by the kernel and signature tests.
//!
//! The oracle acquires the same borrows in parameter order and holds every
//! guard until it has scanned the whole signature, exactly as the generated
//! wrapper does (ADR-0012, lemma L1). It reports the parameter at which the
//! real cell first refuses and the first harness request, matching the
//! kernel's witness.

use std::cell::{Ref, RefCell, RefMut};

use super::{BorrowConflict, HarnessAccess};

/// A held guard, of either kind.
///
/// The payload is never read: holding the guard in the vector is what keeps
/// the borrow alive until the scan finishes, and dropping it is what releases
/// the borrow. Each field therefore carries its own dead-code expectation,
/// which is about storage, not use.
enum Guard<'a> {
    /// A shared borrow.
    Shared(
        #[expect(dead_code, reason = "the guard is held only to keep the borrow alive")]
        Ref<'a, u32>,
    ),
    /// An exclusive borrow.
    Exclusive(
        #[expect(dead_code, reason = "the guard is held only to keep the borrow alive")]
        RefMut<'a, u32>,
    ),
}

/// Acquire `requests` in order on one real `RefCell`, holding every guard.
pub(super) fn oracle(requests: &[Option<HarnessAccess>]) -> Option<BorrowConflict> {
    let cell = RefCell::new(0_u32);
    let mut guards: Vec<Guard<'_>> = Vec::new();
    let mut first: Option<usize> = None;
    for (index, request) in requests.iter().enumerate() {
        let Some(request) = request else {
            continue;
        };
        let earlier = *first.get_or_insert(index);
        match request {
            HarnessAccess::Shared => match cell.try_borrow() {
                Ok(guard) => guards.push(Guard::Shared(guard)),
                Err(_) => {
                    return Some(BorrowConflict {
                        request: index,
                        earlier,
                    });
                }
            },
            HarnessAccess::Exclusive => match cell.try_borrow_mut() {
                Ok(guard) => guards.push(Guard::Exclusive(guard)),
                Err(_) => {
                    return Some(BorrowConflict {
                        request: index,
                        earlier,
                    });
                }
            },
        }
    }
    None
}
