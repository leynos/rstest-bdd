//! Rendering tests for policy diagnostics.
//!
//! These pin what a user actually reads, independently of the channel that
//! carries it. They are also the consumer that keeps a nightly test build
//! honest: on nightly the native diagnostic API cannot be called from a test
//! process and the stable token builder is deliberately exclusive to stable,
//! so a rendered warning would otherwise exist with nothing reading it.

use proc_macro2::{Ident, Span};
use rstest::rstest;

#[cfg(not(rstest_bdd_nightly))]
use super::super::emit::Marker;
use super::super::{
    AdapterRoots,
    CanonicalRoots,
    DiagnosticState,
    PolicyInputs,
    SlotIdents,
    default_resolver,
    emit::RenderedWarning,
    model::{Framework, SlotClass, diagnose},
    render::warnings as render,
};

/// Build a state for one input pair, with both slots spelled `written`.
fn state(inputs: PolicyInputs, written: &str) -> DiagnosticState {
    let ident = Ident::new(written, Span::call_site());
    DiagnosticState {
        inputs,
        manifest_error: None,
        slots: SlotIdents {
            harness: Some(ident.clone()),
            attributes: Some(ident),
        },
        findings: diagnose(inputs),
        roots: CanonicalRoots::from_answers(&AdapterRoots::read_or_absent(default_resolver())),
    }
}

/// A synchronous scenario with the supplied slots.
fn scenario(harness: SlotClass, attributes: SlotClass) -> PolicyInputs {
    PolicyInputs::Scenario {
        harness,
        attributes,
        is_async: false,
        has_executor_attr: false,
        has_tokio_test_attr: false,
        has_gpui_test_attr: false,
    }
}

/// The single rendered warning, or a failure naming how many arrived.
fn only_warning(state: &DiagnosticState) -> RenderedWarning {
    let mut warnings = render(state).into_iter();
    let Some(warning) = warnings.next() else {
        panic!("an evidenced slot must yield one warning");
    };
    assert!(
        warnings.next().is_none(),
        "exactly one warning must be rendered"
    );
    warning
}

#[test]
fn the_harness_warning_names_the_canonical_tokio_path() {
    let state = state(
        scenario(SlotClass::Evidenced(Framework::Tokio), SlotClass::Absent),
        "TokioHarness",
    );
    let warning = only_warning(&state);

    assert!(
        warning
            .message
            .starts_with("rstest-bdd[W001]: this path was not recognized"),
        "the message carries its stable code: {}",
        warning.message
    );
    assert!(
        warning
            .message
            .contains("rstest_bdd_harness_tokio::TokioHarness`"),
        "the fix names the canonical path: {}",
        warning.message
    );
    assert!(
        !warning.message.contains("was not applied"),
        "a synchronous Tokio path loses no attribute: {}",
        warning.message
    );
    #[cfg(not(rstest_bdd_nightly))]
    assert_eq!(
        warning.marker,
        Marker::UnrecognizedAdapterPath,
        "W001 uses its own headline marker"
    );
}

#[test]
fn the_attributes_warning_names_the_dropped_gpui_attribute() {
    let state = state(
        scenario(SlotClass::Absent, SlotClass::Evidenced(Framework::Gpui)),
        "GpuiAttributePolicy",
    );
    let warning = only_warning(&state);

    assert!(
        warning.message.contains("`#[gpui::test]` was not applied"),
        "the message names the attribute that was lost: {}",
        warning.message
    );
    assert!(
        warning
            .message
            .contains("rstest_bdd_harness_gpui::GpuiAttributePolicy`"),
        "the fix names the canonical policy: {}",
        warning.message
    );
}

#[test]
fn the_missing_policy_warning_offers_both_fixes() {
    let state = state(
        scenario(SlotClass::Evidenced(Framework::Gpui), SlotClass::Absent),
        "GpuiHarness",
    );
    let warning = only_warning(&state);

    assert!(
        warning
            .message
            .starts_with("rstest-bdd[W002]: no attribute policy could be inferred"),
        "the message carries its stable code: {}",
        warning.message
    );
    assert!(
        warning.message.contains("`#[gpui::test]` was not applied"),
        "the message names the lost attribute: {}",
        warning.message
    );
    assert!(
        warning
            .message
            .contains("Write `rstest_bdd_harness_gpui::GpuiHarness`"),
        "the first fix is the canonical harness: {}",
        warning.message
    );
    assert!(
        warning
            .message
            .contains("attributes = rstest_bdd_harness_gpui::GpuiAttributePolicy`"),
        "the second fix adds the policy explicitly: {}",
        warning.message
    );
    assert!(
        warning.message.contains("leaves warning W001"),
        "the second fix is honest about what it leaves behind: {}",
        warning.message
    );
    #[cfg(not(rstest_bdd_nightly))]
    assert_eq!(
        warning.marker,
        Marker::MissingAttributePolicy,
        "W002 uses its own headline marker"
    );
}

/// One claim case: the configuration, its spelling, and the expected wording.
#[derive(Clone, Copy)]
struct ClaimCase {
    /// The configuration under test.
    inputs: PolicyInputs,
    /// The identifier the diagnostic points at.
    written: &'static str,
    /// The code the message must carry.
    code: &'static str,
    /// The clause the message must contain or omit.
    claim: &'static str,
}

#[rstest]
#[case::gpui(ClaimCase {
    inputs: PolicyInputs::Scenario {
        harness: SlotClass::Evidenced(Framework::Gpui),
        attributes: SlotClass::Absent,
        is_async: false,
        has_executor_attr: true,
        has_tokio_test_attr: false,
        has_gpui_test_attr: true,
    },
    written: "GpuiHarness",
    code: "rstest-bdd[W001]",
    claim: "`#[gpui::test]` was not applied",
})]
#[case::tokio(ClaimCase {
    inputs: PolicyInputs::Scenario {
        harness: SlotClass::Absent,
        attributes: SlotClass::Evidenced(Framework::Tokio),
        is_async: true,
        has_executor_attr: true,
        has_tokio_test_attr: true,
        has_gpui_test_attr: false,
    },
    written: "TokioAttributePolicy",
    code: "rstest-bdd[W001]",
    claim: "`#[tokio::test]` was not applied",
})]
fn a_user_framework_attribute_removes_the_claim(#[case] case: ClaimCase) {
    let warning = only_warning(&state(case.inputs, case.written));

    assert!(
        warning.message.starts_with(case.code),
        "the path claim still holds: {}",
        warning.message
    );
    assert!(
        !warning.message.contains(case.claim),
        "a user-written framework attribute makes the claim false: {}",
        warning.message
    );
}

#[rstest]
#[case::gpui(ClaimCase {
    inputs: PolicyInputs::Scenario {
        harness: SlotClass::Evidenced(Framework::Gpui),
        attributes: SlotClass::Absent,
        is_async: false,
        has_executor_attr: true,
        has_tokio_test_attr: false,
        has_gpui_test_attr: false,
    },
    written: "GpuiHarness",
    code: "rstest-bdd[W002]",
    claim: "`#[gpui::test]` was not applied",
})]
#[case::tokio(ClaimCase {
    inputs: PolicyInputs::Scenario {
        harness: SlotClass::Absent,
        attributes: SlotClass::Evidenced(Framework::Tokio),
        is_async: true,
        has_executor_attr: true,
        has_tokio_test_attr: false,
        has_gpui_test_attr: false,
    },
    written: "TokioAttributePolicy",
    code: "rstest-bdd[W001]",
    claim: "`#[tokio::test]` was not applied",
})]
fn an_executor_attribute_alone_keeps_the_claim(#[case] case: ClaimCase) {
    // `#[test]` satisfies rstest but is not a framework runtime, so the
    // framework attribute really is missing and must still be reported.
    let warning = only_warning(&state(case.inputs, case.written));

    assert!(
        warning.message.starts_with(case.code),
        "the expected code must still hold: {}",
        warning.message
    );
    assert!(
        warning.message.contains(case.claim),
        "the framework attribute is genuinely absent: {}",
        warning.message
    );
}

#[test]
fn the_warning_span_points_at_the_written_identifier() {
    let state = state(
        scenario(SlotClass::Evidenced(Framework::Tokio), SlotClass::Absent),
        "TokioHarness",
    );
    let warning = only_warning(&state);
    let expected = Ident::new("TokioHarness", Span::call_site()).span();

    assert_eq!(
        warning.span.start(),
        expected.start(),
        "the warning must start where the written identifier starts"
    );
    assert_eq!(
        warning.span.end(),
        expected.end(),
        "the warning must end where the written identifier ends"
    );
}

#[test]
fn canonical_and_custom_paths_render_nothing() {
    let quiet = [
        SlotClass::Absent,
        SlotClass::Recognized(rstest_bdd_policy::TestAttributeHint::RstestOnly),
        SlotClass::Foreign,
    ];

    for harness in quiet {
        for attributes in quiet {
            assert!(
                render(&state(scenario(harness, attributes), "TokioHarness")).is_empty(),
                "no warning may be rendered for {harness:?} / {attributes:?}"
            );
        }
    }
}

#[test]
fn both_slots_render_one_warning_each() {
    let state = state(
        scenario(
            SlotClass::Evidenced(Framework::Tokio),
            SlotClass::Evidenced(Framework::Tokio),
        ),
        "TokioAttributePolicy",
    );
    let warnings = render(&state);

    assert_eq!(
        warnings.len(),
        2,
        "two evidenced slots yield one warning each"
    );
    assert!(
        warnings
            .iter()
            .all(|warning| warning.message.contains("rstest-bdd[W001]")),
        "neither slot claims a missing policy when the policy is present"
    );
}

#[test]
fn the_missing_rstest_message_names_the_cause_and_the_fix() {
    let message = super::super::message::missing_rstest_dependency();

    assert!(
        message.starts_with("rstest-bdd[E003]: "),
        "the message must carry its stable code: {message}"
    );
    assert!(
        message.contains("not a direct dependency"),
        "the message must name the missing dependency: {message}"
    );
    assert!(
        message.contains("`rstest = \"0.26.1\"`"),
        "the message must show the manifest fix: {message}"
    );
}
