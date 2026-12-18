//! Tests for suppressing attribute-inference findings on callable expansions.

use proc_macro2::{Ident, Span};

use super::super::{
    AdapterRoots,
    CanonicalRoots,
    DiagnosticState,
    PolicyInputs,
    SharedPolicyDiagnostics,
    SlotClass,
    SlotIdents,
    default_resolver,
    model::{Framework, diagnose},
};

/// Build a state whose harness carries first-party evidence, which is the
/// shape that produces W002.
fn inference_state() -> DiagnosticState {
    let inputs = PolicyInputs::Scenario {
        harness: SlotClass::Evidenced(Framework::Gpui),
        attributes: SlotClass::Absent,
        is_async: false,
        has_executor_attr: false,
        has_tokio_test_attr: false,
        has_gpui_test_attr: false,
    };
    DiagnosticState {
        inputs,
        manifest_error: None,
        slots: SlotIdents {
            harness: Some(Ident::new("GpuiHarness", Span::call_site())),
            attributes: None,
        },
        findings: diagnose(inputs),
        roots: CanonicalRoots::from_answers(&AdapterRoots::read_or_absent(default_resolver())),
    }
}

#[test]
fn callable_emission_drops_attribute_inference_findings() {
    let state = inference_state();
    assert!(
        state.findings.missing_attribute_policy,
        "the witness must actually carry the inference finding"
    );

    let diagnostics = SharedPolicyDiagnostics {
        harness: None,
        attributes: None,
        rstest: crate::codegen::RstestResolution::read(default_resolver()),
        needs_rstest: true,
        state: Some(state),
    }
    .without_attribute_inference();

    let findings = diagnostics.findings();
    assert!(
        !findings.missing_attribute_policy,
        "callable emission must not claim an inferred attribute was dropped"
    );
    assert!(
        findings.slots.harness,
        "the non-canonical harness path must still be reported"
    );
}

#[test]
fn ordinary_emission_keeps_attribute_inference_findings() {
    let diagnostics = SharedPolicyDiagnostics {
        harness: None,
        attributes: None,
        rstest: crate::codegen::RstestResolution::read(default_resolver()),
        needs_rstest: true,
        state: Some(inference_state()),
    };

    assert!(
        diagnostics.findings().missing_attribute_policy,
        "the suppression must be opt-in, not a change to diagnose"
    );
}

#[test]
fn callable_emission_suppresses_the_missing_rstest_error() {
    // A callable expansion emits no `rstest` attribute, so a consumer without
    // a direct `rstest` dependency must still build. `without_attribute_inference`
    // clears the flag that gates the E003 error.
    let diagnostics = SharedPolicyDiagnostics {
        harness: None,
        attributes: None,
        rstest: crate::codegen::RstestResolution::Missing,
        needs_rstest: true,
        state: Some(inference_state()),
    };
    assert!(
        diagnostics.errors().is_some(),
        "an ordinary expansion must still report the missing `rstest` dependency"
    );

    let callable = diagnostics.without_attribute_inference();
    assert!(
        callable.errors().is_none(),
        "a callable expansion must not report a missing `rstest` dependency it never uses"
    );
}
