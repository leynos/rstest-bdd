//! Unit tests for the `scenarios!` macro entry point.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use proc_macro2::Span;
use quote::quote;
use rstest_bdd_policy::RuntimeMode;
#[cfg(feature = "compile-time-validation")]
use serial_test::serial;
use syn::LitStr;
use tempfile::TempDir;

use super::{
    FeatureProcessingContext,
    GeneratedScenariosModule,
    ScenarioProcessor,
    ScenarioTestContext,
    expand_scenarios_tokens,
    generate_and_diagnose,
    generate_scenarios_module,
    macro_args::ScenariosArgs,
    resolve_manifest_directory,
};
#[cfg(feature = "compile-time-validation")]
use crate::{
    StepKeyword,
    validation::steps::{
        clear_registered_steps_for_tests,
        register_step,
        register_step_in_library,
    },
};
use crate::{
    codegen::SharedPolicyDiagnostics,
    parsing::{feature::parse_and_load_feature, tags::TagExpression},
};

pub(super) fn write_feature(contents: &str) -> std::io::Result<(TempDir, std::path::PathBuf)> {
    // Rebuild tracking requires the feature and manifest to share a drive.
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = temp.path().join("example.feature");
    fs::write(&path, contents)?;
    Ok((temp, path))
}

pub(super) fn scenarios_args(dir: &Path) -> ScenariosArgs {
    ScenariosArgs {
        dir: LitStr::new(&dir.display().to_string(), Span::call_site()),
        tag_filter: None,
        fixtures: Vec::new(),
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: None,
        libraries: None,
    }
}

/// Shared inputs for constructing a scenario test context.
#[derive(Clone, Copy)]
struct TestContextArgs<'a> {
    /// The feature file being processed.
    feature_path: &'a Path,
    /// Optional filter limiting processed scenarios.
    tag_filter: Option<&'a TagExpression>,
    /// Optional closed scope for compile-time validation.
    library_validation_names: Option<&'a [Box<str>]>,
    /// Resolved runtime adapter information.
    resolutions: &'a SharedPolicyDiagnostics,
}

fn test_context(args: TestContextArgs<'_>) -> ScenarioTestContext<'_> {
    let TestContextArgs {
        feature_path,
        tag_filter,
        library_validation_names,
        resolutions,
    } = args;
    let scope = Box::leak(Box::new(quote!(::rstest_bdd::StepScope::global())));
    ScenarioTestContext {
        feature_stem: "example",
        rel_path: feature_path,
        tag_filter,
        fixtures: &[],
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: None,
        effective_harness: None,
        scope,
        library_validation_names,
        resolutions,
    }
}

/// Process the first scenario through the per-file processor.
fn process_first(
    feature: &gherkin::Feature,
    ctx: &ScenarioTestContext<'_>,
    used_names: &mut HashSet<String>,
) -> Result<Option<proc_macro2::TokenStream>, proc_macro2::TokenStream> {
    ScenarioProcessor {
        feature,
        ctx,
        used_names,
        reserved_names: &[],
    }
    .process(0)
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial)]
fn expand_scenarios_generates_module_for_valid_features() -> Result<(), String> {
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    let (temp, feature_path) =
        write_feature("Feature: Example\nScenario: works\nGiven the system works\n")
            .map_err(|error| error.to_string())?;
    #[cfg(feature = "compile-time-validation")]
    register_step(
        StepKeyword::Given,
        &LitStr::new("the system works", Span::call_site()),
    );
    let tokens = expand_scenarios_tokens(scenarios_args(temp.path())).to_string();
    let manifest_dir = resolve_manifest_directory().map_err(|error| error.to_string())?;
    let generated_path = feature_path
        .strip_prefix(manifest_dir)
        .map_or_else(|_| feature_path.clone(), Path::to_path_buf);
    let expected_feature_path = LitStr::new(
        &crate::macros::scenario::paths::render_feature_path(&generated_path),
        Span::call_site(),
    );
    let expected_feature_path_tokens = quote!(#expected_feature_path).to_string();

    assert!(tokens.contains("mod "), "{tokens}");
    assert!(tokens.contains("_scenarios"), "{tokens}");
    assert!(tokens.contains("StepScope :: global ()"));
    assert!(tokens.contains(&expected_feature_path_tokens), "{tokens}");
    assert!(!tokens.contains("compile_error"));
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    Ok(())
}

#[test]
fn expand_scenarios_preserves_selected_library_scope() -> Result<(), String> {
    let (temp, _) = write_feature("Feature: Example\nScenario: works\nGiven the system works\n")
        .map_err(|error| error.to_string())?;
    let mut args = scenarios_args(temp.path());
    args.libraries = Some(vec![
        syn::parse_quote!(accounts),
        syn::parse_quote!(filesystem),
    ]);
    let tokens = expand_scenarios_tokens(args).to_string();

    assert!(tokens.contains("StepScope :: new"));
    assert!(tokens.contains("__RSTEST_BDD_STEP_LIBRARY_accounts"));
    assert!(tokens.contains("__RSTEST_BDD_STEP_LIBRARY_filesystem"));
    Ok(())
}

#[test]
fn expand_scenarios_preserves_invalid_tag_diagnostic() -> Result<(), String> {
    let (_, feature_path) =
        write_feature("Feature: Example\n").map_err(|error| error.to_string())?;
    let mut args = scenarios_args(feature_path.as_path());
    args.tag_filter = Some(LitStr::new("@", Span::call_site()));
    let tokens = expand_scenarios_tokens(args).to_string();

    assert!(tokens.contains("compile_error"));
    assert!(tokens.contains("expected tag name after '@'"), "{tokens}");
    Ok(())
}

#[test]
fn expand_scenarios_normalizes_missing_directory_errors() -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|error| error.to_string())?;
    let missing = temp.path().join("missing");
    let tokens = expand_scenarios_tokens(scenarios_args(missing.as_path())).to_string();

    assert!(tokens.contains("compile_error"));
    assert!(tokens.contains("failed to read directory"));
    assert!(tokens.contains("directory not found"));
    Ok(())
}

#[test]
fn generate_scenarios_module_preserves_module_contents() {
    let tokens = generate_scenarios_module(GeneratedScenariosModule {
        dir: PathBuf::from("tests/features/accounts"),
        dir_lit: LitStr::new("tests/features/accounts", Span::call_site()),
        feature_paths: Vec::new(),
        fallback_diagnostics: quote!(compile_error!("fallback diagnostic")),
        tests: vec![quote!(
            fn generated_test() {}
        )],
        errors: vec![quote!(compile_error!("generation error"))],
    })
    .to_string();

    let module_index = tokens
        .find("mod accounts_scenarios")
        .expect("generated module should use the feature directory name");
    let fallback_index = tokens
        .find("fallback diagnostic")
        .expect("fallback diagnostics should remain in the module");
    let test_index = tokens
        .find("fn generated_test")
        .expect("generated tests should remain in the module");
    let error_index = tokens
        .find("generation error")
        .expect("generation errors should remain in the module");

    assert!(
        tokens.contains("Scenarios auto-generated from `tests/features/accounts`."),
        "{tokens}"
    );
    assert!(fallback_index > module_index);
    assert!(fallback_index < test_index);
    assert!(test_index < error_index);
}

#[test]
fn process_scenario_skips_filtered_out_scenarios() -> Result<(), String> {
    let (_temp, feature_path) =
        write_feature("Feature: Example\n@ignored\nScenario: ignored\nGiven the system works\n")
            .map_err(|error| error.to_string())?;
    let feature = parse_and_load_feature(feature_path.as_path())
        .map(|entry| entry.feature.clone())
        .map_err(|error| error.to_string())?;
    let filter = TagExpression::parse("@selected").map_err(|error| error.to_string())?;
    let resolutions = SharedPolicyDiagnostics::for_scenario(crate::codegen::ScenarioRequest {
        harness: None,
        attributes: None,
        facts: scenario_facts(),
    });
    let context = test_context(TestContextArgs {
        feature_path: feature_path.as_path(),
        tag_filter: Some(&filter),
        library_validation_names: None,
        resolutions: &resolutions,
    });
    let mut names = HashSet::new();

    let result =
        process_first(&feature, &context, &mut names).map_err(|error| error.to_string())?;
    assert!(result.is_none());
    Ok(())
}

#[test]
#[cfg(feature = "compile-time-validation")]
#[serial]
fn process_scenario_returns_validation_errors_without_generating_a_test() -> Result<(), String> {
    clear_registered_steps_for_tests();
    let (_temp, feature_path) =
        write_feature("Feature: Example\nScenario: ambiguous\nGiven the system works\n")
            .map_err(|error| error.to_string())?;
    let feature = parse_and_load_feature(feature_path.as_path())
        .map(|entry| entry.feature.clone())
        .map_err(|error| error.to_string())?;
    let pattern = LitStr::new("the system works", Span::call_site());
    register_step_in_library(StepKeyword::Given, &pattern, "accounts");
    register_step_in_library(StepKeyword::Given, &pattern, "accounts");
    let libraries = vec![Box::<str>::from("accounts")];
    let resolutions = SharedPolicyDiagnostics::for_scenario(crate::codegen::ScenarioRequest {
        harness: None,
        attributes: None,
        facts: scenario_facts(),
    });
    let context = test_context(TestContextArgs {
        feature_path: feature_path.as_path(),
        tag_filter: None,
        library_validation_names: Some(&libraries),
        resolutions: &resolutions,
    });
    let mut names = HashSet::new();

    let result = process_first(&feature, &context, &mut names);
    let error = result
        .err()
        .ok_or_else(|| "ambiguous selected definitions should fail validation".to_owned())?
        .to_string();
    assert!(error.contains("compile_error"));
    assert!(error.contains("Ambiguous step definition"));
    assert!(names.is_empty());
    clear_registered_steps_for_tests();
    Ok(())
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial)]
fn process_scenario_generates_a_test_when_validation_succeeds() -> Result<(), String> {
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    let (_temp, feature_path) =
        write_feature("Feature: Example\nScenario: works\nGiven the system works\n")
            .map_err(|error| error.to_string())?;
    let feature = parse_and_load_feature(feature_path.as_path())
        .map(|entry| entry.feature.clone())
        .map_err(|error| error.to_string())?;
    #[cfg(feature = "compile-time-validation")]
    register_step(
        StepKeyword::Given,
        &LitStr::new("the system works", Span::call_site()),
    );
    let resolutions = SharedPolicyDiagnostics::for_scenario(crate::codegen::ScenarioRequest {
        harness: None,
        attributes: None,
        facts: scenario_facts(),
    });
    let context = test_context(TestContextArgs {
        feature_path: feature_path.as_path(),
        tag_filter: None,
        library_validation_names: None,
        resolutions: &resolutions,
    });
    let mut names = HashSet::new();

    let generated = process_first(&feature, &context, &mut names)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "valid scenario should generate a test".to_owned())?
        .to_string();
    assert!(generated.contains("fn example_works"));
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    Ok(())
}

/// Diagnostic facts for a test scenario with no user attributes.
fn scenario_facts() -> crate::codegen::ScenarioFacts {
    crate::codegen::ScenarioFacts {
        is_async: false,
        attributes: crate::codegen::UserAttributes::default(),
    }
}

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

#[path = "tests/rstest_dependency.rs"]
mod rstest_dependency;

#[path = "tests/failure_context_case_alignment.rs"]
mod failure_context_case_alignment;

#[path = "tests/outline_results.rs"]
mod outline_results;
