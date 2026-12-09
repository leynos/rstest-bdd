//! Test-attribute policy resolution for generated scenario tests.
//!
//! This module implements the ADR-0008 precedence chain that selects which
//! framework test attributes are emitted alongside the resolved `rstest`
//! attribute for each generated test function:
//!
//! 1. An explicit `attributes = …` path supplied to the `#[scenario]` or `#[scenarios]` macro takes
//!    highest precedence.
//! 2. A `harness = …` path is consulted next; first-party adapter types (`TokioHarness`,
//!    `GpuiHarness`) are recognized by `codegen::policy_diagnostics`'s classifier.
//! 3. The `RuntimeMode` derived from `runtime = …` or the macro's defaults provides the final
//!    fallback.
//!
//! The production surface is [`generate_test_attrs_with_boundary`] and
//! [`TestAttrPolicy`].
//! Existing user attributes (`#[tokio::test]`, `#[gpui::test]`) are
//! detected so that generated output does not duplicate them.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{RuntimeMode, TestAttributeHint};
use crate::codegen::{
    RstestResolution,
    SlotClass,
    classify_harness_path,
    classify_policy_path,
    default_resolver,
    selected_hint,
};

/// Returns `true` when `attr` is exactly `<crate_name>::<fn_name>`.
fn is_two_segment_attr(attr: &syn::Attribute, crate_name: &str, fn_name: &str) -> bool {
    let mut segments = attr.path().segments.iter();
    let Some(first) = segments.next() else {
        return false;
    };
    let Some(second) = segments.next() else {
        return false;
    };
    segments.next().is_none() && first.ident == crate_name && second.ident == fn_name
}

/// Provides the internal `is_tokio_test_attr` operation.
pub(crate) fn is_tokio_test_attr(attr: &syn::Attribute) -> bool {
    is_two_segment_attr(attr, "tokio", "test")
}

/// Provides the internal `is_gpui_test_attr` operation.
pub(crate) fn is_gpui_test_attr(attr: &syn::Attribute) -> bool {
    is_two_segment_attr(attr, "gpui", "test")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Documents the internal `PolicyAttribute` item.
enum PolicyAttribute {
    /// Represents the internal validation outcome.
    Rstest,
    /// Represents the internal validation outcome.
    TokioCurrentThread,
    /// Represents the internal validation outcome.
    GpuiTest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Documents the internal `ResolvedAttributePolicy` item.
enum ResolvedAttributePolicy {
    /// Represents the internal validation outcome.
    Default,
    /// Represents the internal validation outcome.
    TokioCurrentThread,
    /// Represents the internal validation outcome.
    Gpui,
}

impl ResolvedAttributePolicy {
    /// Provides the internal `test_attributes` operation.
    fn test_attributes(self) -> &'static [PolicyAttribute] {
        const DEFAULT: [PolicyAttribute; 1] = [PolicyAttribute::Rstest];
        const TOKIO: [PolicyAttribute; 2] =
            [PolicyAttribute::Rstest, PolicyAttribute::TokioCurrentThread];
        const GPUI: [PolicyAttribute; 2] = [PolicyAttribute::Rstest, PolicyAttribute::GpuiTest];

        match self {
            Self::Default => &DEFAULT,
            Self::TokioCurrentThread => &TOKIO,
            Self::Gpui => &GPUI,
        }
    }
}

/// Policy-resolution inputs bundled for ADR-0008 precedence.
pub(super) struct TestAttrPolicy<'a> {
    /// Attribute-resolution fallback `RuntimeMode` used when no higher-priority
    /// harness or explicit attribute policy path resolves a `TestAttributeHint`.
    pub(super) runtime: RuntimeMode,
    /// User-supplied harness type path, such as
    /// `rstest_bdd_harness_tokio::TokioHarness`.
    pub(super) harness: Option<&'a syn::Path>,
    /// Explicit attribute policy path supplied by the macro caller; this has
    /// the highest ADR-0008 precedence when present.
    pub(super) attributes: Option<&'a syn::Path>,
}

/// Provides the internal `resolve_attribute_policy` operation.
///
/// Classification and the precedence ladder both live in
/// `codegen::policy_diagnostics`, so the hint a diagnostic reasons about is by
/// construction the hint the generated test is built with.
fn resolve_attribute_policy(policy: &TestAttrPolicy<'_>) -> ResolvedAttributePolicy {
    let resolver = default_resolver();
    // Generation stays total: a failed Cargo read leaves the slot unrecognized
    // and the boundary reports the manifest error instead of generating.
    let harness = policy.harness.map_or(SlotClass::Absent, |path| {
        classify_harness_path(path, resolver).unwrap_or(SlotClass::Foreign)
    });
    let attributes = policy.attributes.map_or(SlotClass::Absent, |path| {
        classify_policy_path(path, resolver).unwrap_or(SlotClass::Foreign)
    });
    let hint = selected_hint(harness, attributes, policy.runtime);
    match hint {
        TestAttributeHint::RstestOnly => ResolvedAttributePolicy::Default,
        TestAttributeHint::RstestWithTokioCurrentThread => {
            ResolvedAttributePolicy::TokioCurrentThread
        }
        TestAttributeHint::RstestWithGpuiTest => ResolvedAttributePolicy::Gpui,
    }
}

/// Generated test attributes and their effect on the function boundary.
pub(super) struct GeneratedTestAttrs {
    /// Stores the internal `tokens` value.
    pub(super) tokens: TokenStream2,
    /// Stores the internal `uses_gpui_boundary` value.
    pub(super) uses_gpui_boundary: bool,
}

/// Provides the internal `render_policy_attribute` operation.
///
/// The `rstest` path comes from the consuming manifest, so a renamed
/// dependency is addressed by the name the consumer gave it. The framework
/// attributes that follow stay canonical: they belong to the first-party
/// adapter crates whose policy selected them.
fn render_policy_attribute(attribute: PolicyAttribute, rstest: &RstestResolution) -> TokenStream2 {
    match attribute {
        PolicyAttribute::Rstest => rstest.attribute(),
        PolicyAttribute::TokioCurrentThread => quote! {
            #[tokio::test(flavor = "current_thread")]
        },
        PolicyAttribute::GpuiTest => quote! { #[gpui::test] },
    }
}

/// Generates framework test attributes for focused policy unit tests.
///
/// The emitted `TokenStream2` always includes the resolved `rstest` attribute,
/// then layers any Tokio or GPUI test attribute selected by explicit `attributes`,
/// first-party `harness`, or `RuntimeMode` fallback precedence. Existing user
/// attributes are inspected so generated output does not duplicate
/// `#[tokio::test]` or `#[gpui::test]`, and Tokio attributes are omitted for
/// synchronous test signatures.
///
/// # Examples
///
/// ```rust,ignore
/// let tokens = generate_test_attrs(
///     &[],
///     &TestAttrPolicy {
///         runtime: RuntimeMode::TokioCurrentThread,
///         harness: None,
///         attributes: None,
///     },
///     true,
/// );
///
/// assert!(tokens.to_string().contains("tokio :: test"));
/// ```
#[cfg(test)]
pub(super) fn generate_test_attrs(
    attrs: &[syn::Attribute],
    policy: &TestAttrPolicy<'_>,
    is_async: bool,
) -> TokenStream2 {
    // These tests render attributes for inspection and never compile the
    // result against a consumer, so the test resolver's canonical answer is
    // what they describe; production always passes the boundary's read.
    let rstest = RstestResolution::read(default_resolver());
    generate_test_attrs_with_boundary(attrs, policy, is_async, &rstest).tokens
}

/// Generates test attributes and reports whether GPUI owns the test boundary.
///
/// Policy resolution is deliberately shared between both outputs because it
/// may allocate path-segment strings for external policy resolvers.
pub(super) fn generate_test_attrs_with_boundary(
    attrs: &[syn::Attribute],
    policy: &TestAttrPolicy<'_>,
    is_async: bool,
    rstest: &RstestResolution,
) -> GeneratedTestAttrs {
    // Match only tokio::test to avoid false positives like #[test] or #[test_case].
    let has_tokio_test = attrs.iter().any(is_tokio_test_attr);
    let has_gpui_test = attrs.iter().any(is_gpui_test_attr);
    let resolved_policy = resolve_attribute_policy(policy);

    let generated_attrs: Vec<_> = resolved_policy
        .test_attributes()
        .iter()
        .copied()
        .filter_map(|attribute| match attribute {
            // Tokio test attributes require async test signatures.
            PolicyAttribute::TokioCurrentThread if !is_async || has_tokio_test => None,
            PolicyAttribute::GpuiTest if has_gpui_test => None,
            _ => Some(render_policy_attribute(attribute, rstest)),
        })
        .collect();

    let tokens = if generated_attrs.is_empty() {
        rstest.attribute()
    } else {
        quote! {
            #(#generated_attrs)*
        }
    };
    GeneratedTestAttrs {
        tokens,
        uses_gpui_boundary: has_gpui_test || resolved_policy == ResolvedAttributePolicy::Gpui,
    }
}
