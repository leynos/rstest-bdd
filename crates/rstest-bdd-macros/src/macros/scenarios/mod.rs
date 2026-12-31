//! Entry-point for the `scenarios!` macro.
//!
//! The module is split into focused helpers: `macro_args` parses the macro
//! input, `feature_discovery` walks the filesystem to enumerate `.feature`
//! files, `path_resolution` canonicalizes paths so diagnostics remain stable
//! across builds, and `test_generation` creates rstest-backed test functions.
//! This file stitches those pieces together, applying any compile-time tag
//! filters and generating the rstest-backed test functions.

mod diagnostics;
mod feature_discovery;
mod macro_args;
mod module_emission;
mod naming;
mod path_resolution;
mod step_validation;
mod test_generation;

use std::path::{Path, PathBuf};

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};

pub(crate) use self::macro_args::{
    RuntimeMode as ScenariosRuntimeMode,
    TestAttributeHint as ScenariosTestAttributeHint,
};
use self::{
    diagnostics::{check_empty_results, generated_module_diagnostics},
    feature_discovery::collect_feature_files,
    macro_args::{
        FixtureSpec,
        RuntimeMode,
        ScenariosArgs,
        library_scope_tokens,
        library_validation_names,
        runtime_compatibility_alias,
    },
    module_emission::generate_scenarios_module,
    naming::{
        allocation_error_tokens,
        feature_stem,
        manifest_relative_path,
        reserve_feature_level_names,
    },
    step_validation::validate_steps_compile_time,
    test_generation::{ScenarioTestContext, generate_scenario_test, resolve_harness_path},
};
use crate::{
    parsing::{
        feature::{extract_scenario_steps, parse_and_load_feature, scenario_view::scenario_count},
        tags::TagExpression,
    },
    utils::{
        errors::{error_to_tokens, normalized_dir_read_error},
        name_allocation::ScenarioNameAllocator,
    },
};

/// Internal data used by the macros implementation.
struct TagFilter {
    /// Stores the internal `expr` value.
    expr: TagExpression,
    /// Stores the internal `span` value.
    span: Span,
    /// Stores the internal `raw` value.
    raw: String,
}

/// Context for processing feature files, bundling configuration
/// that remains constant across multiple feature file operations.
struct FeatureProcessingContext<'a> {
    /// Stores the internal `manifest_dir` value.
    manifest_dir: &'a Path,
    /// Stores the internal `tag_filter` value.
    tag_filter: Option<&'a TagExpression>,
    /// Stores the internal `fixtures` value.
    fixtures: &'a [FixtureSpec],
    /// Stores the internal `runtime` value.
    runtime: RuntimeMode,
    /// Stores the internal `harness` value.
    harness: Option<&'a syn::Path>,
    /// Stores the internal `attributes` value.
    attributes: Option<&'a syn::Path>,
    /// Harness path actually generated against, after applying any runtime
    /// compatibility alias. Resolved once so every scenario agrees with the
    /// single diagnostic emitted at the expansion boundary.
    effective_harness: Option<&'a syn::Path>,
    /// Closed step-library scope used by every generated scenario.
    scope: &'a TokenStream2,
    /// Locally visible identities for compile-time step validation.
    library_validation_names: Option<&'a [Box<str>]>,
    /// Adapter API paths resolved once for the whole `scenarios!` expansion.
    resolutions: &'a crate::codegen::SharedPolicyDiagnostics,
}

/// Provides the internal `resolve_manifest_directory` operation.
fn resolve_manifest_directory() -> Result<PathBuf, TokenStream2> {
    std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_err(|_| {
            let err = syn::Error::new(
                Span::call_site(),
                "CARGO_MANIFEST_DIR is not set. This macro must run within Cargo.",
            );
            error_to_tokens(&err)
        })
}

/// Per-file state for processing the flattened scenarios of one feature.
struct ScenarioProcessor<'feature, 'ctx> {
    /// The parsed feature whose cases are processed.
    feature: &'feature gherkin::Feature,
    /// Generation settings shared by every case in the file.
    ctx: &'ctx ScenarioTestContext<'ctx>,
    /// Scenario namespace shared by the whole expansion.
    name_allocator: &'ctx mut ScenarioNameAllocator,
    /// Reserved names indexed by flattened case position.
    reserved_names: &'ctx [Option<String>],
}

impl ScenarioProcessor<'_, '_> {
    /// Process one scenario while preserving generation and validation order.
    fn process(&mut self, index: usize) -> Result<Option<TokenStream2>, TokenStream2> {
        let mut data = extract_scenario_steps(self.feature, Some(index))?;
        if !self
            .ctx
            .tag_filter
            .is_none_or(|filter| data.filter_by_tags(filter))
        {
            return Ok(None);
        }
        validate_steps_compile_time(&data.steps, self.ctx.library_validation_names)
            .map_err(|error| error_to_tokens(&error))?;
        let reserved_name = self.reserved_names.get(index).and_then(Option::as_deref);

        generate_scenario_test(self.ctx, self.name_allocator, data, reserved_name)
            .map(Some)
            .map_err(|error| allocation_error_tokens(&error))
    }
}

/// Provides the internal `process_scenarios` operation.
fn process_scenarios(
    feature: &gherkin::Feature,
    ctx: &ScenarioTestContext<'_>,
    name_allocator: &mut ScenarioNameAllocator,
    reserved_names: &[Option<String>],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let mut tests = Vec::new();
    let mut errors = Vec::new();
    let mut processor = ScenarioProcessor {
        feature,
        ctx,
        name_allocator,
        reserved_names,
    };

    for index in 0..scenario_count(feature) {
        match processor.process(index) {
            Ok(Some(test)) => tests.push(test),
            Ok(None) => {}
            Err(error) => errors.push(error),
        }
    }

    (tests, errors)
}
/// Provides the internal `process_feature_file` operation.
fn process_feature_file(
    abs_path: &Path,
    ctx: &FeatureProcessingContext<'_>,
    name_allocator: &mut ScenarioNameAllocator,
    reserved_names: &[Option<String>],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let rel_path = manifest_relative_path(abs_path, ctx.manifest_dir);

    let feature = match parse_and_load_feature(rel_path.as_path()) {
        Ok(entry) => entry.feature.clone(),
        Err(err) => return (Vec::new(), vec![err]),
    };

    let stem = feature_stem(&rel_path);
    let test_ctx = ScenarioTestContext {
        feature_stem: &stem,
        rel_path: &rel_path,
        tag_filter: ctx.tag_filter,
        fixtures: ctx.fixtures,
        runtime: ctx.runtime,
        harness: ctx.harness,
        attributes: ctx.attributes,
        effective_harness: ctx.effective_harness,
        scope: ctx.scope,
        library_validation_names: ctx.library_validation_names,
        resolutions: ctx.resolutions,
    };

    process_scenarios(&feature, &test_ctx, name_allocator, reserved_names)
}

/// Provides the internal `generate_tests_from_features` operation.
fn generate_tests_from_features(
    feature_paths: &[PathBuf],
    ctx: &FeatureProcessingContext<'_>,
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let mut name_allocator = ScenarioNameAllocator::new();
    // Reserve every feature-level name first: an earlier rule-owned name must
    // not displace a feature-level test declared in a later file.
    let reservations = match reserve_feature_level_names(
        feature_paths,
        ctx.manifest_dir,
        ctx.tag_filter,
        &mut name_allocator,
    ) {
        Ok(reservations) => reservations,
        Err(error) => return (Vec::new(), vec![error]),
    };
    let mut tests = Vec::new();
    let mut errors = Vec::new();

    for abs_path in feature_paths {
        let rel_path = manifest_relative_path(abs_path, ctx.manifest_dir);
        let reserved_names = reservations
            .get(&rel_path)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let (mut t, mut errs) =
            process_feature_file(abs_path.as_path(), ctx, &mut name_allocator, reserved_names);
        tests.append(&mut t);
        errors.append(&mut errs);
    }

    (tests, errors)
}

/// Provides the internal `parse_tag_filter` operation.
fn parse_tag_filter(tag_lit: Option<syn::LitStr>) -> Result<Option<TagFilter>, TokenStream2> {
    tag_lit.map_or_else(
        || Ok(None),
        |lit| match TagExpression::parse(&lit.value()) {
            Ok(expr) => Ok(Some(TagFilter {
                expr,
                span: lit.span(),
                raw: lit.value(),
            })),
            Err(err) => {
                let syn_err = syn::Error::new(lit.span(), err.to_string());
                Err(error_to_tokens(&syn_err))
            }
        },
    )
}

/// Generate every scenario, then decide whether an error replaces the module.
///
/// `E002` is decided after generation: an invocation that produces no test
/// could not fail per scenario before this diagnostic existed, so it keeps
/// compiling (decision `D46`).
fn generate_and_diagnose(
    feature_paths: &[PathBuf],
    ctx: &FeatureProcessingContext<'_>,
    tag_filter: Option<&TagFilter>,
) -> Result<(Vec<TokenStream2>, Vec<TokenStream2>), TokenStream2> {
    let (tests, mut errors) = generate_tests_from_features(feature_paths, ctx);
    check_empty_results(&tests, &mut errors, tag_filter);
    // An unreadable manifest is never excused by an empty result: no path
    // could be classified, so the invocation cannot be trusted to compile.
    if let Some(manifest) = ctx.resolutions.manifest_error() {
        return Err(manifest);
    }
    if tests.is_empty() {
        return Ok((tests, errors));
    }
    if let Some(error_tokens) = ctx.resolutions.policy_errors() {
        return Err(error_tokens);
    }
    Ok((tests, errors))
}

/// Provides the internal `scenarios` operation.
pub(crate) fn scenarios(input: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(input as ScenariosArgs);
    expand_scenarios(args)
}

/// Expand parsed `scenarios!` arguments into the generated feature module.
fn expand_scenarios(args: ScenariosArgs) -> TokenStream { expand_scenarios_tokens(args).into() }

/// Owns the values emitted in a generated scenarios module.
struct GeneratedScenariosModule {
    /// Source feature directory used to derive the module identifier.
    dir: PathBuf,
    /// Literal source directory used in the module documentation.
    dir_lit: syn::LitStr,
    /// Every discovered feature file, including files excluded by a tag filter.
    feature_paths: Vec<PathBuf>,
    /// Adapter diagnostics emitted inside the generated module.
    fallback_diagnostics: TokenStream2,
    /// Generated scenario test functions in source order.
    tests: Vec<TokenStream2>,
    /// Generation errors emitted after scenario test functions.
    errors: Vec<TokenStream2>,
}
/// Expand parsed arguments into testable proc-macro tokens.
fn expand_scenarios_tokens(args: ScenariosArgs) -> TokenStream2 {
    let ScenariosArgs {
        dir: dir_lit,
        tag_filter: tag_lit,
        fixtures,
        runtime,
        harness,
        attributes,
        libraries,
    } = args;
    let dir = PathBuf::from(dir_lit.value());
    // The alias plus an explicit harness is E002. Deciding it first means the
    // error replaces both the per-scenario rejections and the nightly
    // "redundant" warning that used to describe a fatal configuration.
    let effective_harness =
        resolve_harness_path(harness.as_ref(), runtime_compatibility_alias(runtime));
    let resolutions =
        crate::codegen::SharedPolicyDiagnostics::for_scenarios(crate::codegen::ScenariosRequest {
            harness: harness.as_ref(),
            effective_harness: effective_harness.as_ref(),
            attributes: attributes.as_ref(),
            runtime_alias: runtime_compatibility_alias(runtime).is_some(),
        });
    let tag_filter = match parse_tag_filter(tag_lit) {
        Ok(filter) => filter,
        Err(err_tokens) => return err_tokens,
    };

    let manifest_dir = match resolve_manifest_directory() {
        Ok(dir) => dir,
        Err(err_tokens) => return err_tokens,
    };

    let search_dir = manifest_dir.join(&dir);
    let feature_paths = match collect_feature_files(&search_dir) {
        Ok(paths) => paths,
        Err(err) => {
            let msg = normalized_dir_read_error(&search_dir, &err);
            let err = syn::Error::new(Span::call_site(), msg);
            return error_to_tokens(&err);
        }
    };

    // Every generated scenario reuses the resolution decided above, so a
    // feature directory with many scenarios still reports one diagnostic per
    // supplied path rather than one per generated test.
    let scope = library_scope_tokens(libraries.as_deref());
    let library_validation_names = libraries.as_deref().map(library_validation_names);

    let ctx = FeatureProcessingContext {
        manifest_dir: &manifest_dir,
        tag_filter: tag_filter.as_ref().map(|f| &f.expr),
        fixtures: &fixtures,
        runtime,
        harness: harness.as_ref(),
        attributes: attributes.as_ref(),
        effective_harness: effective_harness.as_ref(),
        scope: &scope,
        library_validation_names: library_validation_names.as_deref(),
        resolutions: &resolutions,
    };
    let (tests, errors) = match generate_and_diagnose(&feature_paths, &ctx, tag_filter.as_ref()) {
        Ok(generated) => generated,
        Err(error_tokens) => return error_tokens,
    };
    let fallback_diagnostics = generated_module_diagnostics(&resolutions, &errors, runtime);

    generate_scenarios_module(GeneratedScenariosModule {
        dir,
        dir_lit,
        feature_paths,
        fallback_diagnostics,
        tests,
        errors,
    })
}
#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "tests.rs"]
mod expansion_tests;

#[cfg(test)]
#[path = "rule_tests.rs"]
mod rule_expansion_tests;
