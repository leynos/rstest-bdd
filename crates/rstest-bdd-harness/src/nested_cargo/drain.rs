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
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    thread,
    time::Instant,
};

/// Bytes read from the pipe per iteration.
const CHUNK: usize = 8 * 1024;

/// One child pipe drained on a background thread.
pub(super) struct Drain {
    /// Chunks as they arrive; the sender drops when the pipe reaches EOF.
    chunks: Receiver<Vec<u8>>,
    /// Set when this handle is dropped; the reader stops at its next read.
    stop: Arc<AtomicBool>,
}

impl Drain {
    /// Start draining `pipe`, retaining at most `limit` bytes.
    ///
    /// Once the limit is reached the reader keeps consuming the pipe but
    /// discards further bytes. Consuming to EOF matters: a child that writes
    /// after the cap would otherwise block on a full pipe and never reach its
    /// own exit. The retained output is what a caller can report; the bound
    /// applies while the child runs, not only after collection returns.
    ///
    /// After the cap no chunk is sent, so the channel can no longer reveal that
    /// the receiver was dropped. A shared flag, set by [`Drop`], stops the
    /// reader instead; without it an abandoned drain would keep consuming a
    /// descendant's output for as long as the descendant wrote, even though
    /// nobody could read it.
    pub(super) fn spawn_with_limit(pipe: impl Read + Send + 'static, limit: usize) -> Self {
        let (sender, chunks) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let reader_stop = Arc::clone(&stop);
        let _ = thread::spawn(move || {
            let mut pipe = pipe;
            let mut buffer = [0_u8; CHUNK];
            let mut remaining = limit;
            loop {
                if reader_stop.load(Ordering::Relaxed) {
                    break;
                }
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
        Self { chunks, stop }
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

impl Drop for Drain {
    /// Stop the reader at its next read once the receiver is abandoned.
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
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

    use proptest::prelude::*;

    use super::Drain;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// The retained bytes are always the written prefix, for any chunking
        /// and any limit, including one inside or on a chunk boundary.
        #[test]
        fn collect_until_retains_the_written_prefix(
            chunk_sizes in prop::collection::vec(1usize..64, 0..8),
            limit in 0usize..256,
        ) {
            let total: usize = chunk_sizes.iter().sum();
            let data: Vec<u8> = (0..total)
                .map(|index| u8::try_from(index & 0xff).unwrap_or(0))
                .collect();
            let (reader, mut writer) = std::io::pipe().expect("pipe");
            let mut drain = Drain::spawn_with_limit(reader, limit);
            let mut offset = 0;
            for size in chunk_sizes {
                let end = offset + size;
                let chunk = data
                    .get(offset..end)
                    .expect("each chunk lies within the generated data");
                writer.write_all(chunk).expect("write");
                offset = end;
            }
            drop(writer);
            let collected = drain.collect_until(Instant::now() + Duration::from_secs(10));
            let retained = limit.min(total);
            let expected = data
                .get(..retained)
                .expect("the retained prefix lies within the generated data");
            prop_assert_eq!(collected.as_slice(), expected);
        }
    }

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
        assert_eq!(
            collected, b"hello",
            "the reader must retain only the configured prefix",
        );
    }

    #[test]
    fn dropping_an_abandoned_drain_stops_reading_a_surviving_writer() {
        // The writer stays alive after the cap is reached, which is the state
        // left by a descendant that outlives the direct child. Once the drain
        // is abandoned, the reader must stop; writing past the pipe buffer
        // then fails because no read end remains.
        let (reader, mut writer) = std::io::pipe().expect("pipe");
        let mut drain = Drain::spawn_with_limit(reader, 4);
        writer.write_all(b"0123456789").expect("write");

        let collected = drain.collect_until(Instant::now() + Duration::from_secs(5));
        assert_eq!(
            collected, b"0123",
            "the reader must retain only the configured prefix",
        );
        drop(drain);

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut closed = false;
        while Instant::now() < deadline {
            if writer.write_all(&[0_u8; 4096]).is_err() {
                closed = true;
                break;
            }
        }
        assert!(
            closed,
            "an abandoned drain must close the read end so writes fail",
        );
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
