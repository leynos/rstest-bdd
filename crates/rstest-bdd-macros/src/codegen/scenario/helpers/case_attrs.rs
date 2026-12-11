//! Case-attribute generation for Examples rows.
//!
//! Every generated case carries the compact row index so the runtime can select
//! that row's substituted steps, tags, and skip policy together. Both the
//! index and the cell literals come from `ExampleTable::cases`, so blank
//! separator rows cannot introduce gaps between the compile-time case list and
//! the runtime metadata.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::cell_to_lit;

/// Generate `#[case(...)]` attributes for a scenario outline.
///
/// Each attribute prepends the row index to the row's cells. The index is
/// derived from the same filtered sequence as the runtime step and metadata
/// arrays, which keeps all three aligned.
///
/// # Examples
///
/// For an Examples table with rows `["5", "apples"]` and `["10", "oranges"]`:
/// ```text
/// #[case(0usize, "5", "apples")]
/// #[case(1usize, "10", "oranges")]
/// ```
pub(crate) fn generate_indexed_case_attrs(
    examples: &crate::parsing::examples::ExampleTable,
) -> Vec<TokenStream2> {
    examples
        .cases()
        .enumerate()
        .map(|(idx, (row, _))| {
            let cells = row.iter().map(|value| {
                let lit = cell_to_lit(value);
                quote! { #lit }
            });
            let idx_lit = syn::LitInt::new(&format!("{idx}usize"), proc_macro2::Span::call_site());
            quote! { #[case( #idx_lit, #(#cells),* )] }
        })
        .collect()
}
