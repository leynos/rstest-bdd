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
    let payload = document.content().trim();
    if payload.is_empty() {
        return Err("the fixture payload must not be empty".to_owned());
    }
    Ok(payload.to_owned())
}

fn no_doc_decode(_document: DocStringRef<'_>) -> Result<String, String> {
    NO_DOC_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
    Err("no decoder may run when the docstring is missing".to_owned())
}

fn bypass_decode(_document: DocStringRef<'_>) -> Result<String, String> {
    BYPASS_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
    Err("no decoder may run for a bypassed step".to_owned())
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
fn isolated_skip() {
    rstest_bdd::skip!("isolation suite asked for a skip");
}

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
    let step = StepInvocation::new(
        StepKeyword::Given,
        "an isolated decoding step without a document",
    );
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
