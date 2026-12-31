//! Tests for bounded source admission over synthetic readers and limits.

use std::io::{self, Cursor, Read};

use proptest::prelude::*;

use super::*;

/// A scripted reader that yields predetermined read outcomes.
#[derive(Clone, Debug)]
enum Step {
    /// Return these bytes, respecting the caller's buffer bound.
    Data(Vec<u8>),
    /// Return `Interrupted`.
    Interrupted,
    /// Return an I/O error with the given kind.
    Error(io::ErrorKind),
}

/// Reader over scripted steps, splitting every data step by the buffer length.
#[derive(Debug)]
struct ScriptedReader {
    steps: std::collections::VecDeque<Step>,
    offset: usize,
}

impl ScriptedReader {
    fn new(steps: Vec<Step>) -> Self {
        Self {
            steps: steps.into(),
            offset: 0,
        }
    }
}

impl Read for ScriptedReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let Some(step) = self.steps.front() else {
                return Ok(0);
            };
            match step {
                Step::Data(bytes) => {
                    if self.offset >= bytes.len() {
                        self.steps.pop_front();
                        self.offset = 0;
                        continue;
                    }
                    let available = bytes.get(self.offset..).unwrap_or_default();
                    let count = available.len().min(buffer.len());
                    let source = available.get(..count).unwrap_or_default();
                    buffer
                        .get_mut(..count)
                        .unwrap_or_default()
                        .copy_from_slice(source);
                    self.offset += count;
                    if self.offset >= bytes.len() {
                        self.steps.pop_front();
                        self.offset = 0;
                    }
                    return Ok(count);
                }
                Step::Interrupted => {
                    self.steps.pop_front();
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "retry"));
                }
                Step::Error(kind) => {
                    let kind = *kind;
                    self.steps.pop_front();
                    return Err(io::Error::new(kind, "scripted failure"));
                }
            }
        }
    }
}

/// Independent whole-buffer oracle for feature admission.
fn oracle_feature(
    bytes: &[u8],
    raw_limit: usize,
    ceiling: Option<usize>,
) -> Result<String, String> {
    if bytes.len() > raw_limit {
        return Err(format!("raw:{}:{}", raw_limit.saturating_add(1), raw_limit));
    }
    let decoded = String::from_utf8(bytes.to_vec())
        .map_err(|error| format!("utf8:{}", error.utf8_error().valid_up_to()))?;
    let ends_with_lf = bytes.last() == Some(&b'\n');
    let normalized = if ends_with_lf {
        bytes.len()
    } else {
        bytes
            .len()
            .checked_add(1)
            .ok_or_else(|| "normalized:overflow".to_owned())?
    };
    if let Some(ceiling) = ceiling
        && normalized >= ceiling
    {
        let observed = normalized.max(ceiling);
        return Err(format!("normalized:{observed}:{ceiling}"));
    }
    Ok(decoded)
}

/// Convert an admission outcome into the oracle's comparable shape.
fn outcome_string(result: &Result<String, AdmissionError>) -> Result<String, String> {
    match result {
        Ok(source) => Ok(source.clone()),
        Err(AdmissionError::TooLarge { len, limit, domain }) => {
            let name = match domain {
                ByteDomain::Raw => "raw",
                ByteDomain::Normalized => "normalized",
            };
            Err(format!("{name}:{len}:{limit}"))
        }
        Err(AdmissionError::InvalidUtf8 { valid_up_to }) => Err(format!("utf8:{valid_up_to}")),
        Err(AdmissionError::Io(error)) => Err(format!("io:{:?}", error.kind())),
    }
}

fn generate_chunks(bytes: &[u8], chunk_sizes: &[usize]) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut offset = 0;
    let mut chunk_index = 0;
    while offset < bytes.len() {
        let remaining = bytes.len().saturating_sub(offset);
        let requested = chunk_sizes
            .get(chunk_index)
            .copied()
            .unwrap_or(remaining)
            .max(1);
        let end = offset.saturating_add(requested).min(bytes.len());
        let chunk = bytes.get(offset..end).unwrap_or_default().to_vec();
        steps.push(Step::Data(chunk));
        offset = end;
        chunk_index = chunk_index.saturating_add(1);
    }
    steps
}

proptest! {
    #[test]
    fn feature_oracle_matches_chunked_reader(
        bytes in proptest::collection::vec(any::<u8>(), 0..64),
        chunk_sizes in proptest::collection::vec(1usize..8, 0..12),
        raw_limit in 0usize..64,
        ceiling in proptest::option::of(0usize..64),
        with_interrupts in any::<bool>(),
    ) {
        let mut steps = generate_chunks(&bytes, &chunk_sizes);
        if with_interrupts {
            let mut inserted = Vec::new();
            for step in steps {
                inserted.push(Step::Interrupted);
                inserted.push(step);
            }
            steps = inserted;
        }
        let mut reader = ScriptedReader::new(steps);
        let limits = SourceLimits::new(raw_limit, ceiling);
        let actual = read_feature_source(&mut reader, limits);
        let expected = oracle_feature(&bytes, raw_limit, ceiling);
        let actual_view = outcome_string(&actual);
        match (actual_view, expected) {
            (Ok(left), Ok(right)) => prop_assert_eq!(left, right, "accepted source mismatch"),
            (Err(left), Err(right)) => prop_assert_eq!(left, right, "rejection detail mismatch"),
            (actual, expected) => prop_assert!(
                false,
                "shape mismatch: actual={actual:?}, expected={expected:?}"
            ),
        }
    }
}

#[test]
fn exact_fit_requires_an_observed_zero_byte_read() {
    let mut exact = Cursor::new(b"abc".to_vec());
    assert_eq!(
        read_feature_source(&mut exact, SourceLimits::new(3, None))
            .expect("exact raw fit is admitted"),
        "abc"
    );
    let mut over = Cursor::new(b"abcd".to_vec());
    assert!(
        matches!(
            read_feature_source(&mut over, SourceLimits::new(3, None)),
            Err(AdmissionError::TooLarge {
                len: 4,
                limit: 3,
                domain: ByteDomain::Raw
            })
        ),
        "one byte past the raw limit must be rejected"
    );
}

#[test]
fn interrupted_probe_is_retried_before_rejection() {
    let steps = vec![
        Step::Data(b"abc".to_vec()),
        Step::Interrupted,
        Step::Data(b"d".to_vec()),
    ];
    let mut reader = ScriptedReader::new(steps);
    assert!(
        matches!(
            read_feature_source(&mut reader, SourceLimits::new(3, None)),
            Err(AdmissionError::TooLarge {
                len: 4,
                limit: 3,
                domain: ByteDomain::Raw
            })
        ),
        "a retried probe must still reject the positive byte"
    );
}

#[test]
fn io_failure_after_a_valid_prefix_is_preserved() {
    let steps = vec![
        Step::Data(b"abc".to_vec()),
        Step::Error(io::ErrorKind::UnexpectedEof),
    ];
    let mut reader = ScriptedReader::new(steps);
    match read_feature_source(&mut reader, SourceLimits::new(3, None)) {
        Err(AdmissionError::Io(error)) => {
            assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        }
        other => panic!("expected the reader error, got {other:?}"),
    }
}

#[test]
fn invalid_utf8_is_distinct_and_checked_after_raw_admission() {
    let mut malformed = Cursor::new(vec![b'a', 0xff]);
    assert!(matches!(
        read_feature_source(&mut malformed, SourceLimits::new(4, None)),
        Err(AdmissionError::InvalidUtf8 { valid_up_to: 1 })
    ));
    let mut raw_and_malformed = Cursor::new(vec![b'a', 0xff, b'b']);
    assert!(matches!(
        read_feature_source(&mut raw_and_malformed, SourceLimits::new(2, None)),
        Err(AdmissionError::TooLarge {
            len: 3,
            limit: 2,
            domain: ByteDomain::Raw
        })
    ));
    let mut malformed_at_ceiling = Cursor::new(vec![b'a', 0xff]);
    assert!(matches!(
        read_feature_source(&mut malformed_at_ceiling, SourceLimits::new(4, Some(2))),
        Err(AdmissionError::InvalidUtf8 { valid_up_to: 1 })
    ));
}

#[test]
fn normalized_ceiling_is_strict_and_applies_to_empty_text() {
    let mut empty = Cursor::new(Vec::new());
    assert!(
        matches!(
            read_feature_source(&mut empty, SourceLimits::new(4, Some(1))),
            Err(AdmissionError::TooLarge {
                len: 1,
                limit: 1,
                domain: ByteDomain::Normalized
            })
        ),
        "empty text normalizes to one byte and hits the exclusive ceiling"
    );
    let mut with_lf = Cursor::new(b"ab\n".to_vec());
    assert_eq!(
        read_feature_source(&mut with_lf, SourceLimits::new(4, Some(4)))
            .expect("raw length equals normalized length below ceiling"),
        "ab\n"
    );
    let mut without_lf = Cursor::new(b"ab".to_vec());
    assert!(
        matches!(
            read_feature_source(&mut without_lf, SourceLimits::new(4, Some(3))),
            Err(AdmissionError::TooLarge {
                len: 3,
                limit: 3,
                domain: ByteDomain::Normalized
            })
        ),
        "missing LF at the ceiling must be rejected"
    );
    let mut at_raw_limit = Cursor::new(b"abc".to_vec());
    assert!(
        matches!(
            read_feature_source(&mut at_raw_limit, SourceLimits::new(3, Some(4))),
            Err(AdmissionError::TooLarge {
                len: 4,
                limit: 4,
                domain: ByteDomain::Normalized
            })
        ),
        "a source at the inclusive raw limit still reaches the normalized ceiling"
    );
}

#[test]
fn crlf_and_multibyte_scalars_split_across_chunks_are_preserved() {
    let bytes = "Feature: demo\r\nGiven 🧪 café\n".as_bytes().to_vec();
    let mut chunks = Vec::new();
    for chunk in bytes.chunks(2) {
        chunks.push(Step::Interrupted);
        chunks.push(Step::Data(chunk.to_vec()));
    }
    let mut reader = ScriptedReader::new(chunks);
    let source = read_feature_source(&mut reader, SourceLimits::new(64, None))
        .expect("UTF-8 split across chunk boundaries is still valid");
    assert_eq!(source, "Feature: demo\r\nGiven 🧪 café\n");
}

#[test]
fn memory_checks_apply_the_same_limits_before_copy() {
    assert!(
        check_feature_memory("abc\n", SourceLimits::new(4, Some(5))).is_ok(),
        "normalized length below the exclusive ceiling is admitted"
    );
    assert!(
        matches!(
            check_feature_memory("abc\n", SourceLimits::new(4, Some(4))),
            Err(AdmissionError::TooLarge {
                domain: ByteDomain::Normalized,
                ..
            })
        ),
        "normalized length at the exclusive ceiling is rejected"
    );
    assert!(
        matches!(
            check_feature_memory("abc", SourceLimits::new(3, Some(4))),
            Err(AdmissionError::TooLarge {
                domain: ByteDomain::Normalized,
                ..
            })
        ),
        "missing LF at the ceiling must be rejected in the normalized domain"
    );
    assert!(
        matches!(
            check_rust_memory("abcd", SourceLimits::new(3, None)),
            Err(AdmissionError::TooLarge {
                domain: ByteDomain::Raw,
                ..
            })
        ),
        "Rust text past the raw limit must be rejected"
    );
}

#[test]
fn terminal_lf_helper_reports_the_authored_length() {
    let mut missing = String::from("Feature: demo");
    assert_eq!(ensure_feature_terminal_lf(&mut missing), 13);
    assert!(missing.ends_with('\n'));
    let mut present = String::from("Feature: demo\n");
    assert_eq!(ensure_feature_terminal_lf(&mut present), 14);
    assert_eq!(present, "Feature: demo\n");
}

#[test]
fn simulated_maximal_counters_do_not_allocate_or_wrap() {
    let mut reader = ScriptedReader::new(vec![Step::Data(vec![b'a'])]);
    let result = read_source_with(
        &mut reader,
        SourceLimits::new(usize::MAX, Some(usize::MAX)),
        LineFeedPolicy::RawOnly,
    );
    assert!(
        result.is_ok(),
        "a raw-only reader never uses normalized ceiling"
    );
    assert!(
        matches!(
            read_transition(usize::MAX, ReadEvent::Positive { count: 1 }, usize::MAX),
            ReaderState::Rejected {
                len: usize::MAX,
                limit: usize::MAX,
                domain: ByteDomain::Raw
            }
        ),
        "simulated maximal counters overflow without wrapping"
    );
}

#[path = "measure_tests.rs"]
mod measure_tests;
