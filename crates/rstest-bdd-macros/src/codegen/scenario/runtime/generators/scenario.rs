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
    /// A harness-driven body is a future, and a harness may drop it at a
    /// suspension point. Dropping the guard there must not record a pass for
    /// a scenario that never finished.
    OnCompletion,
}

/// Generates a local holding the `skip_unless` precondition outcome.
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

/// Initializes the scenario report guard in the current scope.
///
/// `tags_expr` supplies the tags recorded for the generated case: the shared
/// scenario tags for a scenario without Examples, or the selected row's tag
/// set for an outline case.
pub(in crate::codegen::scenario::runtime) fn generate_scenario_guard_instance(
    tags_expr: &TokenStream2,
) -> TokenStream2 {
    quote! {
        let mut __rstest_bdd_scenario_guard = __RstestBddScenarioReportGuard::new(
            __RSTEST_BDD_FEATURE_PATH,
            __rstest_bdd_scenario_name,
            __RSTEST_BDD_SCENARIO_LINE,
            #tags_expr,
            __RSTEST_BDD_STEP_SCOPE,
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

/// Generates the `fail_on_skipped` panic with the terminal step's location.
fn generate_forced_failure_panic() -> TokenStream2 {
    quote! {
        if __rstest_bdd_forced_failure {
            let __rstest_bdd_detail = __rstest_bdd_message
                .unwrap_or_else(|| "scenario skipped".to_string());
            let __rstest_bdd_skip_suffix = __rstest_bdd_skipped_at
                .and_then(|at| __RSTEST_BDD_STEP_LINES.get(at).copied().flatten())
                .map_or_else(String::new, |line| {
                    format!("\n  at {}:{}", __RSTEST_BDD_FEATURE_PATH, line)
                });
            panic!(
                "Scenario skipped with fail_on_skipped enabled: {}\n(feature: {}, scenario: {}){}",
                __rstest_bdd_detail,
                __RSTEST_BDD_FEATURE_PATH,
                __rstest_bdd_scenario_name,
                __rstest_bdd_skip_suffix
            );
        }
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
    let GuardVariant {
        completed_field,
        completed_init,
        complete_method,
        ..
    } = variant;
    quote! {
        struct __RstestBddScenarioReportGuard {
            recorded: bool,
            #completed_field
            feature_path: &'static str,
            scenario_name: &'static str,
            line: u32,
            tags: #path::reporting::ScenarioTags,
            scope: #path::StepScope,
        }

        impl __RstestBddScenarioReportGuard {
            fn new(
                feature_path: &'static str,
                scenario_name: &'static str,
                line: u32,
                tags: #path::reporting::ScenarioTags,
                scope: #path::StepScope,
            ) -> Self {
                Self {
                    recorded: false,
                    #completed_init
                    feature_path,
                    scenario_name,
                    line,
                    tags,
                    scope,
                }
            }

            fn mark_recorded(&mut self) {
                self.recorded = true;
            }

            #complete_method

            fn tags(&self) -> &[String] {
                self.tags.as_ref()
            }

            fn take_tags(&mut self) -> #path::reporting::ScenarioTags {
                std::mem::take(&mut self.tags)
            }
        }
    }
}

/// Generates the `Drop` implementation that records a completed pass.
fn guard_drop_impl(path: &TokenStream2, is_pass: &TokenStream2) -> TokenStream2 {
    quote! {
        impl Drop for __RstestBddScenarioReportGuard {
            fn drop(&mut self) {
                if #is_pass {
                    let tags = self.take_tags();
                    let metadata = #path::reporting::ScenarioMetadata::new(
                        self.feature_path,
                        self.scenario_name,
                        self.line,
                        tags,
                    )
                    .with_scope(self.scope);
                    #path::reporting::record(#path::reporting::ScenarioRecord::from_metadata(
                        metadata,
                        #path::reporting::ScenarioStatus::Passed,
                    ));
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
    let forced_failure_panic = generate_forced_failure_panic();
    quote! {
        if let Some(__rstest_bdd_message) = __rstest_bdd_skipped {
            let __rstest_bdd_fail_on_skipped_enabled = #path::config::fail_on_skipped();
            let __rstest_bdd_forced_failure = __rstest_bdd_fail_on_skipped_enabled && !__rstest_bdd_allow_skipped;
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
                    .map(|(_, (__rstest_bdd_kw, __rstest_bdd_txt, _, _))| (*__rstest_bdd_kw, *__rstest_bdd_txt));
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
            __rstest_bdd_scenario_guard.mark_recorded();
            let __rstest_bdd_scenario_tags_owned = __rstest_bdd_scenario_guard.take_tags();
            let __rstest_bdd_terminal_line = __rstest_bdd_skipped_at
                .and_then(|at| __RSTEST_BDD_STEP_LINES.get(at).copied().flatten());
            let __rstest_bdd_skip_details = #path::reporting::SkippedScenario::new(
                __rstest_bdd_message.clone(),
                __rstest_bdd_allow_skipped,
                __rstest_bdd_forced_failure,
            )
            .with_terminal_line(__rstest_bdd_terminal_line);
            let __rstest_bdd_metadata = #path::reporting::ScenarioMetadata::new(
                __RSTEST_BDD_FEATURE_PATH,
                __rstest_bdd_scenario_name,
                __RSTEST_BDD_SCENARIO_LINE,
                __rstest_bdd_scenario_tags_owned,
            )
            .with_scope(__RSTEST_BDD_STEP_SCOPE);
            #path::reporting::record(#path::reporting::ScenarioRecord::from_metadata(
                __rstest_bdd_metadata,
                #path::reporting::ScenarioStatus::Skipped(__rstest_bdd_skip_details),
            ));
            #forced_failure_panic
            #return_tokens
        }
    }
}
