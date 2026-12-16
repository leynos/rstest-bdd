//! Code generation for scenario tests.
//!
//! This module coordinates code generation for a BDD scenario or outline across
//! eight focused sub-modules:
//!
//! - [`adapters`] — resolves adapter APIs and fallback diagnostics once per expansion boundary.
//! - [`boundary`] — applies shared adapter decisions at the macro-expansion boundary.
//! - [`domain`] — shared types for steps, examples, and docstrings.
//! - [`emit`] — the metadata projection and item assembler shared by both scenario shapes.
//! - [`helpers`] — step-processing utilities and case-attribute generators.
//! - [`metadata`] — feature-path and scenario-name wrappers for generated code.
//! - [`runtime`] — async wrapper and harness-orchestrated runtime tokens.
//! - [`test_attrs`] — ADR-0008 attribute-policy resolution, translating harness and runtime-mode
//!   hints into the correct set of test attributes (`#[rstest::rstest]`, `#[tokio::test]`,
//!   `#[gpui::test]`).
//!
//! The crate-internal entry point is [`generate_scenario_code`], which resolves
//! adapter API paths once, projects the shared metadata, and then dispatches to
//! the regular or outline assembly path. [`emit_scenario_test`] wraps the
//! finished body in the item both paths share.

use std::borrow::Cow;

use proc_macro2::TokenStream as TokenStream2;
use rstest_bdd_patterns::find_outline_placeholders;

mod adapters;

mod boundary;

mod domain;

mod emit;

mod helpers;

mod metadata;

mod outline;

mod runtime;

mod skip;

pub(crate) use self::skip::scenario_allows_skip;

pub(crate) mod test_attrs;

use adapters::resolve_scenario_adapters;
pub(crate) use domain::*;
use emit::{ScenarioEmit, emit_scenario_test, scenario_metadata};
pub(crate) use helpers::process_steps;
#[cfg(test)]
pub(crate) use helpers::{generate_indexed_case_attrs, process_steps_substituted};
pub(crate) use metadata::{FeaturePath, ScenarioName};
use outline::assemble_outline_scenario;
use runtime::{
    ContextIterators,
    ProcessedSteps,
    ScenarioMetadata,
    TestTokensConfig,
    generate_test_tokens,
};

pub(crate) use crate::macros::scenarios::ScenariosRuntimeMode as RuntimeMode;
use crate::{
    macros::scenarios::ScenariosTestAttributeHint as TestAttributeHint,
    parsing::examples::ExampleTable,
};

/// Return kinds supported by scenario bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScenarioReturnKind {
    /// The scenario body returns no value.
    Unit,
    /// The scenario body returns `Result<(), E>`.
    ResultUnit,
}

impl ScenarioReturnKind {
    /// Whether generated code must propagate a scenario-body error.
    pub(crate) fn is_fallible(self) -> bool { matches!(self, Self::ResultUnit) }
}

/// Configuration for generating code for a single scenario test.
pub(crate) struct ScenarioConfig<'a> {
    /// Attributes on the annotated function.
    pub(crate) attrs: &'a [syn::Attribute],
    /// Visibility of the function.
    pub(crate) vis: &'a syn::Visibility,
    /// Signature of the function.
    pub(crate) sig: &'a syn::Signature,
    /// Function body.
    pub(crate) block: &'a syn::Block,
    /// Fully qualified feature file path.
    pub(crate) feature_path: FeaturePath,
    /// Name of the scenario.
    pub(crate) scenario_name: ScenarioName,
    /// Name of the owning `Rule:`, when the scenario is rule-owned.
    pub(crate) rule_name: Option<&'a str>,
    /// Steps in the scenario.
    pub(crate) steps: Vec<crate::parsing::feature::ParsedStep>,
    /// One-based source line for each entry in `steps`, in the same order.
    ///
    /// Kept beside the generated invocation so placeholder substitution and
    /// row filtering cannot change a step's origin. `None` means the parser
    /// recorded no usable position.
    pub(crate) step_lines: Vec<Option<u32>>,
    /// Examples table for scenario outlines.
    pub(crate) examples: Option<crate::parsing::examples::ExampleTable>,
    /// Line number where the scenario is declared in the feature file.
    pub(crate) line: u32,
    /// Scenario-wide skip permission, as computed from `tags`.
    ///
    /// `scenario_metadata` derives an outline row's permission from that row's
    /// effective tags instead; this value therefore decides the shared case
    /// only, and is compared against `tags` there to keep the two in step.
    pub(crate) allow_skipped: bool,
    /// Tags inherited from the feature and scenario declarations.
    pub(crate) tags: &'a [String],
    /// Runtime mode for test execution (sync or async/Tokio).
    pub(crate) runtime: RuntimeMode,
    /// Runtime mode used when resolving generated test attributes.
    pub(crate) attribute_runtime: RuntimeMode,
    /// Return shape expected from the scenario body.
    pub(crate) return_kind: ScenarioReturnKind,
    /// Optional harness adapter type path for compile-time trait assertion.
    pub(crate) harness: Option<&'a syn::Path>,
    /// Optional attribute policy type path for compile-time trait assertion.
    pub(crate) attributes: Option<&'a syn::Path>,
    /// Optional `fn() -> Result<(), E>` precondition evaluated before any step.
    pub(crate) skip_unless: Option<&'a syn::Path>,
    /// Whether this expansion emits a plain callable function instead of a
    /// test. Callable emission skips every generated test attribute and the
    /// GPUI return adaptation while keeping the shared runner.
    pub(crate) is_callable: bool,
    /// Boundary resolution; direct code-generation tests may use the pure local resolver.
    pub(crate) resolutions: Option<&'a crate::codegen::SharedPolicyDiagnostics>,
    /// Boundary tokens for `#[scenario]`; `scenarios!` emits around its module.
    pub(crate) fallback_diagnostics: Option<&'a TokenStream2>,
    /// Closed step-library scope emitted into the executor.
    pub(crate) scope: TokenStream2,
}

/// Configuration for context iterators in scenario code generation.
pub(crate) struct ContextConfig<P, I, Q> {
    /// Tokens emitted before the generated scenario body.
    pub(crate) prelude: P,
    /// Tokens inserted into the generated scenario body.
    pub(crate) inserts: I,
    /// Tokens emitted after the generated scenario body.
    pub(crate) postlude: Q,
}

/// Returns whether `text` references a declared Examples header.
fn text_references_headers(text: &str, headers: &[String]) -> bool {
    !find_outline_placeholders(text, headers).is_empty()
}

/// Checks if any step content references a declared Examples header.
///
/// Undeclared angle-bracket text is literal, so it does not select the
/// substitution path. An outline whose content has no references keeps the
/// regular step-processing path and still emits one case per Examples row.
/// Because each block owns its headers, the check covers the union of all
/// blocks' headers, and substitution later resolves each row against its own.
fn steps_reference_any_headers(
    steps: &[crate::parsing::feature::ParsedStep],
    examples: &ExampleTable,
) -> bool {
    examples.blocks.iter().any(|block| {
        steps.iter().any(|step| {
            text_references_headers(&step.text, &block.headers)
                || step
                    .docstring
                    .as_deref()
                    .is_some_and(|docstring| text_references_headers(docstring, &block.headers))
                || step.table.as_ref().is_some_and(|table| {
                    table.iter().any(|row| {
                        row.iter()
                            .any(|cell| text_references_headers(cell, &block.headers))
                    })
                })
        })
    })
}

/// The shape-specific materials for one generated scenario item.
pub(super) struct ScenarioItem<'a> {
    /// The test signature, with any shape-specific parameters inserted.
    pub(super) signature: Cow<'a, syn::Signature>,
    /// Attributes generated once per Examples row.
    pub(super) case_attrs: Vec<TokenStream2>,
    /// The generated test body.
    pub(super) body: TokenStream2,
}

/// Generate the runtime test for a single scenario.
///
/// Both scenario shapes share this assembly path: the harness rejection, the
/// adapter resolution, the metadata projection, and the final item emission
/// happen once here. Only step processing, case attributes, and the hidden
/// case-index parameter differ, and those live in the two `assemble_*`
/// functions.
pub(crate) fn generate_scenario_code(
    config: &ScenarioConfig<'_>,
    ctx_prelude: impl Iterator<Item = TokenStream2>,
    ctx_inserts: impl Iterator<Item = TokenStream2>,
    ctx_postlude: impl Iterator<Item = TokenStream2>,
) -> TokenStream2 {
    if let Some(rejection) = reject_async_harness(config) {
        return rejection;
    }

    let adapters = resolve_scenario_adapters(config);
    let resolutions = adapters.resolutions.as_ref();
    let metadata = scenario_metadata(
        config,
        resolutions
            .harness
            .as_ref()
            .map(|resolution| resolution.api_path.clone()),
    );
    let ctx = ContextConfig {
        prelude: ctx_prelude,
        inserts: ctx_inserts,
        postlude: ctx_postlude,
    };

    // Every Examples-bearing scenario with at least one surviving row runs
    // through the outline path, even when its steps reference no declared
    // header: each generated case needs its own tag set and skip policy, and
    // that requires the hidden case index. Whether the rows share one step
    // table or get a substituted table each is decided inside the outline
    // assembly. A header-only (or all-blank) table has no cases to index, so
    // it keeps the regular single-test shape; otherwise the generated
    // `#[rstest]` would carry a case-index parameter with no `#[case]` to
    // bind it.
    // The title-only repro needs no extra condition here: a scenario whose
    // only placeholder is in the title still has Examples rows, so it already
    // takes the outline path and renders each row's title there.
    let outline_examples = config
        .examples
        .as_ref()
        .filter(|examples| examples.has_cases());

    let item = match outline_examples {
        Some(examples) => match assemble_outline_scenario(config, examples, metadata, ctx) {
            Ok(item) => item,
            Err(error) => return error,
        },
        None => assemble_regular_scenario(config, metadata, ctx),
    };

    let ScenarioItem {
        mut signature,
        case_attrs,
        body,
    } = item;
    emit_scenario_test(
        config,
        &mut signature,
        ScenarioEmit {
            resolutions,
            case_attrs: &case_attrs,
            body,
        },
    )
}

/// Reject unsupported combinations of a harness and an async scenario.
///
/// Exposed so the expansion boundary can decide it before either channel
/// emits a warning: an error must not arrive beside a diagnostic about the
/// same configuration (decision D9).
pub(crate) fn reject_async_harness_error() -> TokenStream2 {
    let err = syn::Error::new(
        proc_macro2::Span::call_site(),
        concat!(
            "combining `harness` with `async fn` scenarios is not supported; use a synchronous ",
            "scenario function with `TokioHarness` instead (the harness provides the Tokio runtime ",
            "for step functions)",
        ),
    );
    err.into_compile_error()
}

/// Reject unsupported combinations of a harness and an async scenario.
fn reject_async_harness(config: &ScenarioConfig<'_>) -> Option<TokenStream2> {
    if config.harness.is_none() || !config.runtime.is_async() {
        return None;
    }

    let err = syn::Error::new(
        proc_macro2::Span::call_site(),
        concat!(
            "combining `harness` with `async fn` scenarios is not supported; use a synchronous ",
            "scenario function with `TokioHarness` instead (the harness provides the Tokio runtime ",
            "for step functions)",
        ),
    );
    Some(err.into_compile_error())
}

/// Assemble the body, signature, and case attributes for a regular scenario.
///
/// A regular scenario consumes its parsed steps directly. Its signature is
/// borrowed unchanged, because it gains no hidden parameters.
fn assemble_regular_scenario<'a, P, I, Q>(
    config: &'a ScenarioConfig<'_>,
    metadata: ScenarioMetadata<'a>,
    ctx: ContextConfig<P, I, Q>,
) -> ScenarioItem<'a>
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    let processed_steps = process_steps(&config.steps);
    debug_assert_eq!(processed_steps.keyword_tokens.len(), config.steps.len());
    let step_lines = helpers::process_step_lines(&config.step_lines);
    debug_assert_eq!(
        step_lines.len(),
        config.steps.len(),
        "every generated step must carry exactly one source line",
    );
    let test_config = TestTokensConfig {
        processed_steps: ProcessedSteps::from_tokens(processed_steps, step_lines),
        metadata,
    };
    // Only a scenario with no Examples reaches this path, and one whose table
    // has no surviving row emits no cases at all; either way there is no case
    // index to bind, so no per-row attributes are generated here.
    let case_attrs = Vec::new();
    let body = generate_test_tokens(
        &test_config,
        ContextIterators::new(ctx.prelude, ctx.inserts, ctx.postlude),
    );

    ScenarioItem {
        signature: Cow::Borrowed(config.sig),
        case_attrs,
        body,
    }
}

#[cfg(test)]
mod tests;
