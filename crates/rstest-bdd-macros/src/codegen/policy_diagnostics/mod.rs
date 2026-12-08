//! Harness and attribute-policy diagnostics, decided once per expansion.
//!
//! Procedural macros cannot evaluate trait methods, so the macros recognize
//! first-party adapters by the spelling of the supplied paths. When a path is
//! not the spelling they expect, the generated test quietly changes shape:
//! `#[gpui::test]` disappears, or the build fails with an error that names
//! neither the cause nor the fix.
//!
//! This module owns that diagnosis end to end. A boundary supplies the paths
//! it was given, [`classify`](classify) turns each into a [`SlotClass`],
//! [`diagnose`](model::diagnose) decides the findings, and the renderer turns
//! them into warnings carrying a stable code and a fix. Resolution is pure and
//! side-effect free: only the owning boundary emits through
//! [`SharedPolicyDiagnostics::emit_native_warnings`] and collects
//! [`SharedPolicyDiagnostics::warning_tokens`], and it does so once however
//! many tests it generates, so the cardinality contract is structural rather
//! than counted.
//!
//! The module is deliberately separate from `codegen::scenario::emit`, which
//! assembles the generated test item; this one owns only diagnostics.

mod classify;
mod emit;
mod inputs;
mod message;
mod model;
mod render;
mod resolution;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use proc_macro2::{Ident, TokenStream as TokenStream2};

#[cfg(test)]
pub(crate) use self::model::Framework;
use self::{
    classify::CanonicalRoots,
    model::{PolicyInputs, diagnose},
};
pub(crate) use self::{
    classify::{
        AdapterRoots,
        CrateResolver,
        ResolveError,
        classify_harness_path,
        classify_policy_path,
        default_resolver,
    },
    model::{PolicyFindings, SlotClass},
    resolution::selected_hint,
};
use crate::codegen::{HarnessApiResolution, RstestResolution, resolve_harness_api_with};

/// The diagnostics one expansion boundary owns.
///
/// The two API resolutions are what generated code consumes; the state is what
/// diagnostics consume. They are separate because `scenarios!` classifies the
/// *explicit* `harness` argument but generates against the path the runtime
/// alias supplies. The resolved `rstest` path belongs to the same boundary
/// because every generated test carries it, and one read per expansion stops a
/// directory of scenarios from repeating the Cargo lookup.
#[derive(Clone)]
pub(crate) struct SharedPolicyDiagnostics {
    /// API resolution for the harness path generated against, if any.
    pub(crate) harness: Option<HarnessApiResolution>,
    /// API resolution for the supplied attribute-policy path, if any.
    pub(crate) attributes: Option<HarnessApiResolution>,
    /// Cargo's answer about the consumer's `rstest` dependency.
    rstest: RstestResolution,
    /// Classified slots, spans, and findings; absent for an API-only value.
    state: Option<DiagnosticState>,
}

/// The classified inputs and decided findings for one boundary.
#[derive(Clone)]
struct DiagnosticState {
    /// The explicit user arguments, already classified.
    inputs: PolicyInputs,
    /// A Cargo state that could not be read, when one was encountered.
    manifest_error: Option<ResolveError>,
    /// The terminal identifier of each explicit path.
    slots: SlotIdents,
    /// What the classifier found.
    findings: PolicyFindings,
    /// The roots suggested paths are rendered against.
    roots: CanonicalRoots,
}

/// The terminal identifiers a rendered diagnostic can point at.
#[derive(Clone)]
struct SlotIdents {
    /// Terminal identifier of the explicit `harness` path.
    harness: Option<Ident>,
    /// Terminal identifier of the explicit `attributes` path.
    attributes: Option<Ident>,
}

/// The paths one `#[scenario]` expansion supplies.
#[derive(Clone, Copy)]
pub(crate) struct ScenarioRequest<'a> {
    /// The explicit `harness = ...` argument.
    pub(crate) harness: Option<&'a syn::Path>,
    /// The explicit `attributes = ...` argument.
    pub(crate) attributes: Option<&'a syn::Path>,
    /// The facts about the annotated function.
    pub(crate) facts: ScenarioFacts,
}

/// The paths one `scenarios!` expansion supplies.
#[derive(Clone, Copy)]
pub(crate) struct ScenariosRequest<'a> {
    /// The explicit `harness = ...` argument.
    pub(crate) harness: Option<&'a syn::Path>,
    /// The path generated code runs against, after any alias.
    pub(crate) effective_harness: Option<&'a syn::Path>,
    /// The explicit `attributes = ...` argument.
    pub(crate) attributes: Option<&'a syn::Path>,
    /// Whether the deprecated `runtime` alias was supplied.
    pub(crate) runtime_alias: bool,
}

/// Either shape one boundary diagnoses.
#[derive(Clone, Copy)]
enum BoundaryRequest<'a> {
    /// A `#[scenario]` expansion.
    Scenario(ScenarioRequest<'a>),
    /// A `scenarios!` expansion.
    Scenarios(ScenariosRequest<'a>),
}

impl<'a> BoundaryRequest<'a> {
    /// The explicit harness argument, if any.
    fn explicit_harness(self) -> Option<&'a syn::Path> {
        match self {
            Self::Scenario(request) => request.harness,
            Self::Scenarios(request) => request.harness,
        }
    }

    /// The path generated code runs against, if any.
    fn effective_harness(self) -> Option<&'a syn::Path> {
        match self {
            Self::Scenario(request) => request.harness,
            Self::Scenarios(request) => request.effective_harness,
        }
    }

    /// The explicit attributes argument, if any.
    fn attributes(self) -> Option<&'a syn::Path> {
        match self {
            Self::Scenario(request) => request.attributes,
            Self::Scenarios(request) => request.attributes,
        }
    }

    /// The classified inputs, with the supplied classes.
    fn inputs(self, harness: SlotClass, attributes: SlotClass) -> PolicyInputs {
        match self {
            Self::Scenario(request) => PolicyInputs::Scenario {
                harness,
                attributes,
                is_async: request.facts.is_async,
                has_executor_attr: request.facts.attributes.has_executor,
                has_tokio_test_attr: request.facts.attributes.has_tokio_test,
                has_gpui_test_attr: request.facts.attributes.has_gpui_test,
            },
            Self::Scenarios(request) => PolicyInputs::Scenarios {
                harness,
                attributes,
                runtime_alias: request.runtime_alias,
            },
        }
    }
}

/// The facts the `#[scenario]` boundary knows about its function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScenarioFacts {
    /// Whether the annotated function is `async`.
    pub(crate) is_async: bool,
    /// The attributes the author already wrote.
    pub(crate) attributes: UserAttributes,
}

/// The user-written attributes one expansion can see.
///
/// Three separate facts: `rstest` accepts an `async` test when any attribute's
/// last segment is `test`, while the generator deduplicates only against the
/// exact `#[tokio::test]` and `#[gpui::test]` spellings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UserAttributes {
    /// Whether any attribute satisfies `rstest`'s asynchronous-test rule.
    pub(crate) has_executor: bool,
    /// Whether the function already carries `#[tokio::test]`.
    pub(crate) has_tokio_test: bool,
    /// Whether the function already carries `#[gpui::test]`.
    pub(crate) has_gpui_test: bool,
}

impl SharedPolicyDiagnostics {
    /// Resolve the inputs of a `#[scenario]` expansion.
    pub(crate) fn for_scenario(request: ScenarioRequest<'_>) -> Self {
        Self::for_scenario_with(request, default_resolver())
    }

    /// Resolve a `#[scenario]` expansion against an injected resolver.
    ///
    /// Boundary verification uses this to exercise the production wiring with a
    /// chosen Cargo answer instead of the unit-test stub.
    pub(crate) fn for_scenario_with(
        request: ScenarioRequest<'_>,
        resolver: &'static dyn CrateResolver,
    ) -> Self {
        Self::resolve(BoundaryRequest::Scenario(request), resolver)
    }

    /// Resolve the inputs of a `scenarios!` expansion.
    ///
    /// `effective_harness` is the path the generated tests run against, which
    /// the deprecated `runtime` alias supplies when the user wrote no harness.
    /// Classification deliberately uses `harness` instead (decision D21): an
    /// alias is not a supplied harness.
    pub(crate) fn for_scenarios(request: ScenariosRequest<'_>) -> Self {
        Self::for_scenarios_with(request, default_resolver())
    }

    /// Resolve a `scenarios!` expansion against an injected resolver.
    pub(crate) fn for_scenarios_with(
        request: ScenariosRequest<'_>,
        resolver: &'static dyn CrateResolver,
    ) -> Self {
        Self::resolve(BoundaryRequest::Scenarios(request), resolver)
    }

    /// Resolve API paths only, for direct code generation.
    ///
    /// Direct generation never emits, so this value carries no findings. It
    /// exists so `codegen::scenario` can resolve the paths a caller supplied
    /// without pretending a boundary ran.
    pub(crate) fn resolve_api(harness: Option<&syn::Path>, attributes: Option<&syn::Path>) -> Self {
        Self::resolve_api_with(harness, attributes, default_resolver())
    }

    /// Resolve API paths only, against an injected resolver.
    pub(crate) fn resolve_api_with(
        harness: Option<&syn::Path>,
        attributes: Option<&syn::Path>,
        resolver: &'static dyn CrateResolver,
    ) -> Self {
        Self {
            harness: harness.map(|path| resolve_harness_api_with(path, resolver)),
            attributes: attributes.map(|path| resolve_harness_api_with(path, resolver)),
            rstest: RstestResolution::read(resolver),
            state: None,
        }
    }

    /// Classify the explicit paths and decide the findings.
    ///
    /// The Cargo answers are read once here. A read failure is stored, not
    /// folded into absence, and `errors()` reports it on every boundary path.
    fn resolve(request: BoundaryRequest<'_>, resolver: &'static dyn CrateResolver) -> Self {
        let mut manifest_error = None;
        let roots = AdapterRoots::read(resolver).unwrap_or_else(|error| {
            manifest_error = Some(error);
            AdapterRoots::read_or_absent(resolver)
        });
        // The same Cargo state answers for every generated path, so an
        // unreadable manifest is recorded here too: the boundary reports the
        // cause rather than misreporting it as a missing dependency.
        let rstest = RstestResolution::read(resolver);
        if let RstestResolution::Unreadable(error) = &rstest {
            manifest_error.get_or_insert_with(|| error.clone());
        }
        let explicit_harness = request.explicit_harness();
        let attributes = request.attributes();
        let mut classify = |path: &syn::Path, is_harness: bool| {
            let answer = if is_harness {
                classify_harness_path(path, resolver)
            } else {
                classify_policy_path(path, resolver)
            };
            answer.unwrap_or_else(|error| {
                manifest_error.get_or_insert(error);
                SlotClass::Foreign
            })
        };
        let harness = explicit_harness.map_or(SlotClass::Absent, |path| classify(path, true));
        let attribute_slot = attributes.map_or(SlotClass::Absent, |path| classify(path, false));
        let inputs = request.inputs(harness, attribute_slot);
        Self {
            harness: request
                .effective_harness()
                .map(|path| resolve_harness_api_with(path, resolver)),
            attributes: attributes.map(|path| resolve_harness_api_with(path, resolver)),
            rstest,
            state: Some(DiagnosticState {
                inputs,
                manifest_error,
                slots: SlotIdents {
                    harness: explicit_harness.and_then(terminal_ident),
                    attributes: attributes.and_then(terminal_ident),
                },
                findings: diagnose(inputs),
                roots: CanonicalRoots::from_answers(&roots),
            }),
        }
    }

    /// The findings this boundary decided.
    ///
    /// An API-only value reports no findings, which is truthful: no boundary
    /// diagnosed it. Only verification reads this: emission renders the same
    /// state directly.
    #[cfg(test)]
    pub(crate) fn findings(&self) -> PolicyFindings {
        self.state
            .as_ref()
            .map_or_else(PolicyFindings::default, |state| state.findings)
    }

    /// Drop findings that reason about an inferred or required test attribute.
    ///
    /// Callable `#[scenario(..., attributes = [])]` expansions deliberately
    /// emit no test attribute, so W002, W003, and E001 cannot describe them.
    /// Manifest failures and path warnings are unaffected: an unreadable Cargo
    /// state still suppresses every channel, and a non-canonical harness path
    /// still changes which API types are generated against.
    #[must_use]
    pub(crate) fn without_attribute_inference(mut self) -> Self {
        if let Some(state) = self.state.as_mut() {
            state.findings.missing_attribute_policy = false;
            state.findings.conflicting_frameworks = None;
            state.findings.missing_executor = false;
        }
        self
    }

    /// The errors this boundary would report, without emitting anything.
    ///
    /// A manifest failure comes first: it explains why no path could be
    /// resolved, so it replaces policy errors rather than accompanying them.
    pub(crate) fn errors(&self) -> Option<TokenStream2> {
        self.manifest_error().or_else(|| self.policy_errors())
    }

    /// The resolved `rstest` path generated tests must carry.
    pub(crate) fn rstest(&self) -> &RstestResolution { &self.rstest }

    /// The unreadable-manifest error alone, if Cargo state could not be read.
    ///
    /// `scenarios!` checks this before deciding whether an empty expansion may
    /// keep compiling; a manifest failure is never excused by an empty result.
    pub(crate) fn manifest_error(&self) -> Option<TokenStream2> {
        let state = self.state.as_ref()?;
        let error = state.manifest_error.as_ref()?;
        let message = format!(
            "rstest-bdd cannot read the Cargo manifest, so generated dependency \
             paths cannot be resolved: {error}"
        );
        Some(syn::Error::new(proc_macro2::Span::call_site(), message).into_compile_error())
    }

    /// The errors decided for the boundary's generated tests.
    ///
    /// This is the missing-`rstest` error, when the expansion generates at
    /// least one test, followed by the path findings. It is not the manifest
    /// failure. An API-only value diagnoses nothing: no boundary ran, so it
    /// owns no user-facing error even when Cargo could not name `rstest`.
    pub(crate) fn policy_errors(&self) -> Option<TokenStream2> {
        self.state.as_ref()?;
        render::rstest_error(&self.rstest).or_else(|| self.state.as_ref().and_then(render::errors))
    }

    /// The warning tokens this boundary owns. Pure.
    ///
    /// Policy errors suppress warnings structurally: the boundary returns
    /// before reaching either channel. Only a manifest failure is suppressed
    /// defensively here, so an accepted empty `scenarios!` expansion keeps its
    /// warnings even when `rstest` is missing and no E003 was reported.
    pub(crate) fn warning_tokens(&self) -> TokenStream2 {
        if self.manifest_error().is_some() {
            return TokenStream2::new();
        }
        self.state.as_ref().map_or_else(TokenStream2::new, |state| {
            emit::warning_tokens(&render::warnings(state))
        })
    }

    /// Emit the native warnings this boundary owns.
    ///
    /// This is the command half: call it at most once per boundary, after the
    /// boundary's last fallible step succeeds, because nightly emission is a
    /// side effect. A manifest failure suppresses it defensively; policy
    /// errors never reach it.
    pub(crate) fn emit_native_warnings(&self) {
        if self.manifest_error().is_some() {
            return;
        }
        if let Some(state) = self.state.as_ref() {
            emit::emit_native(&render::warnings(state));
        }
    }
}

/// The terminal identifier of a supplied path.
fn terminal_ident(path: &syn::Path) -> Option<Ident> {
    path.segments.last().map(|segment| segment.ident.clone())
}
