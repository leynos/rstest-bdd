//! Component assembly shared by regular and outline scenario shapes.
//!
//! This module translates scenario metadata and processed steps into the
//! static declarations and bridge calls the token assemblers embed. Generated
//! code declares its steps, builds one lowered plan, reports a failure context,
//! and calls the runner; it contains no result classification, skip handler or
//! report guard. Keeping assembly separate from token assembly leaves both
//! modules within the repository's source budget.

use proc_macro2::TokenStream as TokenStream2;

use super::{
    generators::{
        RunShape,
        generate_outline_plan_declarations,
        generate_outline_row_binding,
        generate_plan_binding,
        generate_precondition_prelude,
        generate_regular_plan_declarations,
        generate_regular_row_binding,
        generate_reporting_binding,
        generate_reporting_declarations,
        generate_run_call,
        generate_skip_precondition_binding,
    },
    types::{CodeComponents, ProcessedSteps, ScenarioMetadata},
};
use crate::codegen::scenario::{ScenarioReturnKind, helpers::ProcessedStepTokens};

/// Shared execution settings for the regular and outline component generators.
pub(super) struct ComponentConfig<'a> {
    /// How the scenario drives its plan.
    run_shape: RunShape,
    /// Return shape expected from the scenario body.
    return_kind: ScenarioReturnKind,
    /// Closed step-library scope.
    scope: &'a TokenStream2,
    /// Optional precondition guard.
    skip_unless: Option<&'a syn::Path>,
    /// Name of the owning `Rule:`, when the scenario is rule-owned.
    rule_name: Option<&'a str>,
    /// Rendered example pairs per outline case, in case order.
    example_pairs: Option<&'a [String]>,
}

impl<'config> ComponentConfig<'config> {
    /// Project the shared settings from scenario metadata.
    pub(super) fn from_metadata(metadata: &'config ScenarioMetadata<'_>) -> Self {
        Self {
            run_shape: RunShape::for_scenario(metadata.is_async, metadata.harness.is_some()),
            return_kind: metadata.return_kind,
            scope: &metadata.scope,
            skip_unless: metadata.skip_unless,
            rule_name: metadata.rule_name,
            example_pairs: metadata.example_pairs.as_deref(),
        }
    }
}

/// Assemble the body-part tokens for one scenario shape.
fn assemble_components(config: &ComponentConfig<'_>, parts: ShapeParts) -> CodeComponents {
    let ShapeParts {
        declarations,
        row_binding,
    } = parts;
    let has_example_pairs = config.example_pairs.is_some();
    CodeComponents {
        declarations,
        row_binding,
        reporting_declarations: generate_reporting_declarations(config.example_pairs),
        reporting_binding: generate_reporting_binding(config.rule_name, has_example_pairs),
        plan_binding: generate_plan_binding(),
        run_call: generate_run_call(config.run_shape),
        precondition_binding: generate_skip_precondition_binding(config.skip_unless),
        precondition_prelude: generate_precondition_prelude(
            config.skip_unless.is_some(),
            config.return_kind,
        ),
        return_kind: config.return_kind,
    }
}

/// The shape-specific declarations passed to [`assemble_components`].
struct ShapeParts {
    /// Step scope and static step data.
    declarations: TokenStream2,
    /// Binds `__rstest_bdd_steps` and `__rstest_bdd_step_sources`.
    row_binding: TokenStream2,
}

/// Generate the static declarations and bridge calls for a regular scenario.
pub(super) fn generate_code_components(
    processed_steps: &ProcessedSteps,
    config: &ComponentConfig<'_>,
) -> CodeComponents {
    let ProcessedSteps {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_lines,
        step_sources,
    } = processed_steps;
    assemble_components(
        config,
        ShapeParts {
            declarations: generate_regular_plan_declarations(
                keyword_tokens,
                values,
                docstrings,
                tables,
                step_lines,
                step_sources,
                config.scope,
            ),
            row_binding: generate_regular_row_binding(),
        },
    )
}

/// Generate the static declarations and bridge calls for an outline scenario.
///
/// The selected row's step slice and authored sources are bound at runtime
/// from the per-row `const` arrays by the hidden case index.
pub(super) fn generate_code_components_outline(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
    config: &ComponentConfig<'_>,
) -> CodeComponents {
    assemble_components(
        config,
        ShapeParts {
            declarations: generate_outline_plan_declarations(
                all_rows_steps,
                step_lines,
                config.scope,
            ),
            row_binding: generate_outline_row_binding(),
        },
    )
}
