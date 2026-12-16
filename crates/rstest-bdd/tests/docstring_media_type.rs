//! Both macro entry points deliver the same bytes for bare and annotated doc strings.

use std::cell::OnceCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then};

/// Preserve the reference body for every comparison in this scenario.
type Body = OnceCell<String>;

/// Give each generated scenario its own reference body.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn body() -> Body { Body::new() }

/// Capture the indentation and boundary newlines of a bare block.
#[given("the bare body")]
fn bare_body(body: &Body, docstring: String) {
    assert_eq!(docstring, "\n{\n  \"id\": 7\n}\n");
    assert!(body.set(docstring).is_ok());
}

/// Compare the bytes before any trimming or normalization.
#[then("the body is unchanged")]
fn compare_body(body: &Body, docstring: String) {
    assert_eq!(body.get(), Some(&docstring));
}

/// A token enclosed on the same line is literal content.
#[then("the inline content is literal")]
fn inline_content(docstring: String) {
    assert_eq!(docstring, "json");
}

/// Require the Background to have run before the scenario body.
#[scenario(path = "tests/features/docstring_media_type/body.feature")]
fn annotated_docstrings(body: Body) {
    assert!(body.get().is_some());
}

mod bulk {
    //! Repeat the assertions in the generated bulk scenario.

    use rstest_bdd_macros::scenarios;

    use super::{Body, body};

    scenarios!("tests/features/docstring_media_type", fixtures = [body: Body]);
}
