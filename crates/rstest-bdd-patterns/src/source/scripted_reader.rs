//! Scripted reader and whole-buffer oracle helpers for source-admission tests.

use std::io::{self, Read};

use super::*;

/// A scripted reader that yields predetermined read outcomes.
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// Return these bytes, respecting the caller's buffer bound.
    Data(Vec<u8>),
    /// Return `Interrupted`.
    Interrupted,
    /// Return an I/O error with the given kind.
    Error(io::ErrorKind),
}

/// Reader over scripted steps, splitting every data step by the buffer length.
#[derive(Debug)]
pub(super) struct ScriptedReader {
    /// Pending scripted outcomes in call order.
    steps: std::collections::VecDeque<Step>,
    /// Bytes already returned from the current `Step::Data` entry.
    offset: usize,
}

impl ScriptedReader {
    /// Build a reader that replays `steps` in order.
    pub(super) fn new(steps: Vec<Step>) -> Self {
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
pub(super) fn oracle_feature(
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
pub(super) fn outcome_string(result: &Result<String, AdmissionError>) -> Result<String, String> {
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

/// Split `bytes` into `Step::Data` entries following the requested chunk sizes.
///
/// Once `chunk_sizes` is exhausted the remaining bytes form one final chunk.
pub(super) fn generate_chunks(bytes: &[u8], chunk_sizes: &[usize]) -> Vec<Step> {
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
