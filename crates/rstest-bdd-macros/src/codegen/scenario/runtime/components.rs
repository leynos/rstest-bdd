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
        StepDataSlices,
        generate_outline_steps_declaration,
        generate_scenario_guard,
        generate_skip_extractor,
        generate_skip_handler,
        generate_skip_precondition_apply,
        generate_skip_precondition_binding,
        generate_step_executor_loop,
        generate_step_executor_loop_outline,
    },
    types::{CodeComponents, ProcessedSteps},
};
use crate::codegen::scenario::{ScenarioReturnKind, helpers::ProcessedStepTokens};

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
    /// Plain-assembly application of the precondition binding.
    precondition_apply: TokenStream2,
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
            precondition_apply: self.precondition_apply,
            precondition_steps,
        }
    }
}

/// Returns the common runtime components shared by regular and outline scenarios.
///
/// Extracts `step_executor`, `skip_extractor`, `scenario_guard`, and
/// `skip_handler` to avoid duplicating these generators in both
/// `generate_code_components` and `generate_code_components_outline`.
fn generate_common_components(
    driver: StepDriver<'_>,
    return_kind: ScenarioReturnKind,
    scope: &TokenStream2,
    skip_unless: Option<&syn::Path>,
) -> CommonComponents {
    CommonComponents {
        step_executor: driver.step_executor(scope),
        skip_extractor: generate_skip_extractor(),
        scenario_guard: generate_scenario_guard(driver.pass_recording()),
        skip_handler: generate_skip_handler(return_kind),
        skip_precondition: generate_skip_precondition_binding(skip_unless),
        precondition_apply: generate_skip_precondition_apply(skip_unless),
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
    } = processed_steps;
    // The slice element types are explicit: the precondition branch reads only
    // the keyword and text, so the `None` docstring and table literals would
    // otherwise leave their `Option` payloads unconstrained.
    quote! {
        let __rstest_bdd_steps: &[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>)] =
            &[#((#keyword_tokens, #values, #docstrings, #tables)),*];
    }
}

/// Generate the executor-loop components for a regular scenario.
pub(super) fn generate_code_components(
    processed_steps: &ProcessedSteps,
    driver: StepDriver<'_>,
    return_kind: ScenarioReturnKind,
    scope: &TokenStream2,
    skip_unless: Option<&syn::Path>,
) -> CodeComponents {
    let common = generate_common_components(driver, return_kind, scope, skip_unless);
    let ProcessedSteps {
        keyword_tokens,
        values,
        docstrings,
        tables,
    } = processed_steps;
    let guard_with_skip = skip_unless.is_some();
    let step_executor_loop = generate_step_executor_loop(
        &driver.step_call(),
        StepDataSlices {
            keyword_tokens,
            values,
            docstrings,
            tables,
        },
        guard_with_skip,
    );
    let precondition_steps = generate_precondition_steps(processed_steps, skip_unless);

    common.with_loop(step_executor_loop, precondition_steps)
}

/// Generates code components for scenario outlines with per-row step substitution.
///
/// Unlike `generate_code_components`, which handles a single step array,
/// this function accepts a 2D array of processed steps (one set per Examples
/// row) and produces a loop executor that iterates over rows at runtime.
pub(super) fn generate_code_components_outline(
    all_rows_steps: &[ProcessedStepTokens],
    driver: StepDriver<'_>,
    return_kind: ScenarioReturnKind,
    scope: &TokenStream2,
    skip_unless: Option<&syn::Path>,
) -> CodeComponents {
    let common = generate_common_components(driver, return_kind, scope, skip_unless);
    let guard_with_skip = skip_unless.is_some();
    let step_executor_loop = generate_step_executor_loop_outline(
        &driver.step_call(),
        all_rows_steps,
        guard_with_skip,
    );
    let precondition_steps = if skip_unless.is_some() {
        generate_outline_steps_declaration(all_rows_steps)
    } else {
        TokenStream2::new()
    };

    common.with_loop(step_executor_loop, precondition_steps)
}
