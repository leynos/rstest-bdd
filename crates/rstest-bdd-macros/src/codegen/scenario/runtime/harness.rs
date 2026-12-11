//! Token assembly for harness-delegated scenario execution.
//!
//! When a harness adapter type is specified via the `harness` parameter, the
//! runtime portion of the test (context setup, step executor loop, skip
//! handler, postlude, and user block) is wrapped in an async scenario body
//! passed to `HarnessAdapter::run()`. A `skip_unless` precondition is
//! evaluated before the adapter is constructed, so a rejected scenario never
//! initializes it. The harness decides how that body is driven: a harness that
//! awaits it runs each step through its native async handler, and one that
//! drives it synchronously runs each step through its synchronous handler.
//! Item definitions (constants, inner functions, structs) remain outside the
//! body because they are Rust items visible by name resolution, not captured
//! variables.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    generators::generate_scenario_guard_instance,
    types::{CodeComponents, ScenarioLiterals, TokenAssemblyContext},
};

/// Generates the const/static metadata declarations and item definitions
/// (step executor, skip extractor, scenario guard) that live outside the
/// runner closure.
fn generate_metadata_constants(
    literals: &ScenarioLiterals,
    components: &CodeComponents,
    path: &TokenStream2,
) -> TokenStream2 {
    // Deliberately exhaustive (no `..` rest): a future field addition to
    // `ScenarioLiterals` must be a hard error here, not a silent omission
    // (ExecPlan Milestone 6). `allow_literal` is unused by this assembler —
    // the harness accepts the scenario's skip policy from its request —
    // so it is bound as `_allow_literal` to satisfy that contract.
    let ScenarioLiterals {
        feature_literal,
        scenario_literal,
        scenario_line_literal,
        tag_literals,
        allow_literal: _allow_literal,
    } = literals;
    let CodeComponents {
        step_executor,
        skip_extractor,
        scenario_guard,
        ..
    } = components;

    quote! {
        const __RSTEST_BDD_FEATURE_PATH: &str = #feature_literal;
        const __RSTEST_BDD_SCENARIO_NAME: &str = #scenario_literal;
        const __RSTEST_BDD_SCENARIO_LINE: u32 = #scenario_line_literal;
        static __RSTEST_BDD_SCENARIO_TAGS: std::sync::LazyLock<#path::reporting::ScenarioTags> =
            std::sync::LazyLock::new(|| {
                std::sync::Arc::<[String]>::from(vec![#(#tag_literals.to_string()),*])
            });

        #step_executor
        #skip_extractor
        #scenario_guard
    }
}

/// Parameters for generating the runner closure body.
#[derive(Clone, Copy)]
struct RunnerClosureParams<'a> {
    /// Stores the internal `allow_literal` value.
    allow_literal: &'a syn::LitBool,
    /// Stores the internal `ctx_prelude` value.
    ctx_prelude: &'a [TokenStream2],
    /// Stores the internal `ctx_inserts` value.
    ctx_inserts: &'a [TokenStream2],
    /// Stores the internal `ctx_postlude` value.
    ctx_postlude: &'a [TokenStream2],
    /// Stores the internal `block` value.
    block: &'a TokenStream2,
    /// Stores the internal `step_executor_loop` value.
    step_executor_loop: &'a TokenStream2,
    /// Stores the internal `skip_handler` value.
    skip_handler: &'a TokenStream2,
    /// Stores the internal `path` value.
    path: &'a TokenStream2,
    /// Stores the internal `harness_context_ty` value.
    harness_context_ty: &'a TokenStream2,
}

/// Generates the body of the `ScenarioRunner` closure: context setup, step
/// execution loop, skip handling, postlude, and the user block.
fn generate_runner_closure_body(params: RunnerClosureParams<'_>) -> TokenStream2 {
    let RunnerClosureParams {
        allow_literal,
        ctx_prelude,
        ctx_inserts,
        ctx_postlude,
        block,
        step_executor_loop,
        skip_handler,
        path,
        harness_context_ty,
    } = params;
    let scenario_guard_instance = generate_scenario_guard_instance();

    quote! {
        let __rstest_bdd_allow_skipped: bool = #allow_literal;
        #(#ctx_prelude)*
        let __rstest_bdd_harness_context_cell =
            #path::StepContext::owned_cell(__rstest_bdd_harness_context);
        let mut ctx = {
            let mut ctx = #path::StepContext::default();
            #(#ctx_inserts)*
            ctx.insert_owned_harness_context::<#harness_context_ty>(
                &__rstest_bdd_harness_context_cell
            );
            ctx
        };

        #scenario_guard_instance
        let mut __rstest_bdd_skipped: Option<Option<String>> = None;
        let mut __rstest_bdd_skipped_at: Option<usize> = None;
        #step_executor_loop
        #skip_handler
        #(#ctx_postlude)*
        // A harness may drop this body at a suspension point. Reporting
        // completion here, after the last thing that can suspend or fail,
        // is what stops an abandoned scenario from being recorded as passed.
        let __rstest_bdd_scenario_outcome = #block;
        __rstest_bdd_scenario_guard.complete(__rstest_bdd_scenario_outcome)
    }
}

/// Records a rejected precondition before the harness adapter is constructed.
///
/// The branch reuses the shared skip handler, so reporting, bypassed-step
/// diagnostics and `fail_on_skipped` behave exactly as they do for a step
/// skip. It runs in the test body's scope, outside the adapter closure.
fn generate_harness_precondition_branch(
    components: &CodeComponents,
    allow_literal: &syn::LitBool,
) -> TokenStream2 {
    if components.skip_precondition.is_empty() {
        return TokenStream2::new();
    }
    let skip_handler = &components.skip_handler;
    let scenario_guard_instance = generate_scenario_guard_instance();
    quote! {
        if let ::core::option::Option::Some(__rstest_bdd_precondition_message) =
            __rstest_bdd_precondition_skip
        {
            let __rstest_bdd_allow_skipped: bool = #allow_literal;
            #scenario_guard_instance
            let mut __rstest_bdd_skipped: ::core::option::Option<
                ::core::option::Option<String>,
            > = ::core::option::Option::Some(__rstest_bdd_precondition_message);
            let __rstest_bdd_skipped_at: ::core::option::Option<usize> =
                ::core::option::Option::None;
            #skip_handler
        }
    }
}

/// Emits the precondition binding, step declaration, and rejection branch.
fn generate_precondition_prelude(
    components: &CodeComponents,
    allow_literal: &syn::LitBool,
) -> TokenStream2 {
    let binding = &components.skip_precondition;
    let steps = &components.precondition_steps;
    let branch = generate_harness_precondition_branch(components, allow_literal);
    quote! {
        #binding
        #steps
        #branch
    }
}

/// Parameters for generating the harness invocation around the runner closure.
#[derive(Clone, Copy)]
struct HarnessInvocation<'a> {
    /// Tokens naming the harness API crate.
    harness_crate: &'a TokenStream2,
    /// The user-supplied adapter type.
    harness_path: &'a syn::Path,
    /// Tokens naming the adapter's context type.
    harness_context_ty: &'a TokenStream2,
    /// The generated async runner body.
    closure_body: &'a TokenStream2,
    /// Literal tags for the scenario metadata.
    tag_literals: &'a [syn::LitStr],
}

/// Generates the adapter construction and invocation around the runner closure.
fn generate_harness_invocation(params: HarnessInvocation<'_>) -> TokenStream2 {
    let HarnessInvocation {
        harness_crate,
        harness_path,
        harness_context_ty,
        closure_body,
        tag_literals,
    } = params;
    quote! {
        let __rstest_bdd_harness_metadata = #harness_crate::ScenarioMetadata::new(
            __RSTEST_BDD_FEATURE_PATH,
            __RSTEST_BDD_SCENARIO_NAME,
            __RSTEST_BDD_SCENARIO_LINE,
            vec![#(#tag_literals.to_string()),*],
        );

        // The body is written once, in async form. The harness chooses how
        // to drive it and reports that choice as the run mode, which the step
        // loop passes to each step so that a harness which awaits the body
        // runs async steps natively.
        let __rstest_bdd_runner = #harness_crate::ScenarioRunner::new_async(
            move |
                __rstest_bdd_harness_context: #harness_context_ty,
                __rstest_bdd_run_mode: #harness_crate::RunMode,
            | async move {
                #closure_body
            }
        );

        let __rstest_bdd_request = #harness_crate::ScenarioRunRequest::new(
            __rstest_bdd_harness_metadata,
            __rstest_bdd_runner,
        );

        let __rstest_bdd_harness = <#harness_path as Default>::default();
        <#harness_path as #harness_crate::HarnessAdapter>::run(
            &__rstest_bdd_harness,
            __rstest_bdd_request,
        )
        .unwrap_or_else(|err| {
            let feature_path = __RSTEST_BDD_FEATURE_PATH;
            let scenario_name = __RSTEST_BDD_SCENARIO_NAME;
            let harness_type = std::any::type_name::<#harness_path>();
            let err = err.with_scenario_context(feature_path, scenario_name);
            #harness_crate::tracing::error!(
                %harness_type,
                %feature_path,
                %scenario_name,
                %err,
                "harness failed to initialize scenario"
            );
            panic!("harness failed to initialize scenario: {err}")
        })
    }
}

/// The resolved harness paths threaded through harness token assembly.
///
/// Grouping the adapter type path with the harness API crate path keeps them
/// travelling together: both come from the same harness resolution step, and
/// mixing a path from one resolution with a crate path from another would
/// generate tokens that name a type in the wrong crate.
#[derive(Debug, Clone, Copy)]
pub(super) struct HarnessAssemblyPaths<'a> {
    /// Path to the user-supplied `HarnessAdapter` implementor.
    pub(super) harness_path: &'a syn::Path,
    /// Tokens naming the harness API crate the adapter's traits resolve in.
    pub(super) harness_crate: &'a TokenStream2,
}

/// Assembles test tokens with harness delegation.
pub(super) fn assemble_test_tokens_with_harness(
    literals: &ScenarioLiterals,
    components: &CodeComponents,
    context: TokenAssemblyContext<'_>,
    harness: HarnessAssemblyPaths<'_>,
) -> TokenStream2 {
    let HarnessAssemblyPaths {
        harness_path,
        harness_crate,
    } = harness;
    let path = crate::codegen::rstest_bdd_path();
    let harness_context_ty = quote! {
        <#harness_path as #harness_crate::HarnessAdapter>::Context
    };

    let constants = generate_metadata_constants(literals, components, &path);
    let closure_body = generate_runner_closure_body(RunnerClosureParams {
        allow_literal: &literals.allow_literal,
        ctx_prelude: context.ctx_prelude,
        ctx_inserts: context.ctx_inserts,
        ctx_postlude: context.ctx_postlude,
        block: context.block,
        step_executor_loop: &components.step_executor_loop,
        skip_handler: &components.skip_handler,
        path: &path,
        harness_context_ty: &harness_context_ty,
    });
    let precondition_prelude = generate_precondition_prelude(components, &literals.allow_literal);

    let invocation = generate_harness_invocation(HarnessInvocation {
        harness_crate,
        harness_path,
        harness_context_ty: &harness_context_ty,
        closure_body: &closure_body,
        tag_literals: &literals.tag_literals,
    });

    quote! {
        #constants

        #precondition_prelude

        #invocation
    }
}
