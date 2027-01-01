//! Loader coverage for closing fences followed on the same line by another
//! step or an attached table.
//!
//! The pinned parser accepts these shapes because `nl_eof()` consumes the
//! separating space; the loader must rewrite only the annotation bytes and
//! keep the following token and the parsed body.

use super::loader_fixture::LoaderFixture;

/// The loader accepts and rewrites a closing fence followed on the same line
/// by another step or an attached table, both accepted by the pinned parser.
#[test]
fn a_same_line_closer_before_a_following_step_or_table_is_rewritten() -> std::io::Result<()> {
    let fixture = LoaderFixture::new()?;
    for (name, source, after_fence) in [
        (
            "next-step.feature",
            super::super::support::CLOSER_BEFORE_NEXT_STEP_SOURCE,
            "\"\"\" And another step\n",
        ),
        (
            "table.feature",
            super::super::support::CLOSER_BEFORE_TABLE_SOURCE,
            "\"\"\" | a |\n",
        ),
    ] {
        let path = fixture.write(name, source)?;
        let (entry, calls) = crate::parsing::feature::count_parser_calls(|| {
            crate::parsing::feature::parse_and_load_feature(path.as_std_path())
                .expect("the parser-accepted closing shape must load")
        });
        assert_eq!(
            calls, 2,
            "an annotated feature parses, rewrites, and parses the rewritten form"
        );
        let without_annotation = source.replace("\"\"\"json", "\"\"\"");
        assert_eq!(
            entry.source(),
            without_annotation.as_str(),
            "only the annotation bytes are removed from the snapshot"
        );
        assert!(
            entry.source().contains(after_fence),
            "the bytes from the closing fence onward are preserved: {:?}",
            entry.source()
        );
        let body = entry
            .feature
            .scenarios
            .first()
            .and_then(|scenario| scenario.steps.first())
            .and_then(|step| step.docstring.as_deref());
        assert_eq!(
            body,
            Some("\nbody"),
            "the rewritten source parses to the dedented body"
        );
    }
    Ok(())
}
