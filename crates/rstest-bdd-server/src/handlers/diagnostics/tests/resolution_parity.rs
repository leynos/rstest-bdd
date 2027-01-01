//! Resolution parity fixtures shared by the editor diagnostic tests.
//!
//! The workspace fixture registers the same definitions in opposite orders
//! and exposes the indexed server state, the feature and Rust paths, and the
//! phrase constants the tests drive.

use std::{collections::BTreeMap, path::Path, sync::Arc};

use rstest_bdd_patterns::{
    CandidateRank,
    CandidateResolution,
    SpecificityScore,
    resolve_candidates,
};

use super::{resolution_parity_fixture::*, *};
use crate::{indexing::CompiledStepDefinition, lsp::Diagnostic};

/// A server candidate's compiled definition paired with its cached score.
type ScoredCandidate<'a> = (&'a Arc<CompiledStepDefinition>, SpecificityScore);

/// Resolve one phrase through the shared fold over the server's eligible rows.
fn resolve_server_phrase(candidates: &[ScoredCandidate<'_>], phrase: &str) -> Outcome {
    let eligible: Vec<&Arc<CompiledStepDefinition>> = candidates
        .iter()
        .filter(|(compiled, _)| compiled.regex.is_match(phrase) || compiled.pattern == phrase)
        .map(|(compiled, _)| *compiled)
        .collect();
    let ranks: Vec<CandidateRank> = candidates
        .iter()
        .filter(|(compiled, _)| compiled.regex.is_match(phrase) || compiled.pattern == phrase)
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
        CandidateResolution::Unique(index) => eligible.get(index).copied().map_or_else(
            || {
                panic!(
                    "fold returned index {index} outside {} rows",
                    eligible.len()
                )
            },
            |compiled| Outcome::Unique(server_identity(compiled)),
        ),
        CandidateResolution::Tied(indices) => Outcome::Tied(
            indices
                .into_iter()
                .filter_map(|index| eligible.get(index).copied())
                .map(|compiled| server_identity(compiled))
                .collect(),
        ),
    }
}

/// Return the ambiguous-step diagnostic when one is present.
fn ambiguous_diagnostic(diagnostics: &[Diagnostic]) -> Option<&Diagnostic> {
    diagnostics.iter().find(|diag| {
        diag.code
            == Some(rstest_bdd_server::lsp::NumberOrString::String(
                CODE_AMBIGUOUS_STEP.to_owned(),
            ))
    })
}

/// Assert the unimplemented-step diagnostic agrees with one expected outcome.
fn assert_unimplemented_matches(outcome: &Outcome, text: &str, unordered: &[Diagnostic]) {
    let unimplemented = unordered.iter().any(|diag| {
        diag.code
            == Some(rstest_bdd_server::lsp::NumberOrString::String(
                CODE_UNIMPLEMENTED_STEP.to_owned(),
            ))
            && diag.message.contains(text)
    });
    match outcome {
        Outcome::Missing => assert!(unimplemented, "missing phrase must be flagged: {text}"),
        Outcome::Tied(_) => {}
        Outcome::Unique(_) => assert!(
            !unimplemented,
            "unique phrase must not be flagged missing: {text}"
        ),
    }
}

/// Resolve one phrase through the production language-server diagnostics.
///
/// The tie outcome is read back from the real ambiguous-step diagnostic; the
/// remaining outcomes are read from the same eligibility and shared fold the
/// unambiguous-hit diagnostics use.
fn server_outcome(state: &ServerState, feature_path: &Path, text: &str) -> Outcome {
    let Some(feature_index) = state.feature_index(feature_path) else {
        panic!("fixture feature {feature_path:?} must be indexed");
    };
    let candidates =
        match state.steps_for_feature_keyword_with_scores(feature_path, gherkin::StepType::Given) {
            Ok(candidates) => candidates,
            Err(error) => panic!("fixture scope must be non-conflicting: {error}"),
        };
    let table = compute_table_docstring_mismatch_diagnostics(state, feature_index);
    let unordered = compute_unimplemented_step_diagnostics(state, feature_index);
    let expected_by_phrase: BTreeMap<&str, Outcome> = feature_index
        .steps
        .iter()
        .map(|step| {
            (
                step.text.as_str(),
                resolve_server_phrase(&candidates, &step.text),
            )
        })
        .collect();

    let Some(outcome) = expected_by_phrase.get(text).cloned() else {
        panic!("phrase {text} is not in the fixture feature");
    };
    assert_unimplemented_matches(&outcome, text, &unordered);
    if let Outcome::Tied(expected) = &outcome {
        let Some(diag) = ambiguous_diagnostic(&table) else {
            panic!("tied phrase must be flagged as ambiguous: {text}");
        };
        let reported = tied_definitions_from_message(&diag.message);
        assert_eq!(
            &reported, expected,
            "the ambiguity diagnostic must name exactly the tied definitions"
        );
    }
    outcome
}

#[rstest]
fn lsp_resolution_matches_shared_policy_for_fixture_scope(
    indexed_fixture: FixtureResult<IndexedFixture>,
) -> FixtureResult<()> {
    let fixture = indexed_fixture?;
    let state = &fixture.state;
    let cases = [
        (
            &fixture.feature_path,
            EXACT_STEP,
            Outcome::Unique("resolution_filesystem:resolution exact".into()),
        ),
        (
            &fixture.feature_path,
            TYPED_STEP,
            Outcome::Unique("resolution_filesystem:resolution {n:u32} value".into()),
        ),
        (
            &fixture.feature_path,
            TIE_STEP,
            Outcome::Tied(vec![
                "resolution_accounts:shared resolution literal".into(),
                "resolution_filesystem:shared resolution literal".into(),
            ]),
        ),
        (&fixture.feature_path, MISSING_STEP, Outcome::Missing),
        (
            &fixture.filesystem_feature,
            EXACT_STEP,
            Outcome::Unique("resolution_filesystem:resolution exact".into()),
        ),
        (
            &fixture.filesystem_feature,
            TIE_STEP,
            Outcome::Unique("resolution_filesystem:shared resolution literal".into()),
        ),
        (
            &fixture.feature_path,
            TABLE_STEP,
            Outcome::Unique("resolution_filesystem:resolution table {value:special}".into()),
        ),
        (
            &fixture.feature_path,
            DOCSTRING_STEP,
            Outcome::Unique("resolution_filesystem:resolution attachment {value:special}".into()),
        ),
        (
            &fixture.feature_path,
            MISMATCH_STEP,
            Outcome::Unique("resolution_filesystem:resolution mismatch {value:special}".into()),
        ),
    ];
    for (feature, text, expected) in cases {
        let outcome = server_outcome(state, feature, text);
        assert_eq!(outcome, expected, "editor outcome for {text:?}");
    }

    assert_production_attachment_diagnostics(state, &fixture);
    assert_production_attachment_selection(state, &fixture);
    assert_unused_definitions(state, &fixture);
    Ok(())
}

/// Attachment diagnostic codes expected for one fixture phrase.
///
/// The attachment diagnostics name no phrase in their message, so they are
/// attributed to a phrase by the feature lines their span covers.
fn attachment_codes_for_phrase(
    state: &ServerState,
    feature_path: &Path,
    text: &str,
) -> Vec<String> {
    let Some(feature_index) = state.feature_index(feature_path) else {
        panic!("fixture feature {feature_path:?} must be indexed");
    };
    let Some(step) = feature_index.steps.iter().find(|step| step.text == text) else {
        panic!("fixture feature must contain the step {text:?}");
    };
    let line_index = feature_index.line_index();
    let line_range = |span| {
        let range = crate::handlers::util::span_to_lsp_range(line_index, span);
        range.start.line..=range.end.line
    };
    let mut allowed = vec![line_range(step.span)];
    if let Some(docstring) = &step.docstring {
        allowed.push(line_range(docstring.span));
    }
    if let Some(table) = &step.table {
        allowed.push(line_range(table.span));
    }
    compute_table_docstring_mismatch_diagnostics(state, feature_index)
        .into_iter()
        .filter(|diag| {
            allowed
                .iter()
                .any(|range| range.contains(&diag.range.start.line))
        })
        .filter_map(|diag| match diag.code {
            Some(rstest_bdd_server::lsp::NumberOrString::String(code)) => Some(code),
            _ => None,
        })
        .collect()
}

/// Assert the production attachment selection for every fixture phrase.
///
/// The generic definitions expect a docstring while their exact or typed
/// counterparts do not, so each phrase exposes which definition the
/// production diagnostics path actually chose.
fn assert_production_attachment_selection(state: &ServerState, fixture: &IndexedFixture) {
    let path = fixture.feature_path.as_path();
    let exact = attachment_codes_for_phrase(state, path, EXACT_STEP);
    assert!(
        !exact.contains(&CODE_DOCSTRING_EXPECTED.to_owned()),
        "the exact literal winner expects no docstring, so the generic loser \
         must not win: {exact:?}"
    );
    let typed = attachment_codes_for_phrase(state, path, TYPED_STEP);
    assert!(
        !typed.contains(&CODE_DOCSTRING_EXPECTED.to_owned()),
        "the typed winner expects no docstring, so the generic loser must not \
         win: {typed:?}"
    );
    let table = attachment_codes_for_phrase(state, path, TABLE_STEP);
    assert!(
        table.is_empty(),
        "the table winner expects the supplied table, so no diagnostic is raised: {table:?}"
    );
    let docstring = attachment_codes_for_phrase(state, path, DOCSTRING_STEP);
    assert!(
        docstring.is_empty(),
        "the docstring winner expects a docstring, so no diagnostic is raised: {docstring:?}"
    );
    let mismatch = attachment_codes_for_phrase(state, path, MISMATCH_STEP);
    assert_eq!(
        mismatch,
        vec![CODE_DOCSTRING_NOT_EXPECTED.to_owned()],
        "the mismatch winner expects no docstring"
    );
}

/// Assert the exact unused-step diagnostic set for the fixture.
fn assert_unused_definitions(state: &ServerState, fixture: &IndexedFixture) {
    let mut unused: Vec<String> = compute_unused_step_diagnostics(state, &fixture.rust_path)
        .into_iter()
        .map(|diag| diag.message)
        .collect();
    unused.sort_unstable();
    assert_eq!(
        unused,
        vec![
            "Step definition is not used by any feature file: #[given(\"resolution {item}\")]"
                .to_owned(),
            "Step definition is not used by any feature file: #[given(\"shared resolution literal\")]"
                .to_owned(),
        ],
        "only the two global definitions outside every selected scope are unused"
    );
}

/// Check the production attachment diagnostics and their source ranges.
fn assert_production_attachment_diagnostics(state: &ServerState, fixture: &IndexedFixture) {
    let Some(feature_index) = state.feature_index(&fixture.feature_path) else {
        panic!("fixture feature must be indexed");
    };
    let diagnostics = compute_table_docstring_mismatch_diagnostics(state, feature_index);
    let attachment: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diag| {
            diag.code
                != Some(rstest_bdd_server::lsp::NumberOrString::String(
                    CODE_AMBIGUOUS_STEP.to_owned(),
                ))
        })
        .collect();
    assert_eq!(
        attachment.len(),
        1,
        "only the mismatch phrase must report an attachment diagnostic: {attachment:?}"
    );
    let Some(diagnostic) = attachment.first().copied() else {
        panic!("expected one attachment diagnostic");
    };
    assert_eq!(
        diagnostic.code,
        Some(rstest_bdd_server::lsp::NumberOrString::String(
            CODE_DOCSTRING_NOT_EXPECTED.to_owned()
        )),
        "the more specific typed winner expects no docstring"
    );
    assert!(
        diagnostic.message.contains("Doc string provided"),
        "the diagnostic must explain the unexpected docstring: {}",
        diagnostic.message
    );
    let Some(step) = feature_index
        .steps
        .iter()
        .find(|step| step.text == MISMATCH_STEP)
    else {
        panic!("the fixture feature must contain the mismatch step");
    };
    let Some(docstring) = step.docstring.as_ref() else {
        panic!("the mismatch step must carry a docstring");
    };
    let expected_range =
        crate::handlers::util::span_to_lsp_range(feature_index.line_index(), docstring.span);
    assert_eq!(
        diagnostic.range, expected_range,
        "the diagnostic must cover the feature step docstring span"
    );
}

/// Check the shared policy directly against the same rows the server uses,
/// independent of any editor presentation layer.
#[rstest]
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
