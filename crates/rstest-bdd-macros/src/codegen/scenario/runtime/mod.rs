//! Helpers that generate the runtime scaffolding for scenario tests.

mod body;
mod case_policy;
mod generators;
mod harness;
#[cfg(test)]
mod tests;
mod types;

use body::wrap_scenario_block;
use case_policy::{CasePolicyLiterals, generate_case_policy};
use generators::{
    generate_async_step_executor,
    generate_async_step_executor_loop,
    generate_async_step_executor_loop_outline,
    generate_scenario_guard,
    generate_skip_extractor,
    generate_skip_handler,
    generate_step_executor,
    generate_step_executor_loop,
    generate_step_executor_loop_outline,
};
use harness::{HarnessAssemblyPaths, assemble_test_tokens_with_harness};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
pub(crate) use types::{
    CaseMetadata,
    OutlineTestTokensConfig,
    ProcessedSteps,
    ScenarioMetadata,
    TestTokensConfig,
};
use types::{
    CodeComponents,
    ScenarioLiterals,
    ScenarioLiteralsInput,
    ScenarioTokenInputs,
    TokenAssemblyContext,
};

use super::helpers::ProcessedStepTokens;
use crate::codegen::scenario::ScenarioReturnKind;
/// Common interface for scenario test configuration types.
pub(crate) trait ScenarioTestConfig {
    /// Generates the code components for this scenario type.
    fn generate_components(&self) -> CodeComponents;

    /// Returns the metadata shared by every scenario test configuration.
    fn metadata(&self) -> &ScenarioMetadata<'_>;

    /// Extracts the common scenario metadata fields.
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
            self.metadata.is_async,
            self.metadata.return_kind,
            &self.metadata.scope,
        )
    }

    fn metadata(&self) -> &ScenarioMetadata<'_> { &self.metadata }
}

impl ScenarioTestConfig for OutlineTestTokensConfig<'_> {
    fn generate_components(&self) -> CodeComponents {
        generate_code_components_outline(
            &self.all_rows_steps,
            self.metadata.is_async,
            self.metadata.return_kind,
            &self.metadata.scope,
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

/// Convert one tag list into string literals for generated tokens.
fn tag_literals(tags: &[String]) -> Vec<syn::LitStr> {
    tags.iter()
        .map(|tag| syn::LitStr::new(tag, proc_macro2::Span::call_site()))
        .collect()
}

/// Convert scenario metadata into literals embedded in generated test tokens.
///
/// A scenario with Examples carries one tag set and skip decision per row; one
/// without carries a single shared pair.
fn create_scenario_literals(input: ScenarioLiteralsInput<'_>) -> ScenarioLiterals {
    let feature_literal =
        syn::LitStr::new(input.feature_path.as_str(), proc_macro2::Span::call_site());
    let scenario_literal =
        syn::LitStr::new(input.scenario_name.as_str(), proc_macro2::Span::call_site());
    let scenario_line_literal = syn::LitInt::new(
        &input.scenario_line.to_string(),
        proc_macro2::Span::call_site(),
    );
    let case_policy = input.cases.map_or_else(
        || CasePolicyLiterals::Shared {
            tag_literals: tag_literals(input.tags),
            allow_literal: syn::LitBool::new(input.allow_skipped, proc_macro2::Span::call_site()),
        },
        |cases| CasePolicyLiterals::PerCase {
            tag_literals: cases.iter().map(|case| tag_literals(&case.tags)).collect(),
            allow_literals: cases
                .iter()
                .map(|case| syn::LitBool::new(case.allow_skipped, proc_macro2::Span::call_site()))
                .collect(),
        },
    );

    ScenarioLiterals {
        case_policy,
        feature_literal,
        scenario_literal,
        scenario_line_literal,
    }
}

/// Returns the common runtime components shared by regular and outline scenarios.
///
/// Extracts `step_executor`, `skip_extractor`, `scenario_guard`, and `skip_handler` to avoid
/// duplicating these generators in both `generate_code_components` and
/// `generate_code_components_outline`.
fn generate_common_components(
    is_async: bool,
    return_kind: ScenarioReturnKind,
    scope: &TokenStream2,
) -> (TokenStream2, TokenStream2, TokenStream2, TokenStream2) {
    let step_executor = if is_async {
        generate_async_step_executor(scope)
    } else {
        generate_step_executor(scope)
    };

    (
        step_executor,
        generate_skip_extractor(),
        generate_scenario_guard(),
        generate_skip_handler(return_kind),
    )
}

/// Generate the executor-loop components for a regular scenario.
fn generate_code_components(
    processed_steps: &ProcessedSteps,
    is_async: bool,
    return_kind: ScenarioReturnKind,
    scope: &TokenStream2,
) -> CodeComponents {
    let (step_executor, skip_extractor, scenario_guard, skip_handler) =
        generate_common_components(is_async, return_kind, scope);
    let ProcessedSteps {
        keyword_tokens,
        values,
        docstrings,
        tables,
    } = processed_steps;

    let step_executor_loop = if is_async {
        generate_async_step_executor_loop(keyword_tokens, values, docstrings, tables)
    } else {
        generate_step_executor_loop(keyword_tokens, values, docstrings, tables)
    };

    CodeComponents {
        step_executor,
        skip_extractor,
        scenario_guard,
        step_executor_loop,
        skip_handler,
    }
}

/// Assemble a generated test without harness delegation.
fn assemble_test_tokens(
    inputs: ScenarioTokenInputs<'_>,
    components: CodeComponents,
    context: TokenAssemblyContext<'_>,
) -> TokenStream2 {
    let ScenarioTokenInputs { literals, policy } = inputs;
    let TokenAssemblyContext {
        ctx_prelude,
        ctx_inserts,
        ctx_postlude,
        block,
    } = context;
    let ScenarioLiterals {
        case_policy: _case_policy,
        feature_literal,
        scenario_literal,
        scenario_line_literal,
    } = literals;

    let CodeComponents {
        step_executor,
        skip_extractor,
        scenario_guard,
        step_executor_loop,
        skip_handler,
    } = components;

    let path = crate::codegen::rstest_bdd_path();
    let policy_items = &policy.items;
    let policy_bindings = &policy.bindings;
    let tags_expr = &policy.tags_expr;
    quote! {
        const __RSTEST_BDD_FEATURE_PATH: &str = #feature_literal;
        const __RSTEST_BDD_SCENARIO_NAME: &str = #scenario_literal;
        const __RSTEST_BDD_SCENARIO_LINE: u32 = #scenario_line_literal;
        #policy_items
        #step_executor
        #skip_extractor
        #scenario_guard

        #policy_bindings
        #(#ctx_prelude)*
        let mut ctx = {
            let mut ctx = #path::StepContext::default();
            #(#ctx_inserts)*
            ctx
        };

        let mut __rstest_bdd_scenario_guard = __RstestBddScenarioReportGuard::new(
            __RSTEST_BDD_FEATURE_PATH,
            __RSTEST_BDD_SCENARIO_NAME,
            __RSTEST_BDD_SCENARIO_LINE,
            #tags_expr,
            __RSTEST_BDD_STEP_SCOPE,
        );
        let mut __rstest_bdd_skipped: Option<Option<String>> = None;
        let mut __rstest_bdd_skipped_at: Option<usize> = None;
        #step_executor_loop
        #skip_handler
        #(#ctx_postlude)*
        #block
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
    components: CodeComponents,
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

    let block_tokens = wrap_scenario_block(block, return_kind, is_async);
    let context =
        TokenAssemblyContext::new(&ctx_prelude, &ctx_inserts, &ctx_postlude, &block_tokens);
    let inputs = ScenarioTokenInputs {
        literals: &literals,
        policy: &policy,
    };

    if let Some((harness_path, harness_crate)) = harness {
        let harness = HarnessAssemblyPaths {
            harness_path,
            harness_crate,
        };
        assemble_test_tokens_with_harness(inputs, &components, context, harness)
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
        components,
        ctx_iterators,
        config.harness(),
    )
}

/// Generates code components for scenario outlines with per-row step substitution.
///
/// Unlike `generate_code_components`, which handles a single step array,
/// this function accepts a 2D array of processed steps (one set per Examples row)
/// and produces a loop executor that iterates over rows at runtime.
fn generate_code_components_outline(
    all_rows_steps: &[ProcessedStepTokens],
    is_async: bool,
    return_kind: ScenarioReturnKind,
    scope: &TokenStream2,
) -> CodeComponents {
    let (step_executor, skip_extractor, scenario_guard, skip_handler) =
        generate_common_components(is_async, return_kind, scope);
    let step_executor_loop = if is_async {
        generate_async_step_executor_loop_outline(all_rows_steps)
    } else {
        generate_step_executor_loop_outline(all_rows_steps)
    };

    CodeComponents {
        step_executor,
        skip_extractor,
        scenario_guard,
        step_executor_loop,
        skip_handler,
    }
}
