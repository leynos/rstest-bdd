//! Step executor loop generators.
//!
//! This module emits the loop bodies that iterate through scenario steps and
//! dispatch each step through the appropriate executor. Every scenario shape
//! shares one loop; a [`StepCall`] names the executor that shape calls.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{FailureContextSpec, example_argument, generate_failure_context};

/// Parameter object grouping step data slices for code generation.
///
/// This struct bundles the parallel arrays of step metadata (keywords, values,
/// docstrings, tables, source lines, and diagnostic source pairs) that are used
/// together during step executor loop generation.
#[derive(Clone, Copy)]
pub(in crate::codegen::scenario::runtime) struct StepDataSlices<'a> {
    /// The keyword token of each step.
    pub(in crate::codegen::scenario::runtime) keyword_tokens: &'a [TokenStream2],
    /// The text token of each step.
    pub(in crate::codegen::scenario::runtime) values: &'a [TokenStream2],
    /// The optional docstring token of each step.
    pub(in crate::codegen::scenario::runtime) docstrings: &'a [TokenStream2],
    /// The optional data-table token of each step.
    pub(in crate::codegen::scenario::runtime) tables: &'a [TokenStream2],
    /// One optional source line per step, aligned with the other slices.
    pub(in crate::codegen::scenario::runtime) step_lines: &'a [TokenStream2],
    /// One `(authored keyword, executed text)` tuple per step.
    pub(in crate::codegen::scenario::runtime) step_sources: &'a [TokenStream2],
    /// One `Option<u32>` token per step for the `DocString` opening line.
    pub(in crate::codegen::scenario::runtime) docstring_lines: &'a [TokenStream2],
}

/// The call a generated loop makes to execute one step.
///
/// The three scenario shapes differ only in which executor they call, whether
/// they await it, and whether they pass the harness's run mode ahead of the
/// step data. Describing the call as data keeps one loop generator for all
/// three, so the shapes cannot drift apart.
#[derive(Debug, Clone)]
pub(in crate::codegen::scenario::runtime) struct StepCall {
    /// The generated executor function the loop calls.
    callee: TokenStream2,
    /// Arguments passed ahead of the step data, each followed by a comma.
    leading_args: TokenStream2,
    /// Whether the loop awaits the executor's result.
    is_awaited: bool,
}

impl StepCall {
    /// The call made by a synchronous test function.
    pub(in crate::codegen::scenario::runtime) fn blocking() -> Self {
        Self {
            callee: quote! { __rstest_bdd_execute_single_step },
            leading_args: TokenStream2::new(),
            is_awaited: false,
        }
    }

    /// The call made by an `async fn` test function.
    pub(in crate::codegen::scenario::runtime) fn awaited() -> Self {
        Self {
            callee: quote! { __rstest_bdd_process_async_step },
            leading_args: TokenStream2::new(),
            is_awaited: true,
        }
    }

    /// The call made by a harness-driven scenario body.
    ///
    /// The executor receives the run mode the harness selected, and chooses
    /// the step's synchronous or native async handler accordingly.
    pub(in crate::codegen::scenario::runtime) fn harness_selected() -> Self {
        Self {
            callee: quote! { __rstest_bdd_process_harness_step },
            leading_args: quote! { __rstest_bdd_run_mode, },
            is_awaited: true,
        }
    }
}

/// Generates the result-handling match block for step execution loops.
///
/// This shared implementation is used by both regular and outline executor loops to
/// handle step execution results: value insertion on success, skip propagation on skip,
/// and deferred panic on actual errors. Errors are stored and the loop breaks, with
/// the panic occurring after the loop completes to mirror the skip-handling pattern.
pub(super) fn generate_step_result_handler(step_call: &StepCall) -> TokenStream2 {
    let StepCall {
        callee,
        leading_args,
        is_awaited,
    } = step_call;
    let await_suffix = is_awaited.then(|| quote! { .await });
    let call = quote! {
        #callee(
            #leading_args
            __rstest_bdd_index,
            __rstest_bdd_keyword,
            __rstest_bdd_text,
            __rstest_bdd_docstring,
            __rstest_bdd_table,
            &mut ctx,
            __RSTEST_BDD_FEATURE_PATH,
            __rstest_bdd_scenario_name,
        )#await_suffix
    };
    quote! {
        match #call {
            Ok(Some(__rstest_bdd_val)) => {
                // Intentionally discarded: `InsertOutcome::NoMatch` and
                // `InsertOutcome::AmbiguousIgnored` mean no fixture slot
                // uniquely matches the value's TypeId; `insert_step_return`
                // emits the ambiguity warning before returning.
                let _ = ctx.insert_step_return(__rstest_bdd_val);
            }
            Ok(None) => {}
            Err(ref __rstest_bdd_error) => {
                // Check if this is a skip signal or an actual error
                if let Some(__rstest_bdd_skip_msg) =
                    __rstest_bdd_extract_skip_message(__rstest_bdd_error)
                {
                    __rstest_bdd_skipped = Some(__rstest_bdd_skip_msg);
                    __rstest_bdd_skipped_at = Some(__rstest_bdd_index);
                    break;
                } else {
                    // Store non-skip errors for deferred panic after loop,
                    // remembering the position so the panic can name the
                    // failing step's own source line.
                    __rstest_bdd_failed = Some(format!("{}", __rstest_bdd_error));
                    __rstest_bdd_failed_at = Some(__rstest_bdd_index);
                    __rstest_bdd_argument_failure =
                        __rstest_bdd_is_argument_failure(__rstest_bdd_error);
                    break;
                }
            }
        }
    }
}

/// Generates the step executor loop that iterates over steps and handles results.
///
/// The generated code initializes tracking variables for both skip and failure
/// states, executes each step through `step_call`, and defers any panic until
/// after the loop completes. On success, values are inserted into the context.
/// On skip, the loop breaks and records the skip position; on failure it
/// records the failing index so the deferred panic can name the step's line.
///
/// # Usage
///
/// ```ignore
/// let steps = StepDataSlices { keyword_tokens, values, docstrings, tables, step_lines, step_sources };
/// let loop_tokens = generate_step_executor_loop(&StepCall::blocking(), steps, false, spec);
/// // loop_tokens is embedded into the scenario test function body
/// ```
///
/// # Generated code
///
/// ```text
/// let mut __rstest_bdd_failed: Option<String> = None;
/// let mut __rstest_bdd_failed_at: Option<usize> = None;
/// const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[Some(8), ...];
/// const __RSTEST_BDD_STEP_SOURCES: &[(&str, &str)] = &[("And", "executed text"), ...];
/// let __rstest_bdd_steps = [(keyword, text, docstring, table), ...];
/// for (index, (keyword, text, docstring, table)) in steps.iter().enumerate() {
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
pub(in crate::codegen::scenario::runtime) fn generate_step_executor_loop(
    step_call: &StepCall,
    step_data: StepDataSlices<'_>,
    guard_with_skip: bool,
    failure_spec: FailureContextSpec<'_>,
) -> TokenStream2 {
    let StepDataSlices {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_lines,
        step_sources,
        docstring_lines,
    } = step_data;
    let result_handler = generate_step_result_handler(step_call);
    let failure_context = generate_failure_context(failure_spec);
    let example_argument = example_argument(&failure_spec);
    let step_loop = quote! {
        for (__rstest_bdd_index, (__rstest_bdd_keyword, __rstest_bdd_text, __rstest_bdd_docstring, __rstest_bdd_table)) in __rstest_bdd_steps.iter().copied().enumerate() {
            #result_handler
        }
    };
    // A scenario precondition seeds `__rstest_bdd_skipped` before this loop.
    // Guarding only the loop keeps the steps array in scope for the
    // diagnostics skip handler that follows it.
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
        let mut __rstest_bdd_failed_at: Option<usize> = None;
        let mut __rstest_bdd_argument_failure = false;
        const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[#(#step_lines),*];
        const __RSTEST_BDD_DOCSTRING_LINES: &[Option<u32>] = &[#(#docstring_lines),*];
        const __RSTEST_BDD_STEP_SOURCES: &[(&str, &str)] = &[#(#step_sources),*];
        #failure_context
        let __rstest_bdd_steps = [#((#keyword_tokens, #values, #docstrings, #tables)),*];
        #step_loop
        if let Some(error_msg) = __rstest_bdd_failed {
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
                __RSTEST_BDD_STEP_SOURCES,
                __rstest_bdd_failed_at.unwrap_or(usize::MAX),
                __RSTEST_BDD_FAILURE_RULE_NAME,
                #example_argument,
            );
            panic!("{}{}", error_msg, __rstest_bdd_context);
        }
    }
}
