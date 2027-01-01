//! Closing-fence and bounded-offset rules for the shared `DocString` locator.
//!
//! These cases cover Gherkin's comment handling for closing fences, delimiters
//! that appear inside body comments, and rejection of ranges whose bounds are
//! out of order, far past the source, or inside a multibyte character.

use rstest::rstest;
use rstest_bdd_patterns::docstring::find_doc_string;

use super::locate;

#[rstest]
#[case("\"\"\"")]
#[case("```")]
fn feature_source_accepts_closing_fence_with_trailing_comment(
    #[case] delimiter: &str,
) -> Result<(), String> {
    let source =
        format!("    When a step\n      {delimiter}json\n      body\n      {delimiter} # end\n");

    let doc = locate(&source)?;

    assert_eq!(
        doc.body_source(&source),
        Some("\n      body\n      "),
        "a closing fence followed by a comment must still close the body"
    );
    assert_eq!(
        source.get(doc.closing()),
        Some(delimiter),
        "the closing range must cover only the fence characters before the comment"
    );
    Ok(())
}

#[rstest]
#[case("\"\"\"")]
#[case("```")]
fn feature_source_ignores_delimiters_inside_body_comments(
    #[case] delimiter: &str,
) -> Result<(), String> {
    let source = format!(
        "    When a step\n      {delimiter}json\n      # {delimiter}\n      payload # {delimiter}\n      after\n      {delimiter}\n"
    );
    let expected =
        format!("\n      # {delimiter}\n      payload # {delimiter}\n      after\n      ");

    let doc = locate(&source)?;

    assert_eq!(
        doc.body_source(&source),
        Some(expected.as_str()),
        "a delimiter inside a `#` comment must not truncate the body"
    );
    let closing_start = source
        .rfind(delimiter)
        .ok_or_else(|| "the fixture must end with a closing fence".to_owned())?;
    assert_eq!(
        doc.closing().start,
        closing_start,
        "the closing fence must be the real fence after the comment lines"
    );
    Ok(())
}

#[test]
fn feature_source_locates_a_plain_body_control() -> Result<(), String> {
    let source = "    When a step\n      \"\"\"json\n      payload\n      \"\"\"\n";

    let doc = locate(source)?;

    assert_eq!(
        doc.body_source(source),
        Some("\n      payload\n      "),
        "a body without comment-like lines must keep its full range"
    );
    Ok(())
}

#[test]
fn feature_source_reports_none_for_out_of_range_or_non_boundary_offsets() -> Result<(), String> {
    let source = "      \"\"\"json\n      []\n      \"\"\"\n";

    assert_eq!(
        find_doc_string(source, 0..source.len() + 5),
        None,
        "a range past the end is rejected"
    );
    assert_eq!(
        find_doc_string(source, 0..1),
        None,
        "a range ending before the closing fence is rejected"
    );
    assert_eq!(
        find_doc_string(source, 8..source.len()),
        None,
        "a range starting inside the fence text is not a boundary"
    );

    let unicode = "    When a step\n      \"\"\"json\n      é\n      \"\"\"\n";
    let split = unicode
        .find('é')
        .ok_or_else(|| "the fixture must contain a multibyte character".to_owned())?
        + 1;
    assert!(
        !unicode.is_char_boundary(split),
        "the selected offset must split the multibyte character"
    );
    let fence_line = unicode
        .find("      \"\"\"")
        .ok_or_else(|| "the fixture must contain an opening fence line".to_owned())?;
    assert_eq!(
        find_doc_string(unicode, split..unicode.len()),
        None,
        "a range starting inside a multibyte character is rejected"
    );
    assert_eq!(
        find_doc_string(unicode, fence_line..split),
        None,
        "a range ending inside a multibyte character is rejected"
    );
    assert!(
        find_doc_string(unicode, fence_line..unicode.len()).is_some(),
        "the nearby valid-boundary control must still locate the fence"
    );
    Ok(())
}
