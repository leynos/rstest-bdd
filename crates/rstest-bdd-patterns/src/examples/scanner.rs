//! The shared escape-aware row scanner.
//!
//! [`scan_row`] walks a row once, tracking whether the next byte is escaped
//! by an odd-length run of backslashes. It records the byte positions of every
//! unescaped `|` separator. Those positions are the single input from which
//! both the macro's width check and the server's cell spans are derived.
//!
//! The scan never re-reads suffix text: each byte is visited once, so the cost
//! is linear in the row length. Offsets are plain byte positions local to the
//! row; callers add the row's global offset with checked arithmetic where they
//! need it.
//!
//! # Framing
//!
//! Gherkin rows are `| cell | cell |`: they open with a separator, close with
//! a separator, and may be followed by ASCII padding and a `#` comment. A row
//! that does not open with a separator, or whose final separator is followed
//! by anything but padding and a comment, is *unframed*. An unframed row has
//! no confident cell count, and callers treat that as "cannot substantiate"
//! rather than guessing.
//!
//! # Escape rules
//!
//! A backslash escapes the next byte. Runs are counted from the last
//! unescaped byte: `\|` is an escaped pipe inside a cell, while `\\|` is an
//! escaped backslash followed by a real separator. The scanner models this
//! with a single `escaped` flag that is set on a backslash and consumed by the
//! next byte, which gives odd runs an escape and even runs none.
//!
//! # Verification bridge
//!
//! [`scan_row`] is the production function that `verus/examples/main.rs`
//! verifies. The proof root imports this file with `#[path]`, so the function
//! proved there is the function both crates call. Specifications and ghost
//! state are gated on `cfg(verus_keep_ghost)`, which ordinary builds erase;
//! the crate's `unexpected_cfgs` configuration names that cfg.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{int, proof, verus, verus_spec, Seq, SpecAdd, SpecEq, SpecOrd, SpecSub};
#[cfg(verus_keep_ghost)]
use vstd::string::StringSliceAdditionalSpecFns;
#[cfg(verus_keep_ghost)]
use vstd::view::View;

use super::bounds::{trim_padding, Bounds};

/// The result of scanning one row for separators.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug)]
pub struct RowScan<'a> {
    /// The row text that was scanned.
    row: &'a str,
    /// Byte offsets of the unescaped separators, ascending.
    separators: Vec<usize>,
}

#[cfg(verus_keep_ghost)]
verus! {
/// The result of scanning one row for separators.
///
/// This is the Verus-native twin of the shipped struct above; the bridge
/// check `scripts/check_verus_kernel_bridge.py` compares the two
/// declarations; both carry only `Debug` so the proof twin does not depend
/// on Verus-derived `Clone`/`PartialEq` specs. The gate attribute names this
/// block so the bridge checker picks it rather than a doc-comment mention.
#[derive(Debug)]
pub struct RowScan<'a> {
    /// The row text that was scanned.
    row: &'a str,
    /// Byte offsets of the unescaped separators, ascending.
    separators: Vec<usize>,
}

/// Separator offsets recorded by a scan.
///
/// Declared inside the proof root's module so Verus may read the struct's
/// private fields; the shipped crate never compiles this function.
pub closed spec fn spec_separators(result: RowScan<'_>) -> Seq<usize> {
    result.separators@
}
}

/// Whether a row scan can report a confident logical width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// The row opens with padding and a separator, and closes with a
    /// separator followed by padding and an optional `#` comment.
    Framed,
    /// The row does not open with a separator after padding, or no separator
    /// closes it before an optional `#` comment.
    Unframed,
}

impl<'a> RowScan<'a> {
    /// The scanned row text.
    #[must_use]
    pub fn row(&self) -> &'a str { self.row }

    /// Byte offsets of the unescaped `|` separators, in ascending order.
    #[must_use]
    pub fn separators(&self) -> &[usize] { &self.separators }

    /// The index in [`Self::separators`] of the closing separator.
    ///
    /// A trailing `#` comment may contain unescaped pipes, so the closing
    /// separator is the last separator whose remaining tail, after padding,
    /// is empty or starts a comment. A row with no such separator after the
    /// opening one is unframed.
    fn closing_index(&self) -> Option<usize> {
        let first = *self.separators.first()?;
        let prefix = self.row.get(..first)?;
        if !prefix.bytes().all(is_cell_padding) {
            return None;
        }
        self.separators
            .iter()
            .rposition(|&index| {
                let rest = self.row.get(index.saturating_add(1)..).unwrap_or_default();
                let rest = rest.trim_start_matches([' ', '\t']);
                rest.is_empty() || rest.starts_with('#')
            })
            .filter(|&closing| closing >= 1)
    }

    /// Whether the row is framed.
    #[must_use]
    pub fn framing(&self) -> Framing {
        if self.closing_index().is_some() {
            Framing::Framed
        } else {
            Framing::Unframed
        }
    }

    /// The number of logical cells under Gherkin framing.
    ///
    /// A framed row with `k` cells has `k + 1` separators up to and including
    /// its closing separator: the opening separator, one separator after each
    /// cell. Empty cells still count, because `||` is two adjacent separators
    /// that open and close an empty cell. Returns `None` for an unframed row.
    #[must_use]
    pub fn cell_count(&self) -> Option<usize> { self.closing_index() }

    /// Byte spans of each logical cell's trimmed content, in order.
    ///
    /// Every cell spans the bytes strictly between two adjacent separators,
    /// trimmed of ASCII space and tab padding. An empty cell collapses onto
    /// the position of its closing separator, so its span is empty but still
    /// anchored where the cell would have been.
    ///
    /// Returns `None` for an unframed row.
    #[must_use]
    pub fn cell_spans(&self) -> Option<Vec<Bounds>> {
        let closing = self.closing_index()?;
        let bytes = self.row.as_bytes();
        let relevant = self.separators.get(..=closing)?;
        let mut spans = Vec::with_capacity(closing);
        for window in relevant.windows(2) {
            let [left, right] = *window else {
                continue;
            };
            spans.push(cell_bounds(bytes, left, right));
        }
        Some(spans)
    }
}

/// Scan one row for unescaped `|` separators.
///
/// A separator is a `|` byte preceded by an even-length run of backslashes
/// (including zero). An odd-length run escapes the `|` it precedes.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd_patterns::examples::scan_row;
///
/// let framed = scan_row("| a | b |");
/// assert_eq!(framed.separators(), &[0, 4, 8]);
/// assert_eq!(framed.cell_count(), Some(2));
/// assert_eq!(framed.cell_spans().unwrap().len(), 2);
///
/// let unframed = scan_row("a | b");
/// assert_eq!(unframed.cell_count(), None);
/// ```
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::scan_contract(row.spec_bytes(), spec_separators(result)),
))]
#[must_use]
pub fn scan_row(row: &str) -> RowScan<'_> {
    let bytes = row.as_bytes();
    let mut separators = Vec::new();
    let mut escaped = false;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            escaped == crate::spec::escaped_at(bytes@, index as int),
            crate::spec::separators_match(bytes@, index as int, separators@),
        decreases bytes.len() - index,
    ))]
    #[expect(
        clippy::needless_range_loop,
        reason = "the Verus loop invariant and step lemmas are stated over the index"
    )]
    for index in 0..bytes.len() {
        #[expect(clippy::indexing_slicing, reason = "loop index is below len")]
        let byte = bytes[index];
        if escaped {
            #[cfg(verus_keep_ghost)]
            proof! {
                crate::lemma_state::lemma_escaped_true_step(
                    bytes@,
                    index as int,
                    separators@,
                );
            }
            escaped = false;
        } else if byte == b'\\' {
            #[cfg(verus_keep_ghost)]
            proof! {
                crate::lemma_state::lemma_backslash_step(bytes@, index as int, separators@);
            }
            escaped = true;
        } else if byte == b'|' {
            #[cfg(verus_keep_ghost)]
            proof! {
                crate::lemma_state::lemma_pipe_step(bytes@, index as int, separators@);
            }
            separators.push(index);
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                crate::lemma_state::lemma_other_step(bytes@, index as int, separators@);
            }
        }
    }
    RowScan { row, separators }
}

/// Return the trimmed span of the cell between `left` and `right` at `bytes`.
fn cell_bounds(bytes: &[u8], left: usize, right: usize) -> Bounds {
    if right <= left.saturating_add(1) {
        return Bounds::new(right, right);
    }
    trim_padding(bytes, left.saturating_add(1), right)
}

/// Return whether `byte` can start an escape run.
#[must_use]
pub fn is_escape(byte: u8) -> bool { byte == b'\\' }

/// Return whether `byte` is cell padding.
#[must_use]
pub fn is_cell_padding(byte: u8) -> bool { super::bounds::is_padding(byte) }

/// Scan a row and return its logical width only.
///
/// This is the convenience form for callers that need just the width, such as
/// the macro's diagnostic fallback.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd_patterns::examples::logical_width;
///
/// assert_eq!(logical_width("| a | b |"), Some(2));
/// assert_eq!(logical_width("| a \\| b | c |"), Some(2));
/// assert_eq!(logical_width("| a | b"), None);
/// ```
#[must_use]
pub fn logical_width(row: &str) -> Option<usize> { scan_row(row).cell_count() }
