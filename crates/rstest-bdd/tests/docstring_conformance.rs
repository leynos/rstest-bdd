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
use rstest_bdd::{DocString, DocStringRef};
use rstest_bdd_macros::{given, scenario};

/// Captured attributed `DocString`: body and annotation.
type Captured = (String, Option<String>);

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> RefCell<Vec<Captured>> { RefCell::default() }

fn record(document: &DocString, journal: &RefCell<Vec<Captured>>) {
    journal.borrow_mut().push((
        document.content().to_owned(),
        document.media_type().map(str::to_owned),
    ));
}

#[given("the conformance background docstring is recorded")]
fn record_background(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

#[given("the conformance outline docstring is recorded")]
fn record_outline(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

fn decode_json(document: DocStringRef<'_>) -> Result<serde_json::Value, String> {
    serde_json::from_str(document.content()).map_err(|error| error.to_string())
}

#[given("the conformance decoding step records its payload")]
fn record_decoded(
    #[docstring(with = decode_json)] payload: serde_json::Value,
    journal: &RefCell<Vec<Captured>>,
) {
    journal
        .borrow_mut()
        .push((payload.to_string(), Some("decoded".to_owned())));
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

fn owned(content: &str, annotation: &str) -> Captured {
    (content.to_owned(), Some(annotation.to_owned()))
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
    let [background, outline] = received.as_slice() else {
        panic!("expected the feature background plus the outline step: {received:?}");
    };
    assert_eq!(
        *background,
        owned("\nbackground-body\n", "text/x-background"),
        "the feature background keeps its annotation"
    );
    assert_eq!(
        *outline,
        owned(&format!("\nbody:{value}\n"), fmt),
        "the outline annotation and body must come from the selected row"
    );
}

#[scenario(
    path = "tests/features/docstring_conformance.feature",
    name = "Outline annotation-only placeholder"
)]
fn outline_annotation_only_placeholder(journal: RefCell<Vec<Captured>>, fmt: &'static str) {
    let received = captured(&journal);
    let [background, outline] = received.as_slice() else {
        panic!("expected the background plus the outline step: {received:?}");
    };
    assert_eq!(
        *background,
        owned("\nbackground-body\n", "text/x-background"),
        "the feature background runs before the outline step",
    );
    assert_eq!(
        *outline,
        owned("\nplain body\n", fmt),
        "an annotation-only placeholder must expand per row",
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
    let [background, outline] = received.as_slice() else {
        panic!("expected the background plus the outline step: {received:?}");
    };
    assert_eq!(
        *background,
        owned("\nbackground-body\n", "text/x-background"),
        "the feature background runs before the outline step",
    );
    assert_eq!(
        *outline,
        owned("\nbody:<second>\n", "fmt-<second>"),
        "a substituted value that spells another placeholder is not rescanned: first={first:?} second={second:?}",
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
        owned("\nbackground-body\n", "text/x-background"),
        "the feature background runs before the scenario steps",
    );
    assert_eq!(
        *literal,
        owned(
            "\n<message><item>literal</item></message>\n",
            "application/json"
        ),
        "undeclared angle-bracket text stays literal in the body",
    );
    assert_eq!(
        *decoded,
        ("{\"id\":1}".to_owned(), Some("decoded".to_owned())),
        "the decoder receives the annotated JSON payload",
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
            owned("\nbackground-body\n", "text/x-background"),
            owned("\nrule-background-body\n", "text/x-rule-background"),
            owned("\nrule-scenario-body\n", "text/x-rule-scenario"),
        ],
        "feature background, Rule background, then the scenario step keep their own annotations",
    );
}

mod scenarios_macro_set {
    //! `scenarios!` entry-point conformance for attributed `DocString`s.

    use std::cell::RefCell;

    use rstest::fixture;
    use rstest_bdd::DocString;
    use rstest_bdd_macros::{given, scenarios, then};

    use super::{Captured, record};

    #[rstest_bdd_test_macros::allow_fixture_expansion_lints]
    #[fixture]
    fn journal() -> RefCell<Vec<Captured>> { RefCell::default() }

    #[given("the scenarios-macro background docstring is recorded")]
    fn record_set_background(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
        record(&document, journal);
    }

    #[given("the scenarios-macro outline docstring is recorded")]
    fn record_set_outline(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
        record(&document, journal);
    }

    #[then("the scenarios-macro docstring carries annotation \"{annotation}\" and body \"{body}\"")]
    fn assert_scenarios_macro_records(
        journal: &RefCell<Vec<Captured>>,
        annotation: String,
        body: String,
    ) {
        let recorded = journal.borrow();
        let [background, outline] = recorded.as_slice() else {
            panic!("expected the set background plus the outline step: {recorded:?}");
        };
        assert_eq!(
            *background,
            (
                "\nset-background\n".to_owned(),
                Some("text/x-set-background".to_owned())
            ),
            "each generated scenarios! case must record its background first",
        );
        assert_eq!(
            *outline,
            (format!("\n{body}\n"), Some(annotation.clone())),
            "the outline record must match the selected row's annotation and body",
        );
    }

    scenarios!(
        "tests/features/docstring_conformance_set",
        tags = "@conformance",
        fixtures = [journal: RefCell<Vec<Captured>>]
    );
}

mod async_step {
    //! Async attributed binding on the macro execution path: async steps receive
    //! attributed `DocString`s and decode synchronously.

    use std::cell::RefCell;

    use rstest::fixture;
    use rstest_bdd::{
        DocString,
        DocStringRef,
        StepContext,
        StepKeyword,
        runner::{ScenarioPlanBuilder, ScenarioScope, StepInvocation, run_scenario_async},
    };
    use rstest_bdd_macros::{given, scenario, then};

    use super::journal;

    #[rstest_bdd_test_macros::allow_fixture_expansion_lints]
    #[fixture]
    fn async_journal() -> RefCell<Vec<(String, Option<String>)>> { RefCell::default() }

    fn decode_async(document: DocStringRef<'_>) -> Result<String, String> {
        let media_type = document
            .media_type()
            .ok_or_else(|| "the async decoder requires an annotation".to_owned())?;
        Ok(format!("{media_type}|{}", document.content().trim()))
    }

    #[given("the conformance async decode step records its payload")]
    async fn record_async(
        #[docstring(with = decode_async)] value: String,
        async_journal: &RefCell<Vec<(String, Option<String>)>>,
    ) {
        tokio::task::yield_now().await;
        async_journal.borrow_mut().push((value, None));
    }

    #[then("the conformance async record equals \"{body}\" with annotation \"{annotation}\"")]
    fn assert_async(
        async_journal: &RefCell<Vec<(String, Option<String>)>>,
        body: String,
        annotation: String,
    ) {
        let received = async_journal.borrow().clone();
        assert_eq!(
            received,
            vec![(format!("{annotation}|{body}"), None)],
            "the async step must observe the decoded attributed docstring",
        );
    }

    #[scenario(
        path = "tests/features/docstring_conformance.feature",
        name = "Async step receives attributed docstring"
    )]
    #[tokio::test(flavor = "current_thread")]
    async fn async_attributed_docstring(
        journal: RefCell<Vec<(String, Option<String>)>>,
        async_journal: RefCell<Vec<(String, Option<String>)>>,
    ) {
        let received = async_journal.into_inner();
        assert_eq!(
            received,
            vec![("text/plain|async-body".to_owned(), None)],
            "the async scenario must decode before the body runs",
        );
        let background = journal.into_inner();
        assert_eq!(
            background,
            vec![(
                "\nbackground-body\n".to_owned(),
                Some("text/x-background".to_owned())
            )],
            "the feature background must record its attributed docstring",
        );
    }

    #[given("a direct async attributed docstring step")]
    fn direct_async_step(#[docstring] document: DocString) {
        assert_eq!(
            document.content(),
            "async direct",
            "the async runner must preserve the direct-plan body"
        );
        assert_eq!(
            document.media_type(),
            Some("text/plain"),
            "the async runner must preserve the direct-plan annotation"
        );
    }

    #[test]
    fn direct_async_plan_delivers_attributed_docstring() {
        let step = StepInvocation::new(
            StepKeyword::Given,
            "a direct async attributed docstring step",
        )
        .with_attributed_docstring(DocString::new("async direct").with_media_type("text/plain"));
        let plan = ScenarioPlanBuilder::new("Direct async docstring", "spec/direct.feature")
            .step(step)
            .build();
        let mut ctx = StepContext::default();
        let scope = ScenarioScope::new(&mut ctx).with_skip_policy(true);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a current-thread runtime must be constructible");
        let outcome = runtime.block_on(run_scenario_async(&plan, scope));
        assert!(
            outcome.is_passed(),
            "the direct async plan must deliver the DocString: {:?}",
            outcome.failure().map(ToString::to_string)
        );
    }
}
