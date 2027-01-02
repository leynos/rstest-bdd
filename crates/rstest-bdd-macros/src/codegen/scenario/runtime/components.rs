//! Component assembly shared by regular and outline scenario shapes.
//!
//! This module translates scenario metadata and processed steps into the
//! runtime pieces that the token assemblers embed: the step executor, the skip
//! machinery, and the precondition binding. Keeping assembly separate from
//! token assembly leaves both modules within the repository's source budget.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    driver::StepDriver,
    generators::{
        FailureContextSpec,
        OutlineStepData,
        StepDataSlices,
        generate_outline_steps_declaration,
        generate_scenario_guard,
        generate_scenario_guard_instance,
        generate_skip_extractor,
        generate_skip_handler,
        generate_skip_precondition_binding,
        generate_step_executor_loop,
        generate_step_executor_loop_outline,
    },
    types::{CodeComponents, ProcessedSteps, ScenarioMetadata},
};
use crate::codegen::scenario::{ScenarioReturnKind, helpers::ProcessedStepTokens};

/// Shared execution settings for the regular and outline component generators.
pub(super) struct ComponentConfig<'a> {
    /// Driver that selects the step executor for this scenario shape.
    driver: StepDriver<'a>,
    /// Return shape expected from the scenario body.
    return_kind: ScenarioReturnKind,
    /// Closed step-library scope.
    scope: &'a TokenStream2,
    /// Optional precondition guard.
    skip_unless: Option<&'a syn::Path>,
    /// Labels and data rendering failure context.
    failure: FailureContextSpec<'a>,
}

impl<'config> ComponentConfig<'config> {
    /// Project the shared settings from scenario metadata.
    pub(super) fn from_metadata(metadata: &'config ScenarioMetadata<'_>) -> Self {
        Self {
            driver: StepDriver::for_scenario(metadata),
            return_kind: metadata.return_kind,
            scope: &metadata.scope,
            skip_unless: metadata.skip_unless,
            failure: FailureContextSpec {
                rule_name: metadata.rule_name,
                example_pairs: metadata.example_pairs.as_deref(),
                has_case_index: metadata.cases.is_some(),
            },
        }
    }
}

/// Runtime components shared by the regular and outline scenario shapes.
struct CommonComponents {
    /// Executor that runs one step.
    step_executor: TokenStream2,
    /// Extractor that classifies a skip signal.
    skip_extractor: TokenStream2,
    /// Drop guard that records a passed scenario.
    scenario_guard: TokenStream2,
    /// Handler that records a skipped scenario.
    skip_handler: TokenStream2,
    /// Precondition binding for `skip_unless`.
    skip_precondition: TokenStream2,
}

impl CommonComponents {
    /// Assemble the final bundle with the shape's step loop and steps declaration.
    fn with_loop(
        self,
        step_executor_loop: TokenStream2,
        precondition_steps: TokenStream2,
    ) -> CodeComponents {
        CodeComponents {
            step_executor: self.step_executor,
            skip_extractor: self.skip_extractor,
            scenario_guard: self.scenario_guard,
            step_executor_loop,
            skip_handler: self.skip_handler,
            skip_precondition: self.skip_precondition,
            precondition_steps,
        }
    }
}

/// Returns the common runtime components shared by regular and outline scenarios.
///
/// Extracts `step_executor`, `skip_extractor`, `scenario_guard`, and
/// `skip_handler` to avoid duplicating these generators in both
/// `generate_code_components` and `generate_code_components_outline`.
fn generate_common_components(config: &ComponentConfig<'_>) -> CommonComponents {
    CommonComponents {
        step_executor: config.driver.step_executor(config.scope),
        skip_extractor: generate_skip_extractor(),
        scenario_guard: generate_scenario_guard(config.driver.pass_recording()),
        skip_handler: generate_skip_handler(config.return_kind),
        skip_precondition: generate_skip_precondition_binding(config.skip_unless),
    }
}

/// Declares the regular scenario's steps for the harness precondition branch.
fn generate_precondition_steps(
    processed_steps: &ProcessedSteps,
    skip_unless: Option<&syn::Path>,
) -> TokenStream2 {
    if skip_unless.is_none() {
        return TokenStream2::new();
    }
    let path = crate::codegen::rstest_bdd_path();
    let ProcessedSteps {
        keyword_tokens,
        values,
        docstrings,
        tables,
        ..
    } = processed_steps;
    // The slice element types are explicit: the precondition branch reads only
    // the keyword and text, so the `None` docstring and table literals would
    // otherwise leave their `Option` payloads unconstrained.
    quote! {
        let __rstest_bdd_steps: &[(#path::StepKeyword, &str, Option<#path::DocStringRef<'static>>, Option<&[&[&str]]>)] =
            &[#((#keyword_tokens, #values, #docstrings, #tables)),*];
    }
}

/// Generate the executor-loop components for a regular scenario.
pub(super) fn generate_code_components(
    processed_steps: &ProcessedSteps,
    config: &ComponentConfig<'_>,
) -> CodeComponents {
    let common = generate_common_components(config);
    let ProcessedSteps {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_lines,
        step_sources,
        docstring_lines,
    } = processed_steps;
    let guard_with_skip = config.skip_unless.is_some();
    let step_executor_loop = generate_step_executor_loop(
        &config.driver.step_call(),
        StepDataSlices {
            keyword_tokens,
            values,
            docstrings,
            tables,
            step_lines,
            step_sources,
            docstring_lines,
        },
        guard_with_skip,
        config.failure,
    );
    let precondition_steps = generate_precondition_steps(processed_steps, config.skip_unless);

    common.with_loop(step_executor_loop, precondition_steps)
}

/// Generates code components for scenario outlines with per-row step substitution.
///
/// Unlike `generate_code_components`, which handles a single step array,
/// this function accepts a 2D array of processed steps (one set per Examples
/// row) and produces a loop executor that iterates over rows at runtime.
pub(super) fn generate_code_components_outline(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
    docstring_lines: &[TokenStream2],
    config: &ComponentConfig<'_>,
) -> CodeComponents {
    let common = generate_common_components(config);
    let guard_with_skip = config.skip_unless.is_some();
    let step_executor_loop = generate_step_executor_loop_outline(
        &config.driver.step_call(),
        OutlineStepData {
            all_rows_steps,
            step_lines,
            docstring_lines,
        },
        guard_with_skip,
        config.failure,
    );
    let precondition_steps = if config.skip_unless.is_some() {
        generate_outline_steps_declaration(all_rows_steps)
    } else {
        TokenStream2::new()
    };

    common.with_loop(step_executor_loop, precondition_steps)
}

/// Records a rejected precondition before the fixture prelude or adapter.
///
/// The branch reuses the shared skip handler, so reporting, bypassed-step
/// diagnostics and `fail_on_skipped` behave exactly as they do for a step
/// skip. It runs in the test body's scope, before fixtures and any adapter.
pub(super) fn generate_precondition_branch(
    components: &CodeComponents,
    allow_expr: &TokenStream2,
    tags_expr: &TokenStream2,
) -> TokenStream2 {
    if components.skip_precondition.is_empty() {
        return TokenStream2::new();
    }
    let skip_handler = &components.skip_handler;
    let scenario_guard_instance = generate_scenario_guard_instance(tags_expr);
    quote! {
        if let ::core::option::Option::Some(__rstest_bdd_precondition_message) =
            __rstest_bdd_precondition_skip
        {
            let __rstest_bdd_allow_skipped: bool = #allow_expr;
            #scenario_guard_instance
            let mut __rstest_bdd_skipped: ::core::option::Option<
                ::core::option::Option<String>,
            > = ::core::option::Option::Some(__rstest_bdd_precondition_message);
            let __rstest_bdd_skipped_at: ::core::option::Option<usize> =
                ::core::option::Option::None;
            // The rejection has no step position, so the shared skip handler
            // must see an empty location table; the normal path declares the
            // populated table beside the step loop.
            const __RSTEST_BDD_STEP_LINES: &[::core::option::Option<u32>] = &[];
            #skip_handler
        }
    }
}

/// Emits the precondition binding, step declaration, and rejection branch.
pub(super) fn generate_precondition_prelude(
    components: &CodeComponents,
    allow_expr: &TokenStream2,
    tags_expr: &TokenStream2,
) -> TokenStream2 {
    let binding = &components.skip_precondition;
    let steps = &components.precondition_steps;
    let branch = generate_precondition_branch(components, allow_expr, tags_expr);
    quote! {
        #binding
        #steps
        #branch
    }
}
