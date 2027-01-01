//! Helpers that generate the runtime scaffolding for scenario tests.
//!
//! The generated test is a thin adapter over the parser-neutral runner:
//! compile-time literals declare the scenario and its steps, one lowered
//! [`ScenarioPlan`] is built from them, and the runner call executes it. What
//! belongs at the macro boundary — rstest fixture setup and teardown, harness
//! selection, the Rust test's return shape, the precondition evaluation and
//! the final panic — stays here; what a step result means lives in the
//! runtime bridge.

mod assembly;
mod body;
pub(super) mod case_policy;
mod components;
mod generators;
mod harness;
mod literals;
#[cfg(test)]
mod tests;
mod types;

use assembly::assemble_test_tokens;
use body::{BlockPlacement, wrap_scenario_block};
use case_policy::generate_case_policy;
use components::{ComponentConfig, generate_code_components, generate_code_components_outline};
use harness::{HarnessAssemblyPaths, assemble_test_tokens_with_harness};
use literals::create_scenario_literals;
use proc_macro2::TokenStream as TokenStream2;
pub(crate) use types::{
    CaseMetadata,
    OutlineTestTokensConfig,
    ProcessedSteps,
    ScenarioMetadata,
    TestTokensConfig,
};
use types::{CodeComponents, ScenarioLiteralsInput, ScenarioTokenInputs, TokenAssemblyContext};

use crate::codegen::scenario::ScenarioReturnKind;

/// Common interface for scenario test configuration types.
pub(crate) trait ScenarioTestConfig {
    /// Generates the code components for this scenario type.
    fn generate_components(&self) -> CodeComponents;

    /// Returns the metadata shared by every scenario test configuration.
    fn metadata(&self) -> &ScenarioMetadata<'_>;

    /// Extracts the common scenario metadata fields.
    ///
    /// The per-row display names are drawn from the same `cases` array that
    /// carries each row's tags and skip policy, so the rendered titles and the
    /// reporting metadata cannot disagree about which row ran.
    fn literals_input(&self) -> ScenarioLiteralsInput<'_> { self.metadata().literals_input() }

    /// Returns the test function block.
    fn block(&self) -> &syn::Block { self.metadata().block }

    /// Returns the return kind for the scenario body.
    fn return_kind(&self) -> ScenarioReturnKind { self.metadata().return_kind }

    /// Whether the scenario runs asynchronously.
    fn is_async(&self) -> bool { self.metadata().is_async }

    /// Returns the harness type and its pre-resolved base API path.
    fn harness(&self) -> Option<(&syn::Path, &TokenStream2)> {
        self.metadata()
            .harness
            .zip(self.metadata().harness_api_path.as_ref())
    }
}

impl ScenarioTestConfig for TestTokensConfig<'_> {
    fn generate_components(&self) -> CodeComponents {
        generate_code_components(
            &self.processed_steps,
            &ComponentConfig::from_metadata(&self.metadata),
        )
    }

    fn metadata(&self) -> &ScenarioMetadata<'_> { &self.metadata }
}

impl ScenarioTestConfig for OutlineTestTokensConfig<'_> {
    fn generate_components(&self) -> CodeComponents {
        generate_code_components_outline(
            &self.all_rows_steps,
            &self.step_lines,
            &ComponentConfig::from_metadata(&self.metadata),
        )
    }

    fn metadata(&self) -> &ScenarioMetadata<'_> { &self.metadata }
}

/// Context token stream iterators for test generation.
pub(super) struct ContextIterators<P, I, Q>
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    /// Tokens emitted before the generated test body.
    pub prelude: P,
    /// Tokens inserted into the generated test body.
    pub inserts: I,
    /// Tokens emitted after the generated test body.
    pub postlude: Q,
}

impl<P, I, Q> ContextIterators<P, I, Q>
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    /// Group the three context token iterators for one generation pass.
    pub fn new(prelude: P, inserts: I, postlude: Q) -> Self {
        Self {
            prelude,
            inserts,
            postlude,
        }
    }
}

/// Assembles test tokens using the provided components and configuration.
///
/// This helper consolidates the common pipeline shared by regular and outline
/// test token generation: collecting context iterators, creating literals,
/// and assembling the final token stream. When a harness adapter is specified,
/// delegates to `assemble_test_tokens_with_harness` instead.
fn assemble_test_tokens_with_context<P, I, Q>(
    literals_input: ScenarioLiteralsInput<'_>,
    block: &syn::Block,
    return_kind: ScenarioReturnKind,
    is_async: bool,
    components: &CodeComponents,
    ctx_iterators: ContextIterators<P, I, Q>,
    harness: Option<(&syn::Path, &TokenStream2)>,
) -> TokenStream2
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    let ctx_prelude: Vec<_> = ctx_iterators.prelude.collect();
    let ctx_inserts: Vec<_> = ctx_iterators.inserts.collect();
    let ctx_postlude: Vec<_> = ctx_iterators.postlude.collect();

    let literals = create_scenario_literals(literals_input);
    let path = crate::codegen::rstest_bdd_path();
    // Resolve the tag and skip-policy tokens once, before the plain/harness
    // branch, so both runtime assemblies consume the same values.
    let policy = generate_case_policy(&literals.case_policy, &path);

    let placement = BlockPlacement::for_scenario(is_async, harness.is_some());
    let block_tokens = wrap_scenario_block(block, return_kind, placement);
    let complete_before_drop = placement == BlockPlacement::AsyncFunction;
    let context = TokenAssemblyContext {
        ctx_prelude: &ctx_prelude,
        ctx_inserts: &ctx_inserts,
        ctx_postlude: &ctx_postlude,
        block: &block_tokens,
        complete_before_drop,
    };
    let inputs = ScenarioTokenInputs {
        literals: &literals,
        policy: &policy,
    };

    if let Some((harness_path, harness_crate)) = harness {
        let harness = HarnessAssemblyPaths {
            harness_path,
            harness_crate,
        };
        assemble_test_tokens_with_harness(inputs, components, context, harness)
    } else {
        assemble_test_tokens(inputs, components, context)
    }
}

/// Generates test tokens for any scenario configuration.
pub(crate) fn generate_test_tokens<P, I, Q>(
    config: &impl ScenarioTestConfig,
    ctx_iterators: ContextIterators<P, I, Q>,
) -> TokenStream2
where
    P: Iterator<Item = TokenStream2>,
    I: Iterator<Item = TokenStream2>,
    Q: Iterator<Item = TokenStream2>,
{
    let components = config.generate_components();
    assemble_test_tokens_with_context(
        config.literals_input(),
        config.block(),
        config.return_kind(),
        config.is_async(),
        &components,
        ctx_iterators,
        config.harness(),
    )
}
