//! Runner call generation for each scenario execution shape.
//!
//! A generated scenario runs its plan through one of three bridge entry
//! points: the synchronous driver for a plain test, the asynchronous driver
//! for an `async fn` test, and the harness-selected bridge for a scenario
//! driven by a harness. This module emits the one call that matches the
//! shape; the decision of what a step result means stays in the runner.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// How a generated scenario drives its plan.
#[derive(Debug, Clone, Copy)]
pub(in crate::codegen::scenario::runtime) enum RunShape {
    /// A synchronous test function runs the synchronous driver.
    Blocking,
    /// An `async fn` test function awaits the asynchronous driver.
    Awaited,
    /// A harness drives the body and selects the driver from its run mode.
    HarnessSelected,
}

impl RunShape {
    /// Select the runner call for a scenario.
    ///
    /// A harness takes precedence: it owns the decision about how the body is
    /// driven, whatever the test function's own signature says.
    pub(in crate::codegen::scenario::runtime) fn for_scenario(
        is_async: bool,
        has_harness: bool,
    ) -> Self {
        match (has_harness, is_async) {
            (true, _) => Self::HarnessSelected,
            (false, true) => Self::Awaited,
            (false, false) => Self::Blocking,
        }
    }
}

/// Emit the call that runs the lowered plan.
///
/// Each call returns whether the scenario may continue to its user body: a
/// pass may, a skip may not. A failure does not return because the bridge
/// panics with the translated message.
pub(in crate::codegen::scenario::runtime) fn generate_run_call(shape: RunShape) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    match shape {
        RunShape::Blocking => quote! {
            #path::__macro_support::run_plan_sync(
                &__rstest_bdd_plan,
                &mut __rstest_bdd_scope,
                &__rstest_bdd_reporting,
            )
        },
        RunShape::Awaited => quote! {
            #path::__macro_support::run_plan_async(
                &__rstest_bdd_plan,
                &mut __rstest_bdd_scope,
                &__rstest_bdd_reporting,
            ).await
        },
        RunShape::HarnessSelected => quote! {
            #path::__macro_support::run_plan_harness(
                &__rstest_bdd_plan,
                &mut __rstest_bdd_scope,
                #path::__macro_support::ScenarioRunMode::from_is_async(
                    __rstest_bdd_run_mode.is_async(),
                ),
                &__rstest_bdd_reporting,
            ).await
        },
    }
}
