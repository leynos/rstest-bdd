//! Validation routines for example tables in features.
//!
//! `gherkin` 0.16.0 silently truncates an overlong row to the width of its
//! header, so parsed rows alone cannot prove a table was well formed. The raw
//! source is therefore checked twice:
//!
//! - [`raw::validate_example_table_spans`] inspects every parsed Examples table's source span
//!   before the parsed feature is cached.
//! - [`raw::validate_examples_in_feature_text`] scans the source after a parse failure to surface a
//!   concrete width mismatch over the parser's error.
//!
//! Both checks count unescaped delimiters using Gherkin's escape rules and
//! treat each table's header row as row one, so diagnostics report the table
//! line and the local row number.

mod headers;
mod raw;

#[cfg(test)]
mod tests;

pub(crate) use headers::validate_emitting_block_headers;
use proc_macro2::TokenStream;
pub(crate) use raw::{validate_example_table_spans, validate_examples_in_feature_text};

use crate::utils::errors::error_to_tokens;

/// Where one parsed Examples data row sits in its source feature.
///
/// `local_row` is the one-based, header-inclusive position within the block's
/// table, so the first data row is row 2. `block_ordinal` is zero-based and
/// `examples_line` is the line of the `Examples:` keyword, which together
/// locate the block when the parsed table's standalone header line is not
/// available.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowLocation {
    /// One-based row position within the table, including its header.
    pub(crate) local_row: usize,
    /// Zero-based ordinal of the Examples block within its scenario.
    pub(crate) block_ordinal: usize,
    /// One-based line of the `Examples:` keyword.
    pub(crate) examples_line: usize,
}

impl RowLocation {
    /// Create the location of one data row in its Examples block.
    pub(crate) const fn new(local_row: usize, block_ordinal: usize, examples_line: usize) -> Self {
        Self {
            local_row,
            block_ordinal,
            examples_line,
        }
    }
}

/// Validate one parsed Examples data row's width against its block header.
pub(crate) fn validate_row_width(
    row: &[String],
    expected_width: usize,
    location: RowLocation,
) -> Result<(), TokenStream> {
    if row.len() == expected_width {
        return Ok(());
    }
    let message = format!(
        concat!(
            "Malformed Examples table in Examples block {} (line {}): ",
            "row {} has {} columns, expected {}",
        ),
        location.block_ordinal + 1,
        location.examples_line,
        location.local_row,
        row.len(),
        expected_width,
    );
    Err(error_to_tokens(&syn::Error::new(
        proc_macro2::Span::call_site(),
        message,
    )))
}
