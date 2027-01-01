//! Case-attribute generation for Examples rows.
//!
//! Every retained row emits rstest's named form `#[case::<label>(...)]`, using
//! the label allocated during examples extraction. The first cell is the row's
//! position among retained rows, so the generated body can select the matching
//! substituted step array at runtime. Any remaining cells are the row's values
//! for the columns the test signature binds, in signature order.
//!
//! Cells are resolved by header name within the row's own block, because a
//! block may reorder columns or add a column the steps never use. An empty
//! binding list (as `scenarios!` synthesizes) produces index-only cases.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};

use super::cell_to_lit;
use crate::{
    parsing::examples::BlockRow,
    utils::pattern::{has_case_attribute, normalize_param_name},
};

/// Header keys the generated test's case parameters bind, in signature order.
///
/// A parameter without a `#[case]` marker is a fixture, so it contributes no
/// cell. `scenarios!` synthesizes no example parameters at all, so its
/// generated tests have an index-only case.
pub(crate) fn case_binding_columns(sig: &syn::Signature) -> Result<Vec<String>, TokenStream2> {
    let mut columns = Vec::new();
    for arg in &sig.inputs {
        let syn::FnArg::Typed(pat_ty) = arg else {
            continue;
        };
        if !has_case_attribute(pat_ty) {
            continue;
        }
        let syn::Pat::Ident(ident) = &*pat_ty.pat else {
            let err = syn::Error::new_spanned(
                pat_ty,
                "Examples case parameters must bind to an identifier so the column can be \
                 matched by name",
            );
            return Err(err.into_compile_error());
        };
        columns.push(normalize_param_name(&ident.ident.to_string()).to_owned());
    }
    Ok(columns)
}

/// Generate named case attributes for the retained rows.
///
/// Each attribute carries the row's dense index first, then one literal per
/// bound column, so the generated body can select the matching substituted
/// step array at runtime.
///
/// # Examples
///
/// For a header block `count | item` with rows `["5", "apples"]` and
/// `["10", "oranges"]`, bound to parameters `count` and `item`:
/// ```text
/// #[case::v_5(0usize, "5", "apples")]
/// #[case::v_10(1usize, "10", "oranges")]
/// ```
pub(crate) fn generate_indexed_case_attrs(
    examples: &crate::parsing::examples::ExampleTable,
    columns: &[String],
) -> Result<Vec<TokenStream2>, TokenStream2> {
    examples
        .cases_with_headers()
        .filter_map(|(block, row)| row.as_case().map(|(label, _)| (block, row, label)))
        .enumerate()
        .map(|(idx, (block, row, label))| {
            let case_ident = format_ident!("{}", label);
            let cells = columns
                .iter()
                .map(|column| bound_cell(block.headers.as_slice(), row, column))
                .collect::<Result<Vec<_>, _>>()?;
            let idx_lit = syn::LitInt::new(&format!("{idx}usize"), Span::call_site());
            Ok(quote! { #[case::#case_ident( #idx_lit #(, #cells)* )] })
        })
        .collect()
}

/// Build one case cell from the row's value for `column`.
fn bound_cell(
    headers: &[String],
    row: &BlockRow,
    column: &str,
) -> Result<syn::LitStr, TokenStream2> {
    let position = headers
        .iter()
        .position(|header| header == column)
        .ok_or_else(|| {
            let msg = format!("parameter `{column}` has no matching Examples column for this row");
            syn::Error::new(Span::call_site(), msg).into_compile_error()
        })?;
    let value = row.cells().get(position).ok_or_else(|| {
        let msg = format!(
            "Examples row {} has no value for column `{column}`",
            row.ordinal() + 1,
        );
        syn::Error::new(Span::call_site(), msg).into_compile_error()
    })?;
    Ok(cell_to_lit(value))
}

#[cfg(test)]
mod tests {
    //! Unit tests for named case-attribute generation.

    use super::*;
    use crate::parsing::examples::{BlockRow, ExampleBlock, ExampleTable, single_block_table};

    /// Build a one-column table from cells and their pre-allocated labels.
    fn table(rows: &[(&str, Option<&str>)]) -> ExampleTable {
        let rows: Vec<(Vec<String>, Option<&str>)> = rows
            .iter()
            .map(|(cell, name)| (vec![(*cell).to_owned()], *name))
            .collect();
        single_block_table(&["value"], &rows)
    }

    /// Render attributes to strings for exact token-shape assertions.
    fn rendered(attrs: &[TokenStream2]) -> Vec<String> {
        attrs.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn indexed_cases_are_named_and_skip_empty_rows_densely() {
        let examples = table(&[("a", Some("a")), ("", None), ("b", Some("b"))]);

        assert_eq!(
            rendered(
                &generate_indexed_case_attrs(&examples, &["value".to_owned()])
                    .expect("case attributes should generate")
            ),
            [
                "# [case :: a (0usize , \"a\")]",
                "# [case :: b (1usize , \"b\")]",
            ],
            "the case after an all-empty row must address the second step array",
        );
    }

    #[test]
    fn index_only_cases_bind_no_headers() {
        let examples = table(&[("a", Some("a")), ("b", Some("b"))]);

        assert_eq!(
            rendered(
                &generate_indexed_case_attrs(&examples, &[])
                    .expect("index-only case attributes should generate")
            ),
            ["# [case :: a (0usize)]", "# [case :: b (1usize)]"],
            "with no bound columns, each case carries only its index",
        );
    }

    #[test]
    fn cells_follow_signature_order_not_block_order() {
        let block = |headers: &[&str], cells: &[&str], label: &str, ordinal: usize| ExampleBlock {
            headers: headers.iter().map(|header| (*header).to_owned()).collect(),
            rows: vec![BlockRow::new(
                cells.iter().map(|cell| (*cell).to_owned()).collect(),
                Some(label.to_owned()),
                String::new(),
                0,
            )],
            tags: Vec::new(),
            ordinal,
            line: 0,
            name: None,
        };
        let examples = ExampleTable {
            blocks: vec![
                block(&["item", "count"], &["apples", "2"], "a", 0),
                block(&["count", "item", "note"], &["3", "pears", "bulk"], "b", 1),
            ],
        };

        assert_eq!(
            rendered(
                &generate_indexed_case_attrs(&examples, &["count".to_owned(), "item".to_owned()])
                    .expect("case attributes should generate")
            ),
            [
                "# [case :: a (0usize , \"2\" , \"apples\")]",
                "# [case :: b (1usize , \"3\" , \"pears\")]",
            ],
            "cells must resolve by header name within each block, in signature order",
        );
    }
}
