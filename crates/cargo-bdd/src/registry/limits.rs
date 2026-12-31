//! Internal bounds that keep registry collection memory bounded.
//!
//! Every limit is a whole number of bytes or entries and is inclusive: a value
//! equal to the limit is accepted, and one more is refused. The per-invocation
//! bounds are four times the largest value observed on representative
//! workspaces, rounded up to a power of two; the aggregate bounds are floored
//! at the collection's documented memory ceiling so a consumer workspace larger
//! than this repository is not refused for being large. The measurements and
//! rounding arithmetic are recorded in the `ExecPlan` for issue 1146.

/// Retained byte cap for a single command's stream (stdout or stderr).
///
/// Measured on this workspace (348 packages, 16 members): `cargo metadata`
/// writes 1,626,494 bytes to stdout, the largest structured stream. Four times
/// that is 6,505,976 bytes; the next power of two is 8 MiB. The cap also bounds
/// the metadata document as a whole, because metadata is parsed from one
/// complete stream rather than from per-record slices.
pub(crate) const STREAM_BYTES: usize = 8 * 1024 * 1024;

/// Largest single build-message line or registry-dump entry, in bytes.
///
/// The largest nested record observed in the workspace metadata is a 51,713-byte
/// package record; the largest build-message line from the minimal fixture is
/// 1,273 bytes and the largest registry-dump entry is 338 bytes. Four times the
/// metadata package record is 206,852 bytes; the next power of two is 256 KiB.
pub(crate) const RECORD_BYTES: usize = 256 * 1024;

/// Aggregate byte budget for accepted registry stdout across all binaries.
///
/// Charged on the whole accepted stdout of each binary, so framing and unknown
/// fields count too. A bounded stream holds at most [`STREAM_BYTES`], so this
/// budget admits eight maximum-size dumps; the workspace's own estimated
/// cumulative dumps are about 0.35 MB (945 step definitions, 428 scenarios and
/// their bypassed steps at the measured per-entry sizes), so the ceiling is far
/// above a real collection.
pub(crate) const REGISTRY_BYTES: usize = 64 * 1024 * 1024;

/// Aggregate entry budget for each registry collection across all binaries.
///
/// Applied separately to steps, scenarios, and bypassed steps, so one noisy
/// collection cannot starve the others' diagnostics. 65,536 entries per
/// collection is roughly 69 times the workspace's 945 step definitions and 153
/// times its 428 scenarios, leaving room for a much larger consumer workspace.
pub(crate) const REGISTRY_ENTRIES: usize = 65_536;

/// The complete set of bounds used for one registry collection.
///
/// Small values are injectable in unit tests so boundary cases near zero and
/// exact capacity can be exercised cheaply.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RegistryLimits {
    /// Per-stream retained byte cap for a supervised command.
    pub stream_bytes: usize,
    /// Maximum byte length of one decoded build-message line or dump entry.
    pub record_bytes: usize,
    /// Aggregate byte budget for accepted registry stdout.
    pub registry_bytes: usize,
    /// Aggregate entry budget per registry collection.
    pub registry_entries: usize,
}

impl RegistryLimits {
    /// The production defaults derived from measured workspaces.
    pub(crate) const DEFAULT: Self = Self {
        stream_bytes: STREAM_BYTES,
        record_bytes: RECORD_BYTES,
        registry_bytes: REGISTRY_BYTES,
        registry_entries: REGISTRY_ENTRIES,
    };
}

#[cfg(test)]
mod tests;
