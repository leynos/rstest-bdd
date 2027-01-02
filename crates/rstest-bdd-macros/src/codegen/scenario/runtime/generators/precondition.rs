//! Scenario precondition (`skip_unless`) code generation.
//!
//! A rejected precondition never enters a runner driver, never extracts
//! fixtures, and never constructs a harness: it is evaluated before the fixture
//! prelude, and the rejection is handed to the runtime's narrow precondition
//! bridge so the same outcome shape and skip policy the runner applies to a
//! step skip also apply here. This module emits the binding, the plan built
//! from the scenario's step declarations, and the rejection branch that
//! publishes the converted skip record exactly once.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::ScenarioReturnKind;

/// Generates the local holding the `skip_unless` precondition outcome.
///
/// The binding lets the assembly evaluate the predicate before the generated
/// fixture prelude or the harness adapter runs, then decide whether to record
/// a skip and return.
pub(in crate::codegen::scenario::runtime) fn generate_skip_precondition_binding(
    predicate: Option<&syn::Path>,
) -> TokenStream2 {
    let Some(predicate) = predicate else {
        return TokenStream2::new();
    };
    quote! {
        let __rstest_bdd_precondition_skip: ::core::option::Option<::core::option::Option<String>> =
            match #predicate() {
                ::core::result::Result::Ok(()) => ::core::option::Option::None,
                ::core::result::Result::Err(__rstest_bdd_precondition_error) => {
                    ::core::option::Option::Some(::core::option::Option::Some(
                        ::std::string::ToString::to_string(&__rstest_bdd_precondition_error),
                    ))
                }
            };
    }
}

/// Emits the precondition binding and rejection branch, if configured.
///
/// The branch resolves `fail_on_skipped` once with `scenario_fail_on_skipped`
/// (the same read the generated scenario guard makes, so both paths share the
/// run-start policy), builds the plan from the scenario's declarations, hands
/// the rejection and the resolved policy to the runtime precondition bridge,
/// which assembles the outcome through the runner's one assembler and
/// publishes the converted skip record once. It either returns or panics
/// under `fail_on_skipped` exactly as the step-skip handler does.
pub(in crate::codegen::scenario::runtime) fn generate_precondition_prelude(
    binding: &TokenStream2,
    tags_expr: &TokenStream2,
    allow_expr: &TokenStream2,
    return_kind: ScenarioReturnKind,
) -> TokenStream2 {
    if binding.is_empty() {
        return TokenStream2::new();
    }
    let path = crate::codegen::rstest_bdd_path();
    let return_tokens = if return_kind.is_fallible() {
        quote! { return Ok(()); }
    } else {
        quote! { return; }
    };
    quote! {
        #binding
        if let ::core::option::Option::Some(__rstest_bdd_precondition_message) =
            __rstest_bdd_precondition_skip
        {
            let __rstest_bdd_fail_on_skipped =
                #path::__macro_support::scenario_fail_on_skipped();
            let __rstest_bdd_allow_skipped: bool = #allow_expr;
            let __rstest_bdd_precondition_tags: #path::reporting::ScenarioTags = #tags_expr;
            let __rstest_bdd_precondition_plan: #path::runner::ScenarioPlan =
                #path::__macro_support::macro_plan(
                    #path::__macro_support::MacroPlanSpec {
                        scenario_name: __rstest_bdd_scenario_name,
                        feature_path: __RSTEST_BDD_FEATURE_PATH,
                        scenario_line: __RSTEST_BDD_SCENARIO_LINE,
                        scope: __RSTEST_BDD_STEP_SCOPE,
                        tags: &__rstest_bdd_precondition_tags,
                        allow_skipped: __rstest_bdd_allow_skipped,
                        steps: &__rstest_bdd_steps,
                    },
                );
            #path::__macro_support::record_precondition_bypassed(
                &__rstest_bdd_precondition_plan,
                ::core::option::Option::as_deref(&__rstest_bdd_precondition_message),
            );
            #path::__macro_support::finish_precondition(
                &__rstest_bdd_precondition_plan,
                __rstest_bdd_fail_on_skipped,
                __rstest_bdd_precondition_message,
            );
            #return_tokens
        }
    }
}
