//! Property tests for the shared Gherkin `DocString` source locator.
//!
//! Moved out of the parent test file so both stay inside the repository's
//! 400-line budget. The properties assert that every range the locator reports
//! lies inside the bounded range, keeps the fences exact, and reports only
//! trimmed non-empty annotations.

use proptest::prelude::*;
use rstest_bdd_patterns::docstring::find_doc_string;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn feature_source_ranges_stay_inside_the_bounded_range(
        prefix in "[a-zA-Z0-9 é日]{0,12}",
        indent in " {0,6}",
        delimiter in prop_oneof![Just("\"\"\""), Just("```")],
        annotation in prop_oneof![Just(String::new()), "[a-z/; ]{0,16}"],
        body in "[a-zA-Z0-9 {},\\n]{0,24}",
        newline in prop_oneof![Just("\n"), Just("\r\n")],
        suffix in "[a-zA-Z ]{0,20}",
    ) {
        let source = format!(
            "{prefix}{newline}    When a step{newline}{indent}{delimiter}{annotation}{newline}{indent}{body}{newline}{indent}{delimiter}{newline}{suffix}"
        );
        let range_start =
            prefix.len() + newline.len() + "    When a step".len() + newline.len();
        let range = range_start..source.len();
        let Some(doc) = find_doc_string(&source, range.clone()) else {
            // An annotation or body line containing the fence text is not a valid opener.
            prop_assert!(
                annotation.contains(delimiter) || body.contains(delimiter),
                "only fence-like content may make the fixture unlocatable: {source:?}"
            );
            return Ok(());
        };
        let opening = doc.opening();
        let body_range = doc.body();
        let closing = doc.closing();
        let complete = doc.complete();
        prop_assert!(range.start <= opening.start && opening.end <= body_range.start);
        prop_assert!(body_range.end <= closing.start && closing.end <= range.end);
        prop_assert_eq!(complete.start, opening.start - indent.len());
        prop_assert_eq!(complete.end, closing.end);
        prop_assert_eq!(source.get(opening.clone()), Some(delimiter));
        prop_assert_eq!(source.get(closing.clone()), Some(delimiter));
        prop_assert!(
            doc.annotation().is_none_or(|value| !value.is_empty() && value == value.trim()),
            "reported annotations are trimmed and non-empty"
        );
    }
}
