//! Decoder isolation: call counts, missing arguments, and bypassed steps.

use std::sync::atomic::{AtomicUsize, Ordering};

use rstest_bdd::{
    DocString,
    DocStringRef,
    ExecutionError,
    StepContext,
    StepError,
    StepKeyword,
    runner::{
        FailureKind,
        ScenarioFailure,
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus,
        SourceLocation,
        StepInvocation,
        run_scenario,
    },
};
use rstest_bdd_macros::given;

/// A decoded payload owned by the isolation fixture.
///
/// A dedicated newtype keeps the step signatures free of string primitives and
/// mirrors an application that owns its decoded representation.
struct Decoded(String);

impl Decoded {
    fn as_str(&self) -> &str { &self.0 }
}

static DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
static BODY_CALLS: AtomicUsize = AtomicUsize::new(0);
static NO_DOC_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
static BYPASS_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
static NO_DOC_BODY_CALLS: AtomicUsize = AtomicUsize::new(0);
static EMPTY_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
static EMPTY_BODY_CALLS: AtomicUsize = AtomicUsize::new(0);
static REJECT_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);
static MISSING_ANNOTATION_DECODE_CALLS: AtomicUsize = AtomicUsize::new(0);

fn count(counter: &AtomicUsize) -> usize { counter.load(Ordering::SeqCst) }

fn reset_calls(counters: &[&AtomicUsize]) {
    for counter in counters {
        counter.store(0, Ordering::SeqCst);
    }
}

fn counting_decode(document: DocStringRef<'_>) -> Result<Decoded, String> {
    DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
    let payload = document.content().trim();
    if payload.is_empty() {
        return Err("the fixture payload must not be empty".to_owned());
    }
    Ok(Decoded(payload.to_owned()))
}

fn no_doc_decode(_document: DocStringRef<'_>) -> Result<Decoded, String> {
    NO_DOC_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
    Err("no decoder may run when the docstring is missing".to_owned())
}

fn bypass_decode(_document: DocStringRef<'_>) -> Result<Decoded, String> {
    BYPASS_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
    Err("no decoder may run for a bypassed step".to_owned())
}

/// Accept only the JSON annotation and reject others, like an application
/// that owns its media-type policy.
fn reject_non_json(
    document: DocStringRef<'_>,
    decode_calls: &AtomicUsize,
) -> Result<Decoded, String> {
    decode_calls.fetch_add(1, Ordering::SeqCst);
    match document.media_type() {
        Some("application/json") => Ok(Decoded(document.content().trim().to_owned())),
        other => Err(format!("unsupported annotation {other:?}")),
    }
}

fn json_policy_decode(document: DocStringRef<'_>) -> Result<Decoded, String> {
    reject_non_json(document, &REJECT_DECODE_CALLS)
}

fn missing_annotation_decode(document: DocStringRef<'_>) -> Result<Decoded, String> {
    reject_non_json(document, &MISSING_ANNOTATION_DECODE_CALLS)
}

fn empty_body_decode(document: DocStringRef<'_>) -> Result<Decoded, String> {
    EMPTY_DECODE_CALLS.fetch_add(1, Ordering::SeqCst);
    let expected = "";
    if document.content() == expected {
        return Ok(Decoded(document.content().to_owned()));
    }
    Err(format!(
        "the empty-body fixture expected {expected:?}, got {:?}",
        document.content()
    ))
}

#[given("an isolated counting decode step")]
fn isolated_decode_step(#[docstring(with = counting_decode)] value: Decoded) {
    BODY_CALLS.fetch_add(1, Ordering::SeqCst);
    assert_eq!(
        value.as_str(),
        "payload",
        "the decoder output must reach the body"
    );
}

#[given("an isolated decoding step without a document")]
fn isolated_no_document_step(#[docstring(with = no_doc_decode)] value: Decoded) {
    let _ = value;
    NO_DOC_BODY_CALLS.fetch_add(1, Ordering::SeqCst);
}

#[given("an isolated bypassed decode step")]
fn isolated_bypassed_decode_step(#[docstring(with = bypass_decode)] value: Decoded) {
    let _ = value;
}

#[given("an isolated empty-body decode step")]
fn isolated_empty_body_step(#[docstring(with = empty_body_decode)] value: Decoded) {
    EMPTY_BODY_CALLS.fetch_add(1, Ordering::SeqCst);
    assert_eq!(
        value.as_str(),
        "",
        "a present empty body reaches the decoder unchanged"
    );
}

#[given("an isolated media-policy decode step")]
fn isolated_media_policy_step(#[docstring(with = json_policy_decode)] value: Decoded) {
    let _ = value;
}

#[given("an isolated missing-annotation decode step")]
fn isolated_missing_annotation_step(#[docstring(with = missing_annotation_decode)] value: Decoded) {
    let _ = value;
}

#[given("an isolated step that asks to skip")]
fn isolated_skip() {
    rstest_bdd::skip!("isolation suite asked for a skip");
}

fn plan(steps: Vec<StepInvocation>) -> ScenarioPlan {
    let mut builder = ScenarioPlanBuilder::new("Isolated docstring scenario", "spec/iso.feature");
    for step in steps {
        builder = builder.step(step);
    }
    builder.build()
}

fn run_plan(plan: &ScenarioPlan) -> ScenarioOutcome {
    let mut ctx = StepContext::default();
    run_scenario(plan, ScenarioScope::new(&mut ctx).with_skip_policy(true))
}

fn run_one(step: StepInvocation) -> ScenarioOutcome { run_plan(&plan(vec![step])) }

/// The failure details a decoder rejection must carry through the public
/// runner boundary.
struct RejectionExpectation<'a> {
    decoder_message: &'a str,
    docstring_line: u32,
}

fn assert_rejection(outcome: &ScenarioOutcome, expectation: &RejectionExpectation<'_>) {
    assert!(
        !outcome.is_passed(),
        "a decoder rejection must fail the step"
    );
    let Some(failure) = outcome.failure() else {
        panic!("a decoder rejection must produce a failure");
    };
    let error = failure.error();
    assert!(
        matches!(
            error,
            Some(ExecutionError::HandlerFailed { error, .. })
                if matches!(error.as_ref(), StepError::DocStringDecode { .. })
        ),
        "a decoder rejection must map to StepError::DocStringDecode: {error:?}"
    );
    assert_eq!(
        error.map(FailureKind::of),
        Some(FailureKind::Argument),
        "a decoder rejection must classify as an argument failure"
    );
    assert!(
        failure.to_string().contains(expectation.decoder_message),
        "the decoder's own message must reach the diagnostic: {failure}"
    );
    assert_eq!(
        failure.diagnostic_source().map(SourceLocation::line),
        Some(expectation.docstring_line),
        "the diagnostic must select the DocString opening line"
    );
}

#[test]
fn decoder_runs_once_for_an_executed_step() {
    reset_calls(&[&DECODE_CALLS, &BODY_CALLS]);
    let outcome = run_one(
        StepInvocation::new(StepKeyword::Given, "an isolated counting decode step")
            .with_attributed_docstring(DocString::new("payload")),
    );
    assert!(outcome.is_passed(), "the decoded step must pass");
    assert_eq!(
        count(&DECODE_CALLS),
        1,
        "the decoder must run exactly once for an executed step"
    );
    assert_eq!(
        count(&BODY_CALLS),
        1,
        "the body must run after a successful decode"
    );
}

#[test]
fn missing_docstring_never_calls_the_decoder() {
    reset_calls(&[&NO_DOC_DECODE_CALLS, &NO_DOC_BODY_CALLS]);
    let outcome = run_one(StepInvocation::new(
        StepKeyword::Given,
        "an isolated decoding step without a document",
    ));
    assert!(
        !outcome.is_passed(),
        "a missing docstring must fail the step"
    );
    assert_eq!(
        count(&NO_DOC_DECODE_CALLS),
        0,
        "the decoder must not run when no docstring is supplied"
    );
    assert_eq!(
        count(&NO_DOC_BODY_CALLS),
        0,
        "the step body must not run when no docstring is supplied"
    );
    let error = outcome.failure().and_then(ScenarioFailure::error);
    assert!(
        matches!(
            error,
            Some(ExecutionError::HandlerFailed { error, .. })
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
    reset_calls(&[&BYPASS_DECODE_CALLS]);
    let skip = StepInvocation::new(StepKeyword::Given, "an isolated step that asks to skip");
    let decode = StepInvocation::new(StepKeyword::Given, "an isolated bypassed decode step")
        .with_attributed_docstring(DocString::new("payload"));
    let outcome = run_plan(&plan(vec![skip, decode]));
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Skipped,
        "the run must stop at the skip"
    );
    assert_eq!(
        count(&BYPASS_DECODE_CALLS),
        0,
        "a bypassed step must never call its decoder"
    );
}

#[test]
fn present_empty_body_reaches_the_decoder() {
    reset_calls(&[&EMPTY_DECODE_CALLS, &EMPTY_BODY_CALLS]);
    let outcome = run_one(
        StepInvocation::new(StepKeyword::Given, "an isolated empty-body decode step")
            .with_attributed_docstring(DocString::new("")),
    );
    assert!(
        outcome.is_passed(),
        "a present empty body must be delivered to the decoder: {:?}",
        outcome.failure().map(ToString::to_string)
    );
    assert_eq!(
        count(&EMPTY_DECODE_CALLS),
        1,
        "the decoder must run once for a present empty body"
    );
    assert_eq!(
        count(&EMPTY_BODY_CALLS),
        1,
        "the step body must run after the empty-body decode"
    );
}

#[test]
fn unsupported_annotation_is_an_ordinary_step_failure() {
    reset_calls(&[&REJECT_DECODE_CALLS]);
    let step = StepInvocation::new(StepKeyword::Given, "an isolated media-policy decode step")
        .at(SourceLocation::new_static(
            "spec/isolated.feature",
            5,
            Some(3),
        ))
        .with_attributed_docstring(DocString::new("payload").with_media_type("text/plain").at(
            SourceLocation::new_static("spec/isolated.feature", 6, Some(7)),
        ));
    let outcome = run_one(step);
    assert_rejection(
        &outcome,
        &RejectionExpectation {
            decoder_message: "unsupported annotation Some(\"text/plain\")",
            docstring_line: 6,
        },
    );
    assert_eq!(
        count(&REJECT_DECODE_CALLS),
        1,
        "the decoder must run exactly once for the rejected annotation"
    );
}

#[test]
fn missing_annotation_is_an_ordinary_step_failure() {
    reset_calls(&[&MISSING_ANNOTATION_DECODE_CALLS]);
    let step = StepInvocation::new(
        StepKeyword::Given,
        "an isolated missing-annotation decode step",
    )
    .at(SourceLocation::new_static(
        "spec/isolated.feature",
        9,
        Some(3),
    ))
    .with_attributed_docstring(DocString::new("payload").at(SourceLocation::new_static(
        "spec/isolated.feature",
        10,
        Some(7),
    )));
    let outcome = run_one(step);
    assert_rejection(
        &outcome,
        &RejectionExpectation {
            decoder_message: "unsupported annotation None",
            docstring_line: 10,
        },
    );
    assert_eq!(
        count(&MISSING_ANNOTATION_DECODE_CALLS),
        1,
        "the decoder must run exactly once for the rejected missing annotation"
    );
}
