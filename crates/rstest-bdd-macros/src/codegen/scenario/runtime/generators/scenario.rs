//! Scenario-level code generators.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::ScenarioReturnKind;

/// When a scenario's report guard records the scenario as passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::codegen::scenario::runtime) enum PassRecording {
    /// When the guard is dropped without a panic in progress.
    ///
    /// This suits a test function that runs to its end or unwinds: nothing
    /// else can drop the guard.
    OnDrop,
    /// Only after the scenario body has reported that it completed.
    ///
    /// Any generated async scenario body is a future that the caller, or a
    /// harness driving it, may drop at a suspension point. Dropping the guard
    /// there must not record a pass for a scenario that never finished, nor
    /// attempt to publish a partially recorded step list.
    OnCompletion,
}

/// Initializes the scenario report guard in the current scope.
///
/// `tags_expr` supplies the tags recorded for the generated case: the shared
/// scenario tags for a scenario without Examples, or the selected row's tag
/// set for an outline case.
pub(in crate::codegen::scenario::runtime) fn generate_scenario_guard_instance(
    tags_expr: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        let __rstest_bdd_tags = #tags_expr;
        let __rstest_bdd_scenario_plan = #path::__macro_support::macro_plan(
            #path::__macro_support::MacroPlanSpec {
                scenario_name: __rstest_bdd_scenario_name,
                feature_path: __RSTEST_BDD_FEATURE_PATH,
                scenario_line: __RSTEST_BDD_SCENARIO_LINE,
                scope: __RSTEST_BDD_STEP_SCOPE,
                tags: &__rstest_bdd_tags,
                allow_skipped: __rstest_bdd_allow_skipped,
                steps: &__rstest_bdd_steps,
            },
        );
        let mut __rstest_bdd_scenario_guard = __RstestBddScenarioReportGuard::new(
            __rstest_bdd_scenario_plan,
            __rstest_bdd_tags,
        );
    }
}

/// Generates the `__RstestBddScenarioReportGuard` struct that records scenario
/// results on drop if not already recorded.
///
/// The generated struct implements a drop guard that records passed scenarios
/// automatically when the test completes without explicit recording. Under
/// [`PassRecording::OnCompletion`] the guard also carries a `completed` flag
/// and a `complete` method, and records a pass only once `complete` has run.
///
/// # Generated code
///
/// ```text
/// struct __RstestBddScenarioReportGuard {
///     recorded: bool,
///     feature_path: &'static str,
///     scenario_name: &'static str,
///     line: u32,
///     tags: ScenarioTags,
/// }
///
/// impl __RstestBddScenarioReportGuard {
///     fn new(...) -> Self { ... }
///     fn mark_recorded(&mut self) { ... }
///     fn tags(&self) -> &[String] { ... }
///     fn take_tags(&mut self) -> ScenarioTags { ... }
/// }
///
/// impl Drop for __RstestBddScenarioReportGuard {
///     fn drop(&mut self) { /* record if not already recorded */ }
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_scenario_guard(
    pass_recording: PassRecording,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let variant = guard_variant(pass_recording);
    let definition = guard_definition(&path, &variant);
    let drop_impl = guard_drop_impl(&path, &variant.is_pass);
    quote! {
        #definition
        #drop_impl
    }
}

/// The generated tokens that differ between the two pass-recording modes.
struct GuardVariant {
    /// The extra guard field; empty for [`PassRecording::OnDrop`].
    completed_field: TokenStream2,
    /// The initializer matching [`Self::completed_field`].
    completed_init: TokenStream2,
    /// The `complete` method; empty for [`PassRecording::OnDrop`].
    complete_method: TokenStream2,
    /// The condition under which the generated `Drop` records a pass.
    is_pass: TokenStream2,
}

/// Selects the tokens that implement `pass_recording`.
fn guard_variant(pass_recording: PassRecording) -> GuardVariant {
    match pass_recording {
        PassRecording::OnDrop => GuardVariant {
            completed_field: TokenStream2::new(),
            completed_init: TokenStream2::new(),
            complete_method: TokenStream2::new(),
            is_pass: quote! { !self.recorded && !std::thread::panicking() },
        },
        PassRecording::OnCompletion => GuardVariant {
            completed_field: quote! { completed: bool, },
            completed_init: quote! { completed: false, },
            complete_method: quote! {
                fn complete<T>(&mut self, outcome: T) -> T {
                    self.completed = true;
                    outcome
                }
            },
            is_pass: quote! { self.completed && !self.recorded && !std::thread::panicking() },
        },
    }
}

/// Generates the guard struct and its inherent implementation.
fn guard_definition(path: &TokenStream2, variant: &GuardVariant) -> TokenStream2 {
    let struct_def = guard_struct(path, variant);
    let impl_def = guard_impl(path, variant);
    quote! {
        #struct_def
        #impl_def
    }
}

/// Generates the guard's struct declaration.
fn guard_struct(path: &TokenStream2, variant: &GuardVariant) -> TokenStream2 {
    let completed_field = &variant.completed_field;
    quote! {
        struct __RstestBddScenarioReportGuard {
            recorded: bool,
            #completed_field
            plan: #path::runner::ScenarioPlan,
            tags: #path::reporting::ScenarioTags,
            bridge: ::core::option::Option<#path::__macro_support::MacroStepBridge>,
        }
    }
}

/// Generates the guard's inherent implementation.
fn guard_impl(path: &TokenStream2, variant: &GuardVariant) -> TokenStream2 {
    let core = guard_core_impl(path, &variant.completed_init, &variant.complete_method);
    let access = guard_access_impl(path);
    quote! {
        #core
        #access
    }
}

/// Generates the guard's construction and step-recording methods.
fn guard_core_impl(
    path: &TokenStream2,
    completed_init: &TokenStream2,
    complete_method: &TokenStream2,
) -> TokenStream2 {
    quote! {
        impl __RstestBddScenarioReportGuard {
            fn new(
                plan: #path::runner::ScenarioPlan,
                tags: #path::reporting::ScenarioTags,
            ) -> Self {
                Self {
                    recorded: false,
                    #completed_init
                    plan,
                    tags,
                    bridge: ::core::option::Option::None,
                }
            }

            fn mark_recorded(&mut self) {
                self.recorded = true;
            }

            fn record_step(
                &mut self,
                index: usize,
                result: ::core::result::Result<
                    ::core::option::Option<::std::boxed::Box<dyn ::std::any::Any>>,
                    #path::execution::ExecutionError,
                >,
                ctx: &mut #path::StepContext<'_>,
            ) {
                self.bridge_mut().record_step(index, result, |value| {
                    ctx.insert_step_return(value).into()
                });
            }

            fn mark_skipped(
                &mut self,
                index: ::core::option::Option<usize>,
                message: ::core::option::Option<::std::string::String>,
            ) {
                self.bridge_mut().mark_skipped(index.unwrap_or(0), message);
            }

            #complete_method
        }
    }
}

/// Generates the guard's bridge and plan accessors.
fn guard_access_impl(path: &TokenStream2) -> TokenStream2 {
    quote! {
        impl __RstestBddScenarioReportGuard {
            fn finish_bypassed(&mut self) {
                if let ::core::option::Option::Some(bridge) = self.bridge.as_mut() {
                    bridge.finish_bypassed();
                }
            }

            fn has_step_failure(&self) -> bool {
                self.bridge
                    .as_ref()
                    .is_some_and(#path::__macro_support::MacroStepBridge::has_step_failure)
            }

            fn is_terminal(&self) -> bool {
                self.bridge.as_ref().is_some_and(#path::__macro_support::MacroStepBridge::is_terminal)
            }

            fn plan(&self) -> &#path::runner::ScenarioPlan {
                &self.plan
            }

            fn tags(&self) -> &[::std::string::String] {
                self.tags.as_ref()
            }

            fn bridge_mut(&mut self) -> &mut #path::__macro_support::MacroStepBridge {
                let plan = self.plan.clone();
                self.bridge.get_or_insert_with(|| {
                    #path::__macro_support::MacroStepBridge::new(plan)
                })
            }

            fn take_bridge(&mut self) -> #path::__macro_support::MacroStepBridge {
                let plan = self.plan.clone();
                self.bridge.take().unwrap_or_else(|| {
                    #path::__macro_support::MacroStepBridge::new(plan)
                })
            }
        }
    }
}

/// Generates the `Drop` implementation that records a completed pass.
///
/// The completion boundary publishes through `publish_completion`, which
/// publishes the assembled outcome once and then folds it. An empty plan
/// assembles as a failure, so the record is published and the harness panics
/// rather than letting a green test sit beside a failed record.
fn guard_drop_impl(path: &TokenStream2, is_pass: &TokenStream2) -> TokenStream2 {
    quote! {
        impl Drop for __RstestBddScenarioReportGuard {
            fn drop(&mut self) {
                if #is_pass {
                    let outcome = self.take_bridge().into_outcome();
                    #path::__macro_support::publish_completion(&self.plan, outcome);
                }
            }
        }
    }
}

/// Generates the skip handler code that processes skipped scenarios.
///
/// The generated code handles scenarios that were skipped during execution,
/// recording bypassed steps, updating the scenario guard, and optionally
/// panicking if `fail_on_skipped` is enabled without `@allow-skipped`.
///
/// # Generated code
///
/// ```text
/// if let Some(message) = __rstest_bdd_skipped {
///     // Check fail_on_skipped configuration
///     // Record bypassed steps if diagnostics enabled, starting after the
///     // step that skipped or at the first step when a precondition skipped
///     // Mark scenario as recorded
///     // Record skip status
///     // Panic if forced failure
/// }
/// ```
pub(in crate::codegen::scenario::runtime) fn generate_skip_handler(
    return_kind: ScenarioReturnKind,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let return_tokens = if return_kind.is_fallible() {
        quote! { return Ok(()); }
    } else {
        quote! { return; }
    };
    quote! {
        if let Some(__rstest_bdd_message) = __rstest_bdd_skipped {
            __rstest_bdd_scenario_guard.mark_skipped(
                __rstest_bdd_skipped_at,
                __rstest_bdd_message.clone(),
            );
            if #path::diagnostics_enabled() {
                // A missing skip index means the scenario skipped before its
                // first step (a `skip_unless` precondition), so every step is
                // bypassed. An index `i` bypasses the steps after it.
                let __rstest_bdd_first_bypassed = __rstest_bdd_skipped_at
                    .map_or(0, |__rstest_bdd_start| __rstest_bdd_start + 1);
                let __rstest_bdd_bypassed = __rstest_bdd_steps
                    .iter()
                    .enumerate()
                    .skip(__rstest_bdd_first_bypassed)
                    .map(|(_, (__rstest_bdd_kw, __rstest_bdd_txt, _, _, _))| (*__rstest_bdd_kw, *__rstest_bdd_txt));
                #path::record_bypassed_steps(
                    #path::BypassedScenario::new(
                        __RSTEST_BDD_FEATURE_PATH,
                        __rstest_bdd_scenario_name,
                        __RSTEST_BDD_SCENARIO_LINE,
                    )
                    .with_tags(__rstest_bdd_scenario_guard.tags())
                    .with_reason(__rstest_bdd_message.as_deref())
                    .with_scope(__RSTEST_BDD_STEP_SCOPE),
                    __rstest_bdd_bypassed,
                );
            }
            let __rstest_bdd_outcome = __rstest_bdd_scenario_guard.take_bridge().into_outcome();
            __rstest_bdd_scenario_guard.mark_recorded();
            let __rstest_bdd_fold = __rstest_bdd_outcome.clone().into_harness_result();
            #path::__macro_support::publish_outcome(
                __rstest_bdd_scenario_guard.plan(),
                &__rstest_bdd_outcome,
            );
            if let ::core::result::Result::Err(__rstest_bdd_failure) = __rstest_bdd_fold {
                let __rstest_bdd_detail = __rstest_bdd_failure
                    .skip()
                    .and_then(#path::runner::ScenarioSkip::message)
                    .unwrap_or("scenario skipped")
                    .to_owned();
                let __rstest_bdd_skip_suffix = __rstest_bdd_failure
                    .step_source()
                    .map_or_else(String::new, |__rstest_bdd_source| {
                        format!("\n  at {}:{}", __rstest_bdd_source.path(), __rstest_bdd_source.line())
                    });
                panic!(
                    "Scenario skipped with fail_on_skipped enabled: {}\n(feature: {}, scenario: {}){}",
                    __rstest_bdd_detail,
                    __RSTEST_BDD_FEATURE_PATH,
                    __rstest_bdd_scenario_name,
                    __rstest_bdd_skip_suffix
                );
            }
            #return_tokens
        }
    }
}
