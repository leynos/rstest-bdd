//! Assembly of the plain (non-harness) generated scenario test.
//!
//! The generated test is split into two halves: a pre-run prelude that names
//! the scenario, builds its plan and evaluates `skip_unless`, and a run-and-body
//! half that sets up the fixture context, drives the plan through the runner
//! bridge and runs the user block. Both scenario shapes — regular and outline —
//! use the same assembly, so the two cannot drift apart.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{
    literals::generate_scenario_name_binding,
    types::{CodeComponents, ScenarioLiterals, ScenarioTokenInputs, TokenAssemblyContext},
};
use crate::codegen::scenario::ScenarioReturnKind;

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
    /// `(async #block).await` by `wrap_scenario_block`, so a diverging user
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
            let mut __rstest_bdd_scope =
                #path::__macro_support::generated_scenario_scope(&mut ctx);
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
pub(super) fn assemble_test_tokens(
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
