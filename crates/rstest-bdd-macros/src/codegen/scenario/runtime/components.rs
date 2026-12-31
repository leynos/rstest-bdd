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
        StepDataSlices,
        generate_failure_handler,
        generate_scenario_guard,
        generate_skip_extractor,
        generate_skip_handler,
        generate_skip_precondition_binding,
        generate_step_declarations,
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
    /// Return shape expected from the scenario body.
    return_kind: ScenarioReturnKind,
}

/// The shape-specific pieces a regular or outline scenario adds to the common
/// runtime components.
struct LoopComponents {
    /// Step rows declared for the generated step loop.
    step_declarations: TokenStream2,
    /// The generated step loop itself.
    step_executor_loop: TokenStream2,
    /// Step rows declared for the `skip_unless` precondition, when present.
    precondition_steps: TokenStream2,
    /// The generated failure handler that publishes and panics.
    failure_handler: TokenStream2,
}

impl CommonComponents {
    /// Assemble the final bundle with the shape's step loop and steps declaration.
    fn with_loop(self, loop_parts: LoopComponents) -> CodeComponents {
        let LoopComponents {
            step_declarations,
            step_executor_loop,
            precondition_steps,
            failure_handler,
        } = loop_parts;
        CodeComponents {
            step_executor: self.step_executor,
            skip_extractor: self.skip_extractor,
            scenario_guard: self.scenario_guard,
            step_declarations,
            step_executor_loop,
            skip_handler: self.skip_handler,
            skip_precondition: self.skip_precondition,
            return_kind: self.return_kind,
            precondition_steps,
            failure_handler,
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
        return_kind: config.return_kind,
    }
}

/// Declares the regular scenario's steps outside the harness closure.
///
/// The harness precondition evaluates before the adapter closure, so it needs
/// its own declarations of the step rows in that outer scope. The closure body
/// declares its own shadowed copies for the loop.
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
        step_lines,
        ..
    } = processed_steps;
    quote! {
        let __rstest_bdd_steps: &[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>, Option<u32>)] =
            &[#((#keyword_tokens, #values, #docstrings, #tables, #step_lines)),*];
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
    } = processed_steps;
    let guard_with_skip = config.skip_unless.is_some();
    let declarations = generate_step_declarations(
        StepDataSlices {
            keyword_tokens,
            values,
            docstrings,
            tables,
            step_lines,
            step_sources,
        },
        config.failure,
    );
    let step_executor_loop =
        generate_step_executor_loop(&config.driver.step_call(), guard_with_skip);
    let failure_handler = generate_failure_handler(config.failure, false);
    let precondition_steps = generate_precondition_steps(processed_steps, config.skip_unless);

    common.with_loop(LoopComponents {
        step_declarations: declarations,
        step_executor_loop,
        precondition_steps,
        failure_handler,
    })
}

/// Generates code components for scenario outlines with per-row step substitution.
///
/// Unlike `generate_code_components`, which handles a single step array,
/// this function accepts a 2D array of processed steps (one set per Examples
/// row) and produces a loop executor that iterates over rows at runtime.
pub(super) fn generate_code_components_outline(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
    config: &ComponentConfig<'_>,
) -> CodeComponents {
    let common = generate_common_components(config);
    let guard_with_skip = config.skip_unless.is_some();
    let declarations = super::generators::generate_outline_step_declarations(
        all_rows_steps,
        step_lines,
        config.failure,
    );
    let step_executor_loop =
        generate_step_executor_loop_outline(&config.driver.step_call(), guard_with_skip);
    let failure_handler = generate_failure_handler(config.failure, true);
    let precondition_steps = if config.skip_unless.is_some() {
        super::generators::generate_outline_steps_declaration(all_rows_steps, step_lines)
    } else {
        TokenStream2::new()
    };

    common.with_loop(LoopComponents {
        step_declarations: declarations,
        step_executor_loop,
        precondition_steps,
        failure_handler,
    })
}

/// Emits the precondition binding and plan/publish branch.
///
/// The branch builds the plan the scenario's guard and loop already declared
/// and hands a rejection to the runtime precondition bridge. It runs before
/// fixtures and any harness adapter are constructed.
pub(super) fn generate_precondition_prelude(
    components: &CodeComponents,
    allow_expr: &TokenStream2,
    tags_expr: &TokenStream2,
) -> TokenStream2 {
    super::generators::generate_precondition_prelude(
        &components.skip_precondition,
        tags_expr,
        allow_expr,
        components.return_kind,
    )
}
