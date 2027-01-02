//! Step executor loop generators for scenario outlines.
//!
//! This module generates the loop bodies that execute outline steps with
//! placeholder substitution. Outline steps are emitted as 2D arrays, one row per
//! examples entry, and the executor loop selects the appropriate row before
//! dispatching each step through the shared result handler.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    FailureContextSpec,
    example_argument,
    generate_failure_context,
    step_loop::{StepCall, generate_step_result_handler},
};
use crate::codegen::scenario::helpers::ProcessedStepTokens;

/// Parameter object grouping outline step data for code generation.
///
/// The outline loop needs both the per-row processed steps and the optional
/// source lines shared by those rows. Bundling them keeps the generator's
/// signature within the repository's argument limit.
#[derive(Clone, Copy)]
pub(in crate::codegen::scenario::runtime) struct OutlineStepData<'a> {
    /// Processed steps for each Examples row.
    pub(in crate::codegen::scenario::runtime) all_rows_steps: &'a [ProcessedStepTokens],
    /// One optional source line per step, rendered for the panic.
    pub(in crate::codegen::scenario::runtime) step_lines: &'a [TokenStream2],
    /// One optional `DocString` opening line per step, rendered for the panic.
    pub(in crate::codegen::scenario::runtime) docstring_lines: &'a [TokenStream2],
}

/// Generates the per-row step arrays shared by the loop and declaration forms.
fn generate_row_arrays(all_rows_steps: &[ProcessedStepTokens]) -> Vec<TokenStream2> {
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
                &[#((#keyword_tokens, #values, #docstrings, #tables)),*]
            }
        })
        .collect()
}

/// Generates the per-row diagnostic source arrays for the outline failure
/// context.
fn generate_row_source_arrays(all_rows_steps: &[ProcessedStepTokens]) -> Vec<TokenStream2> {
    all_rows_steps
        .iter()
        .map(|steps| {
            let step_sources = &steps.step_sources;
            quote! { &[#(#step_sources),*] }
        })
        .collect()
}

/// Declares the selected outline row's steps outside the harness closure.
///
/// The harness precondition needs the bypassed steps before the adapter runs,
/// and the adapter closure body declares its own shadowed `__rstest_bdd_steps`.
pub(in crate::codegen::scenario::runtime) fn generate_outline_steps_declaration(
    all_rows_steps: &[ProcessedStepTokens],
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let row_arrays = generate_row_arrays(all_rows_steps);
    quote! {
        const __RSTEST_BDD_PRECONDITION_STEPS: &[&[(#path::StepKeyword, &str, Option<#path::DocStringRef<'static>>, Option<&[&[&str]]>)]] = &[
            #(#row_arrays),*
        ];
        let __rstest_bdd_steps = __RSTEST_BDD_PRECONDITION_STEPS[__rstest_bdd_case_idx];
    }
}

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
/// * `step_data` - The processed steps for each Examples row, including diagnostic source pairs,
///   and their shared source lines.
/// * `guard_with_skip` - Whether the loop is guarded by a scenario precondition.
/// * `failure_spec` - Rule and example context for the failure-context block.
///
/// # Generated code
///
/// ```text
/// let mut __rstest_bdd_failed: Option<String> = None;
/// let mut __rstest_bdd_failed_at: Option<usize> = None;
/// const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[Some(5), ...];
/// const __RSTEST_BDD_ALL_STEP_SOURCES: &[&[(&str, &str)]] = &[&[("And", "substituted text row 0")], ...];
/// const __RSTEST_BDD_FAILURE_EXAMPLE_PAIRS: Option<&[&str]> = Some(&["col = \"v\""]);
/// const __RSTEST_BDD_ALL_STEPS: &[&[(StepKeyword, &str, Option<DocStringRef<'static>>, Option<&[&[&str]]>)]] = &[
///     &[(kw0, "substituted text row 0", ...), ...],
///     &[(kw0, "substituted text row 1", ...), ...],
/// ];
/// let __rstest_bdd_steps = __RSTEST_BDD_ALL_STEPS[__rstest_bdd_case_idx];
/// for (index, (keyword, text, docstring, table)) in steps.iter().copied().enumerate() {
///     match __rstest_bdd_execute_single_step(...) {
///         Ok(value) => { /* insert value into context */ }
///         Err(error) => { /* extract skip or store error and index, break */ }
///     }
/// }
/// if let Some(error_msg) = __rstest_bdd_failed {
///     let context = __rstest_bdd_failure_context(/* feature, line, scenario, sources, index, rule, example */);
///     panic!("{}{}", error_msg, context);
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_step_executor_loop_outline(
    step_call: &StepCall,
    step_data: OutlineStepData<'_>,
    guard_with_skip: bool,
    failure_spec: FailureContextSpec<'_>,
) -> TokenStream2 {
    let OutlineStepData {
        all_rows_steps,
        step_lines,
        docstring_lines,
    } = step_data;
    let row_arrays = generate_row_arrays(all_rows_steps);
    let row_sources = generate_row_source_arrays(all_rows_steps);
    let failure_context = generate_failure_context(failure_spec);
    let example_argument = example_argument(&failure_spec);
    let step_loop = outline_step_loop(step_call, guard_with_skip);
    let deferred_panic = outline_deferred_panic(&example_argument);
    let path = crate::codegen::rstest_bdd_path();

    quote! {
        let mut __rstest_bdd_failed: Option<String> = None;
        let mut __rstest_bdd_failed_at: Option<usize> = None;
        let mut __rstest_bdd_argument_failure = false;
        const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[#(#step_lines),*];
        const __RSTEST_BDD_DOCSTRING_LINES: &[Option<u32>] = &[#(#docstring_lines),*];
        const __RSTEST_BDD_ALL_STEP_SOURCES: &[&[(&str, &str)]] = &[
            #(#row_sources),*
        ];
        #failure_context
        const __RSTEST_BDD_ALL_STEPS: &[&[(#path::StepKeyword, &str, Option<#path::DocStringRef<'static>>, Option<&[&[&str]]>)]] = &[
            #(#row_arrays),*
        ];
        let __rstest_bdd_steps = __RSTEST_BDD_ALL_STEPS[__rstest_bdd_case_idx];
        #step_loop
        #deferred_panic
    }
}

/// Generates the guarded outline step loop.
fn outline_step_loop(step_call: &StepCall, guard_with_skip: bool) -> TokenStream2 {
    let result_handler = generate_step_result_handler(step_call);
    let step_loop = quote! {
        for (__rstest_bdd_index, (__rstest_bdd_keyword, __rstest_bdd_text, __rstest_bdd_docstring, __rstest_bdd_table)) in __rstest_bdd_steps.iter().copied().enumerate() {
            #result_handler
        }
    };
    // A scenario precondition seeds `__rstest_bdd_skipped` before this loop.
    if guard_with_skip {
        quote! {
            if __rstest_bdd_skipped.is_none() {
                #step_loop
            }
        }
    } else {
        step_loop
    }
}

/// Generates the deferred panic that appends the outline failure context.
fn outline_deferred_panic(example_argument: &TokenStream2) -> TokenStream2 {
    quote! {
        if let Some(error_msg) = __rstest_bdd_failed {
            let __rstest_bdd_step_sources = __RSTEST_BDD_ALL_STEP_SOURCES
                .get(__rstest_bdd_case_idx)
                .copied()
                .unwrap_or(&[]);
            let __rstest_bdd_step_line = __rstest_bdd_failed_at
                .and_then(|at| __RSTEST_BDD_STEP_LINES.get(at).copied().flatten());
            let __rstest_bdd_docstring_line = __rstest_bdd_failed_at
                .and_then(|at| __RSTEST_BDD_DOCSTRING_LINES.get(at).copied().flatten());
            let __rstest_bdd_context = __rstest_bdd_failure_context(
                __RSTEST_BDD_FEATURE_PATH,
                __rstest_bdd_step_line,
                __rstest_bdd_docstring_line,
                __rstest_bdd_argument_failure,
                __rstest_bdd_scenario_name,
                __rstest_bdd_step_sources,
                __rstest_bdd_failed_at.unwrap_or(usize::MAX),
                __RSTEST_BDD_FAILURE_RULE_NAME,
                #example_argument,
            );
            panic!("{}{}", error_msg, __rstest_bdd_context);
        }
    }
}
