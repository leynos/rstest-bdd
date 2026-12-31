//! Resource-characterization tests for the bounded reader.

use std::io::{self, Cursor, Read};

use super::super::{
    MAX_FEATURE_RAW_BYTES,
    SCRATCH_BYTES,
    SERVER_FEATURE_SOURCE_LIMITS,
    read_feature_source,
};

/// Reader that records each call and the bytes it observed.
struct CountingReader {
    /// Underlying reader supplying the scripted source bytes.
    inner: Cursor<Vec<u8>>,
    /// Number of `read` calls made, including the zero-byte EOF probe.
    calls: usize,
    /// Bytes returned across all calls.
    observed: usize,
}

impl CountingReader {
    /// Wrap a byte buffer and start the counters at zero.
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            inner: Cursor::new(bytes),
            calls: 0,
            observed: 0,
        }
    }
}

impl Read for CountingReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.calls = self.calls.saturating_add(1);
        let count = self.inner.read(buffer)?;
        self.observed = self.observed.saturating_add(count);
        Ok(count)
    }
}

#[test]
fn small_and_large_sources_use_one_chunk_per_scratch_and_an_eof_probe() {
    let small = b"Feature: small\n".to_vec();
    let mut small_reader = CountingReader::new(small.clone());
    let admitted_small = read_feature_source(&mut small_reader, SERVER_FEATURE_SOURCE_LIMITS)
        .expect("small feature is admitted");
    assert_eq!(admitted_small.len(), small.len());
    assert_eq!(
        small_reader.calls, 2,
        "small source: one data read plus one zero-byte probe"
    );
    assert_eq!(
        small_reader.observed,
        small.len(),
        "small source bytes observed"
    );

    let mut large = vec![b'a'; MAX_FEATURE_RAW_BYTES - 1];
    large.push(b'\n');
    let mut large_reader = CountingReader::new(large);
    let admitted_large = read_feature_source(&mut large_reader, SERVER_FEATURE_SOURCE_LIMITS)
        .expect("source at the inclusive raw cap is admitted");
    assert_eq!(admitted_large.len(), MAX_FEATURE_RAW_BYTES);
    let expected_calls = MAX_FEATURE_RAW_BYTES
        .checked_div(SCRATCH_BYTES)
        .and_then(|chunks| chunks.checked_add(1))
        .expect("scratch chunk count is representable");
    assert_eq!(
        large_reader.calls, expected_calls,
        "large source uses fixed scratch reads plus the EOF probe"
    );
    assert_eq!(
        large_reader.observed, MAX_FEATURE_RAW_BYTES,
        "large source bytes observed"
    );
}

/// Measure retained buffer capacity: incremental growth may double, so the
/// single retained buffer never exceeds twice the admitted byte count.
#[test]
fn retained_buffer_capacity_stays_below_two_times_the_admitted_bytes() {
    let small = b"Feature: small\n".to_vec();
    let mut small_reader = CountingReader::new(small.clone());
    let admitted_small = read_feature_source(&mut small_reader, SERVER_FEATURE_SOURCE_LIMITS)
        .expect("small feature is admitted");
    assert!(
        admitted_small.capacity() <= admitted_small.len().saturating_mul(2),
        "the retained small buffer must not exceed doubling overhead"
    );

    let mut large = vec![b'a'; MAX_FEATURE_RAW_BYTES - 1];
    large.push(b'\n');
    let mut large_reader = CountingReader::new(large);
    let admitted_large = read_feature_source(&mut large_reader, SERVER_FEATURE_SOURCE_LIMITS)
        .expect("source at the inclusive raw cap is admitted");
    assert!(
        admitted_large.capacity() <= admitted_large.len().saturating_mul(2),
        "the retained near-cap buffer must not exceed doubling overhead"
    );
    assert_eq!(
        large_reader.observed,
        admitted_large.len(),
        "each observed byte is admitted exactly once"
    );
}
