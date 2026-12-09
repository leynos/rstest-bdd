//! Classify a supplied `syn::Path` into a [`SlotClass`].
//!
//! Recognition must agree with code generation exactly: a path is
//! `Recognized` when — and only when — the attribute-policy resolver and the
//! first-party adapter hint agree that it names a first-party adapter. A path
//! that is not recognized but still carries first-party evidence is
//! `Evidenced`; everything else is `Foreign` and stays silent (ADR-0008 keeps
//! third-party harnesses valid without an attribute policy).
//!
//! Cargo state is read through an injected [`CrateResolver`] so unit tests can
//! reach the renamed-dependency and unresolvable branches without a real
//! manifest. Production uses [`ProcMacroCrateResolver`]; unit tests use
//! [`SyntacticCrateResolver`], which keeps the historical fiction that a
//! syntactic candidate is resolvable.

use proc_macro2::Ident;
use rstest_bdd_policy::{
    TestAttributeHint,
    resolve_test_attribute_hint_for_harness_path,
    resolve_test_attribute_hint_for_policy_path,
};

use super::model::{Framework, SlotClass};
use crate::codegen::{
    CrateSpec,
    GPUI_HARNESS,
    TOKIO_HARNESS,
    first_party_adapter_attribute_hint,
    path_last_ident_matches,
};

/// A Cargo-state read that could not be answered.
///
/// `CrateNotFound` is not an error: it is the normal answer for a package the
/// caller does not depend on. A manifest that cannot be read or parsed is
/// different, and folding it into absence would silently downgrade recognition
/// and suggested paths, so it stays explicit.
#[derive(Clone, Debug)]
pub(crate) struct ResolveError {
    /// The package whose Cargo state could not be read.
    pub(crate) package: String,
    /// What the reader reported, rendered once so the error can be cloned
    /// through the boundary's shared state.
    pub(crate) detail: String,
}

impl ResolveError {
    /// Record an unreadable answer for `package`.
    pub(crate) fn new(package: &str, source: impl std::fmt::Display) -> Self {
        Self {
            package: package.to_owned(),
            detail: source.to_string(),
        }
    }
}

impl std::error::Error for ResolveError {}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "could not read the Cargo state for `{}`: {}",
            self.package, self.detail
        )
    }
}

/// Cargo's answer about one first-party adapter crate.
pub(crate) trait CrateResolver {
    /// The root identifier under which `package_name` is a direct dependency.
    ///
    /// `Ok(None)` is the normal "not a dependency" answer; `Err` means the
    /// manifest state could not be read at all.
    fn resolved_root(&self, package_name: &str) -> Result<Option<Ident>, ResolveError>;

    /// Whether syntactic evidence alone may treat `package_name` as present.
    ///
    /// Production ties this to [`Self::resolved_root`]; the unit-test
    /// implementation keeps the historical stub in which a syntactic
    /// candidate counts as present even though no renamed root can match.
    fn is_direct_dependency(&self, package_name: &str) -> Result<bool, ResolveError>;
}

/// The resolver used by every real macro expansion.
#[cfg(not(test))]
pub(crate) struct ProcMacroCrateResolver;

#[cfg(not(test))]
impl CrateResolver for ProcMacroCrateResolver {
    fn resolved_root(&self, package_name: &str) -> Result<Option<Ident>, ResolveError> {
        map_crate_answer(package_name, proc_macro_crate::crate_name(package_name))
    }

    fn is_direct_dependency(&self, package_name: &str) -> Result<bool, ResolveError> {
        self.resolved_root(package_name).map(|root| root.is_some())
    }
}

/// The resolver unit tests see by default.
///
/// The macros crate does not depend on the adapter crates, so a real resolver
/// reports them absent in a unit test. Reusing that answer would make every
/// syntactic case unresolvable and change the meaning of the existing tests;
/// this stub keeps the pre-existing split, where a syntactic candidate carries
/// evidence but no renamed root matches.
///
/// `rstest` is the exception because the unit-test package genuinely declares
/// it as a dev-dependency, so the canonical root is the answer a real resolver
/// gives. Every test that renders generated attributes therefore exercises the
/// production path, and a renamed or missing answer is injected explicitly.
#[cfg(test)]
pub(crate) struct SyntacticCrateResolver;

#[cfg(test)]
impl CrateResolver for SyntacticCrateResolver {
    fn resolved_root(&self, package_name: &str) -> Result<Option<Ident>, ResolveError> {
        let is_rstest = package_name == crate::codegen::rstest::RSTEST_PACKAGE;
        Ok(is_rstest.then(|| Ident::new(package_name, proc_macro2::Span::call_site())))
    }

    fn is_direct_dependency(&self, _: &str) -> Result<bool, ResolveError> { Ok(true) }
}

/// The resolver a boundary uses when none is injected.
#[cfg(not(test))]
pub(crate) fn default_resolver() -> &'static dyn CrateResolver { &ProcMacroCrateResolver }

/// The resolver a boundary uses when none is injected.
#[cfg(test)]
pub(crate) fn default_resolver() -> &'static dyn CrateResolver { &SyntacticCrateResolver }

/// The Cargo answers path recognition needs, read once per call.
///
/// Both adapter roots are read together so the predicates stay pure and every
/// caller decides in one place what an unreadable manifest means.
pub(crate) struct AdapterRoots {
    /// Each adapter package and the root Cargo resolved it to, if any.
    answers: [(&'static str, Option<Ident>); 2],
}

impl AdapterRoots {
    /// Read both answers, reporting the first unreadable manifest.
    pub(crate) fn read(resolver: &dyn CrateResolver) -> Result<Self, ResolveError> {
        let tokio = resolver.resolved_root(TOKIO_HARNESS.package_name)?;
        let gpui = resolver.resolved_root(GPUI_HARNESS.package_name)?;
        Ok(Self::new(tokio, gpui))
    }

    /// Read both answers, treating an unreadable manifest as absence.
    ///
    /// Generated code must stay total: the boundary reports the failure and
    /// produces no code, so recognition only needs a usable fallback here.
    pub(crate) fn read_or_absent(resolver: &dyn CrateResolver) -> Self {
        Self::new(
            resolver
                .resolved_root(TOKIO_HARNESS.package_name)
                .ok()
                .flatten(),
            resolver
                .resolved_root(GPUI_HARNESS.package_name)
                .ok()
                .flatten(),
        )
    }

    /// Build from the two answers, in probe order.
    fn new(tokio: Option<Ident>, gpui: Option<Ident>) -> Self {
        Self {
            answers: [
                (TOKIO_HARNESS.package_name, tokio),
                (GPUI_HARNESS.package_name, gpui),
            ],
        }
    }

    /// The root Cargo resolved `spec` to, when it is a dependency.
    pub(crate) fn root(&self, spec: &CrateSpec) -> Option<&Ident> {
        self.answers
            .iter()
            .find(|(package, _)| *package == spec.package_name)
            .and_then(|(_, root)| root.as_ref())
    }
}

/// The crate root each suggested path must use.
///
/// Computed once at construction, so rendering never reads Cargo state. A
/// renamed dependency is told to use the name it actually has; everything else
/// gets the canonical name.
#[derive(Clone)]
pub(super) struct CanonicalRoots {
    /// Root a Tokio suggestion must use.
    tokio: String,
    /// Root a GPUI suggestion must use.
    gpui: String,
}

impl CanonicalRoots {
    /// Derive the suggested roots from the answers already read.
    pub(super) fn from_answers(roots: &AdapterRoots) -> Self {
        Self {
            tokio: suggested_root(&TOKIO_HARNESS, roots),
            gpui: suggested_root(&GPUI_HARNESS, roots),
        }
    }

    /// The root a suggestion for `framework` must use.
    pub(super) fn for_framework(&self, framework: Framework) -> &str {
        match framework {
            Framework::Tokio => &self.tokio,
            Framework::Gpui => &self.gpui,
        }
    }
}

/// The root to suggest for one adapter.
fn suggested_root(spec: &CrateSpec, roots: &AdapterRoots) -> String {
    roots
        .root(spec)
        .map_or_else(|| spec.default_crate_name.to_owned(), ToString::to_string)
}

/// Classify a `harness = ...` path.
pub(crate) fn classify_harness_path(
    path: &syn::Path,
    resolver: &dyn CrateResolver,
) -> Result<SlotClass, ResolveError> {
    classify(path, resolver, resolve_test_attribute_hint_for_harness_path)
}

/// Classify an `attributes = ...` path.
pub(crate) fn classify_policy_path(
    path: &syn::Path,
    resolver: &dyn CrateResolver,
) -> Result<SlotClass, ResolveError> {
    classify(path, resolver, resolve_test_attribute_hint_for_policy_path)
}

/// A policy-table lookup for one slot kind.
type Lookup = fn(&[&str]) -> Option<TestAttributeHint>;

/// Classify through the slot's own policy table and the shared adapter hint.
///
/// The Cargo answers are read first: an unreadable manifest is reported, never
/// folded into "not recognized".
fn classify(
    path: &syn::Path,
    resolver: &dyn CrateResolver,
    lookup: Lookup,
) -> Result<SlotClass, ResolveError> {
    let roots = AdapterRoots::read(resolver)?;
    if let Some(hint) = recognized_hint(path, &roots, lookup) {
        return Ok(SlotClass::Recognized(hint));
    }
    let evidence = evidence_framework(path, resolver, &roots)?;
    Ok(evidence.map_or(SlotClass::Foreign, SlotClass::Evidenced))
}

/// The hint a path selects, using exactly the code generator's predicates.
fn recognized_hint(
    path: &syn::Path,
    roots: &AdapterRoots,
    lookup: Lookup,
) -> Option<TestAttributeHint> {
    let names = segment_names(path);
    let segments = names.iter().map(String::as_str).collect::<Vec<_>>();
    lookup(&segments).or_else(|| first_party_adapter_attribute_hint(path, roots))
}

/// The path's segments, as the policy tables spell them.
fn segment_names(path: &syn::Path) -> Vec<String> {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
}

/// The framework a path evidences, when it evidences one.
///
/// Evidence needs three things together: the adapter type name in the final
/// position, the crate's identifier somewhere below the root, and the crate
/// resolvable as a direct dependency. A path that merely ends in
/// `TokioHarness` is a custom type (ADR-0017), and a canonical root is
/// recognition rather than evidence, so it never reaches this function.
fn evidence_framework(
    path: &syn::Path,
    resolver: &dyn CrateResolver,
    roots: &AdapterRoots,
) -> Result<Option<Framework>, ResolveError> {
    for framework in [Framework::Tokio, Framework::Gpui] {
        let spec = adapter_spec(framework);
        let applies = path_last_ident_matches(path, spec.adapter_type_names)
            && crate_identifier_below_root(path, spec, roots);
        if applies && resolver.is_direct_dependency(spec.package_name)? {
            return Ok(Some(framework));
        }
    }
    Ok(None)
}

/// Whether the adapter crate's identifier appears anywhere below the root.
///
/// Both spellings count: the canonical crate identifier, and — for a renamed
/// dependency — the root identifier Cargo resolved it to, so a nested path
/// such as `a::tok::TokioHarness` still carries evidence.
fn crate_identifier_below_root(path: &syn::Path, spec: &CrateSpec, roots: &AdapterRoots) -> bool {
    let renamed = roots.root(spec);
    path.segments.iter().skip(1).any(|segment| {
        segment.ident == spec.default_crate_name
            || renamed.is_some_and(|root| segment.ident == *root)
    })
}

/// The crate specification for a framework.
pub(super) fn adapter_spec(framework: Framework) -> &'static CrateSpec {
    match framework {
        Framework::Tokio => &TOKIO_HARNESS,
        Framework::Gpui => &GPUI_HARNESS,
    }
}

/// Map a `proc_macro_crate` answer onto the resolver contract.
///
/// `CrateNotFound` is the normal "not a dependency" answer; every other error
/// means the manifest state could not be read, so it stays explicit.
pub(super) fn map_crate_answer(
    package_name: &str,
    answer: Result<proc_macro_crate::FoundCrate, proc_macro_crate::Error>,
) -> Result<Option<Ident>, ResolveError> {
    match answer {
        Ok(proc_macro_crate::FoundCrate::Itself) => Ok(Some(crate_root(package_name))),
        Ok(proc_macro_crate::FoundCrate::Name(name)) => Ok(Some(crate_root(&name))),
        Err(proc_macro_crate::Error::CrateNotFound { .. }) => Ok(None),
        Err(source) => Err(ResolveError::new(package_name, source)),
    }
}

/// A crate-name identifier for a resolved root.
fn crate_root(name: &str) -> Ident {
    Ident::new(&name.replace('-', "_"), proc_macro2::Span::call_site())
}
