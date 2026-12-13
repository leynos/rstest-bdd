//! Case-attribute generation for Examples rows.
//!
//! Every retained row emits rstest's named form `#[case::<label>(...)]`, using
//! the label allocated during examples extraction. Scenario outlines prepend
//! the row's position among retained rows so the generated test can select the
//! matching substituted step array at runtime. Both forms share the same
//! cell-literal construction and skip all-empty rows.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

use super::cell_to_lit;
use crate::parsing::examples::{ExampleTable, OutlineRow};

/// Generate named rstest case attributes for a regular Examples-backed
/// scenario.
pub(crate) fn generate_case_attrs(examples: &ExampleTable) -> Vec<TokenStream2> {
    generate_case_attrs_internal(examples, false)
}

/// Generate named case attributes with a prepended case index for outlines.
///
/// The index is the row's position after all-empty rows are excluded, which is
/// also its position in the substituted step array. Enumerating after the
/// exclusion keeps those two sequences aligned.
fn generate_case_attrs_internal(examples: &ExampleTable, prepend_index: bool) -> Vec<TokenStream2> {
    examples
        .rows
        .iter()
        .filter_map(OutlineRow::as_case)
        .enumerate()
        .map(|(idx, (case_name, cells))| {
            let case_ident = format_ident!("{}", case_name);
            let cells = cells.iter().map(String::as_str).map(cell_to_lit);
            if prepend_index {
                let idx_lit =
                    syn::LitInt::new(&format!("{idx}usize"), proc_macro2::Span::call_site());
                quote! { #[case::#case_ident( #idx_lit, #(#cells),* )] }
            } else {
                quote! { #[case::#case_ident( #(#cells),* )] }
            }
        })
        .collect()
}

/// Generate case attributes with a prepended case index for scenario outlines.
///
/// Each `#[case::<label>(...)]` attribute includes the retained-row index as
/// its first argument, enabling the generated test to select the correct
/// substituted step array.
///
/// # Examples
///
/// For an Examples table with rows `["5", "apples"]` and `["10", "oranges"]`:
/// ```text
/// #[case::v_5(0usize, "5", "apples")]
/// #[case::v_10(1usize, "10", "oranges")]
/// ```
pub(crate) fn generate_indexed_case_attrs(examples: &ExampleTable) -> Vec<TokenStream2> {
    generate_case_attrs_internal(examples, true)
}

#[cfg(test)]
mod tests {
    //! Unit tests for named case-attribute generation.

    use super::*;
    use crate::parsing::examples::{ExampleTable, OutlineRow};

    /// Build a one-column table from cells and their pre-allocated labels.
    fn table(rows: &[(&str, Option<&str>)]) -> ExampleTable {
        ExampleTable {
            headers: vec!["value".to_owned()],
            rows: rows
                .iter()
                .copied()
                .map(|(cell, name)| {
                    OutlineRow::new(vec![cell.to_owned()], Vec::new(), name.map(str::to_owned))
                })
                .collect(),
        }
    }

    /// Render attributes to strings for exact token-shape assertions.
    fn rendered(attrs: &[TokenStream2]) -> Vec<String> {
        attrs.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn indexed_cases_are_named_and_skip_empty_rows_densely() {
        let examples = table(&[("a", Some("a")), ("", None), ("b", Some("b"))]);

        assert_eq!(
            rendered(&generate_indexed_case_attrs(&examples)),
            [
                "# [case :: a (0usize , \"a\")]",
                "# [case :: b (1usize , \"b\")]",
            ],
            "the case after an all-empty row must address the second step array",
        );
    }

    #[test]
    fn unindexed_cases_are_named() {
        let examples = table(&[("Alice", Some("alice"))]);

        assert_eq!(
            rendered(&generate_case_attrs(&examples)),
            ["# [case :: alice (\"Alice\")]"],
            "regular Examples-backed scenarios should emit the named case form",
        );
    }
}
