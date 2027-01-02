//! Scenario status values recorded by the reporting collector.
//!
//! Split out of the record module so both files stay inside the repository's
//! line budget while the status types keep their own documentation and
//! accessors. They are re-exported from `reporting` unchanged.

use crate::runner::FailureKind;

/// Status of a scenario execution recorded by the collector.
///
/// Non-exhaustive so a future status can be added without breaking a caller's
/// `match`; report writers match with a wildcard arm.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScenarioStatus {
    /// Scenario executed every step and reached the body without errors.
    Passed,
    /// Scenario requested to skip at runtime.
    Skipped(SkippedScenario),
    /// Scenario failed: a step failed, an empty plan was executed, or a skip
    /// policy forced the skip to fail.
    Failed(FailedScenario),
}

impl ScenarioStatus {
    /// Retrieve the lowercase label for the stored status.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    /// let passed = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(passed.status().label(), "passed");
    /// ```
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Skipped(_) => "skipped",
            Self::Failed(_) => "failed",
        }
    }
}

/// Details captured when a scenario fails.
///
/// The representation is private so it can gain fields without breaking
/// callers; read it through the accessors. A failure produced by converting a
/// runner outcome carries the scene identity (`scenario_path`, optional
/// `scenario_line`) and the failing invocation's optional coordinates, while a
/// failure built through [`FailedScenario::new`] carries only its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedScenario {
    /// Stable classification of the failure.
    kind: FailureKind,
    /// Document the failing scenario came from, when the runner supplied it.
    scenario_path: Option<String>,
    /// Scenario's declared line, when the frontend supplied it.
    scenario_line: Option<u32>,
    /// Path of the invocation or document that ended the run, when known.
    terminal_path: Option<String>,
    /// One-based line of the terminal invocation, when known.
    terminal_line: Option<u32>,
    /// One-based column of the terminal invocation, when known.
    terminal_column: Option<u32>,
}

impl FailedScenario {
    /// Create a failure record classified by `kind`.
    ///
    /// This is the manually constructed shape: it carries the classification
    /// only. A failure converted from a runner outcome also carries the
    /// scenario identity and terminal coordinates.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::{reporting::FailedScenario, runner::FailureKind};
    ///
    /// let failed = FailedScenario::new(FailureKind::Assertion);
    /// assert_eq!(failed.kind(), FailureKind::Assertion);
    /// assert_eq!(failed.terminal_path(), None);
    /// ```
    #[must_use]
    pub const fn new(kind: FailureKind) -> Self {
        Self {
            kind,
            scenario_path: None,
            scenario_line: None,
            terminal_path: None,
            terminal_line: None,
            terminal_column: None,
        }
    }

    /// Attach the scenario's document path and optional declared line.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::{reporting::FailedScenario, runner::FailureKind};
    ///
    /// let failed =
    ///     FailedScenario::new(FailureKind::Undefined).with_scenario("spec/cases.toml", Some(4));
    /// assert_eq!(failed.scenario_path(), Some("spec/cases.toml"));
    /// assert_eq!(failed.scenario_line(), Some(4));
    /// ```
    #[must_use]
    pub fn with_scenario(mut self, path: impl Into<String>, line: Option<u32>) -> Self {
        self.scenario_path = Some(path.into());
        self.scenario_line = line;
        self
    }

    /// Attach the terminal invocation's path, line, and optional column.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::{reporting::FailedScenario, runner::FailureKind};
    ///
    /// let failed =
    ///     FailedScenario::new(FailureKind::Assertion).with_terminal("spec/cases.toml", 9, Some(3));
    /// assert_eq!(failed.terminal_path(), Some("spec/cases.toml"));
    /// assert_eq!(failed.terminal_line(), Some(9));
    /// assert_eq!(failed.terminal_column(), Some(3));
    /// ```
    #[must_use]
    pub fn with_terminal(
        mut self,
        path: impl Into<String>,
        line: u32,
        column: Option<u32>,
    ) -> Self {
        self.terminal_path = Some(path.into());
        self.terminal_line = Some(line);
        self.terminal_column = column;
        self
    }

    /// Return the failure classification.
    #[must_use]
    pub const fn kind(&self) -> FailureKind { self.kind }

    /// Return the scenario's document path, when known.
    #[must_use]
    pub fn scenario_path(&self) -> Option<&str> { self.scenario_path.as_deref() }

    /// Return the scenario's declared line, when known.
    #[must_use]
    pub const fn scenario_line(&self) -> Option<u32> { self.scenario_line }

    /// Return the terminal invocation's path, when known.
    #[must_use]
    pub fn terminal_path(&self) -> Option<&str> { self.terminal_path.as_deref() }

    /// Return the terminal invocation's one-based line, when known.
    #[must_use]
    pub const fn terminal_line(&self) -> Option<u32> { self.terminal_line }

    /// Return the terminal invocation's one-based column, when known.
    #[must_use]
    pub const fn terminal_column(&self) -> Option<u32> { self.terminal_column }
}

/// Details captured when a scenario skips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedScenario {
    /// Optional message supplied by the skipping step.
    message: Option<String>,
    /// Whether the scenario explicitly permits skipping.
    allow_skipped: bool,
    /// Whether global policy converts the skip into a failure.
    forced_failure: bool,
    /// One-based line of the step that requested the skip, when known.
    terminal_line: Option<u32>,
    /// Path of the invocation that requested the skip, when known.
    terminal_path: Option<String>,
    /// One-based column of the skipping invocation, when known.
    terminal_column: Option<u32>,
}

impl SkippedScenario {
    /// Create a new skip record with the supplied metadata.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioStatus, SkippedScenario, ScenarioRecord};
    ///
    /// let skipped = SkippedScenario::new(Some("pending".into()), true, false);
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    /// let record = ScenarioRecord::from_metadata(
    ///     metadata,
    ///     ScenarioStatus::Skipped(skipped.clone()),
    /// );
    /// assert!(matches!(
    ///     record.status(),
    ///     ScenarioStatus::Skipped(data) if data.message() == Some("pending")
    /// ));
    /// ```
    #[must_use]
    pub fn new(message: Option<String>, allow_skipped: bool, forced_failure: bool) -> Self {
        Self {
            message,
            allow_skipped,
            forced_failure,
            terminal_line: None,
            terminal_path: None,
            terminal_column: None,
        }
    }

    /// Attach the full terminal invocation coordinates of the skip.
    ///
    /// A converted record supplies the skipping invocation's own path, line,
    /// and optional column, so the terminal path is preserved independently of
    /// the scenario's path. An absent line or column stays absent.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped =
    ///     SkippedScenario::new(None, true, false).with_terminal("spec/cases.toml", 12, Some(4));
    /// assert_eq!(skipped.terminal_path(), Some("spec/cases.toml"));
    /// assert_eq!(skipped.terminal_line(), Some(12));
    /// assert_eq!(skipped.terminal_column(), Some(4));
    /// ```
    #[must_use]
    pub fn with_terminal(
        mut self,
        path: impl Into<String>,
        line: u32,
        column: Option<u32>,
    ) -> Self {
        self.terminal_path = Some(path.into());
        self.terminal_line = Some(line);
        self.terminal_column = column;
        self
    }

    /// Return the path of the invocation that requested the skip, when known.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(None, true, false);
    /// assert_eq!(skipped.terminal_path(), None);
    /// ```
    #[must_use]
    pub fn terminal_path(&self) -> Option<&str> { self.terminal_path.as_deref() }

    /// Return the one-based column of the skipping invocation, when known.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped =
    ///     SkippedScenario::new(None, true, false).with_terminal("spec/cases.toml", 12, Some(4));
    /// assert_eq!(skipped.terminal_column(), Some(4));
    /// ```
    #[must_use]
    pub const fn terminal_column(&self) -> Option<u32> { self.terminal_column }

    /// Attach the one-based line of the step that requested the skip.
    ///
    /// The generated Gherkin loop supplies the line when the parser recorded
    /// one. A frontend that has no step location leaves it unset.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(None, true, false).with_terminal_line(Some(12));
    /// assert_eq!(skipped.terminal_line(), Some(12));
    /// ```
    #[must_use]
    pub const fn with_terminal_line(mut self, line: Option<u32>) -> Self {
        self.terminal_line = line;
        self
    }

    /// Attach a terminal path without a known line.
    ///
    /// This is for callers that know where a terminal event happened but not
    /// which line; it keeps the path while leaving the line and column absent
    /// rather than inventing coordinates. A converted record always has both
    /// a path and a line for a terminal source, so this exists for the manual
    /// path only.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(None, true, false).with_terminal_path("spec/cases.toml");
    /// assert_eq!(skipped.terminal_path(), Some("spec/cases.toml"));
    /// assert_eq!(skipped.terminal_line(), None);
    /// ```
    #[must_use]
    pub fn with_terminal_path(mut self, path: impl Into<String>) -> Self {
        self.terminal_path = Some(path.into());
        self
    }

    /// Return the one-based line of the skipping step, when known.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(None, true, false);
    /// assert_eq!(skipped.terminal_line(), None);
    /// ```
    #[must_use]
    pub const fn terminal_line(&self) -> Option<u32> { self.terminal_line }

    /// Retrieve the message provided by the skipping step, if any.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(Some("not implemented".into()), true, false);
    /// assert_eq!(skipped.message(), Some("not implemented"));
    /// ```
    #[must_use]
    pub fn message(&self) -> Option<&str> { self.message.as_deref() }

    /// Whether the scenario allowed skipping without failing the run.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(None, true, false);
    /// assert!(skipped.allow_skipped());
    /// ```
    #[must_use]
    pub fn allow_skipped(&self) -> bool { self.allow_skipped }

    /// Whether a skip forced the suite to fail due to the global configuration.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::SkippedScenario;
    ///
    /// let skipped = SkippedScenario::new(None, false, true);
    /// assert!(skipped.forced_failure());
    /// ```
    #[must_use]
    pub fn forced_failure(&self) -> bool { self.forced_failure }
}

/// Lowercase wire label for a runner failure classification.
///
/// The JSON report, the `JUnit` report, and the registry dump all spell a
/// failure kind the same way, so the single mapping lives here rather than
/// being copied into each writer. Every caller is gated on the `diagnostics`
/// feature, so a default-features-off build would otherwise see a dead item.
#[cfg(feature = "diagnostics")]
#[must_use]
pub(crate) const fn failure_kind_label(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Undefined => "undefined",
        FailureKind::MissingFixture => "missing_fixture",
        FailureKind::Assertion => "assertion",
        FailureKind::Panic => "panic",
        FailureKind::Other => "other",
        FailureKind::EmptyPlan => "empty_plan",
    }
}
