//! Error-path tests for Cargo reads.
//!
//! An unreadable manifest must be reported by every boundary that reads Cargo
//! state, must silence that boundary's warnings, and must never be folded into
//! "not recognized" or "not a dependency".

use proc_macro2::{Ident, Span};
use rstest::rstest;

use super::super::{
    AdapterRoots,
    CanonicalRoots,
    CrateResolver,
    DiagnosticState,
    PolicyInputs,
    ResolveError,
    ScenarioFacts,
    ScenarioRequest,
    ScenariosRequest,
    SharedPolicyDiagnostics,
    SlotClass,
    SlotIdents,
    classify::{classify_harness_path, map_crate_answer},
    default_resolver,
    model::{Framework, diagnose},
    render,
};

/// A resolver whose chosen read fails.
struct FailingResolver {
    /// Whether `resolved_root` fails.
    fails_root: bool,
    /// Whether `is_direct_dependency` fails.
    fails_dependency: bool,
}

impl FailingResolver {
    /// A resolver that fails the named reads.
    const fn new(fails_root: bool, fails_dependency: bool) -> Self {
        Self {
            fails_root,
            fails_dependency,
        }
    }

    /// The failure every read reports.
    fn failure(package: &str) -> ResolveError {
        ResolveError::new(package, "the manifest could not be read")
    }
}

impl CrateResolver for FailingResolver {
    fn resolved_root(&self, package: &str) -> Result<Option<Ident>, ResolveError> {
        if self.fails_root {
            Err(Self::failure(package))
        } else {
            Ok(Some(Ident::new("tok", Span::call_site())))
        }
    }

    fn is_direct_dependency(&self, package: &str) -> Result<bool, ResolveError> {
        if self.fails_dependency {
            Err(Self::failure(package))
        } else {
            Ok(true)
        }
    }
}

/// A resolver whose manifest cannot be read at all.
static UNREADABLE: FailingResolver = FailingResolver::new(true, false);

/// A resolver that reads roots but fails the dependency question.
static UNREADABLE_DEPENDENCY: FailingResolver = FailingResolver::new(false, true);

/// The facts of a plain synchronous scenario.
fn facts() -> ScenarioFacts {
    ScenarioFacts {
        is_async: false,
        attributes: crate::codegen::UserAttributes::default(),
    }
}

/// Render tokens as text for content assertions.
fn text(tokens: &proc_macro2::TokenStream) -> String { tokens.to_string() }

/// Which expansion boundary a case exercises.
#[derive(Clone, Copy)]
enum Boundary {
    /// A `#[scenario]` expansion.
    Scenario,
    /// A `scenarios!` expansion.
    Scenarios,
}

/// Build the chosen boundary against `resolver`.
fn boundary(kind: Boundary, resolver: &'static dyn CrateResolver) -> SharedPolicyDiagnostics {
    match kind {
        Boundary::Scenario => SharedPolicyDiagnostics::for_scenario_with(
            ScenarioRequest {
                harness: None,
                attributes: None,
                facts: facts(),
            },
            resolver,
        ),
        Boundary::Scenarios => SharedPolicyDiagnostics::for_scenarios_with(
            ScenariosRequest {
                harness: None,
                effective_harness: None,
                attributes: None,
                runtime_alias: false,
            },
            resolver,
        ),
    }
}

#[rstest]
#[case::scenario(Boundary::Scenario)]
#[case::scenarios(Boundary::Scenarios)]
fn an_unreadable_manifest_is_reported_at_every_boundary(#[case] kind: Boundary) {
    let diagnostics = boundary(kind, &UNREADABLE);
    let error = diagnostics.errors().map_or_else(
        || panic!("an unreadable manifest must be reported"),
        |tokens| text(&tokens),
    );

    assert!(
        error.contains("cannot read the Cargo manifest"),
        "the error must name the manifest: {error}"
    );
    assert!(
        diagnostics.manifest_error().is_some(),
        "the manifest query must report the failure on its own"
    );
    assert!(
        diagnostics.warning_tokens().is_empty(),
        "an erroring boundary must emit no warning tokens"
    );
}

#[test]
fn a_failed_dependency_read_is_not_absence() {
    let path: syn::Path = syn::parse_quote!(alias::rstest_bdd_harness_tokio::TokioHarness);
    let answer = classify_harness_path(&path, &UNREADABLE_DEPENDENCY);

    assert!(
        answer.is_err(),
        "a failed dependency read must be reported, never read as Foreign: {answer:?}"
    );
}

#[test]
fn a_manifest_failure_suppresses_a_would_be_warning() {
    let inputs = PolicyInputs::Scenarios {
        harness: SlotClass::Evidenced(Framework::Gpui),
        attributes: SlotClass::Absent,
        runtime_alias: false,
    };
    let ident = Ident::new("GpuiHarness", Span::call_site());
    let state = DiagnosticState {
        inputs,
        manifest_error: Some(ResolveError::new("rstest-bdd-harness-gpui", "unreadable")),
        slots: SlotIdents {
            harness: Some(ident),
            attributes: None,
        },
        findings: diagnose(inputs),
        roots: CanonicalRoots::from_answers(&AdapterRoots::read_or_absent(default_resolver())),
    };
    assert!(
        !render::warnings(&state).is_empty(),
        "the state must carry a finding, or the suppression assertion is vacuous"
    );

    let diagnostics = SharedPolicyDiagnostics {
        harness: None,
        attributes: None,
        state: Some(state),
    };
    assert!(
        diagnostics.warning_tokens().is_empty(),
        "the manifest failure must suppress the marker tokens"
    );
}

#[test]
fn api_resolution_stays_total_when_the_manifest_fails() {
    let path: syn::Path = syn::parse_quote!(alias::rstest_bdd_harness_tokio::TokioHarness);
    let api = SharedPolicyDiagnostics::resolve_api_with(Some(&path), None, &UNREADABLE);
    let resolved = api
        .harness
        .as_ref()
        .map(|resolution| resolution.api_path.to_string())
        .unwrap_or_default();
    let expected = crate::codegen::rstest_bdd_harness_path().to_string();

    assert_eq!(
        resolved, expected,
        "a failed read must fall back to the base harness API path"
    );
    assert!(
        api.errors().is_none(),
        "an API-only value diagnoses nothing; the boundary owns the error"
    );
}

#[test]
fn a_missing_crate_maps_to_no_dependency() {
    let answer = map_crate_answer(
        "rstest-bdd-harness-tokio",
        Err(proc_macro_crate::Error::CrateNotFound {
            crate_name: "rstest-bdd-harness-tokio".to_owned(),
            path: std::path::PathBuf::from("Cargo.toml"),
        }),
    );

    assert!(
        matches!(answer, Ok(None)),
        "CrateNotFound is the normal absence answer: {answer:?}"
    );
}

#[test]
fn any_other_cargo_error_is_reported() {
    let answer = map_crate_answer(
        "rstest-bdd-harness-tokio",
        Err(proc_macro_crate::Error::CargoManifestDirNotSet),
    );

    assert!(
        answer.is_err(),
        "an unreadable manifest must not become absence: {answer:?}"
    );
}
