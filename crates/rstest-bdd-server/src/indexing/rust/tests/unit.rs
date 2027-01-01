//! Direct Rust step-indexing tests.

use super::*;

#[test]
fn indexes_step_definitions_and_infers_patterns() {
    let source = concat!(
        "use rstest_bdd_macros::{given, when, then};\n",
        "\n",
        "#[given(\"a message\")]\n",
        "fn has_pattern() {}\n",
        "\n",
        "#[when]\n",
        "fn inferred_from_name() {}\n",
        "\n",
        "#[then(\"   \")]\n",
        "fn inferred_from_whitespace() {}\n",
        "\n",
        "#[given(\"\")]\n",
        "fn empty_pattern() {}\n",
        "\n",
        "#[rstest_bdd_macros::when(\"qualified\")]\n",
        "fn qualified_attribute() {}\n",
    );

    let index = index_rust_source(PathBuf::from("steps.rs"), source).expect("index rust source");
    assert_eq!(index.step_definitions.len(), 5);

    let given = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "has_pattern")
        .expect("given step");
    assert_eq!(given.keyword, StepType::Given);
    assert_eq!(given.pattern, "a message");
    assert!(!given.pattern_inferred);

    let inferred = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "inferred_from_name")
        .expect("when step");
    assert_eq!(inferred.keyword, StepType::When);
    assert_eq!(inferred.pattern, "inferred from name");
    assert!(inferred.pattern_inferred);

    let inferred_whitespace = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "inferred_from_whitespace")
        .expect("then step");
    assert_eq!(inferred_whitespace.keyword, StepType::Then);
    assert_eq!(inferred_whitespace.pattern, "inferred from whitespace");
    assert!(inferred_whitespace.pattern_inferred);

    let empty_pattern = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "empty_pattern")
        .expect("empty pattern step");
    assert_eq!(empty_pattern.keyword, StepType::Given);
    assert_eq!(empty_pattern.pattern, "");
    assert!(!empty_pattern.pattern_inferred);

    let qualified = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "qualified_attribute")
        .expect("qualified attribute step");
    assert_eq!(qualified.keyword, StepType::When);
    assert_eq!(qualified.pattern, "qualified");
}

#[test]
fn raw_identifier_inference_matches_macro_spelling() {
    let source = concat!(
        "#[when]\n",
        "fn r#type_logs_in() {}\n",
        "\n",
        "#[given(\"   \")]\n",
        "fn r#match_logs_in() {}\n",
        "\n",
        "#[when()]\n",
        "fn r#loop_again() {}\n",
    );

    let index = index_rust_source(PathBuf::from("steps.rs"), source).expect("index rust source");
    let by_name = |name: &str| {
        index
            .step_definitions
            .iter()
            .find(|step| step.function.name == name)
            .unwrap_or_else(|| panic!("expected indexed step for {name}"))
    };

    let bare = by_name("r#type_logs_in");
    assert_eq!(bare.pattern, "type logs in", "raw prefix must be removed");
    assert!(bare.pattern_inferred, "missing literal infers");

    let whitespace = by_name("r#match_logs_in");
    assert_eq!(
        whitespace.pattern, "match logs in",
        "whitespace-only literal infers from a raw identifier"
    );
    assert!(
        whitespace.pattern_inferred,
        "whitespace-only literal is inferred"
    );

    let empty_parens = by_name("r#loop_again");
    assert_eq!(
        empty_parens.pattern, "loop again",
        "empty attribute parentheses infer from a raw identifier"
    );
    assert!(
        empty_parens.pattern_inferred,
        "empty attribute parentheses are inferred"
    );
}

#[test]
fn indexes_parameter_expectations_for_tables_and_docstrings() {
    let source = concat!(
        "use rstest_bdd_macros::when;\n",
        "\n",
        "#[when]\n",
        "fn uses_param_attrs(#[datatable] table: Vec<Vec<String>>, docstring: String) {}\n",
        "\n",
        "#[when]\n",
        "fn uses_param_names(datatable: Vec<Vec<String>>) {}\n",
        "\n",
        "#[when]\n",
        "fn docstring_std(docstring: std::string::String) {}\n",
        "\n",
        "#[when]\n",
        "fn docstring_alloc(docstring: alloc::string::String) {}\n",
        "\n",
        "#[when]\n",
        "fn docstring_wrong_type(docstring: &str) {}\n",
    );

    let index = index_rust_source(PathBuf::from("steps.rs"), source).expect("index rust source");

    let uses_param_attrs = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "uses_param_attrs")
        .expect("expected step");
    assert!(uses_param_attrs.expects_table);
    assert!(uses_param_attrs.expects_docstring);
    assert_eq!(uses_param_attrs.parameters.len(), 2);
    assert!(
        uses_param_attrs
            .parameters
            .iter()
            .any(|param| param.is_datatable)
    );
    assert!(
        uses_param_attrs
            .parameters
            .iter()
            .any(|param| param.is_docstring)
    );

    let uses_param_names = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "uses_param_names")
        .expect("expected step");
    assert!(uses_param_names.expects_table);
    assert!(!uses_param_names.expects_docstring);

    for function in ["uses_param_attrs", "docstring_std", "docstring_alloc"] {
        let step = index
            .step_definitions
            .iter()
            .find(|step| step.function.name == function)
            .expect("expected step");
        assert!(step.expects_docstring);
    }

    let docstring_wrong_type = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "docstring_wrong_type")
        .expect("expected step");
    assert!(!docstring_wrong_type.expects_docstring);
}

#[test]
fn preserves_module_path_for_nested_definitions() {
    let source = concat!(
        "use rstest_bdd_macros::given;\n",
        "\n",
        "mod outer {\n",
        "    mod inner {\n",
        "        use rstest_bdd_macros::given;\n",
        "        #[given(\"nested\")]\n",
        "        fn nested_step() {}\n",
        "    }\n",
        "}\n",
    );

    let index = index_rust_source(PathBuf::from("steps.rs"), source).expect("index rust source");
    assert_eq!(index.step_definitions.len(), 1);
    let step = index
        .step_definitions
        .first()
        .expect("expected nested step");
    assert_eq!(
        step.function.module_path,
        vec!["outer".to_owned(), "inner".to_owned()]
    );
    assert_eq!(step.function.name, "nested_step");
}

#[test]
fn assigns_steps_to_the_nearest_step_library() {
    let source = concat!(
        "use rstest_bdd_macros::{given, step_library};\n",
        "\n",
        "#[step_library]\n",
        "mod accounts {\n",
        "    use rstest_bdd_macros::{given, step_library};\n",
        "    #[given(\"account step\")]\n",
        "    fn account_step() {}\n",
        "    #[step_library]\n",
        "    mod transfers {\n",
        "        use rstest_bdd_macros::given;\n",
        "        #[given(\"transfer step\")]\n",
        "        fn transfer_step() {}\n",
        "    }\n",
        "}\n",
    );

    let index = index_rust_source(PathBuf::from("steps.rs"), source).expect("index rust source");
    let account = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "account_step")
        .expect("account step");
    let transfer = index
        .step_definitions
        .iter()
        .find(|step| step.function.name == "transfer_step")
        .expect("transfer step");
    assert_eq!(account.library, "accounts");
    assert_eq!(transfer.library, "accounts::transfers");
}

#[test]
fn qualified_step_library_attributes_define_scoped_steps() {
    let source = concat!(
        "#[rstest_bdd_macros::step_library]\n",
        "mod accounts {\n",
        "    #[rstest_bdd_macros::given(\"account step\")]\n",
        "    fn account_step() {}\n",
        "}\n",
    );
    let index = index_rust_source(PathBuf::from("steps.rs"), source).expect("index Rust source");
    let account = index
        .step_definitions
        .first()
        .expect("qualified library step");
    assert_eq!(account.library, "accounts");

    let mut registry = crate::indexing::StepDefinitionRegistry::default();
    let errors = registry.replace_rust_file(&index);
    assert!(errors.is_empty(), "patterns should compile: {errors:?}");
    let selected =
        registry.steps_for_keyword_in_scope(StepType::Given, &[String::from("accounts")]);
    assert_eq!(selected.len(), 1);
    assert_eq!(
        selected.first().map(|step| step.library.as_str()),
        Some("accounts")
    );
}

#[test]
fn reports_multiple_step_attributes_without_discarding_valid_steps() {
    let source = concat!(
        "use rstest_bdd_macros::{given, when};\n",
        "\n",
        "#[given(\"a\")]\n",
        "#[when(\"b\")]\n",
        "fn conflicting_step() {}\n",
        "\n",
        "#[given(\"valid\")]\n",
        "fn valid_step() {}\n",
    );

    let result = index_rust_source(PathBuf::from("steps.rs"), source)
        .expect("source syntax should remain indexable");
    assert_eq!(result.step_definitions.len(), 1);

    match result.diagnostics.as_slice() {
        [RustStepIndexDiagnostic::MultipleStepAttributes { function }] => {
            assert_eq!(function, "conflicting_step");
        }
        other => panic!("unexpected diagnostics: {other:?}"),
    }
}
