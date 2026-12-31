//! Escape-aware scanning of Gherkin Examples table rows.
//!
//! The macro crate validates Examples table widths and the language server
//! maps table cells to source spans. Both need the same answer to the
//! question "where does one cell end and the next begin", so this module is
//! the single owner of that rule.
//!
//! The scan is deliberately small and pure. A row is a line of source text;
//! separators are `|` bytes that are not escaped by an odd-length run of
//! backslashes before them. Framed rows start and end with such a separator,
//! optionally followed by ASCII whitespace and a `#` comment. Each framed row
//! with `k` adjacent separator pairs has `k` logical cells, including empty
//! cells.
//!
//! # Examples
//!
//! ```rust
//! use rstest_bdd_patterns::examples::scan_row;
//!
//! let row = scan_row("| a \\| b | c |");
//! assert_eq!(row.cell_count(), Some(2));
//! assert_eq!(row.separators(), &[0, 9, 13]);
//! ```

mod bounds;
mod scanner;

#[cfg(test)]
mod tests;

pub use bounds::{Bounds, is_padding, trim_padding};
pub use scanner::{RowScan, is_cell_padding, is_escape, logical_width, scan_row};
