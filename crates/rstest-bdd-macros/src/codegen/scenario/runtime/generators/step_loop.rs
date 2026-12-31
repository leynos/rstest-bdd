//! Step executor loop generators.
//!
//! This module emits the loop bodies that iterate through scenario steps and
//! dispatch each step through the appropriate executor. Every scenario shape
//! shares one loop; a [`StepCall`] names the executor that shape calls. The
//! loop does not decide what a step result means: it hands each result to the
//! report guard's bridge, which applies the runner's one step decision and
//! stops the loop once a terminal event is recorded.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    FailureContextSpec,
    example_argument,
    generate_failure_context,
    step_loop_support::outline_declarations,
};
use crate::codegen::scenario::helpers::ProcessedStepTokens;

/// Parameter object grouping step data slices for code generation.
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
}

/// The call a generated loop makes to execute one step.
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
    pub(in crate::codegen::scenario::runtime) fn harness_selected() -> Self {
        Self {
            callee: quote! { __rstest_bdd_process_harness_step },
            leading_args: quote! { __rstest_bdd_run_mode, },
            is_awaited: true,
        }
    }
}

/// Generates the result-handling block for one step.
///
/// A skip signal stops the loop with the skip message recorded for the shared
/// skip handler; every other result is handed to the report guard's bridge,
/// which absorbs the returned value, records the step outcome, and reports
/// whether a terminal event ended the run.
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
        {
            let __rstest_bdd_step_result = #call;
            if let ::core::result::Result::Err(ref __rstest_bdd_error) =
                __rstest_bdd_step_result
            {
                if __rstest_bdd_error.is_skip() {
                    __rstest_bdd_skipped = ::core::option::Option::Some(
                        __rstest_bdd_error.skip_message().map(::std::string::String::from),
                    );
                    __rstest_bdd_skipped_at = ::core::option::Option::Some(__rstest_bdd_index);
                    break;
                }
            }
            __rstest_bdd_scenario_guard
                .record_step(__rstest_bdd_index, __rstest_bdd_step_result, &mut ctx);
            if __rstest_bdd_scenario_guard.is_terminal() {
                break;
            }
        }
    }
}

/// Generates the regular scenario's step declarations and failure context.
pub(in crate::codegen::scenario::runtime) fn generate_step_declarations(
    step_data: StepDataSlices<'_>,
    failure_spec: FailureContextSpec<'_>,
) -> TokenStream2 {
    let StepDataSlices {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_lines,
        step_sources,
    } = step_data;
    let failure_context = generate_failure_context(failure_spec);
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[#(#step_lines),*];
        const __RSTEST_BDD_STEP_SOURCES: &[(&str, &str)] = &[#(#step_sources),*];
        let __rstest_bdd_steps: &[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>)] =
            &[#((#keyword_tokens, #values, #docstrings, #tables)),*];
        #failure_context
    }
}

/// Generates the regular scenario's step loop, optionally guarded by a skip
/// precondition.
pub(in crate::codegen::scenario::runtime) fn generate_step_executor_loop(
    step_call: &StepCall,
    guard_with_skip: bool,
) -> TokenStream2 {
    let result_handler = generate_step_result_handler(step_call);
    let step_loop = quote! {
        for (__rstest_bdd_index, (__rstest_bdd_keyword, __rstest_bdd_text, __rstest_bdd_docstring, __rstest_bdd_table)) in __rstest_bdd_steps.iter().copied().enumerate() {
            #result_handler
        }
    };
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
        #step_loop
        __rstest_bdd_scenario_guard.finish_bypassed();
    }
}

/// Generates the outline scenario's step declarations and failure context.
pub(in crate::codegen::scenario::runtime) fn generate_outline_step_declarations(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
    failure_spec: FailureContextSpec<'_>,
) -> TokenStream2 {
    let declarations = outline_declarations(all_rows_steps, step_lines);
    let failure_context = generate_failure_context(failure_spec);
    quote! {
        #declarations
        #failure_context
    }
}

/// Generates the outline scenario's step loop, optionally guarded by a skip
/// precondition.
pub(in crate::codegen::scenario::runtime) fn generate_step_executor_loop_outline(
    step_call: &StepCall,
    guard_with_skip: bool,
) -> TokenStream2 {
    let result_handler = generate_step_result_handler(step_call);
    let step_loop = quote! {
        for (__rstest_bdd_index, (__rstest_bdd_keyword, __rstest_bdd_text, __rstest_bdd_docstring, __rstest_bdd_table)) in __rstest_bdd_steps.iter().copied().enumerate() {
            #result_handler
        }
    };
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
        #step_loop
        __rstest_bdd_scenario_guard.finish_bypassed();
    }
}

/// Generates the deferred failure publication and panic.
///
/// Runs after the step loop when the guard's bridge recorded a terminal
/// failure. The outcome is published once through the production conversion;
/// the canonical fold supplies the failure whose message is rendered with the
/// same localized failure-context block the generated tests previously built.
pub(in crate::codegen::scenario::runtime) fn generate_failure_handler(
    failure_spec: FailureContextSpec<'_>,
    outline: bool,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let example_argument = example_argument(&failure_spec);
    let sources = if outline {
        quote! {
            let __rstest_bdd_step_sources = __RSTEST_BDD_ALL_STEP_SOURCES
                .get(__rstest_bdd_case_idx)
                .copied()
                .unwrap_or(&[]);
        }
    } else {
        quote! { let __rstest_bdd_step_sources = __RSTEST_BDD_STEP_SOURCES; }
    };
    quote! {
        if __rstest_bdd_scenario_guard.has_step_failure() {
            let __rstest_bdd_outcome = __rstest_bdd_scenario_guard.take_bridge().into_outcome();
            __rstest_bdd_scenario_guard.mark_recorded();
            let __rstest_bdd_fold = __rstest_bdd_outcome.clone().into_harness_result();
            #path::__macro_support::publish_outcome(
                __rstest_bdd_scenario_guard.plan(),
                &__rstest_bdd_outcome,
            );
            if let ::core::result::Result::Err(__rstest_bdd_failure) = __rstest_bdd_fold {
                let __rstest_bdd_error_msg = __rstest_bdd_failure
                    .error()
                    .map_or_else(::std::string::String::new, ::std::string::ToString::to_string);
                let __rstest_bdd_failed_at = match __rstest_bdd_failure.site() {
                    #path::runner::FailureSite::Step(__rstest_bdd_index) => __rstest_bdd_index,
                    _ => usize::MAX,
                };
                #sources
                let __rstest_bdd_context = __rstest_bdd_failure_context(
                    __RSTEST_BDD_FEATURE_PATH,
                    __rstest_bdd_failure
                        .step_source()
                        .map(#path::runner::SourceLocation::line),
                    __rstest_bdd_scenario_name,
                    __rstest_bdd_step_sources,
                    __rstest_bdd_failed_at,
                    __RSTEST_BDD_FAILURE_RULE_NAME,
                    #example_argument,
                );
                panic!("{}{}", __rstest_bdd_error_msg, __rstest_bdd_context);
            }
        }
    }
}
