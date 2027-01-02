//! Bounded decoding of structured child output.
//!
//! Every structured parse in registry collection starts from a harness
//! [`StreamCapture`] and goes through one rule: [`require_complete`] returns
//! the bytes only when the stream reached clean end-of-file without discarded
//! excess. Metadata, Cargo build messages, and registry dumps reuse that rule;
//! they do not each decide for themselves whether a prefix may be parsed.
//!
//! Parse failures stay distinguishable from capture failures: each is its own
//! error type, and the caller adds the phase and the child it was reading from
//! (metadata, a package/target build, or a test binary), which this module
//! cannot know.

use std::fmt;

use eyre::{Result, WrapErr};
use rstest_bdd_harness::nested_cargo::{CollectionTerminal, StreamCapture};
use serde::Deserialize;

/// Why a captured stream could not be used as complete structured input.
///
/// Variants keep the causes apart so a failure names whether the bytes were
/// cut short by the size cap, interrupted mid-read, or never reached the end
/// within the collection deadline.
#[derive(Debug)]
pub(crate) enum CaptureError {
    /// The stream exceeded its per-stream limit and bytes were discarded.
    SizeExceeded {
        /// The inclusive per-stream limit, in bytes.
        limit: usize,
    },
    /// Reading the pipe failed after some bytes arrived.
    ReadFailed(String),
    /// The collection deadline expired before end-of-file.
    DeadlineExpired,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SizeExceeded { limit } => {
                write!(
                    f,
                    "stream exceeded the {limit}-byte limit and was truncated"
                )
            }
            Self::ReadFailed(error) => write!(f, "reading the stream failed: {error}"),
            Self::DeadlineExpired => {
                f.write_str("stream did not reach end-of-file before the collection deadline")
            }
        }
    }
}

impl std::error::Error for CaptureError {}

/// Classify why a stream is not complete, or `None` when it is complete.
///
/// This is the one rule the decoder applies; it mirrors the harness's
/// [`StreamCapture::is_complete`] predicate: a stream is complete only when it
/// reached end-of-file with no discarded excess. The retained length never
/// decides completeness: a stream that filled its limit exactly and then
/// reached EOF is complete, while a read error, excess, or expired deadline
/// is not.
#[must_use]
pub(crate) fn incomplete_reason(
    terminal: &CollectionTerminal,
    discarded_excess: bool,
    limit: usize,
) -> Option<CaptureError> {
    if discarded_excess {
        return Some(CaptureError::SizeExceeded { limit });
    }
    match terminal {
        CollectionTerminal::Eof => None,
        CollectionTerminal::ReadError(error) => Some(CaptureError::ReadFailed(error.to_string())),
        CollectionTerminal::CollectionDeadline => Some(CaptureError::DeadlineExpired),
    }
}

/// Return the stream's bytes when it is complete, or classify why not.
///
/// This is the single gate before any structured decode. It defers the
/// completeness decision to the harness accessor
/// [`StreamCapture::complete_bytes`], and only classifies the reason on
/// failure, so the shipped predicate and the diagnostic cannot disagree.
///
/// # Errors
///
/// Returns a [`CaptureError`] naming the first reason the stream is not
/// complete: discarded excess, a read failure, or an expired deadline.
pub(crate) fn require_complete(
    stream: &StreamCapture,
    limit: usize,
) -> Result<&[u8], CaptureError> {
    if let Some(bytes) = stream.complete_bytes() {
        return Ok(bytes);
    }
    Err(
        incomplete_reason(stream.terminal(), stream.discarded_excess(), limit)
            .unwrap_or(CaptureError::DeadlineExpired),
    )
}

/// Why a complete Cargo build-message stream could not be decoded.
#[derive(Debug)]
pub(crate) enum MessageError {
    /// A JSON record was present but could not be deserialized into a Cargo
    /// message.
    Malformed {
        /// One-based index of the offending line in the stream.
        line: usize,
        /// The deserializer's explanation.
        source: serde_json::Error,
    },
    /// A record was longer than the configured per-record limit.
    RecordTooLarge {
        /// One-based index of the offending line in the stream.
        line: usize,
        /// The record's length in bytes, excluding any line terminator.
        bytes: usize,
    },
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed { line, source } => {
                write!(f, "malformed Cargo message on line {line}: {source}")
            }
            Self::RecordTooLarge { line, bytes } => {
                write!(
                    f,
                    "Cargo message on line {line} is {bytes} bytes, too large to decode"
                )
            }
        }
    }
}

impl std::error::Error for MessageError {}

/// One classified line of a complete Cargo build-message stream.
enum MessageLine<'a> {
    /// A blank line, or Cargo's plain progress output.
    Ignored,
    /// A JSON message line within the record limit.
    Json(&'a [u8]),
    /// A JSON message line above the record limit, at this line number.
    TooLarge {
        /// One-based line number within the stream.
        line: usize,
        /// Length of the offending line in bytes.
        bytes: usize,
    },
}

/// Classify one newline-delimited stream line, trimming a trailing carriage return.
fn classify_message_line(
    raw_line: &[u8],
    line_number: usize,
    record_limit: usize,
) -> MessageLine<'_> {
    let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
    if line.iter().all(u8::is_ascii_whitespace) || line.first() != Some(&b'{') {
        return MessageLine::Ignored;
    }
    if line.len() > record_limit {
        return MessageLine::TooLarge {
            line: line_number,
            bytes: line.len(),
        };
    }
    MessageLine::Json(line)
}

/// Decode one JSON message line into the test executable it names, if any.
///
/// A `reason` that `cargo_metadata` does not know is a forward-compatible
/// message from a newer Cargo and is ignored, but only after the whole line
/// is proven to be syntactically valid JSON: Serde reports an unknown tag
/// before it finishes reading the object, so a truncated unknown-reason
/// record would otherwise pass as forward-compatible. Any syntax error or
/// other deserialization failure is malformed data.
fn decode_message_line(
    line: &[u8],
    line_number: usize,
) -> Result<Option<std::path::PathBuf>, MessageError> {
    match serde_json::from_slice::<cargo_metadata::Message>(line) {
        Ok(message) => Ok(super::extract_test_executable(&message)),
        Err(source) if is_unknown_reason(&source) => validate_ignored_record(line, line_number),
        Err(source) => Err(MessageError::Malformed {
            line: line_number,
            source,
        }),
    }
}

/// Accept an unknown-reason record only when the complete line is valid JSON.
fn validate_ignored_record(
    line: &[u8],
    line_number: usize,
) -> Result<Option<std::path::PathBuf>, MessageError> {
    serde_json::from_slice::<&serde_json::value::RawValue>(line)
        .map(|_| None)
        .map_err(|source| MessageError::Malformed {
            line: line_number,
            source,
        })
}

/// Decode a complete Cargo build-message stream into test-executable paths.
///
/// The stream is split on newlines and each line is classified:
///
/// - blank lines are skipped;
/// - lines that do not start with `{` are Cargo's plain progress output and are ignored;
/// - lines starting with `{` are Cargo JSON messages, each checked against `record_limit` before
///   decoding and deserialized directly into [`cargo_metadata::Message`]. Malformed JSON, or a
///   known record with invalid fields, is an error rather than being silently dropped.
///
/// A Cargo message with a `reason` that `cargo_metadata` does not know (a
/// forward-compatible message type) carries no test executable this tool can
/// use, so it is validated as JSON and ignored. Only executable paths are
/// retained; each decoded message is dropped before the next is read.
///
/// # Errors
///
/// Returns [`MessageError`] for the first JSON record that is oversized or
/// malformed. `bytes` must already be a complete stream.
pub(crate) fn decode_test_binaries(
    bytes: &[u8],
    record_limit: usize,
) -> Result<Vec<std::path::PathBuf>, MessageError> {
    let mut binaries = Vec::new();
    for (index, raw_line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        let line_number = index + 1;
        let line = match classify_message_line(raw_line, line_number, record_limit) {
            MessageLine::Ignored => continue,
            MessageLine::Json(line) => line,
            MessageLine::TooLarge { line, bytes } => {
                return Err(MessageError::RecordTooLarge { line, bytes });
            }
        };
        if let Some(executable) = decode_message_line(line, line_number)? {
            binaries.push(executable);
        }
    }
    Ok(binaries)
}

/// Whether a decode failure is only an unrecognized `reason` variant.
///
/// `cargo_metadata::Message` is a tagged enum on `reason`; a message from a
/// newer Cargo with a reason this crate does not model is still valid JSON and
/// cannot name a test binary, so it is ignored rather than treated as corrupt.
fn is_unknown_reason(source: &serde_json::Error) -> bool {
    source.to_string().starts_with("unknown variant")
}

/// Decode a preflighted registry dump into the owned registry types.
///
/// The entry and record limits are enforced by [`super::dump::preflight`]
/// before this typed decode runs; this function maps the complete document
/// into the registry types, keeping the existing legacy defaults and
/// unknown-field handling.
///
/// # Errors
///
/// Returns the Serde error when the complete document is not a valid dump.
pub(crate) fn decode_registry_dump(bytes: &[u8]) -> Result<super::RegistryDump> {
    super::parse_registry_dump(bytes).wrap_err("invalid registry dump JSON")
}

/// Borrowed view of the known collections, used to count a dump before owning
/// it. Unknown fields, including any added by newer producers, are ignored.
#[derive(Debug, Deserialize)]
pub(crate) struct RawRegistryArrays<'a> {
    #[serde(default, borrow)]
    /// Raw step entries, when present.
    pub(crate) steps: Vec<&'a serde_json::value::RawValue>,
    #[serde(default, borrow)]
    /// Raw scenario entries, when present.
    pub(crate) scenarios: Vec<&'a serde_json::value::RawValue>,
    #[serde(default, borrow)]
    /// Raw bypassed-step entries, when present.
    pub(crate) bypassed_steps: Vec<&'a serde_json::value::RawValue>,
}
