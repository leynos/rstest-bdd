//! Bounded draining of a nested command's output pipes.
//!
//! A pipe is drained on a background thread into a channel, so the waiting
//! side can take what has arrived without depending on EOF. That distinction
//! only matters after a timeout: killing a child leaves any grandchildren it
//! spawned holding the same pipe write ends, and joining a `read_to_end`
//! thread would then wait for those descendants rather than for the bound the
//! caller asked for. A nine-minute preparation bound that outlived its child
//! this way was observed to run until the test runner killed the whole test.

use std::{
    io::Read,
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::Instant,
};

/// Bytes read from the pipe per iteration.
const CHUNK: usize = 8 * 1024;

/// One child pipe drained on a background thread.
pub(super) struct Drain {
    /// Chunks as they arrive; the sender drops when the pipe reaches EOF.
    chunks: Receiver<Vec<u8>>,
}

impl Drain {
    /// Start draining `pipe`, retaining at most `limit` bytes.
    ///
    /// Once the limit is reached the reader keeps consuming the pipe but
    /// discards further bytes. Consuming to EOF matters: a child that writes
    /// after the cap would otherwise block on a full pipe and never reach its
    /// own exit. The retained output is what a caller can report; the bound
    /// applies while the child runs, not only after collection returns.
    pub(super) fn spawn_with_limit(pipe: impl Read + Send + 'static, limit: usize) -> Self {
        let (sender, chunks) = channel();
        let _ = thread::spawn(move || {
            let mut pipe = pipe;
            let mut buffer = [0_u8; CHUNK];
            let mut remaining = limit;
            loop {
                match pipe.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        let Some(chunk) = buffer.get(..read) else {
                            break;
                        };
                        let take = read.min(remaining);
                        if take > 0 {
                            let Some(retained) = chunk.get(..take) else {
                                break;
                            };
                            if sender.send(retained.to_vec()).is_err() {
                                break;
                            }
                            remaining -= take;
                        }
                    }
                }
            }
        });
        Self { chunks }
    }

    /// Collect what the pipe has produced, stopping at EOF or at `stop`.
    ///
    /// Returns everything read so far when `stop` arrives first, so a caller
    /// that has already abandoned the child still reports its output instead
    /// of blocking on a write end some descendant still holds.
    pub(super) fn collect_until(&mut self, stop: Instant) -> Vec<u8> {
        let mut collected = Vec::new();
        while let Some(remaining) = stop.checked_duration_since(Instant::now()) {
            match self.chunks.recv_timeout(remaining) {
                Ok(chunk) => collected.extend_from_slice(&chunk),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        collected
    }
}

#[cfg(test)]
mod tests {
    //! Draining behaviour that does not need a real child process.
    //!
    //! Exercises [`Drain::spawn_with_limit`] and [`Drain::collect_until`] from the parent
    //! [`drain`](super) module against an `std::io` pipe the case writes to
    //! itself, which is how the two halves of the contract are tested without a
    //! child: a reader that reaches EOF returns everything buffered, and one
    //! whose write end is still open returns at its stop time with whatever
    //! prefix arrived. The function that pairs these with a real child is
    //! [`run_bounded_with_timeout`](super::super::run_bounded_with_timeout),
    //! and it is covered by the suites that run bounded nested commands.

    use std::{
        io::Write,
        time::{Duration, Instant},
    };

    use super::Drain;

    #[test]
    fn collect_until_returns_buffered_output_at_eof() {
        let (reader, mut writer) = std::io::pipe().expect("pipe");
        let mut drain = Drain::spawn_with_limit(reader, usize::MAX);
        writer.write_all(b"hello").expect("write");
        drop(writer);
        let collected = drain.collect_until(Instant::now() + Duration::from_secs(10));
        assert_eq!(collected, b"hello");
    }

    #[test]
    fn collect_until_retains_at_most_the_configured_limit() {
        let (reader, mut writer) = std::io::pipe().expect("pipe");
        let mut drain = Drain::spawn_with_limit(reader, 5);
        writer.write_all(b"hello world").expect("write");
        drop(writer);
        let collected = drain.collect_until(Instant::now() + Duration::from_secs(10));
        assert_eq!(collected, b"hello");
    }

    #[test]
    fn collect_until_returns_at_the_stop_time_while_the_pipe_stays_open() {
        // The writer stays alive, which is exactly the state of a pipe whose
        // write end an orphaned grandchild still holds. The bound must still
        // be honoured.
        //
        // The two assertions are split into separate collections on purpose. A
        // single short window would make the test depend on the reader thread
        // being scheduled inside it: on a loaded machine the bytes may not
        // have arrived, and the failure would read as a draining bug rather
        // than as a scheduling race. So the first collection gets a generous
        // cap and asserts the content, and only then — with the writer still
        // open — does a second, bounded collection assert that nothing further
        // arrives and that the bound is prompt.
        let (reader, mut writer) = std::io::pipe().expect("pipe");
        let mut drain = Drain::spawn_with_limit(reader, usize::MAX);
        writer.write_all(b"partial").expect("write");

        let collected = drain.collect_until(Instant::now() + Duration::from_secs(30));
        assert_eq!(collected, b"partial");

        let started = Instant::now();
        let trailing = drain.collect_until(started + Duration::from_millis(50));
        assert!(
            trailing.is_empty(),
            "no further data should arrive while the writer is open: {trailing:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the stop time must bound the wait: {:?}",
            started.elapsed()
        );
        drop(writer);
    }
}
