//! Pure decision procedure for harness-context borrow compatibility.
//!
//! A step wrapper borrows the reserved harness-context fixture once per
//! parameter that asks for it and holds every guard until the user function
//! returns (ADR-0012). A signature therefore has a run-time failure it can
//! never avoid when it holds two exclusive borrows, or an exclusive and a
//! shared borrow, at the same time. This module decides that property from the
//! sequence of access modes alone.
//!
//! `first_harness_conflict` is the whole decision: a single forward scan that
//! reports the earliest parameter that makes the signature incompatible and the
//! first harness request it conflicts with. `check_harness_borrows` in the
//! parent module projects classified arguments into this slice, renders the
//! diagnostic, and spans it at the reported parameter.
//!
//! # Verification bridge
//!
//! This file is also the unit Verus verifies. The proof root
//! `verus/harness_borrow/main.rs` imports it with `#[path]`, so the function
//! proved there is the function the macro calls. Specifications and proof
//! blocks are attributes and macros gated on `cfg(verus_keep_ghost)`, which the
//! ordinary toolchain erases; the crate's `unexpected_cfgs` configuration names
//! that cfg so the build stays warning-free. The specification functions the
//! attributes refer to live in the proof tree, not in this crate, which is why
//! they appear only inside the gated attributes.

/// How one step parameter borrows the harness context.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessAccess {
    /// A shared borrow: `&T`, an owned `T`, or `Harness<T>`.
    Shared,
    /// An exclusive borrow: `&mut T` or `HarnessMut<T>`.
    Exclusive,
}

/// The earliest incompatible parameter and the request it conflicts with.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorrowConflict {
    /// Position of the earliest parameter that makes the signature
    /// incompatible.
    pub request: usize,
    /// Position of the first harness-context parameter, which `request`
    /// conflicts with.
    pub earlier: usize,
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, proof, verus, verus_spec};
#[cfg(verus_keep_ghost)]
use vstd::view::View;

#[cfg(verus_keep_ghost)]
verus! {

/// How one step parameter borrows the harness context.
///
/// This is the Verus-native twin of the shipped enumeration below; the bridge
/// check `scripts/check_verus_kernel_bridge.py` compares the two declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessAccess {
    /// A shared borrow: `&T`, an owned `T`, or `Harness<T>`.
    Shared,
    /// An exclusive borrow: `&mut T` or `HarnessMut<T>`.
    Exclusive,
}

/// The earliest incompatible parameter and the request it conflicts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorrowConflict {
    /// Position of the earliest parameter that makes the signature
    /// incompatible.
    pub request: usize,
    /// Position of the first harness-context parameter, which `request`
    /// conflicts with.
    pub earlier: usize,
}

}

/// Decide the first harness-borrow conflict in a signature.
///
/// Returns `None` when the signature's harness borrows can all be held at
/// once, and otherwise the earliest incompatible parameter together with the
/// first harness request it conflicts with. Ordinary parameters do not affect
/// the decision.
// @codescene(disable:"Complex Method", disable:"Large Method") The scan keeps
// its Verus loop invariants and the lemma calls that discharge them beside the
// state they describe. The conflict proof already moved into
// `lemma_conflict_contract`; extracting more would duplicate the loop state as
// explicit contracts, so the remaining length and branches are the verified
// decision procedure itself (2026-12-10).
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
                if exclusive_seen {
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
