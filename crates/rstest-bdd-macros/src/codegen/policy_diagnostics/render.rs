//! Render findings into the channel-neutral values the emitters carry.
//!
//! Warnings and errors are built here, away from the boundary type, so the
//! decision (findings), the wording (messages) and the transport (channels)
//! stay separately readable. Errors suppress warnings at the boundary
//! (decision D9); this module only builds what it is asked for.

use proc_macro2::TokenStream as TokenStream2;

#[cfg(not(rstest_bdd_nightly))]
use super::emit::Marker;
use super::{
    DiagnosticState,
    PolicyInputs,
    SlotClass,
    classify::CanonicalRoots,
    emit::RenderedWarning,
    message,
    model::Framework,
    resolution::emitted_attributes,
};
use crate::codegen::RstestResolution;

/// Turn the findings into channel-neutral warnings.
///
/// A finding can hold only for an evidenced slot, whose path is by definition
/// present; a missing slot therefore means the model and the stored inputs
/// disagree, and dropping the warning keeps the renderer total without a
/// panic.
pub(super) fn warnings(state: &DiagnosticState) -> Vec<RenderedWarning> {
    [
        harness_warning(state),
        attributes_warning(state),
        conflict_warning(state),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Build the W003 warning, spanned at the `attributes` path.
fn conflict_warning(state: &DiagnosticState) -> Option<RenderedWarning> {
    let conflict = state.findings.conflicting_frameworks?;
    let ident = state.slots.attributes.as_ref()?;
    let matching_policy = canonical_policy_path(&state.roots, conflict.harness);
    let harness_needs_fixing = matches!(state.inputs.harness(), SlotClass::Evidenced(_));
    let attributes_recognized = matches!(state.inputs.attributes(), SlotClass::Recognized(_));
    Some(RenderedWarning {
        message: message::conflicting_selectors(&message::ConflictWording {
            harness: conflict.harness.display_name(),
            attributes: conflict.attributes.display_name(),
            attributes_recognized,
            matching_policy: &matching_policy,
            harness_needs_fixing,
        }),
        span: ident.span(),
        #[cfg(not(rstest_bdd_nightly))]
        marker: Marker::ConflictingHarnessAndPolicy,
    })
}

/// E003, spanned at the invocation that needs the dependency.
///
/// An unreadable Cargo state is a manifest failure and is reported elsewhere,
/// never as a missing dependency.
pub(super) fn rstest_error(rstest: &RstestResolution) -> Option<TokenStream2> {
    match rstest {
        RstestResolution::Missing => {
            let error = syn::Error::new(
                proc_macro2::Span::call_site(),
                message::missing_rstest_dependency(),
            );
            Some(error.into_compile_error())
        }
        RstestResolution::Resolved(_) | RstestResolution::Unreadable(_) => None,
    }
}

/// Build the errors this boundary must report, if any.
pub(super) fn errors(state: &DiagnosticState) -> Option<TokenStream2> {
    if state.findings.missing_executor {
        return executor_error(state);
    }
    if !state.findings.runtime_alias_with_harness {
        return None;
    }
    let ident = state.slots.harness.as_ref()?;
    let canonical = match state.inputs.harness() {
        SlotClass::Evidenced(framework) => Some(canonical_adapter_path(
            &state.roots,
            framework,
            &ident.to_string(),
        )),
        SlotClass::Absent | SlotClass::Recognized(_) | SlotClass::Foreign => None,
    };
    let error = syn::Error::new(
        ident.span(),
        message::runtime_alias_with_harness(canonical.as_deref()),
    );
    Some(error.into_compile_error())
}

/// Build the harness slot's warning, W002 taking the place of W001.
fn harness_warning(state: &DiagnosticState) -> Option<RenderedWarning> {
    let ident = state.slots.harness.as_ref()?;
    let SlotClass::Evidenced(framework) = state.inputs.harness() else {
        return None;
    };
    let written = ident.to_string();
    let canonical_harness = canonical_adapter_path(&state.roots, framework, &written);
    let canonicalized = state
        .inputs
        .with_harness(SlotClass::Recognized(framework.into()));
    let dropped = lost_attributes(state.inputs, canonicalized);
    let message = if state.findings.missing_attribute_policy {
        let canonical_policy = canonical_policy_path(&state.roots, framework);
        message::missing_attribute_policy(&canonical_harness, &canonical_policy, &dropped)
    } else {
        message::unrecognized_adapter_path(&written, &canonical_harness, &dropped)
    };
    #[cfg(not(rstest_bdd_nightly))]
    let marker = if state.findings.missing_attribute_policy {
        Marker::MissingAttributePolicy
    } else {
        Marker::UnrecognizedAdapterPath
    };
    Some(RenderedWarning {
        message,
        span: ident.span(),
        #[cfg(not(rstest_bdd_nightly))]
        marker,
    })
}

/// Build the attributes slot's warning, which is always W001.
fn attributes_warning(state: &DiagnosticState) -> Option<RenderedWarning> {
    let ident = state.slots.attributes.as_ref()?;
    let SlotClass::Evidenced(framework) = state.inputs.attributes() else {
        return None;
    };
    let written = ident.to_string();
    let canonical = canonical_adapter_path(&state.roots, framework, &written);
    let canonicalized = state
        .inputs
        .with_attributes(SlotClass::Recognized(framework.into()));
    let dropped = lost_attributes(state.inputs, canonicalized);
    Some(RenderedWarning {
        message: message::unrecognized_adapter_path(&written, &canonical, &dropped),
        span: ident.span(),
        #[cfg(not(rstest_bdd_nightly))]
        marker: Marker::UnrecognizedAdapterPath,
    })
}

/// The attributes the canonical spelling adds and the actual expansion omits.
///
/// What the function carries is the generated set plus any framework attribute
/// the user wrote: the generator deduplicates against exactly `#[tokio::test]`
/// and `#[gpui::test]`, so those two can make the claim false. A `#[test]`
/// satisfies `rstest` but leaves the framework attribute genuinely absent, so
/// it must not silence the warning (decision D31).
fn lost_attributes(actual: PolicyInputs, canonical: PolicyInputs) -> Vec<&'static str> {
    let mut present = emitted_attributes(actual);
    present.tokio |= actual.has_tokio_test_attr();
    present.gpui |= actual.has_gpui_test_attr();
    emitted_attributes(canonical).difference(present)
}

/// A canonical adapter path rooted at the crate name the dependency has.
fn canonical_adapter_path(roots: &CanonicalRoots, framework: Framework, written: &str) -> String {
    format!("{}::{written}", roots.for_framework(framework))
}

/// A canonical attribute-policy path for one framework.
fn canonical_policy_path(roots: &CanonicalRoots, framework: Framework) -> String {
    format!(
        "{}::{}",
        roots.for_framework(framework),
        framework.attribute_policy_type()
    )
}

/// E001, spanned at the `attributes` path that adds no executor.
fn executor_error(state: &DiagnosticState) -> Option<TokenStream2> {
    let ident = state.slots.attributes.as_ref()?;
    let tokio_policy = canonical_policy_path(&state.roots, Framework::Tokio);
    let third_party = matches!(state.inputs.attributes(), SlotClass::Foreign);
    let error = syn::Error::new(
        ident.span(),
        message::missing_executor(&tokio_policy, third_party),
    );
    Some(error.into_compile_error())
}
