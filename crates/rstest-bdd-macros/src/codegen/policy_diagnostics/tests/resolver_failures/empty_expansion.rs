//! Warning preservation for an accepted empty `scenarios!` expansion.
//!
//! An empty expansion with a missing `rstest` does not report E003, so the
//! boundary must still deliver its warnings rather than treating the
//! unreported error as fatal.

use super::MISSING_RSTEST;
use crate::codegen::{ScenariosRequest, SharedPolicyDiagnostics};

/// An empty `scenarios!` expansion does not report E003, so it must not let
/// that unreported error suppress the boundary's warnings.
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
        "an accepted empty expansion must keep its warnings despite the unreported E003"
    );
}
