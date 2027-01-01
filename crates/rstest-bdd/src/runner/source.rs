//! Source identity for a scenario plan and its steps.
//!
//! The path is opaque to the runtime: a `.feature` file, a Markdown document,
//! or any other identifier a frontend chooses. Nothing here knows what Gherkin
//! is, which is what lets a non-Gherkin frontend keep its own source paths and
//! line numbers all the way into the outcome.

use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

use super::{plan::ScenarioPlan, plan_labels::PlanLabels};

/// A source path that is `const`-constructible on the macro path and shared on
/// the dynamic path.
///
/// The variant is a **storage choice**, not part of the path's identity. A
/// `Static` and a `Shared` path holding the same text compare equal and hash
/// alike, because a frontend that parsed a document into an owned buffer and
/// the same frontend compiling a literal for it are describing one document.
/// Equality reaching `SourceLocation`, `StepOutcome`, and `ScenarioOutcome`
/// would otherwise report two records of one document as different records.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::SourcePath;
///
/// let static_path = SourcePath::Static("notes/arithmetic.md");
/// assert_eq!(static_path.as_str(), "notes/arithmetic.md");
///
/// let shared: SourcePath = std::sync::Arc::<str>::from("spec/cases.toml").into();
/// assert_eq!(shared.as_str(), "spec/cases.toml");
///
/// // The storage differs; the path does not.
/// let same: SourcePath = std::sync::Arc::<str>::from("notes/arithmetic.md").into();
/// assert_eq!(static_path, same);
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum SourcePath {
    /// A path known at compile time; [`Clone`] is a copy.
    Static(&'static str),
    /// A path parsed at run time and shared across a scenario's steps.
    Shared(Arc<str>),
}

impl Default for SourcePath {
    /// An empty path, so a defaulted plan honestly reports that no document
    /// was named rather than inventing one.
    fn default() -> Self { Self::Static("") }
}

impl SourcePath {
    /// Borrow the path as a string slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::SourcePath;
    ///
    /// assert_eq!(SourcePath::Static("a.md").as_str(), "a.md");
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Static(path) => path,
            Self::Shared(path) => path,
        }
    }
}

// The three trait impls below are written by hand rather than derived, and
// they are one decision, not three: the variant is a storage choice, so the
// path text is the whole of the identity. A derived `PartialEq` compares the
// discriminant first and would call `Static("a.md")` and
// `Shared(Arc::from("a.md"))` unequal despite their holding the same path.
//
// `Hash` must hash the same basis as `Eq` compares, or a map keyed by any of
// these types would fail to find a key it had just inserted — the classic
// inconsistency, and one the compiler cannot see.
impl PartialEq for SourcePath {
    fn eq(&self, other: &Self) -> bool { self.as_str() == other.as_str() }
}

impl Eq for SourcePath {}

impl Hash for SourcePath {
    fn hash<H: Hasher>(&self, state: &mut H) { self.as_str().hash(state); }
}

impl std::fmt::Display for SourcePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for SourcePath {
    fn from(path: &'static str) -> Self { Self::Static(path) }
}

impl From<Arc<str>> for SourcePath {
    fn from(path: Arc<str>) -> Self { Self::Shared(path) }
}

impl From<String> for SourcePath {
    fn from(path: String) -> Self { Self::Shared(Arc::from(path)) }
}

/// The document a scenario came from, as the runner records it.
///
/// A frontend can build a `ScenarioPlan` without knowing, or without telling
/// the runner, which document it parsed. The runner therefore carries the
/// path and optional line as one value from the plan into every outcome and
/// every folded failure, so a caller that only sees the outcome can still name
/// the document.
///
/// The public coordinates are the document path and optional line. The
/// scenario name, tags, scope, its own skip permission, and each step's
/// docstring and table are carried only as a private bound-plan snapshot, so
/// conversion can reject a same-location plan that would relabel the run
/// without exposing labels as source coordinates. No column is carried: the
/// plan accepts none, and adding one here would be an API extension this item
/// does not need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScenarioIdentity {
    /// The frontend's own identifier for the document.
    path: SourcePath,
    /// Where the scenario is declared, when the frontend recorded it.
    line: Option<u32>,
    /// The executed plan's labels and permission, shared across clones of this
    /// identity.
    bound: Option<BoundPlan>,
}

/// The executed plan facts the recorded outcome does not itself carry.
///
/// The permission sits beside the shared label heap rather than inside the
/// `Arc` because the Kani empty-pass harness runs under a heap model whose
/// drop-glue path depends on the `Arc` payload's layout; an extra field inside
/// the `Arc` made CBMC unwind `memcmp` over a symbolic length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoundPlan {
    /// The plan's labels and step payloads, shared across clones.
    labels: Arc<PlanLabels>,
    /// Whether the executed plan itself permitted skipping.
    allow_skipped: bool,
}

impl BoundPlan {
    /// Snapshot the bound facts of `plan`.
    fn of(plan: &ScenarioPlan) -> Self {
        Self {
            labels: Arc::new(PlanLabels::of(plan)),
            allow_skipped: plan.allow_skipped(),
        }
    }
}

impl ScenarioIdentity {
    /// Build the identity of a plan, once per run.
    #[must_use]
    pub(crate) fn of(plan: &ScenarioPlan) -> Self {
        Self {
            path: plan.source_path().clone(),
            line: plan.source_line(),
            bound: Some(BoundPlan::of(plan)),
        }
    }

    /// Build an identity from its source coordinates, for the in-crate tests.
    ///
    /// Constructor-shaped rather than a literal so the tests state the
    /// identity they give an outcome in one place. It is test-only because the
    /// production path goes through [`of`](Self::of), which makes the plan the
    /// single source of a run's identity. The identity carries no bound-plan
    /// snapshot, so it matches no plan and conversion refuses to pair it with
    /// one.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn new(path: SourcePath, line: Option<u32>) -> Self {
        Self {
            path,
            line,
            bound: None,
        }
    }

    /// Borrow the document's path.
    #[must_use]
    pub(crate) fn path(&self) -> &str { self.path.as_str() }

    /// Return the scenario's one-based line, when one was recorded.
    #[must_use]
    pub(crate) const fn line(&self) -> Option<u32> { self.line }

    /// Borrow the executed plan's label snapshot, when this identity has one.
    #[must_use]
    pub(crate) fn labels(&self) -> Option<&PlanLabels> {
        self.bound.as_ref().map(|b| b.labels.as_ref())
    }

    /// Return the first scenario label that differs from `plan`.
    ///
    /// An identity built by [`new`](Self::new) carries no snapshot and
    /// therefore matches no plan.
    pub(crate) fn labels_mismatch(&self, plan: &ScenarioPlan) -> Option<&'static str> {
        let Some(bound) = self.bound.as_ref() else {
            return Some("plan identity");
        };
        if bound.allow_skipped != plan.allow_skipped() {
            return Some("scenario allow_skipped");
        }
        bound.labels.scenario_mismatch(plan)
    }
}

/// A one-based position in a frontend's own source text.
///
/// The path is opaque to the runtime. Columns are measured in Unicode scalar
/// values. Unlike a step's location, a scenario's own line is optional, so it
/// is a plain accessor on
/// [`ScenarioPlan`](crate::runner::ScenarioPlan) rather than a second variant
/// here.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::SourceLocation;
///
/// let location = SourceLocation::new_static("notes/arithmetic.md", 43, Some(5));
/// assert_eq!(location.path(), "notes/arithmetic.md");
/// assert_eq!(location.line(), 43);
/// assert_eq!(location.column(), Some(5));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SourceLocation {
    /// The frontend's own identifier for the document.
    path: SourcePath,
    /// One-based line number.
    line: u32,
    /// One-based column, when the frontend records columns.
    column: Option<u32>,
}

impl SourceLocation {
    /// Construct a location whose path is a compile-time literal.
    ///
    /// # Panics
    ///
    /// Panics when `line` is zero or when `column` is `Some(0)`, because both
    /// coordinates are one-based. A zero means the caller stated a position no
    /// parser can have observed, and failing loudly at the boundary beats
    /// carrying an unrepresentable position into an outcome: a `0` that
    /// survived would be rendered by the runner's `path:line` helper and read
    /// as a real position by whoever saw it.
    ///
    /// The check is active in every profile, not only debug. It has to be: the
    /// coordinate is supplied by a frontend's parser, which means a malformed
    /// document is one route to it and a frontend's own off-by-one is another,
    /// and a release build that silently stored the zero would be the build in
    /// which the resulting diagnostic was hardest to trace back.
    ///
    /// Because this is a `const fn`, a call evaluated at compile time with a
    /// bad coordinate is a compile error rather than a runtime panic.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::SourceLocation;
    ///
    /// const LOCATION: SourceLocation = SourceLocation::new_static("notes/arithmetic.md", 1, None);
    /// assert_eq!(LOCATION.line(), 1);
    /// ```
    #[must_use]
    pub const fn new_static(path: &'static str, line: u32, column: Option<u32>) -> Self {
        assert!(line >= 1, "a source line is one-based");
        // `matches!` rather than `Option::is_none_or` or `Option::map_or`:
        // both are non-const on this toolchain (E0658), so a `const fn` cannot
        // call them. Expressing the rejection directly is also clearer than
        // asserting a negated predicate over a mapped value.
        assert!(!matches!(column, Some(0)), "a source column is one-based");
        Self {
            path: SourcePath::Static(path),
            line,
            column,
        }
    }

    /// Construct a location from any convertible path.
    ///
    /// # Panics
    ///
    /// Panics when `line` is zero or when `column` is `Some(0)`, because both
    /// coordinates are one-based. Active in every profile, for the reasons
    /// [`new_static`](Self::new_static) gives.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::SourceLocation;
    ///
    /// let location = SourceLocation::new("notes/arithmetic.md", 7, None);
    /// assert_eq!(location.line(), 7);
    /// ```
    #[must_use]
    pub fn new(path: impl Into<SourcePath>, line: u32, column: Option<u32>) -> Self {
        assert!(line >= 1, "a source line is one-based");
        // The same predicate as `new_static`'s, kept in the same spelling so the
        // two constructors cannot drift; see that method for why `matches!` is
        // used rather than a negated `Option` predicate.
        assert!(!matches!(column, Some(0)), "a source column is one-based");
        Self {
            path: path.into(),
            line,
            column,
        }
    }

    /// Borrow the source path.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::SourceLocation;
    ///
    /// let location = SourceLocation::new_static("notes/a.md", 2, None);
    /// assert_eq!(location.path(), "notes/a.md");
    /// ```
    #[must_use]
    pub fn path(&self) -> &str { self.path.as_str() }

    /// Return the one-based source line.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::SourceLocation;
    ///
    /// let location = SourceLocation::new_static("notes/a.md", 2, None);
    /// assert_eq!(location.line(), 2);
    /// ```
    #[must_use]
    pub const fn line(&self) -> u32 { self.line }

    /// Return the one-based source column, when one was recorded.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::SourceLocation;
    ///
    /// let location = SourceLocation::new_static("notes/a.md", 2, Some(9));
    /// assert_eq!(location.column(), Some(9));
    /// ```
    #[must_use]
    pub const fn column(&self) -> Option<u32> { self.column }

    /// Borrow the path as a [`SourcePath`], for callers that share one path
    /// across steps.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::{SourceLocation, SourcePath};
    ///
    /// let location = SourceLocation::new_static("notes/a.md", 2, None);
    /// assert_eq!(location.source_path(), &SourcePath::Static("notes/a.md"));
    /// ```
    #[must_use]
    pub const fn source_path(&self) -> &SourcePath { &self.path }
}
