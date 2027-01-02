//! Step execution code generators.
//!
//! This module generates the runtime Rust code responsible for executing individual
//! scenario steps. The generators produce thin wrapper functions that delegate to
//! [`rstest_bdd::execution`] for the actual step execution logic.
//!
//! # Responsibilities
//!
//! - Generate `__rstest_bdd_execute_single_step`: thin wrapper calling runtime execution
//! - Generate `__rstest_bdd_process_async_step`: async variant that awaits runtime execution
//! - Generate `__rstest_bdd_process_harness_step`: harness variant that follows the run mode
//!
//! # Design
//!
//! The step execution logic has been moved to [`rstest_bdd::execution`] to achieve
//! clearer separation between macro codegen and runtime policy. The generated code
//! simply delegates to the runtime functions, keeping macro output minimal and
//! centralizing policy decisions in the runtime crate.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Generates the `__rstest_bdd_execute_single_step` function.
///
/// The generated function is a thin wrapper that delegates to
/// [`rstest_bdd::execution::execute_step`] for the actual execution logic.
///
/// # Generated code
///
/// ```text
/// fn __rstest_bdd_execute_single_step(
///     index, keyword, text, docstring, table, ctx, feature_path, scenario_name
/// ) -> Result<Option<Box<dyn Any>>, ExecutionError> {
///     rstest_bdd::execution::execute_step(&StepExecutionRequest { ... }, ctx)
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_step_executor(
    scope: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        #[expect(
            clippy::too_many_arguments,
            reason = "wrapper bridges macro-generated calls to runtime StepExecutionRequest",
        )]
        fn __rstest_bdd_execute_single_step(
            index: usize,
            keyword: #path::StepKeyword,
            text: &str,
            docstring: Option<#path::DocStringRef<'_>>,
            table: Option<&[&[&str]]>,
            ctx: &mut #path::StepContext<'_>,
            feature_path: &str,
            scenario_name: &str,
        ) -> Result<Option<Box<dyn std::any::Any>>, #path::execution::ExecutionError> {
            #path::execution::execute_step(
                &#path::execution::StepExecutionRequest {
                    index,
                    keyword,
                    text,
                    docstring,
                    table,
                    feature_path,
                    scenario_name,
                    scope: __RSTEST_BDD_STEP_SCOPE,
                },
                ctx,
            )
        }
    }
}

/// Generates the `__rstest_bdd_extract_skip_message` function.
///
/// The generated function extracts the skip message from an
/// [`rstest_bdd::execution::ExecutionError::Skip`] variant, returning `Some(Option<String>)` for
/// skips and `None` for other errors.
///
/// # Generated code
///
/// ```text
/// fn __rstest_bdd_extract_skip_message(
///     error: &ExecutionError
/// ) -> Option<Option<String>> {
///     if error.is_skip() {
///         Some(error.skip_message().map(String::from))
///     } else {
///         None
///     }
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_skip_extractor() -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        fn __rstest_bdd_extract_skip_message(
            error: &#path::execution::ExecutionError,
        ) -> Option<Option<String>> {
            if error.is_skip() {
                Some(error.skip_message().map(String::from))
            } else {
                None
            }
        }
    }
}

/// Generates the `__rstest_bdd_process_async_step` helper function for async step execution.
///
/// The generated function is a thin wrapper that delegates to
/// [`rstest_bdd::execution::execute_step_async`], enabling true `async fn` step
/// definitions to run natively under async scenario runtimes.
///
/// It mirrors `__rstest_bdd_execute_single_step` but is async and awaits the
/// runtime execution function.
///
/// # Generated code
///
/// ```text
/// async fn __rstest_bdd_process_async_step(
///     index, keyword, text, docstring, table, ctx, feature_path, scenario_name
/// ) -> Result<Option<Box<dyn std::any::Any>>, ExecutionError> {
///     rstest_bdd::execution::execute_step_async(&StepExecutionRequest { ... }, ctx).await
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_async_step_executor(
    scope: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        #[expect(
            clippy::too_many_arguments,
            reason = "wrapper bridges macro-generated calls to runtime StepExecutionRequest",
        )]
        async fn __rstest_bdd_process_async_step(
            index: usize,
            keyword: #path::StepKeyword,
            text: &str,
            docstring: Option<#path::DocStringRef<'_>>,
            table: Option<&[&[&str]]>,
            ctx: &mut #path::StepContext<'_>,
            feature_path: &str,
            scenario_name: &str,
        ) -> Result<Option<Box<dyn std::any::Any>>, #path::execution::ExecutionError> {
            #path::execution::execute_step_async(
                &#path::execution::StepExecutionRequest {
                    index,
                    keyword,
                    text,
                    docstring,
                    table,
                    feature_path,
                    scenario_name,
                    scope: __RSTEST_BDD_STEP_SCOPE,
                },
                ctx,
            )
            .await
        }
    }
}

/// Generates the `__rstest_bdd_process_harness_step` helper for harness-driven scenarios.
///
/// A harness decides how the scenario body is driven, and reports that choice
/// as a run mode. The generated function follows it: when the harness awaits
/// the body, the step runs through `rstest_bdd::execution::execute_step_async`
/// and so through its native async handler, which the harness's runtime polls
/// until it completes. Otherwise the step runs through
/// `rstest_bdd::execution::execute_step`, whose synchronous handler never
/// suspends, so a harness without an executor can still finish the body.
///
/// # Generated code
///
/// ```text
/// async fn __rstest_bdd_process_harness_step(
///     run_mode, index, keyword, text, docstring, table, ctx, feature_path, scenario_name
/// ) -> Result<Option<Box<dyn std::any::Any>>, ExecutionError> {
///     let request = StepExecutionRequest { ... };
///     if run_mode.is_async() {
///         rstest_bdd::execution::execute_step_async(&request, ctx).await
///     } else {
///         rstest_bdd::execution::execute_step(&request, ctx)
///     }
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_harness_step_executor(
    scope: &TokenStream2,
    harness_crate: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        #[expect(
            clippy::too_many_arguments,
            reason = "wrapper bridges macro-generated calls to runtime StepExecutionRequest",
        )]
        async fn __rstest_bdd_process_harness_step(
            run_mode: #harness_crate::RunMode,
            index: usize,
            keyword: #path::StepKeyword,
            text: &str,
            docstring: Option<#path::DocStringRef<'_>>,
            table: Option<&[&[&str]]>,
            ctx: &mut #path::StepContext<'_>,
            feature_path: &str,
            scenario_name: &str,
        ) -> Result<Option<Box<dyn std::any::Any>>, #path::execution::ExecutionError> {
            let request = #path::execution::StepExecutionRequest {
                index,
                keyword,
                text,
                docstring,
                table,
                feature_path,
                scenario_name,
                scope: __RSTEST_BDD_STEP_SCOPE,
            };
            if run_mode.is_async() {
                #path::execution::execute_step_async(&request, ctx).await
            } else {
                #path::execution::execute_step(&request, ctx)
            }
        }
    }
}
