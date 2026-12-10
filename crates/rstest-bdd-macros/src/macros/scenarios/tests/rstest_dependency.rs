//! The empty-expansion guarantee for the `rstest` dependency.
//!
//! `scenarios!` reports a missing `rstest` only when it generated at least one
//! test. An invocation that emits nothing produces no attribute, so it must
//! keep compiling even though the consuming manifest cannot resolve the
//! package.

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

    let generated = generate_and_diagnose(&[], &ctx, None)
        .map_err(|tokens| tokens.to_string())
        .map(|(tests, errors)| (tests.len(), errors.len()))
        .expect("an empty expansion generates no attribute and so needs no `rstest`");

    assert_eq!(
        generated,
        (0, 0),
        "an empty expansion must keep compiling with no `rstest` dependency"
    );
}
