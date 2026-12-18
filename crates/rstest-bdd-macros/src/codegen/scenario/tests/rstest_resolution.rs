//! Tests pinning the resolved `rstest` path in generated attributes.
//!
//! A consumer may rename its `rstest` dependency, so the attribute every
//! generated scenario test carries must address the name the consuming
//! manifest gave it. These tests exercise the resolution directly for each
//! policy shape — default, Tokio, GPUI, third-party fallback and an
//! already-attributed function — and then once through shared scenario
//! generation, so the boundary's single read is the path the item uses.

use proc_macro2::{Ident, Span};

use super::{
    FeaturePath,
    RuntimeMode,
    ScenarioConfig,
    ScenarioName,
    ScenarioReturnKind,
    blank,
    generate_scenario_code,
    generate_test_attrs_with_boundary,
    test_attrs::TestAttrPolicy,
};
use crate::codegen::{
    CrateResolver,
    ResolveError,
    RstestResolution,
    ScenarioFacts,
    ScenarioRequest,
    SharedPolicyDiagnostics,
    UserAttributes,
};

/// The root a consumer gave its renamed `rstest` dependency.
const RENAMED_ROOT: &str = "my_rstest";

/// The renamed resolution every renderer test supplies.
fn renamed() -> RstestResolution {
    RstestResolution::Resolved(Ident::new(RENAMED_ROOT, Span::call_site()))
}

/// Render one attribute set against the renamed resolution.
fn render(policy: &TestAttrPolicy<'_>, is_async: bool) -> String {
    generate_test_attrs_with_boundary(&[], policy, is_async, &renamed())
        .tokens
        .to_string()
}

/// A policy with no harness or explicit attributes.
fn default_policy<'a>() -> TestAttrPolicy<'a> {
    TestAttrPolicy {
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: None,
    }
}

/// Assert `first` leads the rendered output and `second` follows it.
fn assert_leads_with(rendered: &str, first: &str, second: &str) {
    let Some(remainder) = rendered.strip_prefix(first) else {
        panic!("`{first}` must lead the attribute set, got: {rendered}");
    };
    assert!(
        remainder.contains(second),
        "`{second}` must follow `{first}`, got: {rendered}"
    );
}

#[test]
fn the_default_policy_addresses_the_resolved_root() {
    let rendered = render(&default_policy(), false);
    assert_eq!(
        rendered, "# [my_rstest :: rstest]",
        "the default policy must emit the consumer's `rstest` path, got: {rendered}"
    );
}

/// A first-party policy whose attributes must keep `rstest` first.
#[derive(Clone, Copy)]
enum FirstPartyPolicy {
    /// The canonical Tokio harness path.
    Tokio,
    /// The canonical GPUI policy path.
    Gpui,
}

impl FirstPartyPolicy {
    /// The harness path this policy selects, if it is harness-led.
    fn harness(self) -> Option<syn::Path> {
        match self {
            Self::Tokio => Some(syn::parse_quote!(rstest_bdd_harness_tokio::TokioHarness)),
            Self::Gpui => None,
        }
    }

    /// The explicit attribute-policy path this policy selects, if any.
    fn attributes(self) -> Option<syn::Path> {
        match self {
            Self::Tokio => None,
            Self::Gpui => Some(syn::parse_quote!(
                rstest_bdd_harness_gpui::GpuiAttributePolicy
            )),
        }
    }

    /// Whether the selected policy needs an async test signature.
    fn is_async(self) -> bool { matches!(self, Self::Tokio) }

    /// The framework attribute the selected policy adds after `rstest`.
    fn framework_attribute(self) -> &'static str {
        match self {
            Self::Tokio => "tokio :: test",
            Self::Gpui => "gpui :: test",
        }
    }
}

#[rstest::rstest]
#[case::tokio(FirstPartyPolicy::Tokio)]
#[case::gpui(FirstPartyPolicy::Gpui)]
fn the_first_party_policy_keeps_the_resolved_rstest_first(#[case] selected: FirstPartyPolicy) {
    let harness = selected.harness();
    let attributes = selected.attributes();
    let policy = TestAttrPolicy {
        runtime: RuntimeMode::Sync,
        harness: harness.as_ref(),
        attributes: attributes.as_ref(),
    };
    let rendered = render(&policy, selected.is_async());
    assert_leads_with(
        &rendered,
        "# [my_rstest :: rstest]",
        selected.framework_attribute(),
    );
}

#[test]
fn a_third_party_policy_falls_back_to_the_resolved_rstest() {
    let attributes: syn::Path = syn::parse_quote!(third_party::Policy);
    let policy = TestAttrPolicy {
        runtime: RuntimeMode::Sync,
        harness: None,
        attributes: Some(&attributes),
    };
    let rendered = render(&policy, false);
    assert_eq!(
        rendered, "# [my_rstest :: rstest]",
        "an unrecognized policy must still address the consumer's `rstest`, got: {rendered}"
    );
}

#[test]
fn an_existing_tokio_attribute_does_not_duplicate_the_framework_attribute() {
    let attrs: Vec<syn::Attribute> = vec![syn::parse_quote!(#[tokio::test])];
    let harness: syn::Path = syn::parse_quote!(rstest_bdd_harness_tokio::TokioHarness);
    let policy = TestAttrPolicy {
        runtime: RuntimeMode::Sync,
        harness: Some(&harness),
        attributes: None,
    };
    let rendered = generate_test_attrs_with_boundary(&attrs, &policy, true, &renamed())
        .tokens
        .to_string();

    assert!(
        !rendered.contains("tokio :: test"),
        "an existing `#[tokio::test]` must not be duplicated, got: {rendered}"
    );
    assert!(
        rendered.contains("# [my_rstest :: rstest]"),
        "deduplication must not drop the resolved `rstest` attribute, got: {rendered}"
    );
}

/// A resolver that renames `rstest` and answers every other package too.
struct RenamedRstestResolver;

impl CrateResolver for RenamedRstestResolver {
    fn resolved_root(&self, package: &str) -> Result<Option<Ident>, ResolveError> {
        let root = if package == crate::codegen::rstest::RSTEST_PACKAGE {
            Ident::new(RENAMED_ROOT, Span::call_site())
        } else {
            Ident::new("tok", Span::call_site())
        };
        Ok(Some(root))
    }

    fn is_direct_dependency(&self, _: &str) -> Result<bool, ResolveError> { Ok(true) }
}

/// The renamed resolver shared by the boundary test.
static RENAMED: RenamedRstestResolver = RenamedRstestResolver;

#[test]
fn shared_scenario_generation_uses_the_boundary_resolution() {
    let resolutions = SharedPolicyDiagnostics::for_scenario_with(
        ScenarioRequest {
            harness: None,
            attributes: None,
            facts: ScenarioFacts {
                is_async: false,
                attributes: UserAttributes::default(),
            },
        },
        &RENAMED,
    );
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn renamed_rstest_scenario());
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/renamed.feature".to_owned()),
        scenario_name: ScenarioName::new("renamed dependency".to_owned()),
        rule_name: None,
        steps: vec![blank()],
        step_lines: vec![Some(1)],
        examples: None,
        line: 1,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: None,
        attributes: None,
        skip_unless: None,
        is_callable: false,
        resolutions: Some(&resolutions),
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    let output = generate_scenario_code(
        &config,
        std::iter::empty(),
        std::iter::empty(),
        std::iter::empty(),
    )
    .to_string();

    assert!(
        output.contains("# [my_rstest :: rstest]"),
        "shared generation must use the boundary's resolved path: {output}"
    );
    assert!(
        !output.contains("# [rstest :: rstest]"),
        "shared generation must not fall back to the canonical path: {output}"
    );
}
