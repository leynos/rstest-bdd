//! Cross-surface conformance for attributed `DocString`s.
//!
//! Exercises `#[scenario]` and `scenarios!` over source-backed features with
//! both fence kinds, feature and Rule backgrounds, multiple `Examples` blocks,
//! annotation-only outline placeholders, literal angle-bracket text, and
//! single-pass substitution. The decoder-isolation and async cases live in
//! the sibling `docstring_attributed` suite and the direct-plan tests.
//!
//! The `scenarios!` module asserts through its own steps: each generated test
//! creates fresh fixtures, so a per-case assertion must run as a step.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd::{DocString, DocStringRef, runner::SourceLocation};
use rstest_bdd_macros::{given, scenario};

/// Path of the `#[scenario]` conformance feature, as the macro records it.
const FEATURE_PATH: &str = "tests/features/docstring_conformance.feature";

/// Path of the `scenarios!` conformance feature, as the macro records it.
const SET_FEATURE_PATH: &str = "tests/features/docstring_conformance_set/outline.feature";

/// Opening-fence source identity recorded beside a DocString.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    path: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
}

impl Source {
    /// Capture a docstring's source location, or an absent one.
    fn of(location: Option<&SourceLocation>) -> Self {
        let Some(location) = location else {
            return Self {
                path: None,
                line: None,
                column: None,
            };
        };
        Self {
            path: Some(location.path().to_owned()),
            line: Some(location.line()),
            column: location.column(),
        }
    }
}

/// Captured attributed `DocString`: body, annotation and opening-fence source.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Captured {
    content: String,
    annotation: Option<String>,
    source: Source,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> RefCell<Vec<Captured>> { RefCell::default() }

fn record(document: &DocString, journal: &RefCell<Vec<Captured>>) {
    journal.borrow_mut().push(Captured {
        content: document.content().to_owned(),
        annotation: document.media_type().map(str::to_owned),
        source: Source::of(document.source()),
    });
}

#[given("the conformance background docstring is recorded")]
fn record_background(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

#[given("the conformance outline docstring is recorded")]
fn record_outline(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

/// Decoded payload carrying the view's opening-fence source.
struct DecodedPayload {
    value: serde_json::Value,
    source: Source,
}

fn decode_json(document: DocStringRef<'_>) -> Result<DecodedPayload, String> {
    let value = serde_json::from_str(document.content()).map_err(|error| error.to_string())?;
    Ok(DecodedPayload {
        value,
        source: Source::of(document.source()),
    })
}

#[given("the conformance decoding step records its payload")]
fn record_decoded(
    #[docstring(with = decode_json)] payload: DecodedPayload,
    journal: &RefCell<Vec<Captured>>,
) {
    journal.borrow_mut().push(Captured {
        content: payload.value.to_string(),
        annotation: Some("decoded".to_owned()),
        source: payload.source,
    });
}

fn forbidden_decode(document: DocStringRef<'_>) -> Result<String, String> {
    Err(format!("the bypassed step decoded: {}", document.content()))
}

#[given("the conformance counted decode step is run")]
fn forbidden_decode_step(#[docstring(with = forbidden_decode)] value: String) {
    panic!("a bypassed step body must not run: {value}");
}

#[given("the conformance bypass step asks to skip")]
fn bypass_skip() {
    rstest_bdd::skip!("the conformance suite asked for a skip");
}

#[given("the conformance rule background docstring is recorded")]
fn record_rule_background(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

#[given("the conformance rule step records its docstring")]
fn record_rule_step(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

fn captured(journal: &RefCell<Vec<Captured>>) -> Vec<Captured> { journal.borrow().clone() }

fn owned(content: &str, annotation: &str, line: u32, column: u32) -> Captured {
    Captured {
        content: content.to_owned(),
        annotation: Some(annotation.to_owned()),
        source: Source {
            path: Some(FEATURE_PATH.to_owned()),
            line: Some(line),
            column: Some(column),
        },
    }
}

fn set_owned(content: &str, annotation: &str, line: u32, column: u32) -> Captured {
    let mut captured = owned(content, annotation, line, column);
    captured.source.path = Some(SET_FEATURE_PATH.to_owned());
    captured
}

/// Assert the feature background ran and return the outline step's capture.
fn background_and_outline(received: &[Captured]) -> &Captured {
    let [background, outline] = received else {
        panic!("expected the feature background plus the outline step: {received:?}");
    };
    assert_eq!(
        *background,
        owned("\nbackground-body\n", "text/x-background", 5, 7),
        "the feature background keeps its annotation and opening-fence source",
    );
    outline
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Outline varies content and annotation"
)]
fn outline_varies_content_and_annotation(
    journal: RefCell<Vec<Captured>>,
    fmt: &'static str,
    value: &'static str,
) {
    let received = captured(&journal);
    let outline = background_and_outline(&received);
    assert_eq!(
        *outline,
        owned(&format!("\nbody:{value}\n"), fmt, 12, 7),
        "the outline annotation and body must come from the selected row and keep the template's opening-fence source"
    );
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Outline annotation-only placeholder"
)]
fn outline_annotation_only_placeholder(journal: RefCell<Vec<Captured>>, fmt: &'static str) {
    let received = captured(&journal);
    let outline = background_and_outline(&received);
    assert_eq!(
        *outline,
        owned("\nplain body\n", fmt, 29, 7),
        "an annotation-only placeholder must expand per row and keep the template's source",
    );
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Outline substituted values are never rescanned"
)]
fn outline_values_never_rescanned(
    journal: RefCell<Vec<Captured>>,
    first: &'static str,
    second: &'static str,
) {
    let received = captured(&journal);
    let outline = background_and_outline(&received);
    assert_eq!(
        *outline,
        owned("\nbody:<second>\n", "fmt-<second>", 41, 7),
        "a substituted value that spells another placeholder is not rescanned and keeps the template's source: first={first:?} second={second:?}",
    );
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Literal angle brackets and single-pass values stay verbatim"
)]
fn literal_angle_brackets_survive(journal: RefCell<Vec<Captured>>) {
    let received = captured(&journal);
    let [background, literal, decoded] = received.as_slice() else {
        panic!("expected the background and two steps: {received:?}");
    };
    assert_eq!(
        *background,
        owned("\nbackground-body\n", "text/x-background", 5, 7),
        "the feature background runs before the scenario steps",
    );
    assert_eq!(
        *literal,
        owned(
            "\n<message><item>literal</item></message>\n",
            "application/json",
            52,
            7
        ),
        "undeclared angle-bracket text stays literal in the body",
    );
    assert_eq!(
        *decoded,
        Captured {
            content: "{\"id\":1}".to_owned(),
            annotation: Some("decoded".to_owned()),
            source: Source {
                path: Some(FEATURE_PATH.to_owned()),
                line: Some(56),
                column: Some(7),
            },
        },
        "the decoder receives the annotated JSON payload with its opening-fence source",
    );
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Bypassed step never decodes"
)]
fn bypassed_scenario(journal: RefCell<Vec<Captured>>) {
    let received = captured(&journal);
    assert_eq!(
        received.len(),
        1,
        "only the background should have run before the skip: {received:?}"
    );
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Rule background and scenario docstring"
)]
fn rule_background_and_scenario_docstring(journal: RefCell<Vec<Captured>>) {
    let received = captured(&journal);
    assert_eq!(
        received,
        vec![
            owned("\nbackground-body\n", "text/x-background", 5, 7),
            owned("\nrule-background-body\n", "text/x-rule-background", 80, 9),
            owned("\nrule-scenario-body\n", "text/x-rule-scenario", 86, 9),
        ],
        "feature background, Rule background, then the scenario step keep their own annotations and sources",
    );
}

#[path = "docstring_conformance/scenarios_macro_set.rs"]
mod scenarios_macro_set;

#[path = "docstring_conformance/async_step.rs"]
mod async_step;
