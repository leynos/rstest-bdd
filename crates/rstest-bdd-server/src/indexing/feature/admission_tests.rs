//! Admission and boundary tests for feature indexing entry points.

use rstest::rstest;

use super::*;

#[rstest]
fn source_length_guard_rejects_oversized_text() {
    let limits = SourceLimits::new(16, Some(16));
    assert!(
        check_feature_memory("", limits).is_ok(),
        "an empty source normalizes to one byte and should be indexable"
    );
    assert!(
        check_feature_memory("Feature: demo", limits).is_ok(),
        "a source below both limits should be indexable"
    );
    let error = check_feature_memory("Feature: demo\n!!", limits);
    assert!(
        matches!(error, Err(AdmissionError::TooLarge { .. })),
        "an oversized normalized source should be rejected, got {error:?}"
    );
}

#[rstest]
#[case("Feature: demo\n", 14)]
#[case("Feature: demo", 14)]
#[case("", 1)]
fn normalized_length_counts_the_appended_newline(#[case] source: &str, #[case] expected: usize) {
    assert_eq!(
        rstest_bdd_patterns::source::normalized_len(source.len(), source.ends_with('\n')),
        Some(expected),
        "normalized length mismatch for {source:?}"
    );
}

#[rstest]
fn owned_exact_raw_fit_is_admitted_before_parsing() {
    let source = "Feature: demo";
    let result = index_feature_source_owned_with_limits(
        camino::Utf8PathBuf::from("oversized.feature").into_std_path_buf(),
        source.to_owned(),
        SourceLimits::new(source.len(), None),
    );
    assert!(result.is_ok(), "exact raw fit must be admitted: {result:?}");
}

#[rstest]
fn borrowed_and_owned_entry_points_enforce_injected_limits() {
    let path = camino::Utf8PathBuf::from("demo.feature").into_std_path_buf();
    let source = "Feature: demo\n";
    let borrowed = index_feature_source_with_limits(
        path.clone(),
        source,
        SourceLimits::new(source.len(), None),
    );
    assert!(
        borrowed.is_ok(),
        "the borrowed entry point admits an exact raw fit: {borrowed:?}"
    );
    let borrowed_too_large = index_feature_source_with_limits(
        path.clone(),
        "Feature: demo\n!",
        SourceLimits::new(source.len(), None),
    );
    assert!(
        matches!(
            borrowed_too_large,
            Err(FeatureIndexError::SourceTooLarge { len, max })
                if len == source.len() + 1 && max == source.len()
        ),
        "borrowed admission must reject one byte over without copying: {borrowed_too_large:?}"
    );

    let owned_too_large = index_feature_source_owned_with_limits(
        path.clone(),
        format!("{source}!"),
        SourceLimits::new(source.len(), None),
    );
    assert!(
        matches!(
            owned_too_large,
            Err(FeatureIndexError::SourceTooLarge { len, max })
                if len == source.len() + 1 && max == source.len()
        ),
        "owned admission must reject one byte over before parsing: {owned_too_large:?}"
    );

    let ceiling = index_feature_source_owned_with_limits(
        path.clone(),
        "Feature: demo".to_owned(),
        SourceLimits::new(100, Some(14)),
    );
    assert!(
        matches!(
            ceiling,
            Err(FeatureIndexError::SourceTooLarge { len: 14, max: 14 })
        ),
        "normalized length at the exclusive ceiling must be rejected: {ceiling:?}"
    );
    let below_ceiling = index_feature_source_owned_with_limits(
        path,
        "Feature: demo".to_owned(),
        SourceLimits::new(100, Some(15)),
    );
    assert!(
        below_ceiling.is_ok(),
        "normalized length below the exclusive ceiling is admitted: {below_ceiling:?}"
    );
}

#[rstest]
fn public_borrowed_entry_point_rejects_source_over_default_cap() {
    let oversized = format!("Feature: demo\n{}", "x".repeat(1024 * 1024));
    let error = index_feature_source(
        camino::Utf8PathBuf::from("oversized.feature").into_std_path_buf(),
        &oversized,
    )
    .expect_err("the public borrowed entry point must reject one byte over the raw cap");
    assert!(
        matches!(
            error,
            FeatureIndexError::SourceTooLarge { len, max }
                if len == oversized.len()
                    && max == rstest_bdd_patterns::source::MAX_FEATURE_RAW_BYTES
        ),
        "borrowed rejection must report the observed length and inclusive cap: {error:?}"
    );
}

#[rstest]
fn owned_newline_terminated_source_moves_without_a_second_copy() {
    let source = String::from("Feature: demo\n  Scenario: s\n    Given a message\n");
    let original = source.as_ptr();
    let index = index_feature_source_owned(
        camino::Utf8PathBuf::from("owned.feature").into_std_path_buf(),
        source,
    )
    .expect("owned source indexes");
    assert_eq!(
        index.source().as_ptr(),
        original,
        "newline-terminated owned text must move into the index without copying"
    );
}
