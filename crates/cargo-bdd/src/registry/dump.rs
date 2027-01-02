//! Preflight of a single registry dump before it is owned.
//!
//! A test binary writes one JSON object with `steps`, `scenarios`, and
//! `bypassed_steps` arrays. Before the owned registry types are allocated, the
//! complete document is parsed once into a borrowed view: the three known
//! arrays are borrowed entry by entry as `serde_json::value::RawValue`, each
//! entry's exact encoded length is measured, and the counts are reported as a
//! [`DumpCost`] so the caller can charge them against the running admission
//! totals. Unknown fields, including any a newer producer may add, are skipped
//! here exactly as the typed decode skips them.
//!
//! Checking the raw entry bytes first is what lets an oversized record be
//! refused before an owned string per field is allocated for it. The full wire
//! length of the completed stream is charged separately by the caller; this
//! module reports entry counts and record sizes only.

use std::fmt;

use eyre::Result;
use serde::Deserialize;

use super::{admission::DumpCost, decode::RawRegistryArrays};

/// Which of the three known collections an entry was found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Collection {
    /// The `steps` array.
    Steps,
    /// The `scenarios` array.
    Scenarios,
    /// The `bypassed_steps` array.
    BypassedSteps,
}

impl Collection {
    /// The JSON key that names the collection.
    const fn key(self) -> &'static str {
        match self {
            Self::Steps => "steps",
            Self::Scenarios => "scenarios",
            Self::BypassedSteps => "bypassed_steps",
        }
    }
}

/// Why a complete dump document failed preflight.
#[derive(Debug)]
pub(crate) enum DumpError {
    /// One entry's encoded JSON exceeded the per-record limit.
    RecordTooLarge {
        /// Which collection the oversized entry belongs to.
        collection: Collection,
        /// Zero-based position of the entry within that collection.
        index: usize,
        /// The entry's encoded length in bytes.
        bytes: usize,
        /// The inclusive per-record limit.
        limit: usize,
    },
    /// The document was not valid JSON, had trailing data after the value, or
    /// did not have the expected object and array shapes.
    Malformed {
        /// The underlying JSON syntax or shape error.
        source: serde_json::Error,
    },
}

impl fmt::Display for DumpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RecordTooLarge {
                collection,
                index,
                bytes,
                limit,
            } => write!(
                f,
                "{} entry {index} is {bytes} bytes, above the {limit}-byte record limit",
                collection.key()
            ),
            Self::Malformed { source } => write!(f, "malformed registry dump: {source}"),
        }
    }
}

impl std::error::Error for DumpError {}

/// Check every entry against the per-record limit and count the document.
///
/// The whole document must be one JSON object with nothing after it; trailing
/// junk, a truncated document, or a wrong shape is a [`DumpError::Malformed`].
/// Entries of each known collection are counted and measured in document
/// order, but none is copied or owned.
///
/// # Errors
///
/// Returns [`DumpError::RecordTooLarge`] for the first oversized entry, or
/// [`DumpError::Malformed`] when the document does not parse.
pub(crate) fn preflight(bytes: &[u8], record_limit: usize) -> Result<DumpCost, DumpError> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let arrays = RawRegistryArrays::deserialize(&mut deserializer)
        .map_err(|source| DumpError::Malformed { source })?;
    deserializer
        .end()
        .map_err(|source| DumpError::Malformed { source })?;
    Ok(DumpCost {
        bytes: 0,
        steps: count_checked(&arrays.steps, Collection::Steps, record_limit)?,
        scenarios: count_checked(&arrays.scenarios, Collection::Scenarios, record_limit)?,
        bypassed_steps: count_checked(
            &arrays.bypassed_steps,
            Collection::BypassedSteps,
            record_limit,
        )?,
    })
}

/// Check raw entries against the limit, returning how many there were.
fn count_checked(
    entries: &[&serde_json::value::RawValue],
    collection: Collection,
    limit: usize,
) -> Result<usize, DumpError> {
    for (index, entry) in entries.iter().enumerate() {
        let bytes = entry.get().len();
        if bytes > limit {
            return Err(DumpError::RecordTooLarge {
                collection,
                index,
                bytes,
                limit,
            });
        }
    }
    Ok(entries.len())
}
