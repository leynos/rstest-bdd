//! Shared execution policy types for rstest-bdd.
//!
//! This crate centralizes runtime policy enums so both the runtime crate and
//! the proc-macro crate can depend on a single, canonical definition without
//! creating a proc-macro dependency cycle.
//!
//! It also provides canonical attribute-policy path resolution helpers used by
//! macro codegen.

/// Runtime mode for scenario test execution.
///
/// # Examples
///
/// ```
/// use rstest_bdd_policy::RuntimeMode;
///
/// let mode = RuntimeMode::default();
/// assert!(!mode.is_async());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuntimeMode {
    /// Synchronous execution (default).
    #[default]
    Sync,
    /// Tokio current-thread runtime (`#[tokio::test(flavor = "current_thread")]`).
    TokioCurrentThread,
}

impl RuntimeMode {
    /// Returns `true` if this mode requires async test generation.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_policy::RuntimeMode;
    ///
    /// assert!(!RuntimeMode::Sync.is_async());
    /// assert!(RuntimeMode::TokioCurrentThread.is_async());
    /// ```
    #[must_use]
    pub const fn is_async(self) -> bool { matches!(self, Self::TokioCurrentThread) }

    /// Returns a hint for which test attributes to generate.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_policy::{RuntimeMode, TestAttributeHint};
    ///
    /// assert_eq!(
    ///     RuntimeMode::Sync.test_attribute_hint(),
    ///     TestAttributeHint::RstestOnly
    /// );
    /// assert_eq!(
    ///     RuntimeMode::TokioCurrentThread.test_attribute_hint(),
    ///     TestAttributeHint::RstestWithTokioCurrentThread
    /// );
    /// ```
    #[must_use]
    pub const fn test_attribute_hint(self) -> TestAttributeHint {
        match self {
            Self::Sync => TestAttributeHint::RstestOnly,
            Self::TokioCurrentThread => TestAttributeHint::RstestWithTokioCurrentThread,
        }
    }
}

/// Hint for which test attributes the macro layer should generate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestAttributeHint {
    /// Generate only `#[rstest::rstest]`.
    RstestOnly,
    /// Generate `#[rstest::rstest]` and `#[tokio::test(flavor = "current_thread")]`.
    RstestWithTokioCurrentThread,
    /// Generate `#[rstest::rstest]` and `#[gpui::test]`.
    RstestWithGpuiTest,
}

/// Canonical path segments for `DefaultAttributePolicy`.
pub const DEFAULT_ATTRIBUTE_POLICY_PATH: &[&str] =
    &["rstest_bdd_harness", "DefaultAttributePolicy"];

/// Canonical path segments for `StdHarness`.
pub const STD_HARNESS_PATH: &[&str] = &["rstest_bdd_harness", "StdHarness"];

/// Canonical path segments for `TokioAttributePolicy`.
pub const TOKIO_ATTRIBUTE_POLICY_PATH: &[&str] =
    &["rstest_bdd_harness_tokio", "TokioAttributePolicy"];

/// Canonical path segments for `TokioHarness`.
pub const TOKIO_HARNESS_PATH: &[&str] = &["rstest_bdd_harness_tokio", "TokioHarness"];

/// Canonical path segments for `GpuiAttributePolicy`.
pub const GPUI_ATTRIBUTE_POLICY_PATH: &[&str] = &["rstest_bdd_harness_gpui", "GpuiAttributePolicy"];

/// Canonical path segments for `GpuiHarness`.
pub const GPUI_HARNESS_PATH: &[&str] = &["rstest_bdd_harness_gpui", "GpuiHarness"];

/// Reserved `StepContext` fixture key under which harness adapters publish
/// `HarnessAdapter::Context`.
///
/// Defined here rather than in `rstest-bdd` so the procedural macro crate can
/// synthesize the key without depending on the runtime crate, which would
/// create a dependency cycle. The runtime crate re-exports this value as
/// `rstest_bdd::RSTEST_BDD_HARNESS_CONTEXT_FIXTURE`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE;
///
/// assert_eq!(HARNESS_CONTEXT_FIXTURE, "rstest_bdd_harness_context");
/// ```
pub const HARNESS_CONTEXT_FIXTURE: &str = "rstest_bdd_harness_context";

/// Canonical path segments for `rstest_bdd::Harness`.
///
/// The macro layer records the type it recognizes; this constant names the
/// runtime type that must exist at that path.
///
/// # Examples
///
/// ```
/// use rstest_bdd_policy::HARNESS_VIEW_PATH;
///
/// assert_eq!(
///     HARNESS_VIEW_PATH,
///     &["rstest_bdd", "Harness"][..],
///     "the shared view path should name the runtime type"
/// );
/// ```
pub const HARNESS_VIEW_PATH: &[&str] = &["rstest_bdd", "Harness"];

/// Canonical path segments for `rstest_bdd::HarnessMut`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_policy::HARNESS_VIEW_MUT_PATH;
///
/// assert_eq!(
///     HARNESS_VIEW_MUT_PATH,
///     &["rstest_bdd", "HarnessMut"][..],
///     "the exclusive view path should name the runtime type"
/// );
/// ```
pub const HARNESS_VIEW_MUT_PATH: &[&str] = &["rstest_bdd", "HarnessMut"];

/// Harness and policy paths paired with the test attribute they require.
type FirstPartyAdapterHint = (
    &'static [&'static str],
    &'static [&'static str],
    TestAttributeHint,
);

/// Single source of truth for first-party harness and attribute-policy hints.
const FIRST_PARTY_ADAPTER_HINTS: [FirstPartyAdapterHint; 3] = [
    (
        STD_HARNESS_PATH,
        DEFAULT_ATTRIBUTE_POLICY_PATH,
        TestAttributeHint::RstestOnly,
    ),
    (
        TOKIO_HARNESS_PATH,
        TOKIO_ATTRIBUTE_POLICY_PATH,
        TestAttributeHint::RstestWithTokioCurrentThread,
    ),
    (
        GPUI_HARNESS_PATH,
        GPUI_ATTRIBUTE_POLICY_PATH,
        TestAttributeHint::RstestWithGpuiTest,
    ),
];

/// Resolves a path using one column from the first-party adapter hint table.
///
/// # Examples
///
/// The selector chooses the column to match. Selecting the harness column
/// resolves a harness path and returns its hint:
///
/// ```ignore
/// use rstest_bdd_policy::TestAttributeHint;
///
/// let hint = resolve_test_attribute_hint(
///     &["rstest_bdd_harness_tokio", "TokioHarness"],
///     |(harness_path, _, _)| harness_path,
/// );
/// assert_eq!(hint, Some(TestAttributeHint::RstestWithTokioCurrentThread));
/// ```
fn resolve_test_attribute_hint(
    path_segments: &[&str],
    select_path: impl Fn(&FirstPartyAdapterHint) -> &[&str],
) -> Option<TestAttributeHint> {
    FIRST_PARTY_ADAPTER_HINTS
        .iter()
        .find_map(|entry| (path_segments == select_path(entry)).then_some(entry.2))
}

/// Resolves a canonical attribute policy path into a test-attribute hint.
///
/// Path segments should be provided without a leading `::`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_policy::{TestAttributeHint, resolve_test_attribute_hint_for_policy_path};
///
/// assert_eq!(
///     resolve_test_attribute_hint_for_policy_path(&[
///         "rstest_bdd_harness_tokio",
///         "TokioAttributePolicy",
///     ]),
///     Some(TestAttributeHint::RstestWithTokioCurrentThread)
/// );
/// assert_eq!(
///     resolve_test_attribute_hint_for_policy_path(&["my", "Policy"]),
///     None
/// );
/// ```
#[must_use]
pub fn resolve_test_attribute_hint_for_policy_path(
    path_segments: &[&str],
) -> Option<TestAttributeHint> {
    resolve_test_attribute_hint(path_segments, |(_, policy_path, _)| policy_path)
}

/// Resolves a canonical harness path into a test-attribute hint.
///
/// Path segments should be provided without a leading `::`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_policy::{TestAttributeHint, resolve_test_attribute_hint_for_harness_path};
///
/// assert_eq!(
///     resolve_test_attribute_hint_for_harness_path(
///         &["rstest_bdd_harness_tokio", "TokioHarness",]
///     ),
///     Some(TestAttributeHint::RstestWithTokioCurrentThread)
/// );
/// assert_eq!(
///     resolve_test_attribute_hint_for_harness_path(&["my", "Harness"]),
///     None
/// );
/// ```
#[must_use]
pub fn resolve_test_attribute_hint_for_harness_path(
    path_segments: &[&str],
) -> Option<TestAttributeHint> {
    resolve_test_attribute_hint(path_segments, |(harness_path, ..)| harness_path)
}

#[cfg(test)]
mod tests {
    //! Unit tests for policy configuration parsing and defaults.

    use rstest::rstest;

    use super::{
        DEFAULT_ATTRIBUTE_POLICY_PATH,
        GPUI_ATTRIBUTE_POLICY_PATH,
        GPUI_HARNESS_PATH,
        RuntimeMode,
        STD_HARNESS_PATH,
        TOKIO_ATTRIBUTE_POLICY_PATH,
        TOKIO_HARNESS_PATH,
        TestAttributeHint,
        resolve_test_attribute_hint_for_harness_path,
        resolve_test_attribute_hint_for_policy_path,
    };

    #[test]
    fn runtime_mode_sync_is_default() {
        assert_eq!(RuntimeMode::default(), RuntimeMode::Sync);
    }

    #[test]
    fn runtime_mode_sync_is_not_async() {
        assert!(!RuntimeMode::Sync.is_async());
    }

    #[test]
    fn runtime_mode_tokio_current_thread_is_async() {
        assert!(RuntimeMode::TokioCurrentThread.is_async());
    }

    #[test]
    fn runtime_mode_sync_hint_is_rstest_only() {
        assert_eq!(
            RuntimeMode::Sync.test_attribute_hint(),
            TestAttributeHint::RstestOnly
        );
    }

    #[test]
    fn runtime_mode_tokio_hint_is_rstest_with_tokio() {
        assert_eq!(
            RuntimeMode::TokioCurrentThread.test_attribute_hint(),
            TestAttributeHint::RstestWithTokioCurrentThread
        );
    }

    #[rstest]
    #[case(DEFAULT_ATTRIBUTE_POLICY_PATH, Some(TestAttributeHint::RstestOnly))]
    #[case(
        TOKIO_ATTRIBUTE_POLICY_PATH,
        Some(TestAttributeHint::RstestWithTokioCurrentThread)
    )]
    #[case(
        GPUI_ATTRIBUTE_POLICY_PATH,
        Some(TestAttributeHint::RstestWithGpuiTest)
    )]
    // Unknown policies and unqualified names are third-party code to the
    // macro, even when the terminal segment looks first-party.
    #[case(&["my", "Policy"], None)]
    #[case(&["TokioAttributePolicy"], None)]
    #[case(&["my", "TokioAttributePolicy"], None)]
    // Misqualified and overqualified first-party-looking paths must not be
    // accepted, otherwise a third-party crate could be mistaken for an adapter.
    #[case(&["rstest_bdd_harness", "TokioAttributePolicy"], None)]
    #[case(&["rstest_bdd_harness_tokio", "TokioAttributePolicy", "Extra"], None)]
    #[case(&["third_party_harness", "GpuiAttributePolicy"], None)]
    fn resolves_attribute_policy_paths(
        #[case] path: &[&str],
        #[case] expected: Option<TestAttributeHint>,
    ) {
        assert_eq!(resolve_test_attribute_hint_for_policy_path(path), expected);
    }

    #[rstest]
    #[case(STD_HARNESS_PATH, Some(TestAttributeHint::RstestOnly))]
    #[case(
        TOKIO_HARNESS_PATH,
        Some(TestAttributeHint::RstestWithTokioCurrentThread)
    )]
    #[case(GPUI_HARNESS_PATH, Some(TestAttributeHint::RstestWithGpuiTest))]
    #[case(&["my", "Harness"], None)]
    #[case(&["TokioHarness"], None)]
    #[case(&["my", "TokioHarness"], None)]
    #[case(&["rstest_bdd_harness", "TokioHarness"], None)]
    #[case(&["rstest_bdd_harness_tokio", "TokioHarness", "Extra"], None)]
    fn resolves_harness_paths(#[case] path: &[&str], #[case] expected: Option<TestAttributeHint>) {
        assert_eq!(resolve_test_attribute_hint_for_harness_path(path), expected);
    }
}

#[cfg(test)]
mod extractor_path_tests {
    //! Path constants for the typed harness-context extractors.

    use super::{HARNESS_VIEW_MUT_PATH, HARNESS_VIEW_PATH};

    #[test]
    fn extractor_paths_name_the_runtime_types() {
        assert_eq!(
            HARNESS_VIEW_PATH,
            &["rstest_bdd", "Harness"][..],
            "the shared extractor path must name rstest_bdd::Harness"
        );
        assert_eq!(
            HARNESS_VIEW_MUT_PATH,
            &["rstest_bdd", "HarnessMut"][..],
            "the exclusive extractor path must name rstest_bdd::HarnessMut"
        );
    }
}
