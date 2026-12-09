//! Data structures representing scenario results captured by the reporter.

use std::sync::Arc;

use crate::StepScope;

/// Tags applied to a scenario.
pub type ScenarioTags = Arc<[String]>;

/// Metadata describing a scenario to be recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioMetadata {
    /// Path to the feature file containing the scenario.
    ///
    /// Manifest-relative to the consuming crate when the file lies within its
    /// manifest directory (`tests/features/x.feature`), absolute otherwise
    /// (see the v0.6.0 migration guide's breaking-change note and `ExecPlan`
    /// 10.3.3 Decision D3).
    pub feature_path: String,
    /// Human-readable scenario name.
    pub scenario_name: String,
    /// Line number where the scenario is declared.
    pub line: u32,
    /// Tags applied to the scenario.
    pub tags: ScenarioTags,
    /// Closed library vocabulary selected by the scenario.
    pub scope: StepScope,
}

impl ScenarioMetadata {
    /// Create metadata from compile-time values.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::ScenarioMetadata;
    ///
    /// let metadata = ScenarioMetadata::new(
    ///     "features/example.feature",
    ///     "example scenario",
    ///     3,
    ///     vec!["@allow_skipped".into()],
    /// );
    /// assert_eq!(metadata.line, 3);
    /// ```
    #[must_use]
    pub fn new(
        feature_path: impl Into<String>,
        scenario_name: impl Into<String>,
        line: u32,
        tags: impl Into<ScenarioTags>,
    ) -> Self {
        Self {
            feature_path: feature_path.into(),
            scenario_name: scenario_name.into(),
            line,
            tags: tags.into(),
            scope: StepScope::global(),
        }
    }

    /// Attach the closed step-library vocabulary selected for the scenario.
    #[must_use]
    pub const fn with_scope(mut self, scope: StepScope) -> Self {
        self.scope = scope;
        self
    }
}

/// Outcome recorded for a single scenario execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioRecord {
    /// Path to the feature containing the scenario.
    feature_path: String,
    /// Human-readable scenario name.
    scenario_name: String,
    /// Source line where the scenario is declared.
    line: u32,
    /// Tags attached to the scenario.
    tags: ScenarioTags,
    /// Closed library vocabulary selected by the scenario.
    scope: StepScope,
    /// Outcome of executing the scenario.
    status: ScenarioStatus,
}

impl ScenarioRecord {
    /// Construct a record from prepared scenario metadata.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(record.scenario_name(), "scenario");
    /// ```
    #[must_use]
    pub fn from_metadata(metadata: ScenarioMetadata, status: ScenarioStatus) -> Self {
        Self {
            feature_path: metadata.feature_path,
            scenario_name: metadata.scenario_name,
            line: metadata.line,
            tags: metadata.tags,
            scope: metadata.scope,
            status,
        }
    }

    /// Access the recorded feature path.
    ///
    /// Manifest-relative within the consuming crate's manifest directory;
    /// absolute otherwise (see `ScenarioMetadata::feature_path`).
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(record.feature_path(), "feature");
    /// ```
    #[must_use]
    pub fn feature_path(&self) -> &str { &self.feature_path }

    /// Access the recorded scenario name.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(record.scenario_name(), "scenario");
    /// ```
    #[must_use]
    pub fn scenario_name(&self) -> &str { &self.scenario_name }

    /// Access the recorded scenario line number.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 42, Vec::new());
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(record.line(), 42);
    /// ```
    #[must_use]
    pub fn line(&self) -> u32 { self.line }

    /// Access the recorded scenario tags.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, vec!["@tag".to_string()]);
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(record.tags(), &["@tag".to_string()]);
    /// ```
    #[must_use]
    pub fn tags(&self) -> &[String] { self.tags.as_ref() }

    /// Access the selected step-library identities in declaration order.
    #[must_use]
    pub const fn scope(&self) -> StepScope { self.scope }

    /// Access the stored status value.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert!(matches!(record.status(), ScenarioStatus::Passed));
    /// ```
    #[must_use]
    pub fn status(&self) -> &ScenarioStatus { &self.status }
}

/// Status of a scenario execution recorded by the collector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioStatus {
    /// Scenario executed every step and reached the body without errors.
    Passed,
    /// Scenario requested to skip at runtime.
    Skipped(SkippedScenario),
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
        }
    }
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
        }
    }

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
