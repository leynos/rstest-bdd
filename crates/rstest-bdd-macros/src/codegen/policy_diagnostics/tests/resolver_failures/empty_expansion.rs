//! Warning preservation for the policy diagnostics of an empty `scenarios!`
//! expansion.
//!
//! The policy layer does not report E003 for an empty expansion, so its own
//! state keeps warnings; the expansion boundary separately suppresses their
//! emission once it records the no-scenarios error.

use super::MISSING_RSTEST;
use crate::codegen::{ScenariosRequest, SharedPolicyDiagnostics};

/// An empty `scenarios!` expansion does not report E003, so the policy layer
/// itself keeps its warnings even though the boundary will suppress them.
#[test]
fn an_empty_expansion_keeps_warnings_when_rstest_is_missing() {
    let harness: syn::Path = syn::parse_quote!(alias::rstest_bdd_harness_tokio::TokioHarness);
    let diagnostics = SharedPolicyDiagnostics::for_scenarios_with(
        ScenariosRequest {
            harness: Some(&harness),
            effective_harness: Some(&harness),
            attributes: None,
            runtime_alias: false,
        },
        &MISSING_RSTEST,
    );

    assert!(
        diagnostics.errors().is_some(),
        "a missing `rstest` dependency must still be an error for a non-empty expansion"
    );
    assert!(
        !diagnostics.warning_tokens().is_empty(),
        "the policy layer must keep its warnings despite the unreported E003"
    );
}
