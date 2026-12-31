//! Pure retention and completion decisions for one captured process stream.
//!
//! The collector reads bytes from a pipe and must answer two separate
//! questions: how much of each read to retain, and whether the retained bytes
//! are the whole stream. Both are arithmetic and flag transitions over reads,
//! limits, and terminal reasons. No I/O, thread, or lock appears here, so the
//! same decision is called by the collector and verified directly by
//! `verus/pipe_capture/main.rs`.
//!
//! Completion is deliberately not inferred from the retained length. A stream
//! that wrote exactly its limit is complete, one that wrote a byte more is not,
//! and one whose pipe stayed open until the collection deadline is not complete
//! regardless of its length. The collector records those facts through
//! [`Retention::finish_eof`], [`Retention::finish_read_error`], and
//! [`Retention::finish_deadline`]; the `cfg(verus_keep_ghost)` specifications
//! state the resulting contract.

/// Why collection of one stream stopped.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    /// The reader observed end-of-file.
    Eof,
    /// The reader observed an I/O error other than [`std::io::ErrorKind::Interrupted`].
    ReadError,
    /// The collection deadline arrived before end-of-file.
    Deadline,
}

/// The retained length, sticky discard flag, and terminal reason of one stream.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug)]
pub struct Retention {
    /// The per-stream retention cap. `usize::MAX` keeps every byte.
    pub limit: usize,
    /// Number of bytes retained so far; never exceeds `limit`.
    pub retained_len: usize,
    /// Whether a read ever produced more bytes than there was room to retain.
    pub discarded_excess: bool,
    /// The terminal reason once collection has stopped, if any.
    pub terminal: Option<Terminal>,
}

impl Retention {
    /// Start a stream with an empty prefix and no terminal reason.
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            retained_len: 0,
            discarded_excess: false,
            terminal: None,
        }
    }

    /// Admit one non-empty read of `read_len` bytes and return how many to retain.
    pub(crate) fn admit(&mut self, read_len: usize) -> usize {
        let step = retain(*self, self.limit, read_len);
        *self = step.state;
        step.accepted
    }

    /// Record that the reader observed end-of-file.
    pub(crate) fn finish_eof(&mut self, observed_before_cutoff: bool) {
        self.terminal = Some(if observed_before_cutoff {
            Terminal::Eof
        } else {
            Terminal::Deadline
        });
    }

    /// Record that the reader stopped because the collection deadline arrived.
    pub(crate) fn finish_deadline(&mut self) { self.terminal = Some(Terminal::Deadline); }

    /// Record that the reader stopped on an I/O error.
    pub(crate) fn finish_read_error(&mut self) { self.terminal = Some(Terminal::ReadError); }

    /// How many bytes have been retained so far.
    #[cfg(test)]
    pub(crate) fn retained_len(&self) -> usize { self.retained_len }

    /// Whether any bytes beyond the retention cap were discarded.
    pub(crate) fn discarded_excess(&self) -> bool { self.discarded_excess }

    /// The terminal reason once collection has stopped.
    pub(crate) fn terminal(&self) -> Option<Terminal> { self.terminal }

    /// Whether the retained bytes are the complete stream.
    #[cfg(test)]
    pub(crate) fn is_complete(&self) -> bool { is_complete(self.terminal, self.discarded_excess) }

    /// Return the retained length when the stream is complete, or `None`.
    #[cfg(test)]
    pub(crate) fn complete_bytes_len(&self) -> Option<usize> {
        self.is_complete().then_some(self.retained_len)
    }
}

/// One retention step's accepted byte count and resulting state.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug)]
pub struct RetentionStep {
    /// Number of bytes of this read to retain.
    pub accepted: usize,
    /// State after the step.
    pub state: Retention,
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, proof, verus, verus_spec};

#[cfg(verus_keep_ghost)]
verus! {

/// Verus-native twin of the shipped `Terminal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    Eof,
    ReadError,
    Deadline,
}

/// Verus-native twin of the shipped `Retention`.
#[derive(Clone, Copy, Debug)]
pub struct Retention {
    pub limit: usize,
    pub retained_len: usize,
    pub discarded_excess: bool,
    pub terminal: Option<Terminal>,
}

/// Verus-native twin of the shipped `RetentionStep`.
#[derive(Clone, Copy, Debug)]
pub struct RetentionStep {
    pub accepted: usize,
    pub state: Retention,
}

}

/// Retain as much of one read as fits under `limit`.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires state.retained_len as int <= limit as int,
    ensures crate::spec::retain_contract(state, limit, read_len, result),
))]
pub(crate) fn retain(state: Retention, limit: usize, read_len: usize) -> RetentionStep {
    let room = if state.retained_len >= limit {
        0
    } else {
        limit - state.retained_len
    };
    let accepted = if read_len > room { room } else { read_len };
    RetentionStep {
        accepted,
        state: Retention {
            limit,
            retained_len: state.retained_len + accepted,
            discarded_excess: state.discarded_excess || read_len > accepted,
            terminal: state.terminal,
        },
    }
}

/// Whether a stream with terminal reason `end` and discard flag
/// `discarded_excess` is complete.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        result == crate::spec::is_complete_model(end, discarded_excess),
))]
pub(crate) fn is_complete(end: Option<Terminal>, discarded_excess: bool) -> bool {
    matches!(end, Some(Terminal::Eof)) && !discarded_excess
}

#[cfg(test)]
#[path = "pipe_capture_tests.rs"]
mod tests;
