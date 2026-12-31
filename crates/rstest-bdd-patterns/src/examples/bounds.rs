//! Byte-range helpers for the Examples row scan.
//!
//! The span arithmetic lives here so the core scan stays a single pass over
//! the row and the offsets it produces have one checked implementation.

/// A half-open byte range inside a scanned row.
///
/// `start` is inclusive and `end` is exclusive. An empty range has
/// `start == end`; that is how an empty cell is represented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// Start byte offset.
    pub start: usize,
    /// Exclusive end byte offset.
    pub end: usize,
}

impl Bounds {
    /// Create a byte range from `start` to `end`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use rstest_bdd_patterns::examples::Bounds;
    ///
    /// let bounds = Bounds::new(2, 5);
    /// assert_eq!((bounds.start, bounds.end), (2, 5));
    /// assert_eq!(bounds.len(), 3);
    /// ```
    #[must_use]
    pub fn new(start: usize, end: usize) -> Self { Self { start, end } }

    /// Length of the range in bytes, saturating at zero for a reversed range.
    #[must_use]
    pub fn len(&self) -> usize { self.end.saturating_sub(self.start) }

    /// Return whether the range is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool { self.start >= self.end }
}

/// Whether a byte is ASCII table-cell padding.
#[must_use]
pub fn is_padding(byte: u8) -> bool { matches!(byte, b' ' | b'\t') }

/// Trim ASCII space and tab bytes from both ends of `bytes[start..end]`.
///
/// Offsets beyond `bytes.len()` are clamped. A range consisting only of
/// padding collapses to an empty range at its last byte, matching the
/// empty-cell convention.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd_patterns::examples::trim_padding;
///
/// let bounds = trim_padding(b"  value \t", 0, 10);
/// assert_eq!((bounds.start, bounds.end), (2, 7));
/// ```
#[must_use]
pub fn trim_padding(bytes: &[u8], start: usize, end: usize) -> Bounds {
    let mut left = start.min(bytes.len());
    let mut right = end.min(bytes.len());
    while left < right && bytes.get(left).is_some_and(|byte| is_padding(*byte)) {
        left += 1;
    }
    while right > left
        && bytes
            .get(right.saturating_sub(1))
            .is_some_and(|byte| is_padding(*byte))
    {
        right -= 1;
    }
    Bounds::new(left, right)
}

#[cfg(test)]
mod tests {
    //! Unit tests for the byte-range helpers.

    use super::{is_padding, trim_padding, Bounds};

    #[test]
    fn trims_space_and_tab_only_at_the_edges() {
        let bytes = b" \t a \t b \t ";
        let bounds = trim_padding(bytes, 0, bytes.len());
        assert_eq!(
            bytes.get(bounds.start..bounds.end),
            Some(&b"a \t b"[..]),
            "only edge padding is trimmed"
        );
    }

    #[test]
    fn clamps_offsets_and_collapses_padding_only_ranges() {
        let bounds = trim_padding(b"   ", 1, 99);
        assert!(bounds.is_empty(), "padding-only range must collapse");
        assert_eq!(bounds, Bounds::new(3, 3), "collapse point is the end");
        assert!(is_padding(b'\t'), "tab is cell padding");
        assert!(!is_padding(b'a'), "a letter is not padding");
    }

    #[test]
    fn checked_helpers_cover_empty_and_non_empty_ranges() {
        let reversed = Bounds::new(5, 3);
        assert!(reversed.is_empty(), "reversed range must report empty");
        assert_eq!(reversed.len(), 0, "reversed range has zero length");
        let empty = Bounds::new(4, 4);
        assert!(empty.is_empty(), "a zero-width range is empty");
        assert_eq!(empty.len(), 0, "a zero-width range has zero length");
        let span = Bounds::new(2, 7);
        assert!(
            !span.is_empty(),
            "a forward range with content is not empty"
        );
        assert_eq!(span.len(), 5, "a forward range reports its byte length");
    }
}
