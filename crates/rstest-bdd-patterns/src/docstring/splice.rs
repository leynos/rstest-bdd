//! Splicing of annotation deletion ranges out of a source snapshot.
//!
//! The arithmetic ([`super::kernel::ranges_disjoint`] and
//! [`super::kernel::spliced_len`]) is verified in
//! `verus/docstring_location/main.rs`; this adapter sorts the ranges, rejects
//! an invalid or overlapping list, and copies every byte outside the removals
//! into one buffer. It never removes a byte outside a supplied range.

use std::ops::Range;

use super::kernel::{ranges_disjoint, spliced_len};

/// Remove the supplied half-open byte ranges from `source`, keeping every
/// other byte verbatim.
///
/// The ranges are sorted by `(start, end)`. Returns `None` when a range is out
/// of bounds, inverted or does not fall on a UTF-8 character boundary, when two
/// ranges overlap, or when the removals exceed the source length. An empty
/// list is rejected rather than returning a copy, because callers use `None`
/// to mean "nothing to rewrite".
#[must_use]
pub fn splice_removals(source: &str, mut removals: Vec<Range<usize>>) -> Option<String> {
    if removals.is_empty() {
        return None;
    }
    removals.sort_by_key(|range| (range.start, range.end));
    let pairs: Vec<(usize, usize)> = removals
        .iter()
        .map(|range| (range.start, range.end))
        .collect();
    if pairs.iter().any(|&(start, end)| {
        end > source.len()
            || start > end
            || !source.is_char_boundary(start)
            || !source.is_char_boundary(end)
    }) {
        return None;
    }
    if !ranges_disjoint(&pairs) {
        return None;
    }
    let capacity = spliced_len(source.len(), &pairs)?;
    let mut output = String::with_capacity(capacity);
    let mut cursor = 0usize;
    for range in removals {
        // The bounds were checked above, so both slices are present; a `?`
        // keeps a failed slice from silently dropping bytes around a removal.
        output.push_str(source.get(cursor..range.start)?);
        cursor = range.end;
    }
    output.push_str(source.get(cursor..)?);
    Some(output)
}
