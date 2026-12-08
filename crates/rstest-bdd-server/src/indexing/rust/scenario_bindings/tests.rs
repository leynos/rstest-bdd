//! Unit tests for Rust scenario-binding indexing.

use rstest::rstest;

use super::*;

#[rstest]
#[case("accounts", "outer::nested::accounts")]
#[case("crate::root", "root")]
#[case("self::accounts", "outer::nested::accounts")]
#[case("super::shared", "outer::shared")]
#[case("::external_steps::accounts", "external_steps::accounts")]
#[case("shared_steps::accounts", "shared_steps::accounts")]
#[case("rstest_bdd::global", "rstest_bdd::global")]
fn resolves_library_path_prefixes(#[case] source: &str, #[case] expected: &str) {
    let path = syn::parse_str(source).expect("library path");
    let module_path = [String::from("outer"), String::from("nested")];
    let module_paths = HashSet::from([vec![
        String::from("outer"),
        String::from("nested"),
        String::from("accounts"),
    ]]);

    assert_eq!(
        resolve_library_path(&path, &module_path, &module_paths),
        expected
    );
}

#[test]
fn indexes_scenario_and_scenarios_library_scopes() {
    let file = syn::parse_file(concat!(
        "#[scenario(path = \"tests/features/account.feature\", libraries = [common, accounts])]\n",
        "fn account() {}\n",
        "scenarios!(dir = \"tests/features/files\", libraries = [crate::filesystem]);\n",
    ))
    .expect("Rust source");

    let bindings = index_scenario_bindings(&file, Path::new("steps.rs")).bindings;

    assert_eq!(bindings.len(), 2);
    let account_binding = bindings.first().expect("account scenario binding");
    let filesystem_binding = bindings.get(1).expect("filesystem scenarios binding");
    assert_eq!(account_binding.libraries, ["common", "accounts"]);
    assert_eq!(filesystem_binding.libraries, ["filesystem"]);
    assert!(matches!(
        &account_binding.target,
        ScenarioBindingTarget::Feature(path)
            if path == &PathBuf::from("tests/features/account.feature")
    ));
    assert!(matches!(
        &filesystem_binding.target,
        ScenarioBindingTarget::Directory(path)
            if path == &PathBuf::from("tests/features/files")
    ));
}

#[test]
fn defaults_unscoped_scenarios_to_the_global_library() {
    let file =
        syn::parse_file("#[scenario(\"test.feature\")]\nfn test() {}\n").expect("Rust source");

    let bindings = index_scenario_bindings(&file, Path::new("steps.rs")).bindings;

    assert_eq!(
        bindings.first().expect("global scenario binding").libraries,
        ["rstest_bdd::global"]
    );
}

#[test]
fn resolves_library_paths_from_the_enclosing_module() {
    let file = syn::parse_file(concat!(
        "mod outer {\n",
        "  mod nested {\n",
        "    mod steps {}\n",
        "    #[scenario(path = \"test.feature\", libraries = [self::accounts, ",
        "super::shared, crate::root, rstest_bdd::global, steps::global])]\n",
        "    fn test() {}\n",
        "  }\n",
        "}\n",
    ))
    .expect("Rust source");

    let bindings = index_scenario_bindings(&file, Path::new("steps.rs")).bindings;

    assert_eq!(
        bindings.first().expect("nested scenario binding").libraries,
        [
            "outer::nested::accounts",
            "outer::shared",
            "root",
            "rstest_bdd::global",
            "outer::nested::steps::global",
        ]
    );
}

#[test]
fn preserves_external_library_paths_without_a_module_prefix() {
    let file = syn::parse_file(concat!(
        "mod outer {\n",
        "  mod nested {\n",
        "    #[scenario(path = \"test.feature\", libraries = [shared_steps::accounts])]\n",
        "    fn test() {}\n",
        "  }\n",
        "}\n",
    ))
    .expect("Rust source");

    let bindings = index_scenario_bindings(&file, Path::new("steps.rs")).bindings;

    assert_eq!(
        bindings
            .first()
            .expect("external scenario binding")
            .libraries,
        ["shared_steps::accounts"]
    );
}

#[test]
fn retains_source_path_in_ignored_binding_diagnostics() {
    let file = syn::parse_file("#[scenario(libraries = [accounts])]\nfn test() {}\n")
        .expect("Rust source");
    let index = index_scenario_bindings(&file, Path::new("src/scenarios.rs"));

    assert_eq!(index.bindings, []);
    assert_eq!(index.diagnostics.len(), 1);
    assert_eq!(
        index
            .diagnostics
            .first()
            .expect("binding diagnostic")
            .source_path,
        PathBuf::from("src/scenarios.rs")
    );
}

#[test]
fn classifies_ignored_binding_failures() {
    let missing_path = "libraries = [accounts]"
        .parse()
        .expect("valid binding tokens");
    let malformed_path = "path = 7".parse().expect("valid binding tokens");

    assert!(matches!(
        parse_binding_arguments(&missing_path, BindingKind::Feature),
        Err(BindingIndexFailure::MissingPath)
    ));
    assert!(matches!(
        parse_binding_arguments(&malformed_path, BindingKind::Feature),
        Err(BindingIndexFailure::Malformed)
    ));
}

#[test]
fn rejects_unknown_binding_arguments() {
    let tokens = r#"path = "test.feature", libraries = [accounts], vocab = "nonsense""#
        .parse()
        .expect("valid binding tokens");

    assert!(matches!(
        parse_binding_arguments(&tokens, BindingKind::Feature),
        Err(BindingIndexFailure::Malformed)
    ));
}

#[test]
fn rejects_repeated_path_binding_arguments() {
    let tokens = r#"path = "one.feature", path = "two.feature""#
        .parse()
        .expect("valid binding tokens");

    assert!(matches!(
        parse_binding_arguments(&tokens, BindingKind::Feature),
        Err(BindingIndexFailure::Malformed)
    ));
}

#[test]
fn rejects_repeated_libraries_binding_arguments() {
    let tokens = r#"path = "test.feature", libraries = [accounts], libraries = [filesystem]"#
        .parse()
        .expect("valid binding tokens");

    assert!(matches!(
        parse_binding_arguments(&tokens, BindingKind::Feature),
        Err(BindingIndexFailure::Malformed)
    ));
}

#[test]
fn duplicate_binding_arguments_produce_one_diagnostic_without_indexing() {
    for duplicate in [
        r#"path = "one.feature", path = "two.feature""#,
        r#"path = "test.feature", libraries = [accounts], libraries = [filesystem]"#,
    ] {
        let source = format!("#[scenario({duplicate})]\nfn test() {{}}\n");
        let file = syn::parse_file(&source).expect("Rust source");

        let index = index_scenario_bindings(&file, Path::new("steps.rs"));

        assert!(
            index.bindings.is_empty(),
            "duplicate arguments must not install a binding"
        );
        assert_eq!(
            index.diagnostics.len(),
            1,
            "duplicate arguments must yield exactly one diagnostic"
        );
        assert!(matches!(
            index
                .diagnostics
                .first()
                .map(super::diagnostics::ScenarioBindingIndexDiagnostic::failure_category,),
            Some("malformed-arguments")
        ));
    }
}

#[test]
fn indexes_a_callable_scenario_with_an_empty_attribute_list() {
    let file = syn::parse_file(concat!(
        "#[scenario(path = \"tests/features/account.feature\", attributes = [], ",
        "libraries = [common])]\n",
        "fn account() {}\n",
    ))
    .expect("Rust source");

    let index = index_scenario_bindings(&file, Path::new("steps.rs"));

    assert!(
        index.diagnostics.is_empty(),
        "the empty attribute list must not be malformed: {:?}",
        index
            .diagnostics
            .iter()
            .map(ScenarioBindingIndexDiagnostic::failure_category)
            .collect::<Vec<_>>()
    );
    let binding = index
        .bindings
        .first()
        .expect("the callable binding must be indexed");
    assert_eq!(
        binding.libraries,
        ["common"],
        "the explicit libraries scope must survive callable emission"
    );
    assert!(
        matches!(
            &binding.target,
            ScenarioBindingTarget::Feature(path)
                if path == &PathBuf::from("tests/features/account.feature")
        ),
        "the binding must still target the selected feature file"
    );
}

/// Whether each `attributes = ...` spelling is accepted for its binding kind.
///
/// `#[scenario]` accepts a policy path and the callable empty list but no
/// non-empty list; `scenarios!` generates tests, so it accepts only a path.
#[rstest]
#[case::feature_policy_path("path = \"test.feature\"", BindingKind::Feature, true)]
#[case::feature_empty_list("path = \"test.feature\", attributes = []", BindingKind::Feature, true)]
#[case::feature_rejects_nonempty_list(
    "path = \"test.feature\", attributes = [Policy]",
    BindingKind::Feature,
    false
)]
#[case::scenarios_rejects_empty_list(
    "dir = \"tests/features\", attributes = []",
    BindingKind::Directory,
    false
)]
#[case::scenarios_policy_path(
    "dir = \"tests/features\", attributes = rstest_bdd_harness::DefaultAttributePolicy",
    BindingKind::Directory,
    true
)]
fn attributes_spellings_are_accepted_only_for_their_binding_kind(
    #[case] arguments: &str,
    #[case] kind: BindingKind,
    #[case] should_succeed: bool,
) {
    let tokens = arguments.parse().expect("valid binding tokens");
    assert_eq!(
        parse_binding_arguments(&tokens, kind).is_ok(),
        should_succeed,
        "the {kind:?} binding must treat `attributes` this way: {arguments}"
    );
}
