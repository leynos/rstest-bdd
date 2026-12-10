//! Constructor and accessors for the cached feature index.
//!
//! The fields derived from the feature source stay private to
//! [`FeatureFileIndex`]; this module builds and exposes them so callers cannot
//! pair a source with an index built from different text.

use std::path::PathBuf;

use line_index::LineIndex;

use super::{FeatureFileIndex, IndexedExampleColumn, IndexedScenarioOutline, IndexedStep};

/// Parsed components stored in a [`FeatureFileIndex`].
#[derive(Debug, Default)]
pub(crate) struct FeatureIndexParts {
    /// All steps found in the feature (including backgrounds and rules).
    pub steps: Vec<IndexedStep>,
    /// Example header columns extracted from scenario outlines.
    pub example_columns: Vec<IndexedExampleColumn>,
    /// Scenario outlines with their steps and example tables.
    pub scenario_outlines: Vec<IndexedScenarioOutline>,
}

impl FeatureFileIndex {
    /// Build an index from its path, source, and parsed components, deriving
    /// the line index from `source`.
    ///
    /// The constructor is crate-internal so downstream code builds feature
    /// indices through [`crate::indexing::index_feature_source`], keeping `source` and
    /// `line_index` consistent.
    pub(crate) fn new(path: PathBuf, source: String, parts: FeatureIndexParts) -> Self {
        let line_index = LineIndex::new(&source);
        Self {
            path,
            source,
            line_index,
            steps: parts.steps,
            example_columns: parts.example_columns,
            scenario_outlines: parts.scenario_outlines,
        }
    }

    /// Return the normalized source text the index was built from.
    #[must_use]
    pub fn source(&self) -> &str { &self.source }

    /// Return the cached line index over [`FeatureFileIndex::source`].
    #[must_use]
    pub fn line_index(&self) -> &LineIndex { &self.line_index }
}
