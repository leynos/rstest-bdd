//! Data structures representing scenario results captured by the reporter.

use std::sync::Arc;

use crate::{StepScope, reporting::ScenarioStatus};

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
    /// Line number where the scenario is declared, when the frontend supplied
    /// one. Converted records carry `None` when the plan omits the line.
    pub line: Option<u32>,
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
    /// assert_eq!(metadata.line, Some(3));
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
            line: Some(line),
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

    /// Record that the scenario's declared line is unknown.
    ///
    /// A frontend is free to omit the scenario line, so a converted record
    /// carries `None` rather than inventing a coordinate.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::ScenarioMetadata;
    ///
    /// let metadata = ScenarioMetadata::new("spec/cases.toml", "adds", 1, Vec::new())
    ///     .without_line();
    /// assert_eq!(metadata.line, None);
    /// ```
    #[must_use]
    pub const fn without_line(mut self) -> Self {
        self.line = None;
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
    /// Source line where the scenario is declared, when known.
    line: Option<u32>,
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

    /// Access the recorded scenario line number, when the frontend supplied
    /// one.
    ///
    /// # Examples
    /// ```
    /// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus};
    ///
    /// let metadata = ScenarioMetadata::new("feature", "scenario", 42, Vec::new());
    /// let record = ScenarioRecord::from_metadata(metadata, ScenarioStatus::Passed);
    /// assert_eq!(record.line(), Some(42));
    ///
    /// let line_unknown = ScenarioRecord::from_metadata(
    ///     ScenarioMetadata::new("feature", "scenario", 1, Vec::new()).without_line(),
    ///     ScenarioStatus::Passed,
    /// );
    /// assert_eq!(line_unknown.line(), None);
    /// ```
    #[must_use]
    pub const fn line(&self) -> Option<u32> { self.line }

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

