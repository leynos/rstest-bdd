//! The empty-expansion guarantee for the `rstest` dependency.
//!
//! `scenarios!` reports a missing `rstest` only when it generated at least one
//! test. An invocation that emits nothing produces no attribute, so its
//! diagnostic must be the no-scenarios error rather than a dependency error
//! from a manifest that cannot resolve `rstest`.

use std::path::PathBuf;

use proc_macro2::Span;
use quote::quote;
use rstest_bdd_policy::RuntimeMode;

use super::super::{FeatureProcessingContext, generate_and_diagnose};
use crate::codegen::SharedPolicyDiagnostics;

/// A resolver with a readable manifest that does not declare `rstest`.
struct MissingRstestManifest;

impl crate::codegen::CrateResolver for MissingRstestManifest {
    fn resolved_root(
        &self,
        package: &str,
    ) -> Result<Option<proc_macro2::Ident>, crate::codegen::ResolveError> {
        let is_rstest = package == crate::codegen::rstest::RSTEST_PACKAGE;
        Ok((!is_rstest).then(|| proc_macro2::Ident::new("tok", Span::call_site())))
    }

    fn is_direct_dependency(&self, _: &str) -> Result<bool, crate::codegen::ResolveError> {
        Ok(true)
    }
}

#[test]
fn an_empty_expansion_does_not_require_rstest() {
    static RESOLVER: MissingRstestManifest = MissingRstestManifest;
    let resolutions = SharedPolicyDiagnostics::for_scenarios_with(
        crate::codegen::ScenariosRequest {
            harness: None,
            effective_harness: None,
            attributes: None,
            runtime_alias: false,
        },
        &RESOLVER,
    );
    let manifest_dir = PathBuf::from("/nonexistent");
    let scope = quote!();
    let ctx = FeatureProcessingContext {
        manifest_dir: &manifest_dir,
        tag_filter: None,
        fixtures: &[],
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: None,
        effective_harness: None,
        scope: &scope,
        library_validation_names: None,
        resolutions: &resolutions,
    };

    let dir_lit = syn::LitStr::new("empty", Span::call_site());
    let (tests, errors) = generate_and_diagnose(&[], &ctx, None, &dir_lit)
        .map_err(|tokens| tokens.to_string())
        .expect("an empty expansion generates no attribute and so needs no `rstest`");
    let messages = errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        tests.is_empty(),
        "an empty expansion must generate no tests"
    );
    assert_eq!(
        errors.len(),
        1,
        "empty expansion should report one error: {messages}"
    );
    assert!(
        messages.contains("no scenarios found in `empty`"),
        "empty expansion should report the no-scenarios diagnostic: {messages}",
    );
    assert!(
        !messages.contains("rstest") && !messages.contains("E003"),
        "empty expansion must not report a missing rstest dependency: {messages}",
    );
}
