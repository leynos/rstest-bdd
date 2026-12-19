//! Seeded negative control N2: only adjacent parameters are compared

use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus_spec};
use vstd::view::View;

pub use crate::real_kernel::{BorrowConflict, HarnessAccess};

/// only adjacent parameters are compared

// @codescene(disable:"Complex Method", disable:"Large Method") Seeded control
// N2 carries the production scan's invariants and proof steps so removing
// only its fault makes verification succeed; flattening it would break that
// baseline and the fault attribution (2026-12-11).
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::kernel_contract(requests@, result),
))]
pub fn first_harness_conflict(requests: &[Option<HarnessAccess>]) -> Option<BorrowConflict> {
    let mut index: usize = 0;
    let mut has_first = false;
    let mut first_index: usize = 0;
    let mut exclusive_seen = false;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= requests.len(),
            crate::spec::compatible(requests@.take(index as int)),
            has_first ==> first_index < index,
            has_first ==> requests@[first_index as int].is_some(),
            has_first ==> forall|k: int| 0 <= k < first_index as int
                ==> #[trigger] requests@[k].is_none(),
            has_first && !exclusive_seen
                ==> crate::spec::is_shared_option(requests@[first_index as int]),
            has_first && exclusive_seen
                ==> !crate::spec::is_shared_option(requests@[first_index as int]),
            !has_first ==> forall|k: int| 0 <= k < index as int
                ==> #[trigger] requests@[k].is_none(),
            exclusive_seen ==> has_first,
            exclusive_seen == (crate::spec::exclusive_count(requests@.take(index as int)) == 1),
        decreases requests.len() - index,
    ))]
    while index < requests.len() {
        #[expect(clippy::indexing_slicing, reason = "`index` is in bounds")]
        match requests[index] {
            None => {}
            Some(HarnessAccess::Shared) => {
                // FAULT N2: only an immediately preceding exclusive request is
                // compared, so a conflict separated by an ordinary parameter
                // is missed.
                #[expect(clippy::indexing_slicing, reason = "`index` is in bounds")]
                let adjacent_exclusive = index > 0
                    && matches!(requests[index - 1], Some(HarnessAccess::Exclusive));
                if exclusive_seen && adjacent_exclusive {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        crate::kernel_lemmas::lemma_conflict_contract(
                            requests@,
                            index,
                            first_index,
                            exclusive_seen,
                        );
                    }
                    return Some(BorrowConflict {
                        request: index,
                        earlier: first_index,
                    });
                }
                if !has_first {
                    has_first = true;
                    first_index = index;
                }
            }
            Some(HarnessAccess::Exclusive) => {
                if exclusive_seen || has_first {
                    #[cfg(verus_keep_ghost)]
                    proof! {
                        crate::kernel_lemmas::lemma_conflict_contract(
                            requests@,
                            index,
                            first_index,
                            exclusive_seen,
                        );
                    }
                    return Some(BorrowConflict {
                        request: index,
                        earlier: first_index,
                    });
                }
                has_first = true;
                first_index = index;
                exclusive_seen = true;
            }
        }
        #[cfg(verus_keep_ghost)]
        let previous = index;
        index += 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::kernel_lemmas::lemma_take_snoc(requests@, previous as int);
            crate::kernel_lemmas::lemma_counts_take(requests@, previous as int);
            crate::kernel_lemmas::lemma_counts_push(
                requests@.take(previous as int),
                requests@[previous as int],
            );
            crate::kernel_lemmas::lemma_compatible_push(
                requests@.take(previous as int),
                requests@[previous as int],
            );
            if !has_first {
                crate::kernel_lemmas::lemma_all_none_counts(requests@, previous as int);
            } else if first_index == previous {
                crate::kernel_lemmas::lemma_all_none_counts(requests@, previous as int);
            }
            crate::kernel_lemmas::lemma_counts_take(requests@, index as int);
            assert(crate::spec::compatible(requests@.take(index as int)));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        crate::kernel_lemmas::lemma_take_len(requests@);
    }
    None
}
