//! Internal bounds that keep registry collection memory bounded.
//!
//! Every limit is a whole number of bytes or entries and is inclusive: a value
//! equal to the limit is accepted, and one more is refused. The numbers are
//! derived from representative workspaces measured during development, with
//! headroom, rather than from the shape of a single test fixture. See the
//! ExecPlan for `docs/execplans/issue-1146-...` for the measurements and the
//! rounding rule.

/// Retained byte cap for a single command's stream (stdout or stderr).
///
/// The largest observed structured stream is `cargo metadata` on the workspace
/// (about 1.6 MiB), so the per-stream cap is 16 MiB: a power of two well above
/// four times that maximum, leaving room for larger workspaces.
pub(crate) const STREAM_BYTES: usize = 16 * 1024 * 1024;

/// Largest single metadata, Cargo message, or dump record, in bytes.
///
/// Recorded diagnostics and structured records are small; the cap exists to
/// refuse a single runaway record before it is deserialised. 4 MiB comfortably
/// exceeds the largest observed package record (about 52 KiB) while staying
/// well inside the per-stream cap.
pub(crate) const RECORD_BYTES: usize = 4 * 1024 * 1024;

/// Aggregate byte budget for accepted registry stdout across all binaries.
///
/// Charged on the whole accepted stdout of each binary, so framing and unknown
/// fields count too. Set equal to a power of two generously above the measured
/// cumulative dumps of representative workspaces.
pub(crate) const REGISTRY_BYTES: usize = 64 * 1024 * 1024;

/// Aggregate entry budget for each registry collection across all binaries.
///
/// Applied separately to steps, scenarios, and bypassed steps, so one noisy
/// collection cannot starve the others' diagnostics. 65,536 entries per
/// collection is far above the hundreds a real workspace produces.
pub(crate) const REGISTRY_ENTRIES: usize = 65_536;

/// The complete set of bounds used for one registry collection.
///
/// Small values are injectable in unit tests so boundary cases near zero and
/// exact capacity can be exercised cheaply.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RegistryLimits {
    /// Per-stream retained byte cap for a supervised command.
    pub stream_bytes: usize,
    /// Maximum byte length of one decoded record.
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
