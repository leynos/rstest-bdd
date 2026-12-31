//! Deterministic first-free name allocator shared by `scenarios!` and outline
//! rows.
//!
//! An allocator owns the names already handed out in one namespace and, per
//! collision stem, the next numeric suffix to consider. The first request for
//! a raw base name claims that base unchanged and records no cursor. Later
//! requests for the same base name mint `{stem}_{suffix}` from the stem's
//! cursor, starting at the adapter's initial suffix (1 for scenario tests, 2
//! for outline case labels) and advancing only over suffixes that are actually
//! used. Because the cursor never moves backwards, the total probe count over a
//! long run of identical names is linear in the number of allocations rather
//! than quadratic, and a suffix produced naturally by another raw input is
//! skipped rather than handed out twice.
//!
//! The eligible suffix space is the inclusive range `[initial_suffix,
//! max_suffix]`. Production adapters use `max_suffix = usize::MAX`; tests and
//! bounded model-checking harnesses may choose a smaller bound to exercise
//! exhaustion directly. Exhaustion is explicit: when every eligible suffix is
//! already used, allocation returns [`NameAllocationError::Exhausted`] without
//! incrementing past `max_suffix`, so no counter can wrap, and the allocator
//! keeps the state it had before that call.
//!
//! # Verification bridge
//!
//! This file is also the unit Verus verifies. The proof root
//! `verus/name_allocation/main.rs` imports it with `#[path]`, so the
//! functions proved there are the functions the macro calls. Specifications
//! and proof blocks are attributes and macros gated on `cfg(verus_keep_ghost)`,
//! which the ordinary toolchain erases; the crate's `unexpected_cfgs`
//! configuration names that cfg so the build stays warning-free. The
//! specification functions the attributes refer to live in the proof tree, not
//! in this crate, which is why they appear only inside the gated attributes.

#[cfg(not(verus_keep_ghost))]
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Failure of a name allocation that cannot mint a fresh name.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug, PartialEq, Eq)]
pub enum NameAllocationError {
    /// Every suffix candidate from the stem's cursor through `max_suffix` is
    /// already used.
    Exhausted {
        /// Collision stem whose suffix space is full.
        stem: String,
        /// Highest suffix that was probed.
        last_suffix: usize,
    },
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Display for NameAllocationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exhausted { stem, last_suffix } => write!(
                formatter,
                "name allocation exhausted for stem `{stem}` at suffix {last_suffix}; \
                 no free name remains in the eligible suffix range"
            ),
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl std::error::Error for NameAllocationError {}

/// Shipped alias for the set of allocated names.
#[cfg(not(verus_keep_ghost))]
type NameSet = HashSet<String>;
/// Shipped alias for the per-stem suffix cursors.
#[cfg(not(verus_keep_ghost))]
type NameCursors = HashMap<String, usize>;

/// Shared allocator state: used names and monotone per-stem cursors.
#[cfg(not(verus_keep_ghost))]
pub struct NameAllocator {
    /// First suffix to probe on collision.
    pub initial_suffix: usize,
    /// Last suffix eligible for allocation, inclusive.
    pub max_suffix: usize,
    /// Names handed out so far in this namespace.
    pub used: NameSet,
    /// Next suffix to probe for each colliding stem. Always in
    /// `[initial_suffix, max_suffix]`.
    pub cursors: NameCursors,
    /// Number of candidate names formatted and checked by `allocate`.
    ///
    /// Compiled only under `cfg(test)` so measurements can assert the
    /// allocator's probe behaviour without affecting production builds or the
    /// verified kernel.
    #[cfg(test)]
    pub probes: usize,
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Debug for NameAllocator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = formatter.debug_struct("NameAllocator");
        debug
            .field("initial_suffix", &self.initial_suffix)
            .field("max_suffix", &self.max_suffix)
            .field("used", &self.used)
            .field("cursors", &self.cursors);
        #[cfg(test)]
        debug.field("probes", &self.probes);
        debug.finish()
    }
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::{
    Map,
    Seq,
    Set,
    SpecAdd,
    SpecEq,
    SpecOrd,
    SpecSub,
    nat,
    old,
    proof,
    verus,
    verus_spec,
};
#[cfg(verus_keep_ghost)]
use vstd::view::View;

#[cfg(verus_keep_ghost)]
verus! {

/// Failure of a name allocation that cannot mint a fresh name.
///
/// This is the Verus-native twin of the shipped error type; the bridge check
/// `scripts/check_verus_kernel_bridge.py` compares the two declarations.
#[derive(Debug, PartialEq, Eq)]
pub enum NameAllocationError {
    /// Every suffix candidate from the stem's cursor through `max_suffix` is
    /// already used.
    Exhausted {
        /// Collision stem whose suffix space is full.
        stem: String,
        /// Highest suffix that was probed.
        last_suffix: usize,
    },
}

/// Names already allocated in one namespace.
pub type NameSet = vstd::hash_set::StringHashSet;
/// Next numeric suffix to probe for each collision stem, keyed by the
/// collision stem as a sequence of characters.
pub type NameCursors = vstd::hash_map::StringHashMap<usize>;

/// Shared allocator state: used names and monotone per-stem cursors.
///
/// This is the Verus-native twin of the shipped allocator; the bridge check
/// `scripts/check_verus_kernel_bridge.py` compares the two declarations.
pub struct NameAllocator {
    /// First suffix to probe on collision.
    pub initial_suffix: usize,
    /// Last suffix eligible for allocation, inclusive.
    pub max_suffix: usize,
    /// Names handed out so far in this namespace.
    pub used: NameSet,
    /// Next suffix to probe for each colliding stem. Always in
    /// `[initial_suffix, max_suffix]`.
    pub cursors: NameCursors,
    /// Number of candidate names formatted and checked by `allocate`.
    ///
    /// Compiled only under `cfg(test)` so measurements can assert the
    /// allocator's probe behaviour without affecting production builds or the
    /// verified kernel.
    #[cfg(test)]
    pub probes: usize,
}

}

impl NameAllocator {
    /// Whether no name has been allocated in this namespace.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool { self.used.is_empty() }

    /// Allocate the next free name for raw `base`, whose collision stem is
    /// `stem`.
    ///
    /// The first request for a raw base claims it unchanged and records no
    /// cursor. A later request probes `{stem}_{suffix}` from the stem's cursor
    /// (the initial suffix when no cursor is recorded), advancing past every
    /// used candidate. A successful allocation inserts the name and leaves the
    /// stem's cursor just above the suffix it minted, clamped at `max_suffix`;
    /// the clamped cursor makes the next request re-probe `max_suffix` and
    /// report exhaustion if it is used, without ever incrementing past the
    /// bound.
    ///
    /// # Errors
    ///
    /// Returns [`NameAllocationError::Exhausted`] when every suffix from the
    /// cursor through `max_suffix` is already used; the used-name set and all
    /// cursors are left unchanged.
    #[expect(
        clippy::option_if_let_else,
        reason = "the explicit match keeps the Verus spec context readable"
    )]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            crate::spec::allocator_invariant(
                old(self).initial_suffix,
                old(self).max_suffix,
                old(self).used@,
                old(self).cursors@,
            ),
        ensures
            crate::spec::allocate_contract(
                old(self).initial_suffix,
                old(self).max_suffix,
                old(self).used@,
                old(self).cursors@,
                base@,
                stem@,
                match result {
                    Ok(name) => Ok(name@),
                    Err(NameAllocationError::Exhausted { stem, last_suffix }) => {
                        Err((stem@, last_suffix))
                    }
                },
                final(self).used@,
                final(self).cursors@,
            ),
    ))]
    pub(crate) fn allocate(
        &mut self,
        base: &str,
        stem: &str,
    ) -> Result<String, NameAllocationError> {
        if !self.used.contains(base) {
            self.used.insert(base.to_owned());
            return Ok(base.to_owned());
        }
        let initial = self.initial_suffix;
        let max_suffix = self.max_suffix;
        let start = match self.cursors.get(stem) {
            Some(value) => *value,
            None => initial,
        };
        let mut suffix = start;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                crate::spec::allocator_invariant(
                    self.initial_suffix,
                    self.max_suffix,
                    self.used@,
                    self.cursors@,
                ),
                self.initial_suffix == initial,
                self.max_suffix == max_suffix,
                start == (if old(self).cursors@.contains_key(stem@) {
                    old(self).cursors@[stem@]
                } else {
                    old(self).initial_suffix
                }),
                self.initial_suffix <= start && start <= suffix && suffix <= self.max_suffix,
                self.used@ == old(self).used@,
                self.used@.contains(base@),
                self.cursors@ == old(self).cursors@,
                forall|s: usize|
                    self.initial_suffix <= s && s < suffix
                    ==> #[trigger] self.used@.contains(crate::spec::candidate(stem@, s)),
            decreases (max_suffix - suffix) as nat,
        ))]
        loop {
            #[cfg(test)]
            {
                self.probes += 1;
            }
            let mut name = stem.to_owned();
            name.push('_');
            push_decimal(&mut name, suffix);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(name@ == crate::spec::candidate(stem@, suffix));
            }
            if !self.used.contains(name.as_str()) {
                #[cfg(verus_keep_ghost)]
                proof! {
                    crate::spec::lemma_least_free_suffix_is_some(
                        old(self).used@,
                        stem@,
                        start,
                        suffix,
                        max_suffix,
                    );
                }
                self.used.insert(name.clone());
                let next_suffix = if suffix == max_suffix {
                    max_suffix
                } else {
                    suffix + 1
                };
                self.cursors.insert(stem.to_owned(), next_suffix);
                return Ok(name);
            }
            if suffix == max_suffix {
                #[cfg(verus_keep_ghost)]
                proof! {
                    crate::spec::lemma_combined_all_used(
                        old(self).used@,
                        stem@,
                        start,
                        suffix,
                        max_suffix,
                    );
                    crate::spec::lemma_all_used_no_suffix(
                        old(self).used@,
                        stem@,
                        start,
                        max_suffix,
                    );
                }
                return Err(NameAllocationError::Exhausted {
                    stem: stem.to_owned(),
                    last_suffix: suffix,
                });
            }
            suffix += 1;
        }
    }
}

/// Create an empty allocator whose eligible suffix range is the inclusive
/// interval `[initial_suffix, max_suffix]`.
///
/// Adapters pass `initial_suffix = 1` (scenarios) or `2` (outline rows) and
/// `max_suffix = usize::MAX`; tests and bounded harnesses may pass a smaller
/// bound to reach exhaustion.
///
/// # Examples
///
/// ```rust,ignore
/// let mut names = new_allocator(2, 3);
/// assert_eq!(names.allocate("row", "row"), Ok("row".to_owned()));
/// assert_eq!(names.allocate("row", "row"), Ok("row_2".to_owned()));
/// assert_eq!(names.allocate("row", "row"), Ok("row_3".to_owned()));
/// assert!(names.allocate("row", "row").is_err());
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        initial_suffix >= 1,
        initial_suffix <= max_suffix,
    ensures
        result.initial_suffix == initial_suffix,
        result.max_suffix == max_suffix,
        result.used@ == Set::<Seq<char>>::empty(),
        result.cursors@ == Map::<Seq<char>, usize>::empty(),
        crate::spec::allocator_invariant(
            initial_suffix,
            max_suffix,
            result.used@,
            result.cursors@,
        ),
))]
pub(crate) fn new_allocator(initial_suffix: usize, max_suffix: usize) -> NameAllocator {
    NameAllocator {
        initial_suffix,
        max_suffix,
        used: NameSet::new(),
        cursors: NameCursors::new(),
        #[cfg(test)]
        probes: 0,
    }
}

/// Append the decimal representation of `value` to `out`.
///
/// Written by hand rather than with `format!` so the Verus proof can state
/// and verify its exact effect on the string's character sequence.
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures
        final(out)@ == old(out)@ + crate::spec::decimal(value as nat),
    decreases value,
))]
#[expect(
    clippy::cast_possible_truncation,
    clippy::integer_division,
    clippy::integer_division_remainder_used,
    reason = "base-10 digit extraction needs division, remainder and a bounded \
              digit cast; the helper is short, total, and verified for every usize"
)]
fn push_decimal(out: &mut String, value: usize) {
    if value < 10 {
        let digit = (b'0' + (value as u8)) as char;
        out.push(digit);
    } else {
        push_decimal(out, value / 10);
        let digit = (b'0' + ((value % 10) as u8)) as char;
        out.push(digit);
    }
}
