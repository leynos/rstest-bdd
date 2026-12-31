//! Pure checked byte-admission arithmetic and completion decisions.
//!
//! This module is separable from the standard I/O adapter in [`super`]: it has
//! no path access and performs no allocation. The proof root
//! `verus/source_admission/main.rs` imports this file by `#[path]`, so the
//! functions proved there are the functions the crate ships. Specifications
//! and proof blocks are gated on `cfg(verus_keep_ghost)`, which ordinary
//! builds erase.
//!
//! Terms used here: the *raw* length is the exact number of bytes observed from
//! a reader. The *normalized* length of feature text is the raw length plus one
//! byte when the text is empty or does not end in a line feed, and equals the
//! raw length otherwise. Raw limits are inclusive; normalized ceilings are
//! exclusive, matching `line-index` 0.1.2's assertion that the indexed text is
//! shorter than `u32::MAX`.
//!
//! # Verification bridge
//!
//! `scripts/check_source_admission_bridge.py` checks that the proof root
//! imports this file, that the checked functions carry their unconditional
//! contracts, and that the configuration-selected type declarations agree.

/// Which byte domain a size limit applies to.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteDomain {
    /// The exact number of raw bytes observed from the source.
    Raw,
    /// The source length after appending a terminal line feed when absent.
    Normalized,
}

#[cfg(not(verus_keep_ghost))]
impl std::fmt::Display for ByteDomain {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Raw => "raw",
            Self::Normalized => "normalized",
        };
        formatter.write_str(name)
    }
}

/// A rejected length and the limit that rejected it.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionExcess {
    /// First rejected length in `domain`.
    pub len: usize,
    /// Limit that was exceeded: inclusive for raw, exclusive for normalized.
    pub limit: usize,
    /// Domain of `limit`.
    pub domain: ByteDomain,
}

/// One observable outcome of a single `Read::read` call.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEvent {
    /// The call returned positive bytes.
    Positive {
        /// Exact number of bytes returned.
        count: usize,
    },
    /// The call returned zero bytes, proving end of stream.
    Zero,
    /// The call returned `std::io::ErrorKind::Interrupted`.
    Interrupted,
    /// The call returned another I/O error.
    Failed,
}

/// The bounded reader's state after one event.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderState {
    /// Reading continues with `raw_len` accepted bytes.
    Reading {
        /// Accepted raw byte count.
        raw_len: usize,
    },
    /// End of stream was observed; the source is complete and admitted.
    Complete {
        /// Accepted raw byte count at end of stream.
        raw_len: usize,
    },
    /// The source or stream was rejected.
    Rejected {
        /// First rejected length in `domain`.
        len: usize,
        /// Limit that was exceeded: inclusive for raw, exclusive for normalized.
        limit: usize,
        /// Domain of `limit`.
        domain: ByteDomain,
    },
    /// The reader returned a non-interrupted I/O error.
    IoFailed,
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, proof, verus, verus_spec};
#[cfg(verus_keep_ghost)]
use vstd::view::View;

#[cfg(verus_keep_ghost)]
verus! {

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteDomain {
    Raw,
    Normalized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionExcess {
    pub len: usize,
    pub limit: usize,
    pub domain: ByteDomain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEvent {
    Positive {
        count: usize,
    },
    Zero,
    Interrupted,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderState {
    Reading {
        raw_len: usize,
    },
    Complete {
        raw_len: usize,
    },
    Rejected {
        len: usize,
        limit: usize,
        domain: ByteDomain,
    },
    IoFailed,
}

}

/// Checked addition used for every byte count.
///
/// Returns `None` when the addition would overflow `usize`, so a limit near
/// `usize::MAX` can never wrap into acceptance.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::checked_add;
/// assert_eq!(checked_add(1, 2), Some(3));
/// assert_eq!(checked_add(usize::MAX, 1), None);
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::checked_add_contract(a as nat, b as nat, result),
))]
#[must_use]
pub fn checked_add(a: usize, b: usize) -> Option<usize> { a.checked_add(b) }

/// The feature normalized length: raw length plus one byte when the source is
/// empty or does not end with a line feed, returned only when representable.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::normalized_len;
/// assert_eq!(normalized_len(0, false), Some(1));
/// assert_eq!(normalized_len(5, true), Some(5));
/// assert_eq!(normalized_len(5, false), Some(6));
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::normalized_len_contract(raw_len as nat, ends_with_lf, result),
))]
#[must_use]
pub fn normalized_len(raw_len: usize, ends_with_lf: bool) -> Option<usize> {
    if ends_with_lf {
        Some(raw_len)
    } else {
        checked_add(raw_len, 1)
    }
}

/// First rejected length for an inclusive raw limit.
///
/// Returns `limit.saturating_add(1)`, the smallest raw length that exceeds an
/// inclusive limit; a saturated limit therefore reports `limit`.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::first_rejected_len;
/// assert_eq!(first_rejected_len(3), 4);
/// assert_eq!(first_rejected_len(usize::MAX), usize::MAX);
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::first_rejected_contract(limit as nat, result),
))]
#[must_use]
pub fn first_rejected_len(limit: usize) -> usize { limit.saturating_add(1) }

/// Feature admission rule over a known raw length and trailing-LF flag.
///
/// Returns `None` when the source is admitted, or the observed length with
/// the limit in the domain that rejected it. The raw limit is inclusive and
/// the optional normalized ceiling is exclusive. Raw excess is reported
/// before normalized excess.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::admit_feature_len;
/// assert_eq!(admit_feature_len(3, false, 3, Some(5)), None);
/// assert!(admit_feature_len(4, false, 3, Some(5)).is_some());
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::admit_feature_contract(
            raw_len as nat,
            ends_with_lf,
            raw_limit as nat,
            max_normalized_len,
            result,
        ),
))]
#[must_use]
pub fn admit_feature_len(
    raw_len: usize,
    ends_with_lf: bool,
    raw_limit: usize,
    max_normalized_len: Option<usize>,
) -> Option<AdmissionExcess> {
    if raw_len > raw_limit {
        return Some(AdmissionExcess {
            len: raw_len,
            limit: raw_limit,
            domain: ByteDomain::Raw,
        });
    }
    let ceiling = max_normalized_len?;
    match normalized_len(raw_len, ends_with_lf) {
        None => Some(AdmissionExcess {
            len: usize::MAX,
            limit: ceiling,
            domain: ByteDomain::Normalized,
        }),
        Some(normalized) if normalized >= ceiling => Some(AdmissionExcess {
            len: normalized,
            limit: ceiling,
            domain: ByteDomain::Normalized,
        }),
        Some(_) => None,
    }
}

/// Decide the bounded-reader state after one observed read event.
///
/// A positive read extends the prefix only when its checked sum fits the
/// inclusive raw limit; a zero-byte read (end of stream) completes only when
/// the raw limit admits the observed length. Interrupted leaves the prefix
/// unchanged and any other failure reports `IoFailed`. Normalized ceilings
/// are checked by [`admit_normalized_len`] after decoding.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::{ReadEvent, ReaderState, read_transition};
/// assert!(matches!(
///     read_transition(0, ReadEvent::Zero, 4),
///     ReaderState::Complete { raw_len: 0 },
/// ));
/// assert!(matches!(
///     read_transition(4, ReadEvent::Positive { count: 1 }, 4),
///     ReaderState::Rejected {
///         len: 5,
///         limit: 4,
///         ..
///     },
/// ));
/// ```
/// Normalized-ceiling admission after a raw-admitted stream decodes as UTF-8.
///
/// Only the optional exclusive normalized ceiling is decided here; `None`
/// means the source is admitted or no ceiling was configured.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::admit_normalized_len;
/// assert_eq!(admit_normalized_len(3, false, Some(5)), None);
/// assert!(admit_normalized_len(4, true, Some(4)).is_some());
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::admit_normalized_contract(
            raw_len as nat,
            ends_with_lf,
            max_normalized_len,
            result,
        ),
))]
#[must_use]
pub fn admit_normalized_len(
    raw_len: usize,
    ends_with_lf: bool,
    max_normalized_len: Option<usize>,
) -> Option<AdmissionExcess> {
    admit_feature_len(raw_len, ends_with_lf, raw_len, max_normalized_len)
}

/// Decide the bounded-reader state after one observed read event.
///
/// A positive read extends the prefix only when its checked sum fits the
/// inclusive raw limit; a zero-byte read (end of stream) completes only when
/// the raw limit admits the observed length. Interrupted leaves the prefix
/// unchanged and any other failure reports `IoFailed`. Normalized ceilings
/// are checked by [`admit_normalized_len`] after decoding.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::{ReadEvent, ReaderState, read_transition};
/// assert!(matches!(
///     read_transition(0, ReadEvent::Zero, 4),
///     ReaderState::Complete { raw_len: 0 },
/// ));
/// assert!(matches!(
///     read_transition(4, ReadEvent::Positive { count: 1 }, 4),
///     ReaderState::Rejected {
///         len: 5,
///         limit: 4,
///         ..
///     },
/// ));
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::read_transition_contract(
            raw_len as nat,
            event,
            raw_limit as nat,
            result,
        ),
))]
#[must_use]
pub fn read_transition(raw_len: usize, event: ReadEvent, raw_limit: usize) -> ReaderState {
    match event {
        ReadEvent::Interrupted => ReaderState::Reading { raw_len },
        ReadEvent::Failed => ReaderState::IoFailed,
        ReadEvent::Zero => match admit_feature_len(raw_len, false, raw_limit, None) {
            None => ReaderState::Complete { raw_len },
            Some(excess) => ReaderState::Rejected {
                len: excess.len,
                limit: excess.limit,
                domain: excess.domain,
            },
        },
        ReadEvent::Positive { count } => match checked_add(raw_len, count) {
            None => ReaderState::Rejected {
                len: raw_limit.saturating_add(1),
                limit: raw_limit,
                domain: ByteDomain::Raw,
            },
            Some(new_len) if new_len > raw_limit => ReaderState::Rejected {
                len: raw_limit.saturating_add(1),
                limit: raw_limit,
                domain: ByteDomain::Raw,
            },
            Some(new_len) => ReaderState::Reading { raw_len: new_len },
        },
    }
}

#[cfg(not(verus_keep_ghost))]
impl ReaderState {
    /// Whether this state is a completed, admitted source.
    #[must_use]
    pub const fn is_complete(self) -> bool { matches!(self, Self::Complete { .. }) }

    /// Return the first rejected length for a rejected state, if any.
    #[must_use]
    pub const fn rejected_len(self) -> Option<usize> {
        match self {
            Self::Rejected { len, .. } => Some(len),
            Self::Reading { .. } | Self::Complete { .. } | Self::IoFailed => None,
        }
    }
}

#[cfg(all(test, not(verus_keep_ghost)))]
#[path = "kernel_tests.rs"]
mod tests;
