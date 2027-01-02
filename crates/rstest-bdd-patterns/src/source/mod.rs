//! Checked, bounded source admission shared by macro and language-server
//! feature loading.
//!
//! This module owns the single production rule for admitting source text: a
//! raw byte limit (inclusive) plus an optional normalized-length ceiling
//! (exclusive) for feature text whose missing terminal line feed is supplied
//! synthetically. [`read_feature_source`] and [`read_source_with`] read a
//! standard [`std::io::Read`] into a small scratch buffer, retry interrupted
//! reads, require an observed zero-byte read for completion, and reject excess
//! before decoding so no truncated prefix reaches a parser.
//! [`check_feature_memory`] and [`check_rust_memory`] apply the same byte rule
//! to already-decoded in-memory text before any copy.
//!
//! Path authority, grammar parsing, and diagnostics stay with the callers:
//! the macro loader keeps its parent-directory capability, the language server
//! keeps its workspace-root capability, and neither grammar nor paths live
//! here.
//!
//! # Examples
//! ```
//! use std::io::Cursor;
//!
//! use rstest_bdd_patterns::source::{FEATURE_SOURCE_LIMITS, read_feature_source};
//!
//! let mut cursor = Cursor::new(b"Feature: demo\n".to_vec());
//! let source = read_feature_source(&mut cursor, FEATURE_SOURCE_LIMITS).expect("small feature");
//! assert_eq!(source, "Feature: demo\n", "feature admitted verbatim");
//! ```

mod kernel;

pub use kernel::{
    AdmissionExcess,
    ByteDomain,
    ReadEvent,
    ReaderState,
    admit_feature_len,
    admit_normalized_len,
    checked_add,
    first_rejected_len,
    normalized_len,
    read_transition,
};

/// How the bounded reader reports whether a stream ended in a line feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineFeedPolicy {
    /// Feature text: the normalized length adds one byte when the admitted
    /// text is empty or ends with a byte other than `\n`.
    Feature,
    /// Rust source: only the raw limit applies; no newline is counted.
    RawOnly,
}

/// Inclusive raw byte cap for file-backed and in-memory feature sources.
///
/// The repository's largest checked-in feature is under 2 KiB; 1 MiB leaves
/// more than 500 times that headroom while bounding acquisition before parsing.
pub const MAX_FEATURE_RAW_BYTES: usize = 1024 * 1024;

/// Inclusive raw byte cap for Rust step-source indexing.
///
/// The largest checked-in Rust source is about 20 KiB; 2 MiB gives more than
/// 100 times that headroom and is independent of the feature cap.
pub const MAX_RUST_RAW_BYTES: usize = 2 * 1024 * 1024;

/// Exclusive normalized ceiling imposed by `line-index` 0.1.2.
pub const MAX_LINE_INDEX_SOURCE_LEN: usize = u32::MAX as usize;

/// Stack scratch size for each bounded read call.
const SCRATCH_BYTES: usize = 8 * 1024;

/// Byte-admission limits for one source kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceLimits {
    /// Inclusive maximum raw byte length.
    raw_limit: usize,
    /// Exclusive maximum normalized feature length, when the caller has one.
    max_normalized_len: Option<usize>,
}

impl SourceLimits {
    /// Create limits with an inclusive raw limit and optional exclusive
    /// normalized ceiling.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd_patterns::source::SourceLimits;
    /// let limits = SourceLimits::new(10, Some(12));
    /// assert_eq!(limits.raw_limit(), 10, "raw limit is unchanged");
    /// assert_eq!(limits.max_normalized_len(), Some(12), "ceiling unchanged");
    /// ```
    #[must_use]
    pub const fn new(raw_limit: usize, max_normalized_len: Option<usize>) -> Self {
        Self {
            raw_limit,
            max_normalized_len,
        }
    }

    /// Return the inclusive raw byte limit.
    #[must_use]
    pub const fn raw_limit(self) -> usize { self.raw_limit }

    /// Return the exclusive normalized feature ceiling, when set.
    #[must_use]
    pub const fn max_normalized_len(self) -> Option<usize> { self.max_normalized_len }
}

/// Limits used by the macro feature loader and in-memory feature indexing.
pub const FEATURE_SOURCE_LIMITS: SourceLimits = SourceLimits::new(MAX_FEATURE_RAW_BYTES, None);

/// Limits used by the language server's feature sources, combining the raw cap
/// with the exclusive line-index ceiling.
pub const SERVER_FEATURE_SOURCE_LIMITS: SourceLimits =
    SourceLimits::new(MAX_FEATURE_RAW_BYTES, Some(MAX_LINE_INDEX_SOURCE_LEN));

/// Limits used by Rust step-source indexing.
pub const RUST_SOURCE_LIMITS: SourceLimits = SourceLimits::new(MAX_RUST_RAW_BYTES, None);

/// Why a source or reader observation was rejected before parsing.
#[derive(Debug, thiserror::Error)]
pub enum AdmissionError {
    /// The source exceeded the raw limit or its normalized length reached the
    /// exclusive ceiling.
    #[error("source is too large: {len} bytes exceeds the {domain} limit {limit}")]
    TooLarge {
        /// Observed length in `domain`, or `limit + 1` (saturated) for raw stream excess.
        len: usize,
        /// Limit that was exceeded: inclusive for raw, exclusive for normalized.
        limit: usize,
        /// Domain of `limit`.
        domain: ByteDomain,
    },
    /// The complete admitted byte sequence was not valid UTF-8.
    #[error("source is not valid UTF-8 at byte {valid_up_to}")]
    InvalidUtf8 {
        /// Offset of the first invalid byte sequence.
        valid_up_to: usize,
    },
    /// The reader returned an I/O error other than `Interrupted`.
    #[error("failed to read source: {0}")]
    Io(#[from] std::io::Error),
}

impl AdmissionError {
    /// Convert a rejection into the typed `TooLarge` payload.
    fn too_large(excess: AdmissionExcess) -> Self {
        Self::TooLarge {
            len: excess.len,
            limit: excess.limit,
            domain: excess.domain,
        }
    }

    /// Convert a final normalized-ceiling rejection after UTF-8 validation.
    fn too_large_after_decode(
        raw_len: usize,
        ends_with_lf: bool,
        limits: SourceLimits,
    ) -> Option<Self> {
        let ceiling = limits.max_normalized_len()?;
        if raw_len > limits.raw_limit() {
            return None;
        }
        admit_normalized_len(raw_len, ends_with_lf, Some(ceiling)).map(Self::too_large)
    }
}

/// Apply the byte-admission rule to already-decoded in-memory feature text.
///
/// The raw limit is checked before any copy or append reservation. The
/// normalized length counts an appended terminal line feed when the text is
/// empty or its last byte is not `\n`; CRLF and all other bytes are preserved.
///
/// # Errors
/// Returns [`AdmissionError::TooLarge`] when the raw limit or normalized
/// ceiling is exceeded.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::{SERVER_FEATURE_SOURCE_LIMITS, check_feature_memory};
///
/// check_feature_memory("Feature: demo", SERVER_FEATURE_SOURCE_LIMITS)
///     .expect("a small feature is admitted");
/// ```
pub fn check_feature_memory(source: &str, limits: SourceLimits) -> Result<(), AdmissionError> {
    admit_feature_len(
        source.len(),
        source.ends_with('\n'),
        limits.raw_limit(),
        limits.max_normalized_len(),
    )
    .map_or(Ok(()), |excess| Err(AdmissionError::too_large(excess)))
}

/// Apply the raw byte-admission rule to in-memory Rust source text.
///
/// Rust indexing has no newline normalization or line-index ceiling, so only
/// the inclusive raw limit applies.
///
/// # Errors
/// Returns [`AdmissionError::TooLarge`] when the raw limit is exceeded.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::{RUST_SOURCE_LIMITS, check_rust_memory};
///
/// check_rust_memory("fn step() {}", RUST_SOURCE_LIMITS).expect("small Rust source");
/// ```
pub fn check_rust_memory(source: &str, limits: SourceLimits) -> Result<(), AdmissionError> {
    admit_feature_len(source.len(), true, limits.raw_limit(), None)
        .map_or(Ok(()), |excess| Err(AdmissionError::too_large(excess)))
}

/// Read one source from `reader` under `limits`, with the feature normalization
/// rule.
///
/// See [`read_source_with`] for the byte and completion contract.
///
/// # Errors
/// Returns [`AdmissionError::TooLarge`], [`AdmissionError::InvalidUtf8`], or
/// [`AdmissionError::Io`] preserving the underlying [`std::io::ErrorKind`].
///
/// # Examples
/// ```
/// use std::io::Cursor;
///
/// use rstest_bdd_patterns::source::{AdmissionError, SourceLimits, read_feature_source};
///
/// let limits = SourceLimits::new(3, None);
/// let mut fits = Cursor::new(b"abc".to_vec());
/// let admitted = read_feature_source(&mut fits, limits).expect("exact fit");
/// assert_eq!(admitted, "abc", "an exact raw fit is admitted verbatim");
/// let mut over = Cursor::new(b"abcd".to_vec());
/// let rejected = read_feature_source(&mut over, limits);
/// assert!(
///     matches!(
///         rejected,
///         Err(AdmissionError::TooLarge {
///             len: 4,
///             limit: 3,
///             ..
///         })
///     ),
///     "one byte over the raw limit must be rejected"
/// );
/// ```
pub fn read_feature_source<R: std::io::Read>(
    reader: &mut R,
    limits: SourceLimits,
) -> Result<String, AdmissionError> {
    read_source_with(reader, limits, LineFeedPolicy::Feature)
}

/// Read one complete source from `reader` under `limits`.
///
/// Positive reads extend while the checked raw count fits `limits.raw_limit()`;
/// at exact fit one byte probes EOF and a positive probe rejects without
/// appending. Completion requires an observed zero-byte read while the source
/// is stable; appended data is outside the revision, and a later reader failure
/// is preserved. `Interrupted` is retried and never completes. Metadata is
/// never proof of length. [`LineFeedPolicy::Feature`] checks the exclusive
/// normalized ceiling after UTF-8 decoding; raw excess precedes malformed UTF-8.
///
/// # Errors
/// Returns [`AdmissionError::TooLarge`], [`AdmissionError::InvalidUtf8`], or
/// [`AdmissionError::Io`] preserving the underlying [`std::io::ErrorKind`].
///
/// # Examples
/// ```
/// use std::io::Cursor;
///
/// use rstest_bdd_patterns::source::{LineFeedPolicy, SourceLimits, read_source_with};
///
/// let limits = SourceLimits::new(9, None);
/// let mut reader = Cursor::new(b"fn a() {}".to_vec());
/// let source = read_source_with(&mut reader, limits, LineFeedPolicy::RawOnly)
///     .expect("rust source below raw limit");
/// assert_eq!(source, "fn a() {}", "raw-only source admitted verbatim");
/// ```
pub fn read_source_with<R: std::io::Read>(
    reader: &mut R,
    limits: SourceLimits,
    policy: LineFeedPolicy,
) -> Result<String, AdmissionError> {
    let raw_limit = limits.raw_limit();
    let mut bytes = Vec::new();
    let mut scratch = [0u8; SCRATCH_BYTES];
    let mut raw_len = 0;
    let mut ends_with_lf = false;

    loop {
        let chunk = raw_limit.saturating_sub(raw_len).min(scratch.len()).max(1);
        let Some(buffer) = scratch.get_mut(..chunk) else {
            return Err(AdmissionError::Io(std::io::Error::other(
                "scratch cannot hold a chunk",
            )));
        };
        let event = next_event(reader, buffer)?;
        match read_transition(raw_len, event, raw_limit) {
            ReaderState::Reading { raw_len: next } => {
                observe_reading(buffer, event, &mut bytes, &mut ends_with_lf)?;
                raw_len = next;
            }
            ReaderState::Complete { .. } => return finish(bytes, limits, policy, ends_with_lf),
            ReaderState::Rejected { len, limit, domain } => {
                return Err(AdmissionError::TooLarge { len, limit, domain });
            }
            ReaderState::IoFailed => {
                return Err(AdmissionError::Io(std::io::Error::other(
                    "reader failure was not propagated",
                )));
            }
        }
    }
}

/// Append one positive read to the admitted prefix and return its length.
fn observe_reading(
    buffer: &[u8],
    event: ReadEvent,
    bytes: &mut Vec<u8>,
    ends_with_lf: &mut bool,
) -> Result<usize, AdmissionError> {
    let ReadEvent::Positive { count } = event else {
        return Ok(0);
    };
    let Some(observed) = buffer.get(..count) else {
        return Err(AdmissionError::Io(std::io::Error::other(
            "reader reported more bytes than the buffer holds",
        )));
    };
    bytes.extend_from_slice(observed);
    if let Some(last) = observed.last() {
        *ends_with_lf = *last == b'\n';
    }
    Ok(count)
}

/// Read one event from `reader`, preserving non-interrupted I/O errors.
fn next_event<R: std::io::Read>(
    reader: &mut R,
    buffer: &mut [u8],
) -> Result<ReadEvent, AdmissionError> {
    match reader.read(buffer) {
        Ok(0) => Ok(ReadEvent::Zero),
        Ok(count) => Ok(ReadEvent::Positive { count }),
        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => Ok(ReadEvent::Interrupted),
        Err(error) => Err(AdmissionError::Io(error)),
    }
}

/// Convert admitted complete bytes to UTF-8 and check the feature ceiling.
fn finish(
    bytes: Vec<u8>,
    limits: SourceLimits,
    policy: LineFeedPolicy,
    ends_with_lf: bool,
) -> Result<String, AdmissionError> {
    let raw_len = bytes.len();
    let source = String::from_utf8(bytes).map_err(|error| AdmissionError::InvalidUtf8 {
        valid_up_to: error.utf8_error().valid_up_to(),
    })?;
    if matches!(policy, LineFeedPolicy::Feature)
        && let Some(error) = AdmissionError::too_large_after_decode(raw_len, ends_with_lf, limits)
    {
        return Err(error);
    }
    Ok(source)
}

/// Append the synthetic terminal LF to feature text when it is absent.
///
/// Returns the authored (raw) byte length before the synthetic append. The
/// retained text then always ends with `\n`, while positions at or beyond the
/// returned authored length lie in the synthetic region.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::source::ensure_feature_terminal_lf;
///
/// let mut missing = String::from("Feature: demo");
/// assert_eq!(ensure_feature_terminal_lf(&mut missing), 13, "missing LF");
/// assert_eq!(missing, "Feature: demo\n", "terminal LF appended in place");
///
/// let mut present = String::from("Feature: demo\n");
/// assert_eq!(ensure_feature_terminal_lf(&mut present), 14, "existing LF");
/// ```
pub fn ensure_feature_terminal_lf(source: &mut String) -> usize {
    let authored_len = source.len();
    if !source.ends_with('\n') {
        source.reserve_exact(1);
        source.push('\n');
    }
    authored_len
}

#[cfg(test)]
mod tests;
