//! Structural header validation for emitting Examples blocks.
//!
//! The placeholder matcher deliberately resolves duplicate headers to the
//! first column so standalone pattern use stays total. Macro expansion rejects
//! duplicates before substitution, however: an emitting block with repeated
//! headers is ambiguous for bindings, generated case values, and tag/metadata
//! consumers alike. Non-emitting blocks keep the lenient treatment because
//! they produce no cases.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream};

use crate::{parsing::examples::ExampleTable, utils::errors::error_to_tokens};

/// Reject duplicate headers in every block that emits at least one case.
///
/// The diagnostic names the failing block and lists its columns so the user
/// can identify which duplicate to rename. A block whose rows are all empty or
/// absent, or a block removed by tag filtering, is not emitting and is ignored.
pub(crate) fn validate_emitting_block_headers(
    examples: &ExampleTable,
    span: Span,
) -> Result<(), TokenStream> {
    for block in examples.blocks.iter().filter(|block| block.has_cases()) {
        let mut seen = HashSet::new();
        if let Some(header) = block
            .headers
            .iter()
            .find(|header| !seen.insert(header.as_str()))
        {
            let message = format!(
                "Duplicate Examples header `{header}` in {}. Columns: [{}]",
                block.describe(),
                block.headers.join(", "),
            );
            return Err(error_to_tokens(&syn::Error::new(span, message)));
        }
    }
    Ok(())
}
