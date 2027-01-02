//! Tests for evidence retention alongside compiled steps in the registry.

use super::*;
use crate::indexing::{FileParameterEvidence, RustStepIndexError, index_rust_source_with_bindings};

/// Build file parameter evidence for a source string.
fn evidence_for_source(source: &str) -> Result<FileParameterEvidence, RustStepIndexError> {
    let result = index_rust_source_with_bindings(PathBuf::from("/tmp/evidence.rs"), source)?;
    Ok(result.parameter_evidence)
}

#[test]
fn evidence_tracks_steps_through_replace_and_invalidate() -> Result<(), RustStepIndexError> {
    let path = PathBuf::from("/tmp/evidence.rs");
    let first = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"a\")] fn a() {}\n",
        "#[given(\"b\")] fn b() {}\n",
    );
    let mut registry = StepDefinitionRegistry::default();
    let first_evidence = evidence_for_source(first)?;
    let index = index_rust_source(path.clone(), first).expect("index first source");
    let errors = registry.replace_rust_file_with_evidence(&index, first_evidence.as_slice());
    assert!(errors.is_empty(), "patterns should compile: {errors:?}");
    assert_eq!(
        registry.evidence_for_file(&path),
        first_evidence.as_slice(),
        "evidence stays parallel to the compiled steps"
    );

    let second = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"a\")] fn a() {}\n",
    );
    let second_evidence = evidence_for_source(second)?;
    let index = index_rust_source(path.clone(), second).expect("index second source");
    let errors = registry.replace_rust_file_with_evidence(&index, second_evidence.as_slice());
    assert!(errors.is_empty(), "patterns should compile: {errors:?}");
    assert_eq!(
        registry.evidence_for_file(&path),
        second_evidence.as_slice(),
        "a replacement save replaces the evidence as well as the steps"
    );
    assert_eq!(
        registry.evidence_for_file(&path).len(),
        1,
        "the replacement evidence record count stays one"
    );

    registry.invalidate_file(&path);
    assert!(
        registry.evidence_for_file(&path).is_empty(),
        "invalidating a file drops its evidence"
    );
    Ok(())
}

#[test]
fn evidence_and_steps_drop_together_when_a_pattern_fails_to_compile()
-> Result<(), RustStepIndexError> {
    let path = PathBuf::from("/tmp/evidence.rs");
    let source = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"broken }\")] fn broken() {}\n",
    );
    let evidence = evidence_for_source(source)?;
    let index = index_rust_source(path.clone(), source).expect("index source");
    let mut registry = StepDefinitionRegistry::default();
    let errors = registry.replace_rust_file_with_evidence(&index, evidence.as_slice());
    assert_eq!(errors.len(), 1, "one pattern should fail to compile");
    assert!(
        registry.steps_for_file(&path).is_empty(),
        "step is not kept on a compile error"
    );
    assert_eq!(
        registry.evidence_for_file(&path),
        evidence.as_slice(),
        "evidence stays recorded for the file even when its step failed to compile"
    );
    Ok(())
}

#[test]
fn replacing_file_refreshes_compiled_projection_and_drops_malformed_patterns() {
    let path = PathBuf::from("/tmp/refreshed.rs");
    let first = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"count {x} and {x}\")] fn count(x: u32) {}\n",
    );
    let second = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"count {x}\")] fn count(x: u32) {}\n",
        "#[given(\"broken {value:}\")] fn broken(value: u32) {}\n",
    );
    let first_index = index_rust_source(path.clone(), first).expect("index first source");
    let second_index = index_rust_source(path.clone(), second).expect("index second source");
    let mut registry = StepDefinitionRegistry::default();

    let first_errors = registry.replace_rust_file(&first_index);
    assert!(
        first_errors.is_empty(),
        "the initial valid pattern must compile: {first_errors:?}"
    );
    let first_steps = registry.steps_for_file(&path);
    let first_step = first_steps.first().expect("first file registers a step");
    assert_eq!(
        first_step.compiled.occurrence_count(),
        2,
        "the first file records both occurrences"
    );

    let errors = registry.replace_rust_file(&second_index);
    assert_eq!(
        errors.len(),
        1,
        "the malformed pattern is reported: {errors:?}"
    );
    let error = errors.first().expect("malformed pattern reported");
    assert!(
        error.pattern.contains("broken"),
        "the error names the malformed pattern: {errors:?}"
    );
    let steps = registry.steps_for_file(&path);
    assert_eq!(
        steps.len(),
        1,
        "only the valid pattern remains registered: {steps:?}"
    );
    let step = steps.first().expect("replacement step registered");
    assert_eq!(
        step.pattern, "count {x}",
        "the replacement pattern is registered"
    );
    assert_eq!(
        step.compiled.occurrence_count(),
        1,
        "the replacement projection is stored"
    );
    assert_eq!(
        step.compiled.distinct_names().collect::<Vec<_>>(),
        vec!["x"],
        "the replacement distinct names are stored"
    );
}
