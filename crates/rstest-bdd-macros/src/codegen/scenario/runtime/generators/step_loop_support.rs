//! Shared declaration tokens for outline step arrays.
//!
//! Kept beside `step_loop` so the outline declaration can be reused by both the
//! precondition path and the outline loop without duplicating the array
//! rendering.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::helpers::ProcessedStepTokens;

/// Generates the per-row step arrays.
///
/// Each row's rows are five-tuples: keyword, text, optional docstring,
/// optional table, and the step's optional source line. The source line is
/// shared by every Examples row of one outline because the step is declared
/// once in the feature file.
fn row_arrays(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
) -> Vec<TokenStream2> {
    all_rows_steps
        .iter()
        .map(|steps| {
            let ProcessedStepTokens {
                keyword_tokens,
                values,
                docstrings,
                tables,
                ..
            } = steps;
            quote! {
                &[#((#keyword_tokens, #values, #docstrings, #tables, #step_lines)),*]
            }
        })
        .collect()
}

/// Declarations for the selected outline row: per-row sources, the all-rows
/// step table, and the selected row's `__rstest_bdd_steps`.
pub(super) fn outline_declarations(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let rows = row_arrays(all_rows_steps, step_lines);
    let sources = all_rows_steps.iter().map(|steps| {
        let step_sources = &steps.step_sources;
        quote! { &[#(#step_sources),*] }
    });
    quote! {
        const __RSTEST_BDD_ALL_STEP_SOURCES: &[&[(&str, &str)]] = &[#(#sources),*];
        const __RSTEST_BDD_ALL_STEPS: &[&[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>, Option<u32>)]] = &[
            #(#rows),*
        ];
        let __rstest_bdd_steps = __RSTEST_BDD_ALL_STEPS[__rstest_bdd_case_idx];
    }
}
