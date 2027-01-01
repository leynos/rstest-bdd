//! Generator-coverage accounting for the step-pattern grammar oracle tests.
//!
//! The `Coverage` type counts each generated segment and outcome class so a
//! test can assert that the generator reached every documented variant.

use super::{Oracle, Segment};

/// Counts for each generated segment and outcome class.
#[derive(Default)]
pub struct Coverage {
    literal: usize,
    placeholder: usize,
    duplicate_name: usize,
    nested: usize,
    malformed: usize,
    escaped_brace: usize,
    doubled_brace: usize,
    stray_region: usize,
    unmatched: usize,
    trailing_escape: usize,
    unicode: usize,
    valid_tree: usize,
    error_tree: usize,
}

impl Coverage {
    /// Record one generated tree and its oracle classification.
    pub fn record(&mut self, tree: &[Segment], oracle: &Oracle) {
        for segment in tree {
            match segment {
                Segment::Literal(text) => {
                    if !text.is_empty() {
                        self.literal += 1;
                    }
                }
                Segment::Placeholder { .. } => self.placeholder += 1,
                Segment::NestedPlaceholder { .. } => self.nested += 1,
                Segment::MalformedPlaceholder(_) => self.malformed += 1,
                Segment::Escape(None) => self.trailing_escape += 1,
                Segment::Escape(Some(_)) => {}
                Segment::EscapedBrace(_) => self.escaped_brace += 1,
                Segment::DoubledBrace(_) => self.doubled_brace += 1,
                Segment::StrayRegion { .. } => self.stray_region += 1,
                Segment::UnmatchedBrace(_) => self.unmatched += 1,
            }
        }
        let names: Vec<&str> = oracle
            .placeholders
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        if names
            .iter()
            .enumerate()
            .any(|(index, name)| names.iter().take(index).any(|seen| seen == name))
        {
            self.duplicate_name += 1;
        }
        if !oracle.source.is_ascii() {
            self.unicode += 1;
        }
        if oracle.error.is_some() {
            self.error_tree += 1;
        } else {
            self.valid_tree += 1;
        }
    }

    /// Return the names of classes that were never generated.
    pub fn missing(&self) -> Vec<&'static str> {
        [
            (self.literal > 0, "literal"),
            (self.placeholder > 0, "placeholder"),
            (self.duplicate_name > 0, "duplicate name"),
            (self.nested > 0, "nested placeholder"),
            (self.malformed > 0, "malformed placeholder"),
            (self.escaped_brace > 0, "escaped brace"),
            (self.doubled_brace > 0, "doubled brace"),
            (self.stray_region > 0, "stray region"),
            (self.unmatched > 0, "unmatched brace"),
            (self.trailing_escape > 0, "trailing escape"),
            (self.unicode > 0, "unicode literal"),
            (self.valid_tree > 0, "valid tree"),
            (self.error_tree > 0, "error tree"),
        ]
        .into_iter()
        .filter_map(|(seen, name)| (!seen).then_some(name))
        .collect()
    }
}
