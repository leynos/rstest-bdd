//! Resolution parity checks for editor diagnostics.
//!
//! The fixture registers overlapping definitions in opposite orders, and these
//! tests assert the production diagnostic output for every phrase directly, so
//! the editor outcome is read from the real handlers rather than a test-only
//! resolver. A separate check drives the shared resolution fold over the same
//! row shapes independently of editor presentation.

use std::path::Path;

use rstest::rstest;
use rstest_bdd_patterns::{
    CandidateRank,
    CandidateResolution,
    SpecificityScore,
    resolve_candidates,
};

use super::{resolution_parity_fixture::*, *};
use crate::lsp::Diagnostic;

/// Production diagnostics attributed to one fixture phrase.
struct PhraseDiagnostics {
    /// Diagnostic codes sorted for order-independent comparison.
    codes: Vec<String>,
    /// Message of the ambiguous-step diagnostic, when one is present.
    ambiguous_message: Option<String>,
}

/// Inclusive line ranges covering one feature step and its attached arguments.
fn phrase_line_ranges(
    feature_index: &crate::indexing::FeatureFileIndex,
    step: &crate::indexing::IndexedStep,
) -> Vec<std::ops::RangeInclusive<u32>> {
    let line_index = feature_index.line_index();
    let line_range = |span| {
        let range = crate::handlers::util::span_to_lsp_range(line_index, span);
        range.start.line..=range.end.line
    };
    let mut ranges = vec![line_range(step.span)];
    if let Some(docstring) = &step.docstring {
        ranges.push(line_range(docstring.span));
    }
    if let Some(table) = &step.table {
        ranges.push(line_range(table.span));
    }
    ranges
}

/// Collect the production diagnostics that cover one feature step.
fn phrase_diagnostics(
    state: &ServerState,
    feature_index: &crate::indexing::FeatureFileIndex,
    allowed: &[std::ops::RangeInclusive<u32>],
) -> Vec<Diagnostic> {
    compute_unimplemented_step_diagnostics(state, feature_index)
        .into_iter()
        .chain(compute_table_docstring_mismatch_diagnostics(
            state,
            feature_index,
        ))
        .filter(|diagnostic| {
            allowed
                .iter()
                .any(|range| range.contains(&diagnostic.range.start.line))
        })
        .collect()
}

/// Summarise one phrase's production diagnostics.
fn production_diagnostics_for_phrase(
    state: &ServerState,
    feature_path: &Path,
    text: &str,
) -> PhraseDiagnostics {
    let Some(feature_index) = state.feature_index(feature_path) else {
        panic!("fixture feature {feature_path:?} must be indexed");
    };
    let Some(step) = feature_index.steps.iter().find(|step| step.text == text) else {
        panic!("fixture feature must contain the step {text:?}");
    };
    let allowed = phrase_line_ranges(feature_index, step);
    let mut codes = Vec::new();
    let mut ambiguous_message = None;
    for diagnostic in phrase_diagnostics(state, feature_index, &allowed) {
        let Some(rstest_bdd_server::lsp::NumberOrString::String(code)) = diagnostic.code.as_ref()
        else {
            continue;
        };
        if code.as_str() == CODE_AMBIGUOUS_STEP {
            ambiguous_message = Some(diagnostic.message);
        }
        codes.push(code.clone());
    }
    codes.sort_unstable();
    PhraseDiagnostics {
        codes,
        ambiguous_message,
    }
}

/// Expected production diagnostics for one fixture phrase.
struct ExpectedProduction<'a> {
    /// Feature file containing the phrase.
    feature: &'a Path,
    /// Step text to resolve.
    text: &'a str,
    /// Diagnostic codes the production handlers must emit for this phrase.
    codes: &'a [&'a str],
    /// Tied definition identities named by the ambiguity diagnostic, if any.
    ambiguous: Option<&'a [&'a str]>,
}

/// Assert that the production diagnostics match one expected phrase outcome.
fn assert_expected_production(state: &ServerState, case: &ExpectedProduction<'_>) {
    let observed = production_diagnostics_for_phrase(state, case.feature, case.text);
    let expected_codes: Vec<String> = case.codes.iter().map(|code| (*code).to_owned()).collect();
    assert_eq!(
        observed.codes, expected_codes,
        "production diagnostic codes for {:?}",
        case.text
    );
    match case.ambiguous {
        Some(expected) => {
            let Some(message) = observed.ambiguous_message.as_deref() else {
                panic!(
                    "tied phrase {:?} must report an ambiguous diagnostic",
                    case.text
                );
            };
            let reported = tied_definitions_from_message(message);
            let expected: Vec<String> = expected.iter().map(|entry| (*entry).to_owned()).collect();
            assert_eq!(
                reported, expected,
                "ambiguity diagnostic must name exactly the tied definitions for {:?}",
                case.text
            );
        }
        None => assert!(
            observed.ambiguous_message.is_none(),
            "phrase {:?} must not be ambiguous: {:?}",
            case.text,
            observed.ambiguous_message
        ),
    }
}

/// Fixture phrases that resolve to a unique winner or to no definition.
const UNIQUE_AND_MISSING_PHRASES: &[(&str, &[&str])] = &[
    (EXACT_STEP, &[]),
    (TYPED_STEP, &[]),
    (MISSING_STEP, &[CODE_UNIMPLEMENTED_STEP]),
    (TABLE_STEP, &[]),
    (DOCSTRING_STEP, &[]),
    (MISMATCH_STEP, &[CODE_DOCSTRING_NOT_EXPECTED]),
    (RAW_EXACT_STEP, &[]),
];

#[rstest]
fn lsp_resolution_matches_shared_policy_for_fixture_scope(
    indexed_fixture: FixtureResult<IndexedFixture>,
) -> FixtureResult<()> {
    let fixture = indexed_fixture?;
    let state = &fixture.state;
    for (text, codes) in UNIQUE_AND_MISSING_PHRASES {
        assert_expected_production(
            state,
            &ExpectedProduction {
                feature: fixture.feature_path.as_path(),
                text,
                codes,
                ambiguous: None,
            },
        );
    }
    assert_expected_production(
        state,
        &ExpectedProduction {
            feature: fixture.feature_path.as_path(),
            text: TIE_STEP,
            codes: &[CODE_AMBIGUOUS_STEP],
            ambiguous: Some(&[
                "resolution_accounts:shared resolution literal",
                "resolution_filesystem:shared resolution literal",
            ]),
        },
    );
    assert_expected_production(
        state,
        &ExpectedProduction {
            feature: fixture.filesystem_feature.as_path(),
            text: EXACT_STEP,
            codes: &[],
            ambiguous: None,
        },
    );
    assert_expected_production(
        state,
        &ExpectedProduction {
            feature: fixture.filesystem_feature.as_path(),
            text: TIE_STEP,
            codes: &[],
            ambiguous: None,
        },
    );

    assert_production_attachment_diagnostics(state, &fixture);
    assert_unused_definitions(state, &fixture);
    Ok(())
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
        CandidateRank::regex(SpecificityScore {
            literal_chars: 10,
            placeholder_count: 1,
            typed_placeholder_count: 0,
        }),
        CandidateRank::exact(SpecificityScore::default()),
        CandidateRank::regex(SpecificityScore {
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
