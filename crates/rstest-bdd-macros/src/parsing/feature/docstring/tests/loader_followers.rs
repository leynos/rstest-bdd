//! Loader coverage for closing fences followed on the same line by another
//! step or an attached table.
//!
//! The pinned parser accepts these shapes because `nl_eof()` consumes the
//! separating space; the loader must parse once, keep the following token,
//! and lower the body from the original snapshot.

use super::loader_fixture::LoaderFixture;

/// An annotated DocString closed on the same line as another step.
const CLOSER_BEFORE_NEXT_STEP_SOURCE: &str = concat!(
    "Feature: f\n",
    "  Scenario: s\n",
    "    Given a step\n",
    "      \"\"\"json\n",
    "      body\"\"\" And another step\n",
);

/// An annotated DocString closed before an attached table on the closing line.
const CLOSER_BEFORE_TABLE_SOURCE: &str = concat!(
    "Feature: f\n",
    "  Scenario: s\n",
    "    Given a step\n",
    "      \"\"\"json\n",
    "      body\"\"\" | a |\n",
);

/// The loader accepts and lowers a closing fence followed on the same line
/// by another step or an attached table, both accepted by the pinned parser.
#[test]
fn a_same_line_closer_before_a_following_step_or_table_is_lowered() -> std::io::Result<()> {
    let fixture = LoaderFixture::new()?;
    for (name, source) in [
        ("next-step.feature", CLOSER_BEFORE_NEXT_STEP_SOURCE),
        ("table.feature", CLOSER_BEFORE_TABLE_SOURCE),
    ] {
        let path = fixture.write(name, source)?;
        let (entry, calls) = crate::parsing::feature::count_parser_calls(|| {
            crate::parsing::feature::parse_and_load_feature(path.as_std_path())
                .expect("the parser-accepted closing shape must load")
        });
        assert_eq!(
            calls, 1,
            "an annotated feature parses once and is lowered from the snapshot"
        );
        let Some(scenario) = entry.feature.scenarios.first() else {
            panic!("{name} must parse to a scenario");
        };
        let Some(step) = scenario.steps.first() else {
            panic!("{name} must parse to a step");
        };
        let lowered = entry
            .docstring_for(step)
            .expect("the annotated step carries lowered metadata");
        assert_eq!(
            lowered.content, "\nbody",
            "the lowered body is the dedented bare form"
        );
        assert_eq!(
            lowered.annotation.as_deref(),
            Some("json"),
            "the opener suffix is the opaque annotation"
        );
    }
    Ok(())
}
