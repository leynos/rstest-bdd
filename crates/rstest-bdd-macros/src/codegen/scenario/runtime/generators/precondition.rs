//! Scenario precondition (`skip_unless`) code generation.
//!
//! A rejected precondition never enters a runner driver, never extracts
//! fixtures, and never constructs a harness: it is evaluated before the fixture
//! prelude, and the rejection is handed to the runtime's narrow precondition
//! bridge so the same outcome shape and skip policy the runner applies to a
//! step skip also apply here. This module emits the predicate binding and the
//! rejection branch; the plan the branch hands over is the same
//! `__rstest_bdd_plan` the runner call later executes, so the precondition's
//! record and the run's identity cannot disagree.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::ScenarioReturnKind;

/// Generates the local holding the `skip_unless` precondition outcome.
///
/// The binding evaluates the predicate before the generated fixture prelude or
/// the harness adapter runs. `None` means the predicate accepted the scenario;
/// `Some(message)` carries the rejection's `Display` text.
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

/// Emits the rejection branch for a configured `skip_unless` predicate.
///
/// The branch runs before the fixture prelude, so a rejection avoids fixture
/// extraction and any harness construction. It hands the rejection to the
/// runtime precondition bridge with the plan the generated body already built,
/// which records the skip through the production conversion, records bypassed
/// steps for diagnostics, and panics under `fail_on_skipped` exactly as a
/// policy-forced step skip does. A permitted rejection returns from the test.
pub(in crate::codegen::scenario::runtime) fn generate_precondition_prelude(
    prepared: bool,
    return_kind: ScenarioReturnKind,
) -> TokenStream2 {
    if !prepared {
        return TokenStream2::new();
    }
    let path = crate::codegen::rstest_bdd_path();
    let return_tokens = if return_kind.is_fallible() {
        quote! { return Ok(()); }
    } else {
        quote! { return; }
    };
    quote! {
        if let ::core::option::Option::Some(__rstest_bdd_precondition_message) =
            __rstest_bdd_precondition_skip
        {
            #path::__macro_support::finish_precondition(
                &__rstest_bdd_plan,
                __rstest_bdd_precondition_message,
            );
            #return_tokens
        }
    }
}
