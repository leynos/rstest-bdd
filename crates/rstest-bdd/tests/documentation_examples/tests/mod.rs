//! Unit tests for the tested-living-documentation extractor.
//!
//! The synthetic cases pin the invariants (unmarked fence error, marker/fence
//! adjacency, duplicate and empty identifiers, unterminated fences). The two
//! integration-ish tests run against the real enforced documents, so a
//! malformed marker in `docs/users-guide.md` fails here with a named line.

use eyre::Result;
use rstest::rstest;

use super::{
    DocumentPath,
    EnforcedRegion,
    ExampleId,
    ScanRegion,
    ScanState,
    SectionHeading,
    documented_example,
    extract_marker_id,
    find_region_bounds,
    load_documented_examples,
    parse_fenced_example,
    scan_region,
};

/// The guide's data-table and docstring examples, compiled where the compiler
/// checks them.
mod guide_data_tables;
/// The guide's prelude examples, kept where the compiler checks them.
mod prelude_examples;

fn lines(text: &str) -> Vec<&str> { text.lines().collect() }

#[test]
fn region_runs_from_heading_to_next_same_or_higher_level() {
    let text = lines(concat!(
        "## Top\n\n### Feature file rebuild invalidation\n\nsome text\n\n```rust\nx\n```\n\n### ",
        "Next\n\ntext\n",
    ));
    let (start, end) =
        find_region_bounds(&text, SectionHeading("Feature file rebuild invalidation"))
            .expect("the section must exist");
    assert_eq!(start, 2);
    // The region ends at the next same-or-higher-level heading (exclusive).
    assert_eq!(end, 10);
    assert_eq!(
        text.get(end..).map(|rest| rest.join("\n")),
        Some("### Next\n\ntext".to_owned())
    );
}

#[test]
fn missing_section_is_an_error() {
    let text = lines("## Top\n");
    assert!(find_region_bounds(&text, SectionHeading("No such section")).is_err());
}

#[test]
fn shorter_fence_inside_a_block_does_not_close_it() {
    // A four-backtick block may contain three-backtick lines. Only a fence of
    // at least the opening length closes it, so a heading after the block is
    // still found.
    let text = lines("### Region\n\n````text\n```\nstill fenced\n````\n\n### Next\n");
    let (_, end) =
        find_region_bounds(&text, SectionHeading("Region")).expect("the section must exist");
    assert_eq!(
        end, 7,
        "the region must end at the real heading after the four-backtick block"
    );
}

#[test]
fn hash_lines_inside_a_fence_do_not_end_the_region() {
    // Rustdoc-style hidden lines and `#[derive(...)]` attributes start with `#`
    // at column zero. They are code, not headings, so they must not end the
    // region and truncate the example the region enforces.
    let text = lines(concat!(
        "### Region\n\n```rust\n# use foo::Bar;\n#[derive(Debug)]\nstruct S;\n```\n\n",
        "### Next\n",
    ));
    let (_, end) =
        find_region_bounds(&text, SectionHeading("Region")).expect("the section must exist");
    assert_eq!(
        end, 8,
        "the region must run past the fenced `#` lines to the next real heading"
    );
}

#[test]
fn marker_is_parsed() {
    assert_eq!(
        extract_marker_id("<!-- tested-example: scenarios-build-script -->"),
        Some(ExampleId("scenarios-build-script".to_owned()))
    );
    assert_eq!(extract_marker_id("not a marker"), None);
    assert_eq!(extract_marker_id("<!-- tested-example: -->"), None);
}

#[test]
fn unmarked_fence_in_region_is_a_hard_error() {
    let text = lines("### Region\n\n```rust\nlet x = 1;\n```\n");
    let region = ScanRegion {
        lines: &text,
        start: 0,
        end: text.len(),
        document: DocumentPath("docs.md"),
    };
    let err = scan_region(&region, &mut ScanState::default());
    assert!(err.is_err());
    let message = format!("{err:?}");
    assert!(message.contains("unmarked fenced block"), "{message}");
}

#[test]
fn marked_fence_extracts_example() {
    let text =
        lines("### Region\n\n<!-- tested-example: sample -->\n\n```rust\nfn main() {}\n```\n");
    let region = ScanRegion {
        lines: &text,
        start: 0,
        end: text.len(),
        document: DocumentPath("docs.md"),
    };
    let mut state = ScanState::default();
    scan_region(&region, &mut state).expect("the marked fence must extract");
    assert_eq!(state.collected.len(), 1);
    let sample = state.collected.first().expect("one example was collected");
    assert_eq!(sample.id.as_str(), "sample");
    assert_eq!(sample.language.as_str(), "rust");
    assert_eq!(sample.body, "fn main() {}\n");
}

#[test]
fn marker_without_fence_is_rejected() {
    let text = lines("### Region\n\n<!-- tested-example: sample -->\n\nno fence follows\n");
    let region = ScanRegion {
        lines: &text,
        start: 0,
        end: text.len(),
        document: DocumentPath("docs.md"),
    };
    let error = scan_region(&region, &mut ScanState::default())
        .expect_err("a marker without a fenced example must fail the scan");
    assert!(format!("{error:?}").contains("is not followed by a fenced block"));
}

#[test]
fn duplicate_ids_across_scans_are_errors() {
    let first = lines("### Region\n\n<!-- tested-example: dup -->\n```rust\na\n```\n");
    let second = lines("### Region\n\n<!-- tested-example: dup -->\n```rust\nb\n```\n");
    let first_region = ScanRegion {
        lines: &first,
        start: 0,
        end: first.len(),
        document: DocumentPath("first.md"),
    };
    let second_region = ScanRegion {
        lines: &second,
        start: 0,
        end: second.len(),
        document: DocumentPath("second.md"),
    };
    let mut state = ScanState::default();
    scan_region(&first_region, &mut state).expect("the first identifier is unique");
    let err = scan_region(&second_region, &mut state);
    assert!(err.is_err());
    assert!(format!("{err:?}").contains("duplicate tested-example identifier `dup`"));
}

#[test]
fn empty_id_is_an_error() {
    let text = lines("### Region\n\n<!-- tested-example:  -->\n```rust\na\n```\n");
    let region = ScanRegion {
        lines: &text,
        start: 0,
        end: text.len(),
        document: DocumentPath("docs.md"),
    };
    let err = scan_region(&region, &mut ScanState::default());
    assert!(err.is_err());
}

#[test]
fn fence_without_language_is_an_error() {
    let text = lines("```\na\n```");
    let err = parse_fenced_example(&text, 0, text.len(), ExampleId("no-lang".to_owned()));
    assert!(err.is_err());
}

#[test]
fn unterminated_fence_is_an_error() {
    let text = lines("```rust\na\n");
    let err = parse_fenced_example(&text, 0, text.len(), ExampleId("broken".to_owned()));
    assert!(err.is_err());
}

#[rstest]
#[case::mismatched_delimiter("```rust\na\n~~~\n", "mismatched")]
#[case::shorter_closing_fence("````rust\na\n```\n", "short")]
#[case::closing_fence_with_info_string("```rust\na\n```rust\n", "info-string")]
fn incompatible_closing_fence_is_unterminated(#[case] source: &str, #[case] id: &str) {
    let text = lines(source);
    let result = parse_fenced_example(&text, 0, text.len(), ExampleId(id.to_owned()));
    let error = result
        .err()
        .expect("incompatible closing fences must be unterminated");
    assert!(format!("{error:?}").contains("unterminated"));
}

#[test]
fn indented_fence_is_not_recognized() {
    let text = lines("    ```rust\na\n```\n");
    let error = parse_fenced_example(&text, 0, text.len(), ExampleId("indented".to_owned()))
        .err()
        .expect("Markdown fences may have at most three leading spaces");
    assert!(format!("{error:?}").contains("fence line is invalid"));
}

#[test]
fn fence_cannot_close_outside_its_region() {
    let text = lines("### Region\n<!-- tested-example: bounded -->\n```rust\na\n```\n");
    let region = ScanRegion {
        lines: &text,
        start: 0,
        // The closing fence is deliberately beyond the region boundary.
        end: 4,
        document: DocumentPath("docs.md"),
    };
    let error = scan_region(&region, &mut ScanState::default())
        .expect_err("a fence must not consume the next enforced region");
    assert!(format!("{error:?}").contains("unterminated"));
}

#[test]
fn users_guide_enforced_region_is_coherent() -> Result<()> {
    // Integration guard: the enforced-regions list must match the guide's
    // actual section, and the recipe marker must be loadable with the exact
    // directory line. Cargo re-runs a build script whose `rerun-if-changed`
    // path does not exist on every invocation (treating it as perpetually
    // dirty), so a corruption to a *missing* path would still pass the
    // behavioural test — this exact-line pin is what catches drift with
    // certainty. A corruption to a wrong *existing* path fails the
    // behavioural run outright.
    let examples = load_documented_examples()?;
    let recipe = documented_example("scenarios-build-script")?;
    assert!(
        examples
            .iter()
            .any(|example| example.id.as_str() == "scenarios-build-script")
    );
    assert_eq!(recipe.language.as_str(), "rust");
    assert!(
        recipe
            .body
            .contains("cargo::rerun-if-changed=tests/features"),
        "the recipe must watch the fixture's bound directory:\n{}",
        recipe.body
    );
    Ok(())
}

#[test]
fn enforced_regions_list_is_what_we_think() {
    let regions: Vec<(&str, &str)> = super::enforced_regions()
        .into_iter()
        .map(|EnforcedRegion { document, section }| (document.as_str(), section.as_str()))
        .collect();
    assert_eq!(
        regions,
        vec![
            ("docs/users-guide.md", "Feature file rebuild invalidation"),
            ("docs/users-guide.md", "Importing `rstest-bdd`"),
            ("docs/users-guide.md", "Doc strings"),
            ("docs/users-guide.md", "Debugging data table errors"),
        ]
    );
}

/// The guide's two prelude examples are exactly the text this test compiles.
///
/// Marking a fence inside an enforced region makes the harness require a
/// marker, not a compiler: only an example a test consumes is really tested.
/// The two bodies therefore live once in `prelude_examples/`, where the
/// compiler resolves them, and this test pins the guide's text to that copy. If
/// either side moves alone — a renamed item, a reflowed import, a deleted
/// line — the two disagree and this fails.
#[test]
fn prelude_examples_are_compiled_as_written() -> Result<()> {
    let examples = [
        (
            "prelude-glob-import",
            include_str!("prelude_examples/glob.rs"),
        ),
        (
            "prelude-spelled-import",
            include_str!("prelude_examples/spelled.rs"),
        ),
    ];
    for (id, compiled) in examples {
        assert_eq!(
            example_text(compiled),
            documented_example(id)?.body.trim_end(),
            "the guide's `{id}` example must be the import the test suite compiles",
        );
    }
    Ok(())
}

/// The import one compiled example carries, without the docs and lint
/// allowance an import-only module needs.
fn example_text(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            !(trimmed.starts_with("//!") || trimmed.starts_with("#!["))
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}
