//! Seeded negative control A5: one fault in the copied allocator kernel;
//! the proof root `main_a5.rs` imports this file with `#[path]`.
//!
//! An allocator owns the used-name set and a monotone per-stem cursor. A fresh
//! raw base is claimed unchanged; later collisions probe `{stem}_{suffix}` from
//! the adapter's initial suffix (1 for scenarios, 2 for outline rows) without
//! re-probing used suffixes. Exhaustion is explicit and terminal: the stem
//! records `None` so later requests probe no candidate, without wrapping.
//!
//! The Verus proof root `verus/name_allocation/main.rs` imports this file with
//! `#[path]`; specification attributes and proof blocks are gated on
//! `cfg(verus_keep_ghost)`.

#[cfg(not(verus_keep_ghost))]
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Failure of a name allocation that cannot mint a fresh name.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug, PartialEq, Eq)]
pub enum NameAllocationError {
    /// Every suffix from the stem's cursor through `max_suffix` is used.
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
                concat!(
                    "name allocation exhausted for stem `{}` at suffix {}; ",
                    "no free name remains in the eligible suffix range"
                ),
                stem, last_suffix
            ),
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl std::error::Error for NameAllocationError {}

/// Shipped alias for the set of allocated names.
#[cfg(not(verus_keep_ghost))]
type NameSet = HashSet<String>;
/// Per-stem cursors: `Some` is the next suffix, `None` is exhausted.
#[cfg(not(verus_keep_ghost))]
type NameCursors = HashMap<String, Option<usize>>;

/// Shared allocator state: used names and monotone per-stem cursors.
#[cfg(not(verus_keep_ghost))]
pub struct NameAllocator {
    /// First suffix to probe on collision.
    pub initial_suffix: usize,
    /// Last suffix eligible for allocation, inclusive.
    pub max_suffix: usize,
    /// Names handed out so far in this namespace.
    pub used: NameSet,
    /// Next suffix per colliding stem, or `None` once exhausted.
    pub cursors: NameCursors,
    /// Candidate names formatted and checked by `allocate`.
    #[cfg(test)]
    pub probes: usize,
    /// Base-name membership checks performed by `allocate`.
    #[cfg(test)]
    pub base_probes: usize,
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
        debug
            .field("probes", &self.probes)
            .field("base_probes", &self.base_probes);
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

/// Verus-native twin of the shipped error type.
#[derive(Debug, PartialEq, Eq)]
pub enum NameAllocationError {
    /// Every suffix from the stem's cursor through `max_suffix` is used.
    Exhausted {
        /// Collision stem whose suffix space is full.
        stem: String,
        /// Highest suffix that was probed.
        last_suffix: usize,
    },
}

/// Names already allocated in one namespace.
pub type NameSet = vstd::hash_set::StringHashSet;
/// Per-stem cursors; `None` records terminal exhaustion.
pub type NameCursors = vstd::hash_map::StringHashMap<Option<usize>>;

/// Verus-native twin of the shipped allocator.
pub struct NameAllocator {
    /// First suffix to probe on collision.
    pub initial_suffix: usize,
    /// Last suffix eligible for allocation, inclusive.
    pub max_suffix: usize,
    /// Names handed out so far in this namespace.
    pub used: NameSet,
    /// Next suffix per colliding stem, or `None` once exhausted.
    pub cursors: NameCursors,
    /// Candidate names formatted and checked by `allocate`.
    #[cfg(test)]
    pub probes: usize,
    /// Base-name membership checks performed by `allocate`.
    #[cfg(test)]
    pub base_probes: usize,
}

}

impl NameAllocator {
    /// Whether no name has been allocated in this namespace.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool { self.used.is_empty() }

    /// Return the first suffix a collision search for `stem` probes, or
    /// `None` when the stem is terminally exhausted.
    #[expect(
        clippy::option_if_let_else,
        reason = "Verus does not support Option::map_or, so the match stays"
    )]
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        ensures result == if self.cursors@.contains_key(stem@) {
            self.cursors@[stem@]
        } else {
            Some(self.initial_suffix)
        },
    ))]
    fn collision_start(&self, stem: &str) -> Option<usize> {
        match self.cursors.get(stem) {
            Some(cursor) => *cursor,
            None => Some(self.initial_suffix),
        }
    }

    /// Allocate the next free name for raw `base`, whose collision stem is
    /// `stem`.
    ///
    /// A fresh base is claimed unchanged with no cursor recorded. Otherwise
    /// the search probes `{stem}_{suffix}` from the stem's cursor (or the
    /// initial suffix) and records the next suffix, or `None` when it minted
    /// `max_suffix`.
    ///
    /// # Errors
    ///
    /// Returns [`NameAllocationError::Exhausted`] when every eligible suffix
    /// is used. The used set and other stems' cursors are unchanged; the
    /// exhausted stem records `None` so a repeated request probes nothing.
    #[cfg_attr(verus_keep_ghost, verus_spec(result =>
        requires
            crate::spec::allocator_invariant(
                old(self).initial_suffix,
                old(self).max_suffix,
                old(self).used@,
                old(self).cursors@,
            ),
        ensures
            final(self).initial_suffix == old(self).initial_suffix,
            final(self).max_suffix == old(self).max_suffix,
            crate::spec::allocator_invariant(
                old(self).initial_suffix,
                old(self).max_suffix,
                final(self).used@,
                final(self).cursors@,
            ),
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
    pub(crate) fn allocate_faulty(
        &mut self,
        base: &str,
        stem: &str,
    ) -> Result<String, NameAllocationError> {
        #[cfg(test)]
        {
            self.base_probes += 1;
        }
        if !self.used.contains(base) {
            self.used.insert(base.to_owned());
            return Ok(base.to_owned());
        }
        let Some(start) = self.collision_start(stem) else {
            #[cfg(verus_keep_ghost)]
            proof! { crate::spec::lemma_exhausted_cursor_no_free(self.initial_suffix, self.max_suffix, old(self).used@, old(self).cursors@, stem@); }
            return Err(NameAllocationError::Exhausted {
                stem: stem.to_owned(),
                last_suffix: self.max_suffix,
            });
        };
        let mut suffix = start;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                crate::spec::allocate_loop_invariant(
                    self.initial_suffix, self.max_suffix, old(self).used@,
                    old(self).cursors@, self.used@, self.cursors@,
                    stem@, base@, start, suffix,
                ),
            decreases (self.max_suffix - suffix) as nat,
        ))]
        loop {
            #[cfg(test)]
            {
                self.probes += 1;
            }
            let name = candidate_name(stem, suffix);
            if !self.used.contains(name.as_str()) {
                // FAULT A5: skip the least free candidate; no-skip matches production.
                let max = self.max_suffix;
                let next = candidate_name(stem, suffix.saturating_add(1));
                let skip = suffix < max && !self.used.contains(next.as_str());
                let (name, cursor) = if skip {
                    (candidate_name(stem, suffix + 1), Some(suffix))
                } else {
                    (candidate_name(stem, suffix), next_cursor(suffix, max))
                };
                #[cfg(verus_keep_ghost)]
                proof! { crate::spec::lemma_allocate_success(old(self).used@, stem@, start, suffix, max); }
                self.used.insert(name.clone());
                self.cursors.insert(stem.to_owned(), cursor);
                #[cfg(verus_keep_ghost)]
                proof! { crate::preserve::lemma_allocate_success_preserves_invariant(self.initial_suffix, self.max_suffix, old(self).used@, old(self).cursors@, stem@, start, suffix); }
                return Ok(name);
            }
            if suffix == self.max_suffix {
                #[cfg(verus_keep_ghost)]
                proof! { crate::spec::lemma_allocate_exhausted(old(self).used@, stem@, start, suffix, self.max_suffix); }
                self.cursors.insert(stem.to_owned(), None);
                #[cfg(verus_keep_ghost)]
                proof! { crate::preserve::lemma_allocate_exhausted_preserves_invariant(self.initial_suffix, self.max_suffix, old(self).used@, old(self).cursors@, stem@, start, suffix); }
                return Err(NameAllocationError::Exhausted {
                    stem: stem.to_owned(),
                    last_suffix: suffix,
                });
            }
            suffix += 1;
        }
    }
}

/// Return the cursor after minting `suffix`, or `None` at `max_suffix`.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result == if suffix < max_suffix { Some((suffix + 1) as usize) } else { None },
))]
fn next_cursor(suffix: usize, max_suffix: usize) -> Option<usize> {
    if suffix < max_suffix {
        Some(suffix + 1)
    } else {
        None
    }
}

/// Create an empty allocator over `[initial_suffix, max_suffix]`.
///
/// # Examples
///
/// ```rust,ignore
/// let mut names = new_allocator(2, 3);
/// assert_eq!(
///     names.allocate("row", "row"),
///     Ok("row".to_owned()),
///     "the fresh base is claimed unchanged",
/// );
/// assert_eq!(
///     names.allocate("row", "row"),
///     Ok("row_2".to_owned()),
///     "the first collision takes the initial suffix",
/// );
/// assert_eq!(
///     names.allocate("row", "row"),
///     Ok("row_3".to_owned()),
///     "the next collision takes the following suffix",
/// );
/// assert!(
///     names.allocate("row", "row").is_err(),
///     "the exhausted ceiling reports an error",
/// );
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires
        initial_suffix >= 1,
        initial_suffix <= max_suffix,
    ensures
        result.initial_suffix == initial_suffix,
        result.max_suffix == max_suffix,
        result.used@ == Set::<Seq<char>>::empty(),
        result.cursors@ == Map::<Seq<char>, Option<usize>>::empty(),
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
        #[cfg(test)]
        base_probes: 0,
    }
}

/// Build `{stem}_{suffix}` for one collision probe.
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures
        result@ == crate::spec::candidate(stem@, suffix),
))]
fn candidate_name(stem: &str, suffix: usize) -> String {
    let mut name = stem.to_owned();
    name.push('_');
    push_decimal(&mut name, suffix);
    name
}

/// Append the decimal representation of `value` to `out`.
///
/// Handwritten rather than `format!` so the Verus proof can state its effect.
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures
        final(out)@ == old(out)@ + crate::spec::decimal(value as nat),
    decreases value,
))]
#[expect(
    clippy::cast_possible_truncation,
    clippy::integer_division,
    clippy::integer_division_remainder_used,
    reason = "base-10 digit extraction needs division, remainder and a bounded digit cast; the helper is short, total, and verified for every usize"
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
