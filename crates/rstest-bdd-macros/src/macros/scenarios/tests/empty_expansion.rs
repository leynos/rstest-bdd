//! Unit tests for empty `scenarios!` expansions and manifest diagnostics.

use std::path::PathBuf;

use proc_macro2::Span;
use quote::quote;
use rstest_bdd_policy::RuntimeMode;
use syn::LitStr;

use super::super::{FeatureProcessingContext, generate_and_diagnose};
use crate::codegen::SharedPolicyDiagnostics;

/// A resolver whose Cargo reads cannot be answered.
struct UnreadableManifest;

impl crate::codegen::CrateResolver for UnreadableManifest {
    fn resolved_root(
        &self,
        package: &str,
    ) -> Result<Option<proc_macro2::Ident>, crate::codegen::ResolveError> {
        Err(crate::codegen::ResolveError::new(package, "unreadable"))
    }

    fn is_direct_dependency(&self, package: &str) -> Result<bool, crate::codegen::ResolveError> {
        Err(crate::codegen::ResolveError::new(package, "unreadable"))
    }
}

#[test]
fn an_empty_expansion_still_reports_an_unreadable_manifest() {
    static RESOLVER: UnreadableManifest = UnreadableManifest;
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

    let dir_lit = LitStr::new("empty", Span::call_site());
    let error = generate_and_diagnose(&[], &ctx, None, &dir_lit)
        .err()
        .map(|tokens| tokens.to_string())
        .unwrap_or_default();

    assert!(
        error.contains("cannot read the Cargo manifest"),
        "an empty expansion must not hide an unreadable manifest: {error}"
    );
}
