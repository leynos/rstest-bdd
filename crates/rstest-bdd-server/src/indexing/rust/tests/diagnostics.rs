//! Invalid step-attribute diagnostic tests.

use rstest::rstest;

use super::*;

#[rstest]
#[case(
    concat!(
        "use rstest_bdd_macros::given;\n",
        "\n",
        "#[given(123)]\n",
        "fn invalid_args() {}\n",
        "\n",
        "#[given(\"valid\")]\n",
        "fn valid_step() {}\n",
    ),
    "invalid_args"
)]
#[case(
    concat!(
        "use rstest_bdd_macros::given;\n",
        "\n",
        "#[given(foo = 42)]\n",
        "fn invalid_named_args() {}\n",
        "\n",
        "#[given(\"valid\")]\n",
        "fn valid_step() {}\n",
    ),
    "invalid_named_args"
)]
fn reports_invalid_step_attribute_arguments_without_discarding_valid_steps(
    #[case] source: &'static str,
    #[case] expected_function: &'static str,
) {
    let result = index_rust_source(PathBuf::from("steps.rs"), source)
        .expect("source syntax should remain indexable");

    let indexed_names: Vec<_> = result
        .index
        .step_definitions
        .iter()
        .map(|step| step.function.name.as_str())
        .collect();
    assert_eq!(indexed_names, ["valid_step"]);

    match result.diagnostics.as_slice() {
        [
            RustStepIndexDiagnostic::InvalidStepAttributeArguments {
                function,
                attribute,
                message,
            },
        ] => {
            assert_eq!(function, expected_function);
            assert_eq!(*attribute, "given");
            assert!(
                !message.trim().is_empty(),
                "expected an explanatory error message"
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }
}
