//! Helpers that generate the runtime scaffolding for scenario tests.
//!
//! The generated test is a thin adapter over the parser-neutral runner:
//! compile-time literals declare the scenario and its steps, one lowered
//! [`ScenarioPlan`] is built from them, and the runner call executes it. What
//! belongs at the macro boundary — rstest fixture setup and teardown, harness
//! selection, the Rust test's return shape, the precondition evaluation and
//! the final panic — stays here; what a step result means lives in the
//! runtime bridge.

mod body;
pub(super) mod case_policy;
mod components;
mod generators;
mod harness;
mod literals;
#[cfg(test)]
mod tests;
mod types;

use body::{BlockPlacement, wrap_scenario_block};
use case_policy::generate_case_policy;
use components::{ComponentConfig, generate_code_components, generate_code_components_outline};
use harness::{HarnessAssemblyPaths, assemble_test_tokens_with_harness};
use literals::{create_scenario_literals, generate_scenario_name_binding};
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

/// The pre-run declarations shared by every scenario shape.
///
/// These tokens name the scenario, select its case policy, bind the selected
/// row's steps and authored sources, build the failure-context reporting
/// value and the lowered plan, and evaluate the `skip_unless` precondition.
/// They run before the fixture prelude so a rejected precondition never
/// extracts a fixture or builds a harness.
struct PreRunPrelude<'a> {
    /// Compile-time feature path and scenario line constants.
    identity: TokenStream2,
    /// Policy item declarations (tag sets and per-case arrays).
    policy_items: &'a TokenStream2,
    /// The scenario display-name binding.
    name_binding: TokenStream2,
    /// The policy bindings selecting the case's skip permission and tags.
    policy_bindings: &'a TokenStream2,
    /// Step scope, static step data and source declarations.
    declarations: &'a TokenStream2,
    /// Per-case failure-context declarations.
    reporting_declarations: &'a TokenStream2,
    /// The selected row's step slice and authored sources.
    row_binding: &'a TokenStream2,
    /// The selected case's tags.
    tags_expr: &'a TokenStream2,
    /// The failure-context reporting value.
    reporting_binding: &'a TokenStream2,
    /// The lowered plan binding.
    plan_binding: &'a TokenStream2,
    /// The precondition predicate binding.
    precondition_binding: &'a TokenStream2,
    /// The precondition rejection branch.
    precondition_prelude: &'a TokenStream2,
}

impl PreRunPrelude<'_> {
    /// Render the pre-run declarations in order.
    fn tokens(&self) -> TokenStream2 {
        let path = crate::codegen::rstest_bdd_path();
        let Self {
            identity,
            policy_items,
            name_binding,
            policy_bindings,
            declarations,
            reporting_declarations,
            row_binding,
            tags_expr,
            reporting_binding,
            plan_binding,
            precondition_binding,
            precondition_prelude,
        } = self;
        quote! {
            #identity
            #policy_items
            #declarations
            #reporting_declarations
            #name_binding
            #policy_bindings
            #row_binding
            let __rstest_bdd_tags: #path::reporting::ScenarioTags = #tags_expr;
            #reporting_binding
            #plan_binding
            #precondition_binding
            #precondition_prelude
        }
    }
}

/// The runner call and user body shared by both scenario shapes.
struct RunAndBody<'a> {
    /// The context prelude: fixture setup evaluated before the run.
    ctx_prelude: &'a [TokenStream2],
    /// The context inserts: fixture registration inside the `StepContext`.
    ctx_inserts: &'a [TokenStream2],
    /// The context postlude: fixture re-extraction after the run.
    ctx_postlude: &'a [TokenStream2],
    /// The wrapped user block.
    block: &'a TokenStream2,
    /// The runner call for the scenario's execution shape.
    run_call: &'a TokenStream2,
    /// Return kind expected from the scenario body.
    return_kind: ScenarioReturnKind,
    /// Whether the pass recorder requires body completion before recording.
    complete_before_drop: bool,
}

impl RunAndBody<'_> {
    /// Render the run call and user body.
    ///
    /// The pass recorder is created after the runner call so a skip or a
    /// skipped step's early return leaves no pass record. The runner call
    /// returns whether the scenario may run its user body: a skip has already
    /// published its record and must return without running the postlude,
    /// the block or a pass record.
    ///
    /// An awaited scenario is a future a caller may drop at a suspension
    /// point, so it reports completion after the body returns normally and
    /// before the recorder drops; a blocking function cannot be abandoned and
    /// keeps the plain block. The awaited block is wrapped in
    /// `(async #block).await` by [`wrap_scenario_block`], so a diverging user
    /// block stays inside the async block and the completion call remains
    /// reachable.
    fn tokens(&self) -> TokenStream2 {
        let path = crate::codegen::rstest_bdd_path();
        let Self {
            ctx_prelude,
            ctx_inserts,
            ctx_postlude,
            block,
            run_call,
            return_kind,
            complete_before_drop,
        } = self;
        let return_tokens = if return_kind.is_fallible() {
            quote! { return Ok(()); }
        } else {
            quote! { return; }
        };
        // The awaited block is already wrapped by `wrap_scenario_block`, so a
        // diverging user block stays inside that wrapper and the completion
        // call remains reachable. Binding the outcome before the call then
        // reporting it as the tail keeps the call in tail position.
        let block_tail = if *complete_before_drop {
            quote! {
                let __rstest_bdd_scenario_outcome = #block;
                __rstest_bdd_pass_recorder.complete(__rstest_bdd_scenario_outcome)
            }
        } else {
            quote! { #block }
        };
        quote! {
            #(#ctx_prelude)*
            let mut ctx = {
                let mut ctx = #path::StepContext::default();
                #(#ctx_inserts)*
                ctx
            };
            let mut __rstest_bdd_scope = #path::runner::ScenarioScope::new(&mut ctx);
            if !#run_call {
                #return_tokens
            }
            let __rstest_bdd_pass_recorder =
                #path::__macro_support::PassRecorder::new(__rstest_bdd_plan, #complete_before_drop);
            #(#ctx_postlude)*
            #block_tail
        }
    }
}

/// Assemble a generated test without harness delegation.
fn assemble_test_tokens(
    inputs: ScenarioTokenInputs<'_>,
    components: &CodeComponents,
    context: TokenAssemblyContext<'_>,
) -> TokenStream2 {
    let ScenarioTokenInputs { literals, policy } = inputs;
    let TokenAssemblyContext {
        ctx_prelude,
        ctx_inserts,
        ctx_postlude,
        block,
        complete_before_drop,
    } = context;
    let name_binding = generate_scenario_name_binding(literals);
    let ScenarioLiterals {
        case_policy: _case_policy,
        feature_literal,
        declaration_name_literal: _declaration_name_literal,
        display_name_literals: _display_name_literals,
        scenario_line_literal,
    } = literals;

    let identity = quote! {
        const __RSTEST_BDD_FEATURE_PATH: &str = #feature_literal;
        const __RSTEST_BDD_SCENARIO_LINE: u32 = #scenario_line_literal;
    };
    let prelude = PreRunPrelude {
        identity,
        policy_items: &policy.items,
        name_binding,
        policy_bindings: &policy.bindings,
        declarations: &components.declarations,
        reporting_declarations: &components.reporting_declarations,
        row_binding: &components.row_binding,
        tags_expr: &policy.tags_expr,
        reporting_binding: &components.reporting_binding,
        plan_binding: &components.plan_binding,
        precondition_binding: &components.precondition_binding,
        precondition_prelude: &components.precondition_prelude,
    };
    let prelude_tokens = prelude.tokens();
    let run_and_body = RunAndBody {
        ctx_prelude,
        ctx_inserts,
        ctx_postlude,
        block,
        run_call: &components.run_call,
        return_kind: components.return_kind,
        complete_before_drop,
    };
    let run_tokens = run_and_body.tokens();

    quote! {
        #prelude_tokens
        #run_tokens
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
    let context = TokenAssemblyContext::new(
        &ctx_prelude,
        &ctx_inserts,
        &ctx_postlude,
        &block_tokens,
        complete_before_drop,
    );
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
