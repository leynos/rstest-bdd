//! Behavioural tests for attributed `DocString`s and caller-provided decoding.
//!
//! Covers the owned `#[docstring] document: DocString` binding through a
//! source-backed scenario, the `#[docstring(with = decode)]` binding with a
//! Serde JSON consumer and a non-Serde consumer, and the failure and bypass
//! contracts through directly constructed plans.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd::{
    DocString,
    DocStringRef,
    StepContext,
    StepError,
    StepKeyword,
    runner::{
        FailureKind,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        SourceLocation,
        StepInvocation,
        run_scenario,
    },
};
use rstest_bdd_macros::{given, scenario, then};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Captured {
    content: String,
    media_type: Option<String>,
    line: Option<u32>,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn captured() -> RefCell<Vec<Captured>> { RefCell::default() }

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn decoded_id() -> RefCell<Option<u64>> { RefCell::default() }

fn record(document: &DocString, store: &RefCell<Vec<Captured>>) {
    store.borrow_mut().push(Captured {
        content: document.content().to_owned(),
        media_type: document.media_type().map(str::to_owned),
        line: document.source().map(SourceLocation::line),
    });
}

#[given("the owned docstring is captured with the json fence")]
fn capture_json(#[docstring] document: DocString, captured: &RefCell<Vec<Captured>>) {
    record(&document, captured);
}

#[given("the owned docstring is captured with the backtick fence")]
fn capture_backtick(#[docstring] document: DocString, captured: &RefCell<Vec<Captured>>) {
    record(&document, captured);
}

#[given("the owned docstring is captured with an unrecognized annotation")]
fn capture_custom(#[docstring] document: DocString, captured: &RefCell<Vec<Captured>>) {
    record(&document, captured);
}

#[then("the captured docstrings carry their content, annotations, and locations")]
fn assert_captured(captured: &RefCell<Vec<Captured>>) {
    let received = captured.borrow();
    let [json, backtick, custom] = received.as_slice() else {
        panic!("every capture step must record one attributed docstring: {received:?}");
    };
    assert_eq!(
        json.content, "\n{\"id\": 7}\n",
        "the json body must keep its boundary newlines"
    );
    assert_eq!(
        json.media_type.as_deref(),
        Some("application/json"),
        "the json annotation must be preserved verbatim"
    );
    assert_eq!(
        backtick.media_type.as_deref(),
        Some("text/plain"),
        "the backtick annotation must be preserved verbatim"
    );
    assert_eq!(backtick.content, "\nhello\n", "the backtick body");
    assert_eq!(
        custom.media_type.as_deref(),
        Some("x-custom/thing; version=2"),
        "an unrecognized annotation is opaque metadata, not an error"
    );
    assert_eq!(custom.content, "\nbody\n", "the custom-annotated body");
    assert_eq!(
        json.line,
        Some(4),
        "the json document must report its opening-fence line"
    );
    assert_eq!(
        backtick.line,
        Some(8),
        "the backtick document must report its opening-fence line"
    );
    assert_eq!(
        custom.line,
        Some(12),
        "the custom-annotated document must report its opening-fence line"
    );
}

fn decode_json(document: DocStringRef<'_>) -> Result<serde_json::Value, String> {
    match document.media_type() {
        Some("json" | "application/json") => {
            serde_json::from_str(document.content()).map_err(|error| error.to_string())
        }
        other => Err(format!("expected json or application/json, got {other:?}")),
    }
}

fn decode_id(document: DocStringRef<'_>) -> Result<u64, String> {
    document
        .content()
        .trim()
        .parse()
        .map_err(|error: std::num::ParseIntError| error.to_string())
}

#[given("the decoded payload is received")]
fn receive_payload(
    #[docstring(with = decode_json)] payload: serde_json::Value,
    decoded_id: &RefCell<Option<u64>>,
) {
    let Some(id) = payload.get("id").and_then(serde_json::Value::as_u64) else {
        panic!("the decoded payload must carry a numeric id: {payload}");
    };
    decoded_id.replace(Some(id));
}

#[then("the decoded payload recorded the id 7")]
fn assert_payload(decoded_id: &RefCell<Option<u64>>) {
    assert_eq!(
        decoded_id.replace(None),
        Some(7),
        "the decoder's output must reach the step body"
    );
}

#[scenario(
    path = "tests/features/docstring_attributed.feature",
    name = "Annotated docstrings reach the owned binding"
)]
fn attributed_docstrings_scenario(captured: RefCell<Vec<Captured>>) { let _ = &captured; }

#[scenario(
    path = "tests/features/docstring_attributed.feature",
    name = "A decoder receives the annotated docstring"
)]
fn decoded_payload_scenario(decoded_id: RefCell<Option<u64>>, captured: RefCell<Vec<Captured>>) {
    let _ = (decoded_id, captured);
}

#[given("a plain direct-plan docstring step")]
fn direct_owned(#[docstring] document: DocString) {
    assert_eq!(
        document.content(),
        "direct body",
        "the owned binding must preserve the direct-plan body"
    );
    assert_eq!(
        document.media_type(),
        Some("application/x-direct"),
        "the owned binding must preserve the direct-plan annotation"
    );
    assert_eq!(
        document.source().map(SourceLocation::line),
        Some(21),
        "the supplied argument location must be carried through the plan"
    );
}

#[given("a direct-plan numeric docstring step")]
fn direct_decoded(#[docstring(with = decode_id)] value: u64) {
    assert_eq!(
        value, 42,
        "the non-Serde decoder must bind its parsed value"
    );
}

#[given("a direct-plan decoding step")]
fn direct_failing_decode(#[docstring(with = decode_id)] value: u64) {
    let _ = value;
    panic!("a failed conversion must not run the step body");
}

fn direct_plan(step: StepInvocation) -> ScenarioPlan {
    ScenarioPlanBuilder::new("Direct docstring scenario", "spec/direct.feature")
        .step(step)
        .build()
}

#[test]
fn direct_plan_delivers_attributed_docstring_and_argument_location() {
    let argument = SourceLocation::new_static("spec/direct.feature", 21, Some(7));
    let invocation = StepInvocation::new(StepKeyword::Given, "a plain direct-plan docstring step")
        .at(SourceLocation::new_static(
            "spec/direct.feature",
            5,
            Some(3),
        ))
        .with_attributed_docstring(
            DocString::new("direct body")
                .with_media_type("application/x-direct")
                .at(argument.clone()),
        );
    let plan = direct_plan(invocation);
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(true));
    assert!(
        outcome.is_passed(),
        "the attributed step must pass: {:?}",
        outcome.failure().map(ToString::to_string)
    );
}

#[test]
fn direct_plan_decodes_non_serde_target() {
    let invocation =
        StepInvocation::new(StepKeyword::Given, "a direct-plan numeric docstring step")
            .with_attributed_docstring(DocString::new(" 42 "));
    let plan = direct_plan(invocation);
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(true));
    assert!(
        outcome.is_passed(),
        "the non-Serde decoder must bind: {:?}",
        outcome.failure().map(ToString::to_string)
    );
}

#[test]
fn failed_decode_reports_docstring_decode_and_selects_argument_source() {
    let invocation = StepInvocation::new(StepKeyword::Given, "a direct-plan decoding step")
        .at(SourceLocation::new_static(
            "spec/direct.feature",
            5,
            Some(3),
        ))
        .with_attributed_docstring(
            DocString::new("not a number")
                .with_media_type("text/x-number")
                .at(SourceLocation::new_static(
                    "spec/direct.feature",
                    7,
                    Some(9),
                )),
        );
    let plan = direct_plan(invocation);
    let mut ctx = StepContext::default();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(true));
    let failure = outcome
        .failure()
        .expect("a failed conversion must fail the scenario");
    let error = failure.error();
    assert_eq!(
        error.map(FailureKind::of),
        Some(FailureKind::Argument),
        "conversion failures must be classified as argument failures",
    );
    assert!(
        matches!(
            error,
            Some(rstest_bdd::ExecutionError::HandlerFailed { error, .. })
                if matches!(error.as_ref(), StepError::DocStringDecode { .. })
        ),
        "the failure must be StepError::DocStringDecode: {error:?}"
    );
    assert_eq!(
        failure.diagnostic_source().map(SourceLocation::line),
        Some(7),
        "the diagnostic must select the DocString opening line"
    );
    assert_eq!(
        failure.step_source().map(SourceLocation::line),
        Some(5),
        "the invocation identity must be preserved"
    );
    assert_eq!(
        failure.argument_source().map(SourceLocation::line),
        Some(7),
        "the argument identity must remain inspectable"
    );
}

#[path = "docstring_attributed/isolation.rs"]
mod isolation;
