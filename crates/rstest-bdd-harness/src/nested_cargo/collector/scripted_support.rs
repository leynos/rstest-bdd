//! Scripted reader and release-gate support for collector property tests.

use std::{
    collections::VecDeque,
    io::{self, Read},
    sync::{
        Arc,
        Condvar,
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// One scripted reader observation.
#[derive(Clone, Debug)]
pub(super) enum Script {
    Bytes(Vec<u8>),
    Interrupted,
    Eof,
    Error,
    Pending,
}

/// A one-shot release gate for readers parked at a pending script end.
pub(super) struct Release {
    released: Mutex<bool>,
    condvar: Condvar,
}

impl Release {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            released: Mutex::new(false),
            condvar: Condvar::new(),
        })
    }

    pub(super) fn signal(&self) {
        let mut released = self
            .released
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *released = true;
        self.condvar.notify_all();
    }
}

/// Releases parked readers even when an assertion unwinds.
pub(super) struct ReleaseGuard(pub(super) Arc<Release>);

impl Drop for ReleaseGuard {
    fn drop(&mut self) { self.0.signal(); }
}

/// A reader that replays a fixed script of observations.
pub(super) struct ScriptedReader {
    events: VecDeque<Script>,
    reached: Arc<AtomicBool>,
    release: Arc<Release>,
    current: Option<Vec<u8>>,
}

impl ScriptedReader {
    pub(super) fn new(
        events: Vec<Script>,
        reached: Arc<AtomicBool>,
        release: Arc<Release>,
    ) -> Self {
        Self {
            events: events.into(),
            reached,
            release,
            current: None,
        }
    }

    fn wait_for_release(&self) {
        let mut released = self
            .release
            .released
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while !*released {
            released = self
                .release
                .condvar
                .wait(released)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// Serve the buffered remainder of the previous chunk, if any.
    fn drain_chunk(&mut self, mut chunk: Vec<u8>, buffer: &mut [u8]) -> usize {
        let count = chunk.len().min(buffer.len());
        let Some(destination) = buffer.get_mut(..count) else {
            return 0;
        };
        destination.copy_from_slice(chunk.get(..count).expect("count is bounded"));
        chunk.drain(..count);
        if !chunk.is_empty() {
            self.current = Some(chunk);
        }
        count
    }

    /// Serve the next scripted event, looping past empty byte chunks.
    fn next_event(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let Some(event) = self.events.pop_front() else {
                self.reached.store(true, Ordering::SeqCst);
                return Ok(0);
            };
            match event {
                Script::Interrupted => {
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                Script::Bytes(bytes) => {
                    if let Some(count) = self.deliver_bytes(bytes, buffer) {
                        return Ok(count);
                    }
                }
                Script::Eof => {
                    self.reached.store(true, Ordering::SeqCst);
                    return Ok(0);
                }
                Script::Error => {
                    self.reached.store(true, Ordering::SeqCst);
                    return Err(io::Error::other("scripted read error"));
                }
                Script::Pending => {
                    self.reached.store(true, Ordering::SeqCst);
                    self.wait_for_release();
                    return Ok(0);
                }
            }
        }
    }

    /// Deliver one scripted byte chunk, returning `None` for an empty chunk.
    fn deliver_bytes(&mut self, bytes: Vec<u8>, buffer: &mut [u8]) -> Option<usize> {
        if bytes.is_empty() {
            return None;
        }
        let count = bytes.len().min(buffer.len());
        let Some(destination) = buffer.get_mut(..count) else {
            return Some(0);
        };
        destination.copy_from_slice(bytes.get(..count).expect("count is bounded"));
        if let Some(remainder) = bytes.get(count..).filter(|rest| !rest.is_empty()) {
            self.current = Some(remainder.to_vec());
        }
        Some(count)
    }
}

impl Read for ScriptedReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if let Some(chunk) = self.current.take() {
            return Ok(self.drain_chunk(chunk, buffer));
        }
        self.next_event(buffer)
    }
}
