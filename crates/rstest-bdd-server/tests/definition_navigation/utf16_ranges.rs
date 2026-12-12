//! UTF-16 range assertions for definition navigation.
//!
//! The scenario builder and lookup helpers live in the parent test module.

use super::*;

#[test]
fn definition_range_uses_utf16_columns_for_non_bmp_steps() {
    let (_dir, rust_path, state) = DefinitionTestScenario::new()
        .with_feature(
            "test.feature",
            concat!(
                "Feature: test\n",
                "  Scenario: emoji\n",
                "    Given hello 😀 world\n",
            ),
        )
        .with_rust_steps(concat!(
            "use rstest_bdd_macros::given;\n",
            "\n",
            "#[given(\"hello 😀 world\")]\n",
            "fn hello() {}\n",
        ))
        .build();

    let locations =
        get_definition_locations(&state, &rust_path, 3, 0).expect("response should have locations");
    let loc = locations.first().expect("at least one location");
    assert_eq!(loc.range.start.line, 2, "step is on line 2 (0-indexed)");
    assert_eq!(
        loc.range.start.character, 4,
        "the step keyword starts at column 4"
    );
    assert_eq!(
        loc.range.end.character, 24,
        "the end column counts the emoji as two UTF-16 code units"
    );
}
