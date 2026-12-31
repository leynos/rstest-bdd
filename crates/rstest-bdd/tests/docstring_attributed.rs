//! Behavioural tests for attributed DocStrings and caller-provided decoding.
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

fn record(document: DocString, store: &RefCell<Vec<Captured>>) {
    store.borrow_mut().push(Captured {
        content: document.content().to_owned(),
        media_type: document.media_type().map(str::to_owned),
        line: document.source().map(SourceLocation::line),
    });
}

#[given("the owned docstring is captured with the json fence")]
fn capture_json(
    #[docstring] document: DocString,
    captured: &RefCell<Vec<Captured>>,
) {
    record(document, captured);
}

#[given("the owned docstring is captured with the backtick fence")]
fn capture_backtick(
    #[docstring] document: DocString,
    captured: &RefCell<Vec<Captured>>,
) {
    record(document, captured);
}

#[given("the owned docstring is captured with an unrecognized annotation")]
fn capture_custom(
    #[docstring] document: DocString,
    captured: &RefCell<Vec<Captured>>,
) {
    record(document, captured);
}

#[then("the captured docstrings carry their content, annotations, and locations")]
fn assert_captured(captured: &RefCell<Vec<Captured>>) {
    let received = captured.borrow();
    assert_eq!(
        received.len(),
        3,
        "every capture step must record one attributed docstring: {received:?}"
    );
    assert_eq!(
        received[0].content, "\n{\"id\": 7}\n",
        "the json body must keep its boundary newlines"
    );
    assert_eq!(
        received[0].media_type.as_deref(),
        Some("application/json"),
        "the json annotation must be preserved verbatim"
    );
    assert_eq!(
        received[1].media_type.as_deref(),
        Some("text/plain"),
        "the backtick annotation must be preserved verbatim"
    );
    assert_eq!(received[1].content, "\nhello\n", "the backtick body");
    assert_eq!(
        received[2].media_type.as_deref(),
        Some("x-custom/thing; version=2"),
        "an unrecognized annotation is opaque metadata, not an error"
    );
    assert_eq!(received[2].content, "\nbody\n", "the custom-annotated body");
    assert!(
        received.iter().all(|item| item.line.is_some()),
        "source-backed macro runs must supply the opening-fence line: {received:?}"
    );
}

fn decode_json(document: DocStringRef<'_>) -> Result<serde_json::Value, String> {
    match document.media_type() {
        Some("json" | "application/json") => serde_json::from_str(document.content())
            .map_err(|error| error.to_string()),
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
    let id = payload
        .get("id")
        .and_then(serde_json::Value::as_u64)
        .expect("the decoded payload must carry a numeric id");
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
fn attributed_docstrings_scenario(captured: RefCell<Vec<Captured>>) {
    let _ = &captured;
}

#[scenario(
    path = "tests/features/docstring_attributed.feature",
    name = "A decoder receives the annotated docstring"
)]
fn decoded_payload_scenario(decoded_id: RefCell<Option<u64>>, captured: RefCell<Vec<Captured>>) {
    let _ = (decoded_id, captured);
}

#[given("a plain direct-plan docstring step")]
fn direct_owned(#[docstring] document: DocString) {
    assert_eq!(document.content(), "direct body");
    assert_eq!(document.media_type(), Some("application/x-direct"));
    assert_eq!(
        document.source().map(SourceLocation::line),
        Some(21),
        "the supplied argument location must be carried through the plan"
    );
}

#[given("a direct-plan numeric docstring step")]
fn direct_decoded(#[docstring(with = decode_id)] value: u64) {
    assert_eq!(value, 42, "the non-Serde decoder must bind its parsed value");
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
    let invocation =
        StepInvocation::new(StepKeyword::Given, "a plain direct-plan docstring step")
            .at(SourceLocation::new_static("spec/direct.feature", 5, Some(3)))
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
    let invocation = StepInvocation::new(StepKeyword::Given, "a direct-plan numeric docstring step")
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
        .at(SourceLocation::new_static("spec/direct.feature", 5, Some(3)))
        .with_attributed_docstring(
            DocString::new("not a number")
                .with_media_type("text/x-number")
                .at(SourceLocation::new_static("spec/direct.feature", 7, Some(9))),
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

mod isolation {
    //! Decoder isolation: call counts, missing arguments, and bypassed steps.

    use std::sync::atomic::{AtomicUsize, Ordering};

    use rstest_bdd::{
        DocString,
        DocStringRef,
        StepContext,
        StepError,
        StepKeyword,
        runner::{
            FailureKind,
            ScenarioPlanBuilder,
            ScenarioScope,
            ScenarioStatus,
            StepInvocation,
            run_scenario,
        },
    };
    use rstest_bdd_macros::given;

    static DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
    static BODY_CALLS: AtomicUsize = AtomicUsize::new(0);
    static NO_DOC_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
    static BYPASS_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
    static NO_DOC_BODY_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn counting_decode(document: DocStringRef<'_>) -> Result<String, String> {
        DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(document.content().trim().to_owned())
    }

    fn no_doc_decode(document: DocStringRef<'_>) -> Result<String, String> {
        NO_DOC_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(document.content().trim().to_owned())
    }

    fn bypass_decode(document: DocStringRef<'_>) -> Result<String, String> {
        BYPASS_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(document.content().trim().to_owned())
    }

    #[given("an isolated counting decode step")]
    fn isolated_decode_step(#[docstring(with = counting_decode)] value: String) {
        BODY_CALLS.fetch_add(1, Ordering::SeqCst);
        assert_eq!(value, "payload", "the decoder output must reach the body");
    }

    #[given("an isolated decoding step without a document")]
    fn isolated_no_document_step(#[docstring(with = no_doc_decode)] value: String) {
        let _ = value;
        NO_DOC_BODY_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    #[given("an isolated bypassed decode step")]
    fn isolated_bypassed_decode_step(#[docstring(with = bypass_decode)] value: String) {
        let _ = value;
    }

    #[given("an isolated step that asks to skip")]
    fn isolated_skip() { rstest_bdd::skip!("isolation suite asked for a skip"); }

    fn plan(steps: Vec<StepInvocation>) -> rstest_bdd::runner::ScenarioPlan {
        let mut builder = ScenarioPlanBuilder::new("Isolated docstring scenario", "spec/iso.feature");
        for step in steps {
            builder = builder.step(step);
        }
        builder.build()
    }

    #[test]
    fn decoder_runs_once_for_an_executed_step() {
        DECODE_CALLS.store(0, Ordering::SeqCst);
        BODY_CALLS.store(0, Ordering::SeqCst);
        let step = StepInvocation::new(StepKeyword::Given, "an isolated counting decode step")
            .with_attributed_docstring(DocString::new("payload"));
        let mut ctx = StepContext::default();
        let outcome = run_scenario(
            &plan(vec![step]),
            ScenarioScope::new(&mut ctx).with_skip_policy(true),
        );
        assert!(outcome.is_passed(), "the decoded step must pass");
        assert_eq!(
            DECODE_CALLS.load(Ordering::SeqCst),
            1,
            "the decoder must run exactly once for an executed step"
        );
        assert_eq!(
            BODY_CALLS.load(Ordering::SeqCst),
            1,
            "the body must run after a successful decode"
        );
    }

    #[test]
    fn missing_docstring_never_calls_the_decoder() {
        NO_DOC_DECODE_CALLS.store(0, Ordering::SeqCst);
        NO_DOC_BODY_CALLS.store(0, Ordering::SeqCst);
        let step = StepInvocation::new(StepKeyword::Given, "an isolated decoding step without a document");
        let mut ctx = StepContext::default();
        let outcome = run_scenario(
            &plan(vec![step]),
            ScenarioScope::new(&mut ctx).with_skip_policy(true),
        );
        assert!(
            !outcome.is_passed(),
            "a missing docstring must fail the step"
        );
        assert_eq!(
            NO_DOC_DECODE_CALLS.load(Ordering::SeqCst),
            0,
            "the decoder must not run when no docstring is supplied"
        );
        assert_eq!(
            NO_DOC_BODY_CALLS.load(Ordering::SeqCst),
            0,
            "the step body must not run when no docstring is supplied"
        );
        let error = outcome
            .failure()
            .and_then(rstest_bdd::runner::ScenarioFailure::error);
        assert!(
            matches!(
                error,
                Some(rstest_bdd::ExecutionError::HandlerFailed { error, .. })
                    if matches!(error.as_ref(), StepError::ExecutionError { .. })
            ),
            "missing docstrings must keep the missing-argument error: {error:?}"
        );
        assert_ne!(
            error.map(FailureKind::of),
            Some(FailureKind::Argument),
            "a missing docstring must not be classified as a conversion failure"
        );
    }

    #[test]
    fn bypassed_step_never_calls_the_decoder() {
        BYPASS_DECODE_CALLS.store(0, Ordering::SeqCst);
        let skip = StepInvocation::new(StepKeyword::Given, "an isolated step that asks to skip");
        let decode = StepInvocation::new(StepKeyword::Given, "an isolated bypassed decode step")
            .with_attributed_docstring(DocString::new("payload"));
        let mut ctx = StepContext::default();
        let outcome = run_scenario(
            &plan(vec![skip, decode]),
            ScenarioScope::new(&mut ctx).with_skip_policy(true),
        );
        assert_eq!(
            outcome.status(),
            ScenarioStatus::Skipped,
            "the run must stop at the skip"
        );
        assert_eq!(
            BYPASS_DECODE_CALLS.load(Ordering::SeqCst),
            0,
            "a bypassed step must never call its decoder"
        );
    }
}
