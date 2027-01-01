//! Unit tests for the step registry index.

use super::*;
use crate::indexing::{FileParameterEvidence, index_rust_source, index_rust_source_with_bindings};

#[test]
fn replaces_file_entries_and_populates_keyword_registry() {
    let source = concat!(
        "use rstest_bdd_macros::{given, when};\n",
        "\n",
        "#[given(\"I have {n:u32}\")]\n",
        "fn have_number() {}\n",
        "\n",
        "#[when(\"I add 1\")]\n",
        "fn add_one() {}\n",
    );
    let index =
        index_rust_source(PathBuf::from("/tmp/steps.rs"), source).expect("index rust source");
    let mut registry = StepDefinitionRegistry::default();
    let errors = registry.replace_rust_file(&index);
    assert!(
        errors.is_empty(),
        "expected patterns to compile successfully: {errors:?}"
    );
    let given = registry.steps_for_keyword(StepType::Given);
    assert_eq!(given.len(), 1);
    assert!(
        given
            .first()
            .expect("compiled given matcher")
            .regex
            .is_match("I have 42")
    );
    let when = registry.steps_for_keyword(StepType::When);
    assert_eq!(when.len(), 1);
    assert!(
        when.first()
            .expect("compiled when matcher")
            .regex
            .is_match("I add 1")
    );
}

#[test]
fn filters_keyword_lookup_to_selected_libraries() {
    let source = concat!(
        "use rstest_bdd_macros::{given, step_library};\n",
        "#[step_library] mod accounts { use rstest_bdd_macros::given; ",
        "#[given(\"the domain is empty\")] fn empty() {} }\n",
        "#[step_library] mod filesystem { use rstest_bdd_macros::given; ",
        "#[given(\"the domain is empty\")] fn empty() {} }\n",
    );
    let index =
        index_rust_source(PathBuf::from("/tmp/steps.rs"), source).expect("index rust source");
    let mut registry = StepDefinitionRegistry::default();
    let errors = registry.replace_rust_file(&index);
    assert!(errors.is_empty(), "patterns should compile: {errors:?}");
    let accounts =
        registry.steps_for_keyword_in_scope(StepType::Given, &[String::from("accounts")]);
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        accounts
            .first()
            .map(|definition| definition.library.as_str()),
        Some("accounts")
    );
}

#[test]
fn invalidates_entries_for_a_single_file_incrementally() {
    let path = PathBuf::from("/tmp/steps.rs");
    let first = concat!(
        "use rstest_bdd_macros::{given, when};\n#[given(\"a\")] fn step_a() ",
        "{}\n#[when(\"b\")] fn step_b() {}\n",
    );
    let second = "use rstest_bdd_macros::given;\n#[given(\"a\")] fn step_a() {}\n";
    let index_first = index_rust_source(path.clone(), first).expect("index first source");
    let index_second = index_rust_source(path.clone(), second).expect("index second source");
    let mut registry = StepDefinitionRegistry::default();
    registry.replace_rust_file(&index_first);
    assert_eq!(registry.steps_for_keyword(StepType::Given).len(), 1);
    assert_eq!(registry.steps_for_keyword(StepType::When).len(), 1);
    registry.replace_rust_file(&index_second);
    assert_eq!(registry.steps_for_keyword(StepType::Given).len(), 1);
    assert!(registry.steps_for_keyword(StepType::When).is_empty());
    assert_eq!(registry.steps_for_file(&path).len(), 1);
}

#[test]
fn invalidates_swapped_keyword_entries_by_their_updated_position() {
    let first_path = PathBuf::from("/tmp/first_steps.rs");
    let middle_path = PathBuf::from("/tmp/middle_steps.rs");
    let final_path = PathBuf::from("/tmp/final_steps.rs");
    let source = "use rstest_bdd_macros::given;\n#[given(\"a step\")] fn a_step() {}\n";
    let first = index_rust_source(first_path.clone(), source).expect("index first source");
    let middle = index_rust_source(middle_path.clone(), source).expect("index middle source");
    let final_index = index_rust_source(final_path.clone(), source).expect("index final source");
    let mut registry = StepDefinitionRegistry::default();
    registry.replace_rust_file(&first);
    registry.replace_rust_file(&middle);
    registry.replace_rust_file(&final_index);
    // Removing the middle entry swaps the final entry into its slot, so the
    // final entry's recorded position must be re-keyed before it can be
    // removed by identity. Assert the displaced keyword entry itself, not only
    // the per-file maps, or a stale position would leave the wrong entry in
    // the keyword bucket and this test would still pass.
    registry.invalidate_file(&middle_path);
    let after_middle = registry.steps_for_keyword(StepType::Given);
    assert_eq!(
        after_middle.len(),
        2,
        "the first and displaced final entries should remain: {after_middle:?}"
    );
    assert_eq!(
        after_middle.get(1).map(|step| step.source_path.as_path()),
        Some(final_path.as_path()),
        "the final entry should occupy the middle entry's slot: {after_middle:?}"
    );

    registry.invalidate_file(&final_path);
    let remaining = registry.steps_for_keyword(StepType::Given);
    assert_eq!(
        remaining.len(),
        1,
        "only the first file's keyword entry should remain: {remaining:?}"
    );
    assert_eq!(
        remaining.first().map(|step| step.source_path.as_path()),
        Some(first_path.as_path()),
        "the surviving keyword entry must belong to the first file: {remaining:?}"
    );
    assert!(
        remaining.iter().all(|step| step.source_path == first_path),
        "no keyword entry should survive from an invalidated file: {remaining:?}"
    );
    assert_eq!(registry.steps_for_file(&first_path).len(), 1);
    assert!(registry.steps_for_file(&middle_path).is_empty());
    assert!(registry.steps_for_file(&final_path).is_empty());
}

/// Return the live registry identities for Given steps.
fn given_step_ids(registry: &StepDefinitionRegistry) -> Vec<StepId> {
    let Some(positions) = registry.keyword_positions.get(&StepType::Given) else {
        return Vec::new();
    };
    positions.keys().copied().collect()
}

#[test]
fn step_ids_are_unique_and_are_not_reused() {
    let path = PathBuf::from("/tmp/reused_steps.rs");
    let source = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"first step\")] fn first_step() {}\n",
        "#[given(\"second step\")] fn second_step() {}\n",
    );
    let index = index_rust_source(path.clone(), source).expect("index rust source");
    let mut registry = StepDefinitionRegistry::default();
    registry.replace_rust_file(&index);

    let retired_ids = given_step_ids(&registry);
    assert_eq!(
        retired_ids.len(),
        2,
        "both Given steps should be registered with distinct identities: {retired_ids:?}"
    );

    registry.invalidate_file(&path);
    assert!(
        given_step_ids(&registry).is_empty(),
        "invalidation should retire every identity for the file"
    );

    registry.replace_rust_file(&index);
    let reinserted_ids = given_step_ids(&registry);
    assert_eq!(
        reinserted_ids.len(),
        2,
        "both Given steps should be re-registered: {reinserted_ids:?}"
    );

    let highest_retired = retired_ids
        .iter()
        .map(|id| id.0)
        .max()
        .expect("retired step identities");
    let lowest_reinserted = reinserted_ids
        .iter()
        .map(|id| id.0)
        .min()
        .expect("reinserted step identities");
    assert!(
        lowest_reinserted > highest_retired,
        concat!(
            "reinserted identities must not reuse retired identities: ",
            "{} <= {}"
        ),
        lowest_reinserted,
        highest_retired
    );
}

#[test]
fn compiled_projection_populates_occurrences_and_specificity() {
    let source = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"I have {count:u32} and {count:u32} and {name:string}\")]\n",
        "fn have_items(count: u32, name: String) {}\n",
    );
    let index =
        index_rust_source(PathBuf::from("/tmp/projected.rs"), source).expect("index source");
    let mut registry = StepDefinitionRegistry::default();
    let errors = registry.replace_rust_file(&index);
    assert!(errors.is_empty(), "pattern should compile: {errors:?}");

    let step = registry
        .steps_for_keyword(StepType::Given)
        .first()
        .expect("compiled step");
    let compiled = &step.compiled;
    assert_eq!(
        compiled.occurrence_count(),
        3,
        "all occurrences are counted"
    );
    let occurrences: Vec<_> = compiled
        .occurrences()
        .iter()
        .map(|occ| {
            let span = step
                .pattern
                .get(occ.start..occ.end)
                .expect("occurrence span lies on character boundaries");
            (occ.name.as_str(), occ.hint.as_deref(), span)
        })
        .collect();
    assert_eq!(
        occurrences,
        vec![
            ("count", Some("u32"), "{count:u32}"),
            ("count", Some("u32"), "{count:u32}"),
            ("name", Some("string"), "{name:string}"),
        ],
        "occurrences preserve order, hints and byte spans"
    );
    assert_eq!(
        compiled.distinct_names().collect::<Vec<_>>(),
        vec!["count", "name"],
        "distinct names are first-seen"
    );
    let expected = CompiledPattern::compile(&step.pattern).expect("pattern compiles");
    assert_eq!(
        compiled.specificity(),
        expected.specificity(),
        "specificity is shared from the compiled value"
    );
    assert!(
        compiled.regex().is_match("I have 2 and 3 and \"bob\""),
        "the compiled regex matches rendered values"
    );
}

/// Build file parameter evidence for a source string.
fn evidence_for_source(source: &str) -> FileParameterEvidence {
    let result = index_rust_source_with_bindings(PathBuf::from("/tmp/evidence.rs"), source)
        .expect("index rust source with bindings");
    result.parameter_evidence
}

#[test]
fn evidence_tracks_steps_through_replace_and_invalidate() {
    let path = PathBuf::from("/tmp/evidence.rs");
    let first = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"a\")] fn a() {}\n",
        "#[given(\"b\")] fn b() {}\n",
    );
    let mut registry = StepDefinitionRegistry::default();
    let first_evidence = evidence_for_source(first);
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
    let second_evidence = evidence_for_source(second);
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
}

#[test]
fn evidence_and_steps_drop_together_when_a_pattern_fails_to_compile() {
    let path = PathBuf::from("/tmp/evidence.rs");
    let source = concat!(
        "use rstest_bdd_macros::given;\n",
        "#[given(\"broken }\")] fn broken() {}\n",
    );
    let evidence = evidence_for_source(source);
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

    assert!(registry.replace_rust_file(&first_index).is_empty());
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
