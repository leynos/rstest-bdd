//! Token assembly for harness-delegated scenario execution.
//!
//! When a harness adapter type is specified via the `harness` parameter, the
//! runtime portion of the test (context setup, runner call, postlude, and user
//! block) is wrapped in an async scenario body passed to
//! `HarnessAdapter::run()`. A `skip_unless` precondition is evaluated before
//! the adapter is constructed, so a rejected scenario never initializes it.
//! The harness decides how that body is driven: a harness that awaits it runs
//! each step through its native async handler, and one that drives it
//! synchronously runs each step through its synchronous handler. Item
//! definitions (constants, inner functions, structs) remain outside the body
//! because they are Rust items visible by name resolution, not captured
//! variables.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    literals::generate_scenario_name_binding,
    types::{CodeComponents, ScenarioLiterals, ScenarioTokenInputs, TokenAssemblyContext},
};

/// Generates the const/static metadata declarations that live outside the
/// runner closure.
fn generate_metadata_constants(
    literals: &ScenarioLiterals,
    components: &CodeComponents,
    policy_items: &TokenStream2,
) -> TokenStream2 {
    // Deliberately exhaustive (no `..` rest): a future field addition to
    // `ScenarioLiterals` must be a hard error here, not a silent omission
    // (ExecPlan Milestone 6). The case policy and the display-name literals
    // are emitted by their own bindings elsewhere, so the unused fields are
    // bound with a leading underscore.
    let ScenarioLiterals {
        feature_literal,
        declaration_name_literal: _declaration_name_literal,
        display_name_literals: _display_name_literals,
        scenario_line_literal,
        case_policy: _case_policy,
    } = literals;
    let CodeComponents {
        declarations,
        reporting_declarations,
        ..
    } = components;

    quote! {
        const __RSTEST_BDD_FEATURE_PATH: &str = #feature_literal;
        const __RSTEST_BDD_SCENARIO_LINE: u32 = #scenario_line_literal;
        #policy_items
        #declarations
        #reporting_declarations
    }
}

/// Parameters for the pre-run bindings that sit outside the runner closure.
struct PreRunParams<'a> {
    /// Bindings that select the current case's tags and skip policy.
    case_bindings: &'a TokenStream2,
    /// Expression evaluating to the current case's reporting tags.
    tags_expr: &'a TokenStream2,
    /// Binds the selected row's steps and authored sources.
    row_binding: &'a TokenStream2,
    /// Builds the failure-context reporting value.
    reporting_binding: &'a TokenStream2,
    /// Builds the lowered plan.
    plan_binding: &'a TokenStream2,
    /// The precondition predicate binding.
    precondition_binding: &'a TokenStream2,
    /// The precondition rejection branch.
    precondition_prelude: &'a TokenStream2,
    /// Tokens naming the scenario tag type.
    path: &'a TokenStream2,
}

/// Generates the bindings evaluated before the harness adapter is built.
///
/// They select the case's tags and policy, bind the row's steps, build the
/// reporting value and the lowered plan, and evaluate `skip_unless`. The plan
/// moves into the runner closure; the adapter reads the scenario name from the
/// name binding these declarations follow.
fn generate_pre_run_bindings(params: &PreRunParams<'_>) -> TokenStream2 {
    let PreRunParams {
        case_bindings,
        tags_expr,
        row_binding,
        reporting_binding,
        plan_binding,
        precondition_binding,
        precondition_prelude,
        path,
    } = params;
    quote! {
        #case_bindings
        #row_binding
        let __rstest_bdd_tags: #path::reporting::ScenarioTags = #tags_expr;
        #reporting_binding
        #plan_binding
        #precondition_binding
        #precondition_prelude
    }
}

/// Parameters for generating the runner closure body.
#[derive(Clone, Copy)]
struct RunnerClosureParams<'a> {
    /// Stores the internal `ctx_prelude` value.
    ctx_prelude: &'a [TokenStream2],
    /// Stores the internal `ctx_inserts` value.
    ctx_inserts: &'a [TokenStream2],
    /// Stores the internal `ctx_postlude` value.
    ctx_postlude: &'a [TokenStream2],
    /// Stores the internal `block` value.
    block: &'a TokenStream2,
    /// Runner call for the harness-driven shape.
    run_call: &'a TokenStream2,
    /// Return kind expected from the scenario body.
    return_kind: crate::codegen::scenario::ScenarioReturnKind,
    /// Stores the internal `path` value.
    path: &'a TokenStream2,
    /// Stores the internal `harness_context_ty` value.
    harness_context_ty: &'a TokenStream2,
}

/// Generates the body of the `ScenarioRunner` closure: context setup, runner
/// call, postlude, and the user block.
fn generate_runner_closure_body(params: RunnerClosureParams<'_>) -> TokenStream2 {
    let RunnerClosureParams {
        ctx_prelude,
        ctx_inserts,
        ctx_postlude,
        block,
        run_call,
        return_kind,
        path,
        harness_context_ty,
    } = params;
    let return_tokens = if return_kind.is_fallible() {
        quote! { return Ok(()); }
    } else {
        quote! { return; }
    };

    quote! {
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
        let mut __rstest_bdd_scope =
            #path::__macro_support::generated_scenario_scope(&mut ctx);

        if !#run_call {
            #return_tokens
        }
        let __rstest_bdd_pass_recorder =
            #path::__macro_support::PassRecorder::new(__rstest_bdd_plan, true);
        #(#ctx_postlude)*
        // A harness may drop this body at a suspension point. Reporting
        // completion here, after the last thing that can suspend or fail,
        // is what stops an abandoned scenario from being recorded as passed.
        // The block is already wrapped by `wrap_scenario_block`, so a
        // diverging user block stays inside that wrapper and the completion
        // call remains reachable. Binding the outcome before the call ends any
        // borrow the wrapper takes on the recorder before `complete` needs it.
        let __rstest_bdd_scenario_outcome = #block;
        __rstest_bdd_pass_recorder.complete(__rstest_bdd_scenario_outcome)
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
    /// Expression evaluating to the current case's harness metadata tags.
    harness_tags_expr: &'a TokenStream2,
}

/// Generates the adapter construction and invocation around the runner closure.
fn generate_harness_invocation(params: HarnessInvocation<'_>) -> TokenStream2 {
    let HarnessInvocation {
        harness_crate,
        harness_path,
        harness_context_ty,
        closure_body,
        harness_tags_expr,
    } = params;
    quote! {
        let __rstest_bdd_harness_metadata = #harness_crate::ScenarioMetadata::new(
            __RSTEST_BDD_FEATURE_PATH,
            __rstest_bdd_scenario_name,
            __RSTEST_BDD_SCENARIO_LINE,
            #harness_tags_expr,
        );

        // The body is written once, in async form. The harness chooses how
        // to drive it and reports that choice as the run mode, which the
        // runner bridge passes to the driver so that a harness which awaits
        // the body runs async steps natively.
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
            let scenario_name = __rstest_bdd_scenario_name;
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
    inputs: ScenarioTokenInputs<'_>,
    components: &CodeComponents,
    context: TokenAssemblyContext<'_>,
    harness: HarnessAssemblyPaths<'_>,
) -> TokenStream2 {
    let ScenarioTokenInputs { literals, policy } = inputs;
    let HarnessAssemblyPaths {
        harness_path,
        harness_crate,
    } = harness;
    let path = crate::codegen::rstest_bdd_path();
    let harness_context_ty = quote! {
        <#harness_path as #harness_crate::HarnessAdapter>::Context
    };

    let constants = generate_metadata_constants(literals, components, &policy.items);
    let name_binding = generate_scenario_name_binding(literals);
    let pre_run = generate_pre_run_bindings(&PreRunParams {
        case_bindings: &policy.bindings,
        tags_expr: &policy.tags_expr,
        row_binding: &components.row_binding,
        reporting_binding: &components.reporting_binding,
        plan_binding: &components.plan_binding,
        precondition_binding: &components.precondition_binding,
        precondition_prelude: &components.precondition_prelude,
        path: &path,
    });
    let closure_body = generate_runner_closure_body(RunnerClosureParams {
        ctx_prelude: context.ctx_prelude,
        ctx_inserts: context.ctx_inserts,
        ctx_postlude: context.ctx_postlude,
        block: context.block,
        run_call: &components.run_call,
        return_kind: components.return_kind,
        path: &path,
        harness_context_ty: &harness_context_ty,
    });

    let invocation = generate_harness_invocation(HarnessInvocation {
        harness_crate,
        harness_path,
        harness_context_ty: &harness_context_ty,
        closure_body: &closure_body,
        harness_tags_expr: &policy.harness_tags_expr,
    });

    quote! {
        #constants

        #name_binding
        #pre_run

        #invocation
    }
}
