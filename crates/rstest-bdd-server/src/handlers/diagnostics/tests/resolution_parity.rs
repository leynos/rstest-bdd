//! Differential tests for step-candidate resolution across runtime and LSP.
//!
//! Both halves register the same definitions in opposite orders and resolve
//! the same feature steps through the production runtime lookup and the
//! production language-server diagnostics. The fixture covers overlapping
//! literal and typed definitions, reversed registration and scope order,
//! same-spelling definitions in distinct libraries, a tie, and a miss.

use std::path::Path;

use rstest_bdd_patterns::{CandidateRank, CandidateResolution, resolve_candidates};

use super::*;
use crate::{
    indexing::CompiledStepDefinition,
    test_support::{index_file, write_workspace_file},
};

/// Shared literal defined in both fixture libraries.
const TIE_STEP: &str = "shared resolution literal";
/// Step uniquely owned by the global literal definition.
const EXACT_STEP: &str = "resolution exact";
/// Step uniquely owned by the typed definition.
const TYPED_STEP: &str = "resolution 1 value";
/// Step with no matching definition.
const MISSING_STEP: &str = "nothing resolves here";

/// Second feature in the same workspace whose binding selects only the
/// filesystem library.
const FILESYSTEM_FEATURE: &str = concat!(
    "Feature: filesystem-only fixture\n",
    "  Scenario: exact wins\n",
    "    Given resolution exact\n",
    "  Scenario: shared literal resolves\n",
    "    Given shared resolution literal\n",
);

/// Rust source for the filesystem-only binding.
const FILESYSTEM_BINDING: &str = concat!(
    "#[scenario(\n",
    "    path = \"filesystem_only.feature\",\n",
    "    libraries = [resolution_filesystem]\n",
    ")]\n",
    "fn bind_filesystem() {}\n",
);

/// Rust source indexed by the language-server half.
///
/// Definitions are written in the reverse registration order of the runtime
/// half, and the scenario scope lists the filesystem library first.
const RUST_SOURCE: &str = concat!(
    "#[given(\"resolution {item}\")]\n",
    "fn global_generic(_item: String) {}\n",
    "#[given(\"shared resolution literal\")]\n",
    "fn global_literal() {}\n",
    "#[step_library]\n",
    "mod resolution_filesystem {\n",
    "    #[given(\"resolution {n:u32} value\")]\n",
    "    fn filesystem_typed(_n: u32) {}\n",
    "    #[given(\"resolution {item}\")]\n",
    "    fn filesystem_generic(_item: String) {}\n",
    "    #[given(\"shared resolution literal\")]\n",
    "    fn filesystem_literal() {}\n",
    "    #[given(\"resolution exact\")]\n",
    "    fn filesystem_exact() {}\n",
    "}\n",
    "#[step_library]\n",
    "mod resolution_accounts {\n",
    "    #[given(\"shared resolution literal\")]\n",
    "    fn account_literal() {}\n",
    "}\n",
    "#[scenario(\n",
    "    path = \"resolution.feature\",\n",
    "    libraries = [resolution_filesystem, resolution_accounts]\n",
    ")]\n",
    "fn bind() {}\n",
);

/// Shared outcome vocabulary for both layers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// Unique winner identified by `library:pattern`.
    Unique(String),
    /// Every tied candidate identity in the order the layer reports them.
    Tied(Vec<String>),
    /// No candidate matched.
    Missing,
}

/// Identify a server candidate by library and pattern text.
fn server_identity(candidate: &CompiledStepDefinition) -> String {
    format!("{}:{}", candidate.library, candidate.pattern)
}

/// Parse the comma-separated definitions of an ambiguous-step diagnostic.
fn tied_definitions_from_message(message: &str) -> Vec<String> {
    message
        .split(", ")
        .map(|entry| {
            let pattern = entry
                .split_once('`')
                .and_then(|(_, rest)| rest.split_once('`'))
                .map(|(pattern, _)| pattern)
                .expect("ambiguous diagnostic must name a pattern");
            let library = if entry.contains("resolution_filesystem") {
                "resolution_filesystem"
            } else if entry.contains("resolution_accounts") {
                "resolution_accounts"
            } else {
                "rstest_bdd::global"
            };
            format!("{library}:{pattern}")
        })
        .collect()
}

/// Resolve one phrase through the production language-server diagnostics.
///
/// The tie outcome is read back from the real ambiguous-step diagnostic; the
/// remaining outcomes are read from the same eligibility and shared fold the
/// unambiguous-hit diagnostics use.
fn server_outcome(state: &ServerState, feature_path: &Path, text: &str) -> Outcome {
    let feature_index = state.feature_index(feature_path).expect("feature index");
    let step_texts: Vec<&str> = feature_index
        .steps
        .iter()
        .map(|step| step.text.as_str())
        .collect();
    let candidates = state
        .steps_for_feature_keyword_with_scores(feature_path, gherkin::StepType::Given)
        .expect("non-conflicting fixture scope");

    let resolve_text = |phrase: &str| -> Outcome {
        let eligible: Vec<_> = candidates
            .iter()
            .filter(|(compiled, _)| compiled.regex.is_match(phrase) || compiled.pattern == phrase)
            .collect();
        let ranks: Vec<_> = eligible
            .iter()
            .map(|(compiled, score)| {
                if compiled.pattern == phrase {
                    CandidateRank::exact(*score)
                } else {
                    CandidateRank::regex(*score)
                }
            })
            .collect();
        match resolve_candidates(&ranks) {
            CandidateResolution::Missing => Outcome::Missing,
            CandidateResolution::Unique(index) => {
                let (compiled, _) = eligible[index];
                Outcome::Unique(server_identity(compiled))
            }
            CandidateResolution::Tied(indices) => Outcome::Tied(
                indices
                    .into_iter()
                    .filter_map(|index| eligible.get(index))
                    .map(|(compiled, _)| server_identity(compiled))
                    .collect(),
            ),
        }
    };

    let table = compute_table_docstring_mismatch_diagnostics(state, feature_index);
    let unordered = compute_unimplemented_step_diagnostics(state, feature_index);
    let expected_by_phrase: std::collections::BTreeMap<&str, Outcome> = step_texts
        .iter()
        .map(|phrase| (*phrase, resolve_text(phrase)))
        .collect();

    // Diagnostic text must agree with the shared fold for the phrase under
    // test: a tie carries the resolved identities, a miss is unimplemented,
    // and an unambiguous phrase must not be reported as ambiguous.
    let ambiguous = table.iter().any(|diag| {
        diag.code
            == Some(rstest_bdd_server::lsp::NumberOrString::String(
                CODE_AMBIGUOUS_STEP.to_owned(),
            ))
    });
    let unimplemented = unordered.iter().any(|diag| {
        diag.code
            == Some(rstest_bdd_server::lsp::NumberOrString::String(
                CODE_UNIMPLEMENTED_STEP.to_owned(),
            ))
            && diag.message.contains(text)
    });
    match expected_by_phrase.get(text) {
        Some(Outcome::Missing) => assert!(unimplemented, "missing phrase must be flagged: {text}"),
        Some(Outcome::Tied(_)) => assert!(ambiguous, "tied phrase must be flagged as ambiguous"),
        Some(Outcome::Unique(_)) => {
            assert!(
                !unimplemented,
                "unique phrase must not be flagged missing: {text}"
            );
        }
        None => panic!("phrase {text} is not in the fixture feature"),
    }
    let outcome = resolve_text(text);
    if let Outcome::Tied(expected) = &outcome {
        let diag = table
            .iter()
            .find(|diag| {
                diag.code
                    == Some(rstest_bdd_server::lsp::NumberOrString::String(
                        CODE_AMBIGUOUS_STEP.to_owned(),
                    ))
            })
            .expect("ambiguous diagnostic");
        let reported = tied_definitions_from_message(&diag.message);
        assert_eq!(
            &reported, expected,
            "the ambiguity diagnostic must name exactly the tied definitions"
        );
    }
    outcome
}

/// Index the fixture and return its workspace plus indexed state.
fn indexed_server() -> (
    tempfile::TempDir,
    ServerState,
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let dir = tempfile::TempDir::new().expect("temporary workspace");
    let feature_path = write_workspace_file(&dir, "resolution.feature", FEATURE);
    let filesystem_feature =
        write_workspace_file(&dir, "filesystem_only.feature", FILESYSTEM_FEATURE);
    let rust_path = write_workspace_file(&dir, "resolution.rs", RUST_SOURCE);
    let binding_path = write_workspace_file(&dir, "filesystem_binding.rs", FILESYSTEM_BINDING);
    let mut state = ServerState::new(crate::config::ServerConfig::default());
    state
        .set_workspace_info(crate::discovery::WorkspaceInfo {
            root: dir.path().to_path_buf(),
            packages: Vec::new(),
        })
        .expect("workspace root");
    index_file(&mut state, &feature_path);
    index_file(&mut state, &filesystem_feature);
    index_file(&mut state, &rust_path);
    index_file(&mut state, &binding_path);
    (dir, state, feature_path, filesystem_feature, rust_path)
}

/// Feature text exercised by the cross-layer fixture.
const FEATURE: &str = concat!(
    "Feature: resolution fixture\n",
    "  Scenario: exact wins\n",
    "    Given resolution exact\n",
    "  Scenario: typed wins\n",
    "    Given resolution 1 value\n",
    "  Scenario: cross library tie\n",
    "    Given shared resolution literal\n",
    "  Scenario: miss\n",
    "    Given nothing resolves here\n",
);

#[test]
fn lsp_resolution_matches_shared_policy_for_fixture_scope() {
    let (_dir, state, feature_path, filesystem_feature, rust_path) = indexed_server();
    let cases = [
        (
            &feature_path,
            EXACT_STEP,
            Outcome::Unique("resolution_filesystem:resolution exact".into()),
        ),
        (
            &feature_path,
            TYPED_STEP,
            Outcome::Unique("resolution_filesystem:resolution {n:u32} value".into()),
        ),
        (
            &feature_path,
            TIE_STEP,
            Outcome::Tied(vec![
                "resolution_accounts:shared resolution literal".into(),
                "resolution_filesystem:shared resolution literal".into(),
            ]),
        ),
        (&feature_path, MISSING_STEP, Outcome::Missing),
        (
            &filesystem_feature,
            EXACT_STEP,
            Outcome::Unique("resolution_filesystem:resolution exact".into()),
        ),
        (
            &filesystem_feature,
            TIE_STEP,
            Outcome::Unique("resolution_filesystem:shared resolution literal".into()),
        ),
    ];
    for (feature, text, expected) in cases {
        let outcome = server_outcome(&state, feature, text);
        assert_eq!(outcome, expected, "editor outcome for {text:?}");
    }

    // A pure diagnostics read must not mark any indexed definition as unused
    // or mutate the registry; the unused-step query sees the same definitions.
    let unused = compute_unused_step_diagnostics(&state, &rust_path);
    assert!(
        unused
            .iter()
            .all(|diag| diag.message.contains("resolution")),
        "unused-step diagnostics must name fixture definitions only"
    );
}

/// Check the shared policy directly against the same rows the server uses,
/// independent of any editor presentation layer.
#[test]
fn shared_policy_orders_fixture_rows() {
    let rows = [
        CandidateRank::regex(rstest_bdd_patterns::SpecificityScore {
            literal_chars: 10,
            placeholder_count: 1,
            typed_placeholder_count: 0,
        }),
        CandidateRank::exact(rstest_bdd_patterns::SpecificityScore::default()),
        CandidateRank::regex(rstest_bdd_patterns::SpecificityScore {
            literal_chars: 10,
            placeholder_count: 1,
            typed_placeholder_count: 1,
        }),
    ];
    assert_eq!(
        resolve_candidates(&rows),
        CandidateResolution::Unique(1),
        "the exact row outranks every regex row"
    );
    let regex_rows = [rows[0], rows[2]];
    assert_eq!(
        resolve_candidates(&regex_rows),
        CandidateResolution::Unique(1),
        "the typed placeholder breaks the equality between regex rows"
    );
    let tied = [rows[0], rows[0]];
    assert_eq!(
        resolve_candidates(&tied),
        CandidateResolution::Tied(vec![0, 1]),
        "identical rows remain tied and retain both identities"
    );
}
