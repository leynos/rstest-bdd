//! Staged expansion of the `#[scenario]` macro.
//!
//! Each concern the attribute owns is a named stage, mirroring the
//! `generate_scenario_test` staging used by the `scenarios!` path. Stages
//! return [`proc_macro2::TokenStream`] errors so unit tests can exercise their
//! success and failure paths without an active macro expansion;
//! `try_scenario` performs the single conversion to `proc_macro::TokenStream`.
//!
//! [`ScenarioExpansion`] is a plain data holder, populated by direct
//! assignment like `ScenarioTestContext`. It exists so the orchestrator can
//! thread artefacts between stages without a many-argument call, not to hide
//! the stages behind builder syntax.

use camino::Utf8PathBuf;
use proc_macro2::TokenStream as TokenStream2;

use super::{
    ScenarioLookup,
    args::{ScenarioArgs, library_validation_names},
    diagnostics::build_scenario_diagnostics,
    paths::manifest_relative_feature_path,
    return_kind::classify_scenario_return,
    selection::{ensure_feature_not_empty, resolve_candidate_indices, select_scenario},
};
use crate::{
    codegen::{
        SharedPolicyDiagnostics,
        scenario::{
            FeaturePath,
            RuntimeMode,
            ScenarioConfig,
            ScenarioName,
            ScenarioReturnKind,
            generate_scenario_code,
        },
        tracking::feature_tracking_item,
    },
    parsing::{
        feature::{ScenarioData, parse_and_load_feature},
        tags::TagExpression,
    },
    utils::fixtures::{FixtureBindingCode, bind_wildcard_fixtures, extract_function_fixtures},
    validation::{
        parameters::process_scenario_outline_examples,
        placeholder::{ExampleHeaders, validate_step_placeholders},
    },
};

/// The artefacts that flow between the staged `#[scenario]` expansion.
pub(super) struct ScenarioExpansion {
    /// Return shape classified from the user's signature.
    pub(super) return_kind: ScenarioReturnKind,
    /// How the generated test should execute.
    pub(super) runtime: RuntimeMode,
    /// Manifest-relative feature path embedded in generated metadata.
    pub(super) feature_path: String,
    /// The selected scenario and its parsed steps.
    pub(super) data: ScenarioData,
    /// Closed step-library scope tokens.
    pub(super) scope: TokenStream2,
    /// Whether the scenario may be skipped without failing.
    pub(super) allow_skipped: bool,
    /// Fixture wiring extracted from the user's signature.
    pub(super) fixture_setup: FixtureBindingCode,
    /// Adapter API paths resolved at this boundary.
    pub(super) resolutions: SharedPolicyDiagnostics,
    /// Warning tokens for the generated test item.
    pub(super) fallback_diagnostics: TokenStream2,
}

/// Classify the body's return shape and choose the execution runtime.
///
/// Runs before the feature is parsed so an unsupported signature is reported
/// against the user's `fn` rather than against the feature file it names.
///
/// # Examples
///
/// ```ignore
/// let sig: syn::Signature = syn::parse_quote! { async fn case() {} };
/// let (kind, runtime) = classify_return_and_runtime(&sig)?;
/// assert!(matches!(kind, ScenarioReturnKind::Unit));
/// assert!(matches!(runtime, RuntimeMode::TokioCurrentThread));
/// ```
pub(super) fn classify_return_and_runtime(
    sig: &syn::Signature,
) -> Result<(ScenarioReturnKind, RuntimeMode), TokenStream2> {
    let return_kind = classify_scenario_return(sig).map_err(syn::Error::into_compile_error)?;
    let runtime = if sig.asyncness.is_some() {
        RuntimeMode::TokioCurrentThread
    } else {
        RuntimeMode::Sync
    };
    Ok((return_kind, runtime))
}

/// The scenario the macro arguments select, plus its embedded feature path.
pub(super) struct SelectedScenario {
    /// Embedded feature path in the Decision D3 form.
    pub(super) feature_path: String,
    /// The parsed scenario body.
    pub(super) data: ScenarioData,
}

/// Load the feature and resolve the selector and tag filter.
///
/// This is the read-only selection half of expansion: it parses the feature,
/// resolves the selector and tag filter, and returns the chosen scenario. It
/// does not touch the user's signature.
pub(super) fn select_scenario_data(args: &ScenarioArgs) -> Result<SelectedScenario, TokenStream2> {
    let path_lit = &args.path;
    let path = Utf8PathBuf::from(path_lit.value());

    // Retrieve cached feature to avoid repeated parsing.
    let feature = parse_and_load_feature(path.as_std_path())?;
    let tag_filter = parse_tag_filter(args.tag_filter.clone())?;
    ensure_feature_not_empty(path_lit, &feature).map_err(syn::Error::into_compile_error)?;
    let candidate_indices = resolve_candidate_indices(args.selector.as_ref(), &feature, path_lit)
        .map_err(syn::Error::into_compile_error)?;
    let data = select_scenario(
        ScenarioLookup {
            feature: &feature,
            candidate_indices: &candidate_indices,
            tag_filter: tag_filter.as_ref(),
        },
        args.selector.as_ref(),
        path_lit,
    )?;

    // Decision D3: the embedded feature path is manifest-relative within the
    // crate, absolute otherwise (see `manifest_relative_feature_path`).
    Ok(SelectedScenario {
        feature_path: manifest_relative_feature_path(path.as_std_path()),
        data,
    })
}

/// Parse the optional `tags = "..."` argument into a tag expression.
fn parse_tag_filter(
    tag_filter: Option<syn::LitStr>,
) -> Result<Option<super::ScenarioTagFilter>, TokenStream2> {
    tag_filter
        .map(|lit| {
            let raw = lit.value();
            TagExpression::parse(&raw)
                .map(|expr| super::ScenarioTagFilter {
                    expr,
                    span: lit.span(),
                    raw,
                })
                .map_err(|err| syn::Error::new(lit.span(), err.to_string()).into_compile_error())
        })
        .transpose()
}

/// Validate the selected scenario, then expand any outline parameters.
///
/// Outline placeholders are checked before step existence so the more precise
/// diagnostic wins when both checks would fail. The signature mutation is
/// limited to adding `#[case]` parameters that mirror the Examples headers.
pub(super) fn validate_selected_scenario(
    data: &ScenarioData,
    sig: &mut syn::Signature,
    libraries: Option<&[syn::Path]>,
) -> Result<(), TokenStream2> {
    // Validate placeholder references in scenario outline steps.
    if let Some(ref ex) = data.examples {
        validate_step_placeholders(&data.steps, ExampleHeaders::new(&ex.headers))
            .map_err(syn::Error::into_compile_error)?;
    }
    validate_steps_compile_time(&data.steps, libraries).map_or(Ok(()), Err)?;
    process_scenario_outline_examples(sig, data.examples.as_ref())?;
    Ok(())
}

/// Wire the scenario's fixture parameters into the generated step context.
///
/// A fixture whose type is `Result<T, E>` or `StepResult<T, E>` is propagated
/// with `?`, so the scenario must return a fallible type for that generated
/// code to compile. Rejecting the mismatch here produces the diagnostic
/// against the user's signature instead of a `?`-operator error inside
/// generated tokens.
///
/// # Examples
///
/// ```ignore
/// let mut sig: syn::Signature =
///     syn::parse_quote! { fn case(world: Result<World, String>) -> Result<(), String> };
/// let setup = resolve_fixture_setup(&mut sig, ScenarioReturnKind::ResultUnit)?;
/// assert!(setup.has_result_fixtures);
/// ```
pub(super) fn resolve_fixture_setup(
    sig: &mut syn::Signature,
    return_kind: ScenarioReturnKind,
) -> Result<FixtureBindingCode, TokenStream2> {
    // The two phases are explicit: binding rewrites wildcard patterns to
    // generated identifiers, and extraction only reads the bound signature.
    bind_wildcard_fixtures(sig).map_err(syn::Error::into_compile_error)?;
    let (_args, fixture_setup) =
        extract_function_fixtures(sig).map_err(syn::Error::into_compile_error)?;

    if fixture_setup.has_result_fixtures && !return_kind.is_fallible() {
        let err = syn::Error::new_spanned(
            &sig.output,
            concat!(
                "scenarios with fallible fixtures (`Result<T, E>` or `StepResult<T, E>`) ",
                "must return `Result<(), E>` or `StepResult<(), E>` to propagate ",
                "fixture initialization errors",
            ),
        );
        return Err(err.into_compile_error());
    }

    Ok(fixture_setup)
}

/// The adapter decisions this `#[scenario]` boundary owns.
pub(super) struct BoundaryDiagnostics {
    /// Resolved adapter API paths.
    pub(super) resolutions: SharedPolicyDiagnostics,
    /// Warning tokens for the generated test item.
    pub(super) fallback_diagnostics: TokenStream2,
}

/// Resolve adapter paths and the warnings this boundary owns.
pub(super) fn resolve_boundary_diagnostics(
    args: &ScenarioArgs,
    item_fn: &syn::ItemFn,
) -> Result<BoundaryDiagnostics, TokenStream2> {
    let (resolutions, fallback_diagnostics) = build_scenario_diagnostics(args, item_fn)?;
    Ok(BoundaryDiagnostics {
        resolutions,
        fallback_diagnostics,
    })
}

/// Emit native warnings once no later stage can reject this boundary.
pub(super) fn emit_boundary_warnings(diagnostics: &BoundaryDiagnostics) {
    diagnostics.resolutions.emit_native_warnings();
}

/// Assemble the scenario configuration and generate the test item.
///
/// `ScenarioConfig` borrows the user's item and the expansion's tags and
/// diagnostics, so it cannot outlive this function; assembling and generating
/// in one stage keeps those borrows local.
pub(super) fn generate_scenario(
    expansion: ScenarioExpansion,
    args: &ScenarioArgs,
    item_fn: &syn::ItemFn,
) -> TokenStream2 {
    let ScenarioExpansion {
        return_kind,
        runtime,
        feature_path,
        data:
            ScenarioData {
                name: scenario_name,
                // `#[scenario]` names the test from the annotated function, so
                // rule ownership is not needed for identifier generation here.
                rule_name: _,
                steps,
                step_lines,
                examples,
                tags,
                line,
            },
        scope,
        allow_skipped,
        fixture_setup,
        resolutions,
        fallback_diagnostics,
    } = expansion;

    let config = ScenarioConfig {
        attrs: &item_fn.attrs,
        vis: &item_fn.vis,
        sig: &item_fn.sig,
        block: &item_fn.block,
        feature_path: FeaturePath::new(feature_path),
        scenario_name: ScenarioName::new(scenario_name),
        steps,
        step_lines,
        examples,
        allow_skipped,
        line,
        tags: &tags,
        runtime,
        attribute_runtime: runtime,
        return_kind,
        harness: args.harness.as_ref(),
        attributes: args.attributes.as_ref(),
        skip_unless: args.skip_unless.as_ref(),
        resolutions: Some(&resolutions),
        fallback_diagnostics: Some(&fallback_diagnostics),
        scope,
    };

    generate_scenario_code(
        &config,
        fixture_setup.prelude.into_iter(),
        fixture_setup.ctx_inserts.into_iter(),
        fixture_setup.postlude.into_iter(),
    )
}

/// Emit the Cargo rebuild-dependency tracking item for the bound feature.
///
/// This is a sibling of the generated test function, at item scope (Decision
/// D0 in the 10.3.3 ExecPlan): once per bound feature file, independent of
/// scenario codegen, so a `tags =` filter or a harness-replaced body cannot
/// leave the file untracked.
pub(super) fn tracking_item(args: &ScenarioArgs) -> TokenStream2 {
    let path = Utf8PathBuf::from(args.path.value());
    feature_tracking_item(path.as_std_path(), args.path.span())
}

/// Validate steps at compile time, optionally against a closed library list.
///
/// Scoped and unscoped validation differ only in which validator runs; the
/// strictness flag is a build-time choice, and a build with neither validation
/// feature skips the check rather than failing it. Keeping both paths in one
/// function means the feature selection cannot drift between them.
fn validate_steps_compile_time(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[syn::Path]>,
) -> Option<TokenStream2> {
    let libraries = libraries.map(library_validation_names);
    step_validation_error(steps, libraries.as_deref()).map(syn::Error::into_compile_error)
}

/// Return the validation error selected by this build's validation feature.
///
/// The three arms are mutually exclusive build-time choices rather than
/// runtime branches: `strict-compile-time-validation` treats missing steps as
/// errors, `compile-time-validation` reports them as warnings (returning
/// `None`), and a build with neither feature reports nothing. Each arm has its
/// own predicate, so no arm wraps an always-successful `Result`.
#[cfg(feature = "strict-compile-time-validation")]
fn step_validation_error(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
) -> Option<syn::Error> {
    run_step_validator(steps, libraries, true).err()
}

/// See the strict-mode arm for the feature-selection rationale.
#[cfg(all(
    feature = "compile-time-validation",
    not(feature = "strict-compile-time-validation")
))]
fn step_validation_error(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
) -> Option<syn::Error> {
    run_step_validator(steps, libraries, false).err()
}

/// No-validation fallback: step resolution happens entirely at runtime.
#[cfg(not(feature = "compile-time-validation"))]
fn step_validation_error(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
) -> Option<syn::Error> {
    let _ = (steps, libraries);
    None
}

/// Dispatch to the scoped or unscoped validator for this build.
///
/// Only compiled when a validation feature is enabled: the `validation::steps`
/// module is itself feature-gated, so referencing it unconditionally here would
/// break builds that opt out of compile-time validation.
#[cfg(any(
    feature = "compile-time-validation",
    feature = "strict-compile-time-validation"
))]
fn run_step_validator(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
    strict: bool,
) -> Result<(), syn::Error> {
    libraries.map_or_else(
        || crate::validation::steps::validate_steps_exist(steps, strict),
        |libraries| {
            crate::validation::steps::validate_steps_exist_in_scope(steps, libraries, strict)
        },
    )
}

#[cfg(test)]
mod tests;
