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

use super::{Captured, journal, owned};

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
    journal: RefCell<Vec<Captured>>,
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
        vec![owned("\nbackground-body\n", "text/x-background", 5, 7)],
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
