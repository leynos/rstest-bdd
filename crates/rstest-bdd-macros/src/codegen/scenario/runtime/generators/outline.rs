//! Step executor loop generators for scenario outlines.
//!
//! This module generates the loop bodies that execute outline steps with
//! placeholder substitution. Outline steps are emitted as 2D arrays, one row per
//! examples entry, and the executor loop selects the appropriate row before
//! dispatching each step through the shared result handler.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::step_loop::{StepCall, generate_step_result_handler};
use crate::codegen::scenario::helpers::ProcessedStepTokens;

/// Generates the step executor loop for scenario outlines with placeholder substitution.
///
/// For scenario outlines, steps are organized as a 2D array where each row contains
/// the substituted steps for one Examples row. The `__rstest_bdd_case_idx` parameter
/// selects which row to use, and each substituted step is dispatched through
/// `step_call`. The generated code initializes tracking variables for both skip
/// and failure states and defers any panic until after the loop completes.
///
/// # Arguments
///
/// * `step_call` - The executor call the scenario shape makes for each step.
/// * `all_rows_steps` - A vector where each element contains the processed steps for one Examples
///   row. Each inner tuple contains (keywords, values, docstrings, tables).
///
/// # Generated code
///
/// ```text
/// let mut __rstest_bdd_failed: Option<String> = None;
/// const __RSTEST_BDD_ALL_STEPS: &[&[(StepKeyword, &str, Option<&str>, Option<&[&[&str]]>)]] = &[
///     &[(kw0, "substituted text row 0", ...), ...],
///     &[(kw0, "substituted text row 1", ...), ...],
/// ];
/// let __rstest_bdd_steps = __RSTEST_BDD_ALL_STEPS[__rstest_bdd_case_idx];
/// for (index, (keyword, text, docstring, table)) in steps.iter().copied().enumerate() {
///     match __rstest_bdd_execute_single_step(...) {
///         Ok(value) => { /* insert value into context */ }
///         Err(error) => { /* extract skip or store error, break */ }
///     }
/// }
/// if let Some(error_msg) = __rstest_bdd_failed {
///     panic!("{}", error_msg);
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_step_executor_loop_outline(
    step_call: &StepCall,
    all_rows_steps: &[ProcessedStepTokens],
    guard_with_skip: bool,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();

    let row_arrays: Vec<TokenStream2> = all_rows_steps
        .iter()
        .map(|(keywords, values, docstrings, tables)| {
            quote! {
                &[#((#keywords, #values, #docstrings, #tables)),*]
            }
        })
        .collect();
    let result_handler = generate_step_result_handler(step_call);
    let step_loop = quote! {
        for (__rstest_bdd_index, (__rstest_bdd_keyword, __rstest_bdd_text, __rstest_bdd_docstring, __rstest_bdd_table)) in __rstest_bdd_steps.iter().copied().enumerate() {
            #result_handler
        }
    };
    // A scenario precondition seeds `__rstest_bdd_skipped` before this loop.
    let step_loop = if guard_with_skip {
        quote! {
            if __rstest_bdd_skipped.is_none() {
                #step_loop
            }
        }
    } else {
        step_loop
    };

    quote! {
        let mut __rstest_bdd_failed: Option<String> = None;
        const __RSTEST_BDD_ALL_STEPS: &[&[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>)]] = &[
            #(#row_arrays),*
        ];
        let __rstest_bdd_steps = __RSTEST_BDD_ALL_STEPS[__rstest_bdd_case_idx];
        #step_loop
        if let Some(error_msg) = __rstest_bdd_failed {
            panic!("{}", error_msg);
        }
    }
}
