//! Language-server diagnostics over the shared step-resolution corpus.
//!
//! The same step definitions, scenarios and outcome table drive the runtime
//! and compile-time corpus tests. This module stages those fixture files in a
//! temporary workspace, indexes them through the server's save pipeline, and
//! asserts the production diagnostics for every row of `outcomes.tsv`.

use std::path::Path;

use rstest::rstest;

use super::*;
use crate::{
    lsp::{Diagnostic, NumberOrString},
    server::ServerState,
    test_support::{index_file, write_workspace_file},
};

/// Corpus fixture sources embedded from the runtime test fixture directory.
const STEPS: &str =
    include_str!("../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/steps.rs");
/// Shared tab-separated outcomes.
const OUTCOMES: &str =
    include_str!("../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/outcomes.tsv");
/// Scoped feature corpus.
const SCENARIOS: &str = include_str!(
    "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/scenarios.feature"
);
/// Global feature corpus.
const SCENARIOS_GLOBAL: &str = include_str!(
    "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/scenarios_global.feature"
);
/// Scoped scenario binding.
const BINDING: &str =
    include_str!("../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/binding.rs");
/// Global scenario binding.
const BINDING_GLOBAL: &str = include_str!(
    "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/binding_global.rs"
);

#[path = "../../../../../rstest-bdd/tests/fixtures/step-resolution-corpus/outcomes.rs"]
mod corpus_outcomes;

use corpus_outcomes::{CorpusOutcome, parse_outcomes};

/// Error type for the async corpus fixture.
type FixtureResult<T> = Result<T, Box<dyn std::error::Error>>;

/// Indexed server state with the corpus workspace staged.
struct IndexedCorpus {
    /// Temporary directory retained for the fixture lifetime.
    #[expect(dead_code, reason = "the workspace is dropped when the fixture is")]
    dir: tempfile::TempDir,
    /// Server state after every corpus file is indexed.
    state: ServerState,
    /// Scoped feature file path.
    scoped_feature: std::path::PathBuf,
    /// Global feature file path.
    global_feature: std::path::PathBuf,
}

/// Stage and index the shared corpus in one temporary workspace.
fn index_corpus() -> FixtureResult<IndexedCorpus> {
    let dir = tempfile::TempDir::new()?;
    let steps_path = write_workspace_file(&dir, "steps.rs", STEPS);
    let scoped_feature = write_workspace_file(&dir, "scenarios.feature", SCENARIOS);
    let global_feature = write_workspace_file(&dir, "scenarios_global.feature", SCENARIOS_GLOBAL);
    let binding_path = write_workspace_file(&dir, "binding.rs", BINDING);
    let global_binding_path = write_workspace_file(&dir, "binding_global.rs", BINDING_GLOBAL);
    let mut state = ServerState::new(crate::config::ServerConfig::default());
    state.set_workspace_info(crate::discovery::WorkspaceInfo {
        root: dir.path().to_path_buf(),
        packages: Vec::new(),
    })?;
    index_file(&mut state, &steps_path);
    index_file(&mut state, &binding_path);
    index_file(&mut state, &global_binding_path);
    index_file(&mut state, &scoped_feature);
    index_file(&mut state, &global_feature);
    Ok(IndexedCorpus {
        dir,
        state,
        scoped_feature,
        global_feature,
    })
}

/// Feature path for one corpus row's scope.
fn feature_for<'a>(fixture: &'a IndexedCorpus, row: &CorpusOutcome<'_>) -> &'a Path {
    match row.scope {
        "scoped" => fixture.scoped_feature.as_path(),
        "global" => fixture.global_feature.as_path(),
        other => panic!("unknown corpus scope {other:?}"),
    }
}

/// Diagnostic codes and messages observed for one indexed corpus step.
struct ObservedDiagnostics {
    /// Codes sorted for order-independent comparison.
    codes: Vec<String>,
    /// Message of the ambiguity diagnostic, when present.
    ambiguous_message: Option<String>,
}

/// Return the inclusive line range covering a feature step and its docstring.
fn step_line_range(
    feature_index: &crate::indexing::FeatureFileIndex,
    step: &crate::indexing::IndexedStep,
) -> std::ops::RangeInclusive<u32> {
    let line_index = feature_index.line_index();
    let step_range = crate::handlers::util::span_to_lsp_range(line_index, step.span);
    let end_line = step
        .docstring
        .as_ref()
        .map_or(step_range.end.line, |docstring| {
            crate::handlers::util::span_to_lsp_range(line_index, docstring.span)
                .end
                .line
                .max(step_range.end.line)
        });
    step_range.start.line..=end_line
}

/// Collect production diagnostics covering the given feature step.
fn diagnostics_for_step(
    state: &ServerState,
    feature_index: &crate::indexing::FeatureFileIndex,
    step: &crate::indexing::IndexedStep,
) -> Vec<Diagnostic> {
    let range = step_line_range(feature_index, step);
    compute_unimplemented_step_diagnostics(state, feature_index)
        .into_iter()
        .chain(compute_table_docstring_mismatch_diagnostics(
            state,
            feature_index,
        ))
        .filter(|diagnostic| range.contains(&diagnostic.range.start.line))
        .collect()
}

/// Summarize diagnostics for one corpus row's step.
fn observe_row(fixture: &IndexedCorpus, row: &CorpusOutcome<'_>) -> ObservedDiagnostics {
    let path = feature_for(fixture, row);
    let Some(feature_index) = fixture.state.feature_index(path) else {
        panic!("feature {path:?} must be indexed");
    };
    let Some(step) = feature_index.steps.iter().find(|step| {
        step.text == row.phrase && step.keyword.trim().eq_ignore_ascii_case(row.keyword)
    }) else {
        panic!(
            "feature {:?} must contain {:?} {:?}",
            path, row.keyword, row.phrase
        );
    };
    let mut codes = Vec::new();
    let mut ambiguous_message = None;
    for diagnostic in diagnostics_for_step(&fixture.state, feature_index, step) {
        let Some(NumberOrString::String(code)) = diagnostic.code.as_ref() else {
            continue;
        };
        if code.as_str() == "ambiguous-step" {
            ambiguous_message = Some(diagnostic.message.clone());
        }
        codes.push(code.clone());
    }
    codes.sort_unstable();
    ObservedDiagnostics {
        codes,
        ambiguous_message,
    }
}

/// Assert one corpus row's editor diagnostics match the expected outcome.
fn assert_row(fixture: &IndexedCorpus, row: &CorpusOutcome<'_>) {
    let observed = observe_row(fixture, row);
    let expected: Vec<String> = row.server.iter().map(|code| (*code).to_owned()).collect();
    assert_eq!(
        observed.codes, expected,
        "diagnostic codes for {:?} {:?} in {:?} scope",
        row.keyword, row.phrase, row.scope
    );
    match row.server {
        Some("ambiguous-step") => {
            let Some(message) = observed.ambiguous_message.as_deref() else {
                panic!("tied phrase {:?} must report an ambiguity", row.phrase);
            };
            for (library, pattern) in &row.identities {
                let expected_entry = format!("{library} `{pattern}`");
                assert!(
                    message.contains(&expected_entry),
                    "ambiguity diagnostic for {:?} must name {expected_entry:?}: {message}",
                    row.phrase
                );
            }
        }
        _ => assert!(
            observed.ambiguous_message.is_none(),
            "phrase {:?} must not report ambiguity: {:?}",
            row.phrase,
            observed.ambiguous_message
        ),
    }
}

#[rstest]
fn shared_corpus_matches_editor_diagnostics() -> FixtureResult<()> {
    let fixture = index_corpus()?;
    let rows = parse_outcomes(OUTCOMES)
        .map_err(|error| format!("corpus outcome table must parse: {error}"))?;
    assert!(!rows.is_empty(), "corpus outcome table must not be empty");
    for row in &rows {
        row.validate_schema()
            .map_err(|error| format!("corpus row {:?} is malformed: {error}", row.scenario))?;
        assert_row(&fixture, row);
    }
    Ok(())
}
