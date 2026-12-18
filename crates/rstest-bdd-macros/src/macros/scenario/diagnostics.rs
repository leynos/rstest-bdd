//! The facts the `#[scenario]` boundary hands to policy diagnostics.
//!
//! Gathering them here keeps `try_scenario` from growing and keeps the
//! `rstest` rule in one place.

use proc_macro2::TokenStream as TokenStream2;

use super::args::ScenarioArgs;

/// Build the diagnostics this `#[scenario]` expansion owns.
///
/// The macro cannot evaluate trait methods, so the function's signature and
/// attributes are all the evidence the decision has. An error replaces the
/// generated test, because `#[scenario]` always generates exactly one.
///
/// Warnings are returned, not emitted: the caller emits them only after the
/// boundary's last fallible step succeeds, so a rejection cannot be
/// accompanied by a warning on either channel.
pub(super) fn build_scenario_diagnostics(
    args: &ScenarioArgs,
    item_fn: &syn::ItemFn,
) -> std::result::Result<(crate::codegen::SharedPolicyDiagnostics, TokenStream2), TokenStream2> {
    let request = scenario_request(args, item_fn)?;
    finish_scenario_diagnostics(
        args,
        crate::codegen::SharedPolicyDiagnostics::for_scenario(request),
    )
}

/// Build diagnostics against an injected resolver.
///
/// Unit tests use this to reach manifest failures and adapter-resolution
/// answers without editing a real Cargo manifest; production supplies the
/// process-wide resolver through [`build_scenario_diagnostics`].
#[cfg(test)]
fn build_scenario_diagnostics_with(
    args: &ScenarioArgs,
    item_fn: &syn::ItemFn,
    resolver: &'static dyn crate::codegen::CrateResolver,
) -> std::result::Result<(crate::codegen::SharedPolicyDiagnostics, TokenStream2), TokenStream2> {
    let request = scenario_request(args, item_fn)?;
    finish_scenario_diagnostics(
        args,
        crate::codegen::SharedPolicyDiagnostics::for_scenario_with(request, resolver),
    )
}

/// Collect the facts a `#[scenario]` boundary contributes to diagnostics.
///
/// The async-plus-harness rejection predates the diagnostics and is an error,
/// so it must be decided before either channel speaks (decision D9).
fn scenario_request<'args>(
    args: &'args ScenarioArgs,
    item_fn: &syn::ItemFn,
) -> std::result::Result<crate::codegen::ScenarioRequest<'args>, TokenStream2> {
    let facts = crate::codegen::ScenarioFacts {
        is_async: item_fn.sig.asyncness.is_some(),
        attributes: crate::codegen::UserAttributes {
            has_executor: has_executor_attr(&item_fn.attrs),
            has_tokio_test: has_tokio_test_attr(&item_fn.attrs),
            has_gpui_test: has_gpui_test_attr(&item_fn.attrs),
        },
    };
    if facts.is_async && args.harness.is_some() {
        return Err(crate::codegen::scenario::reject_async_harness_error());
    }
    Ok(crate::codegen::ScenarioRequest {
        harness: args.harness.as_ref(),
        attributes: args.attributes.policy_path(),
        facts,
    })
}

/// Apply callable suppression and render the boundary's warnings.
fn finish_scenario_diagnostics(
    args: &ScenarioArgs,
    resolutions: crate::codegen::SharedPolicyDiagnostics,
) -> std::result::Result<(crate::codegen::SharedPolicyDiagnostics, TokenStream2), TokenStream2> {
    // Callable emission deliberately emits no test attribute, so findings that
    // reason about an inferred or required attribute cannot describe it.
    // Manifest failures and harness-path warnings remain meaningful.
    let resolutions = if args.attributes.is_callable() {
        resolutions.without_attribute_inference()
    } else {
        resolutions
    };
    if let Some(errors) = resolutions.errors() {
        return Err(errors);
    }
    let warnings = resolutions.warning_tokens();
    Ok((resolutions, warnings))
}

/// Whether a user-written attribute satisfies `rstest`'s asynchronous-test
/// rule.
///
/// `rstest` accepts an `async` test when it carries an explicit
/// `#[test_attr(...)]` or any attribute whose final path segment is `test`
/// (`rstest_macros` 0.26.1: `extract_test_attr` and `first_valid_test_attrs`).
/// Mirroring that rule exactly is what stops a diagnostic from rejecting a
/// program `rstest` accepts.
///
/// # Examples
///
/// ```rust,ignore
/// let attrs: Vec<syn::Attribute> = vec![syn::parse_quote!(#[tokio::test])];
/// assert!(has_executor_attr(&attrs));
/// ```
pub(super) fn has_executor_attr(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test_attr")
            || attr
                .path()
                .segments
                .last()
                .is_some_and(|segment| segment.ident == "test")
    })
}

/// Whether the user already wrote `#[tokio::test]`.
///
/// The generator deduplicates against this exact spelling, so it is the only
/// user attribute that can make a "`#[tokio::test]` was not applied" claim
/// false. `#[test]` satisfies `rstest` but is not a Tokio runtime.
///
/// # Examples
///
/// ```rust,ignore
/// let attrs: Vec<syn::Attribute> = vec![syn::parse_quote!(#[tokio::test])];
/// assert!(has_tokio_test_attr(&attrs));
/// ```
pub(super) fn has_tokio_test_attr(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .any(crate::codegen::scenario::test_attrs::is_tokio_test_attr)
}

/// Whether the user already wrote `#[gpui::test]`.
///
/// The generator deduplicates against this attribute and no other, so it is
/// the only user attribute that can make an "was not applied" claim false.
///
/// # Examples
///
/// ```rust,ignore
/// let attrs: Vec<syn::Attribute> = vec![syn::parse_quote!(#[gpui::test])];
/// assert!(has_gpui_test_attr(&attrs));
/// ```
pub(super) fn has_gpui_test_attr(attrs: &[syn::Attribute]) -> bool {
    // Reuse the generator's predicate, so the deduplication this suppresses a
    // claim for is by construction the deduplication that will happen.
    attrs
        .iter()
        .any(crate::codegen::scenario::test_attrs::is_gpui_test_attr)
}

#[cfg(test)]
mod tests {
    //! Tests for the `rstest` executor-attribute rule and callable
    //! diagnostic suppression.

    use proc_macro2::{Ident, Span};
    use rstest::rstest;
    use syn::parse_quote;

    use super::{
        build_scenario_diagnostics,
        build_scenario_diagnostics_with,
        has_executor_attr,
        has_gpui_test_attr,
    };
    use crate::{
        codegen::{CrateResolver, ResolveError},
        macros::scenario::args::ScenarioArgs,
    };

    fn attrs(attribute: &str) -> Vec<syn::Attribute> {
        let source = format!("{attribute} fn example() {{}}");
        match syn::parse_str::<syn::ItemFn>(&source) {
            Ok(item) => item.attrs,
            Err(error) => panic!("{source} should parse: {error}"),
        }
    }

    #[rstest]
    #[case("#[gpui::test]", true)]
    #[case("#[gpui::test(flavor = \"current_thread\")]", true)]
    #[case("#[test]", true)]
    #[case("#[tokio::test]", true)]
    #[case("#[gpui::test]", true)]
    #[case("#[tokio::test(flavor = \"current_thread\")]", true)]
    #[case("#[test_attr(tokio::test)]", true)]
    #[case("#[test_case(1)]", false)]
    #[case("#[should_panic]", false)]
    #[case("#[serial]", false)]
    fn recognizes_an_executor_attribute(#[case] attribute: &str, #[case] expected: bool) {
        assert_eq!(
            has_executor_attr(&attrs(attribute)),
            expected,
            "{attribute} must be classified as an executor attribute: {expected}"
        );
    }

    #[rstest]
    #[case("#[gpui::test]", true)]
    #[case("#[gpui::test(flavor = \"current_thread\")]", true)]
    #[case("#[test]", false)]
    #[case("#[tokio::test]", false)]
    #[case("#[should_panic]", false)]
    fn recognizes_a_user_gpui_test(#[case] attribute: &str, #[case] expected: bool) {
        assert_eq!(
            has_gpui_test_attr(&attrs(attribute)),
            expected,
            "{attribute} GPUI-attribute classification must be {expected}"
        );
    }

    #[test]
    fn an_attribute_free_function_has_no_executor() {
        assert!(
            !has_executor_attr(&[]),
            "no attributes means no executor attribute"
        );
    }

    /// A resolver whose Cargo state cannot be read.
    struct UnreadableManifest;

    impl CrateResolver for UnreadableManifest {
        fn resolved_root(&self, package: &str) -> Result<Option<Ident>, ResolveError> {
            Err(ResolveError::new(package, "the manifest could not be read"))
        }

        fn is_direct_dependency(&self, package: &str) -> Result<bool, ResolveError> {
            Err(ResolveError::new(package, "the manifest could not be read"))
        }
    }

    static UNREADABLE_MANIFEST: UnreadableManifest = UnreadableManifest;

    /// A resolver that has adapter crates but no direct `rstest` dependency.
    struct MissingRstest;

    impl CrateResolver for MissingRstest {
        fn resolved_root(&self, package: &str) -> Result<Option<Ident>, ResolveError> {
            if package == crate::codegen::rstest::RSTEST_PACKAGE {
                Ok(None)
            } else {
                // Cargo package names carry hyphens; the generated identifier
                // replaces them with underscores, as `map_crate_answer` does.
                Ok(Some(Ident::new(
                    &package.replace('-', "_"),
                    Span::call_site(),
                )))
            }
        }

        fn is_direct_dependency(&self, _: &str) -> Result<bool, ResolveError> { Ok(true) }
    }

    static MISSING_RSTEST: MissingRstest = MissingRstest;

    /// Parse scenario arguments for diagnostics tests.
    fn scenario_args(source: proc_macro2::TokenStream) -> ScenarioArgs {
        syn::parse2(source).expect("scenario arguments should parse")
    }

    #[test]
    fn callable_diagnostics_drop_inferred_policy_but_keep_harness_path_finding() {
        let item: syn::ItemFn = parse_quote!(
            fn example() {}
        );
        let callable = scenario_args(quote::quote!(
            path = "tests/features/demo.feature",
            harness = alias::rstest_bdd_harness_gpui::GpuiHarness,
            attributes = []
        ));
        let (resolutions, warnings) = build_scenario_diagnostics(&callable, &item)
            .expect("callable diagnostics should build");

        assert!(
            !resolutions.findings().missing_attribute_policy,
            "callable emission must drop the inferred-attribute-policy finding"
        );
        assert!(
            resolutions.findings().slots.harness,
            "callable emission must keep the harness-path finding"
        );
        #[cfg(not(rstest_bdd_nightly))]
        {
            let rendered = warnings.to_string();
            assert!(
                rendered.contains("UnrecognizedAdapterPath"),
                "the harness-path warning must remain: {rendered}"
            );
            assert!(
                !rendered.contains("MissingAttributePolicy"),
                "the attribute-inference warning must be dropped: {rendered}"
            );
        }
        #[cfg(rstest_bdd_nightly)]
        assert!(
            warnings.is_empty(),
            "nightly carries no stable marker tokens"
        );

        let ordinary = scenario_args(quote::quote!(
            path = "tests/features/demo.feature",
            harness = alias::rstest_bdd_harness_gpui::GpuiHarness
        ));
        let (ordinary_resolutions, _) = build_scenario_diagnostics(&ordinary, &item)
            .expect("ordinary diagnostics should build");
        assert!(
            ordinary_resolutions.findings().missing_attribute_policy,
            "ordinary emission must keep the inferred-attribute-policy finding"
        );
    }

    #[test]
    fn callable_diagnostics_keep_manifest_failures() {
        let args = scenario_args(quote::quote!(
            path = "tests/features/demo.feature",
            attributes = []
        ));
        let item: syn::ItemFn = parse_quote!(
            fn example() {}
        );
        let error = build_scenario_diagnostics_with(&args, &item, &UNREADABLE_MANIFEST)
            .err()
            .expect("a manifest failure must survive callable suppression");
        let rendered = error.to_string();
        assert!(
            rendered.contains("cannot read the Cargo manifest"),
            "the manifest cause must remain: {rendered}"
        );
    }

    #[test]
    fn callable_diagnostics_suppress_the_missing_rstest_error_only_for_callable_emission() {
        let item: syn::ItemFn = parse_quote!(
            fn example() {}
        );
        let callable = scenario_args(quote::quote!(
            path = "tests/features/demo.feature",
            attributes = []
        ));
        let (callable_resolutions, _) =
            build_scenario_diagnostics_with(&callable, &item, &MISSING_RSTEST)
                .expect("callable emission emits no rstest attribute, so E003 must not fire");
        assert!(
            callable_resolutions.errors().is_none(),
            "a missing rstest dependency must not fail a callable expansion"
        );

        let ordinary = scenario_args(quote::quote!(path = "tests/features/demo.feature"));
        let error = build_scenario_diagnostics_with(&ordinary, &item, &MISSING_RSTEST)
            .err()
            .expect("ordinary emission still needs rstest");
        assert!(
            error.to_string().contains("rstest-bdd[E003]"),
            "ordinary emission must report the missing dependency: {error}"
        );
    }

    #[test]
    fn callable_diagnostics_keep_ordinary_items() {
        let args = scenario_args(quote::quote!(
            path = "tests/features/demo.feature",
            attributes = []
        ));
        let item: syn::ItemFn = parse_quote!(
            fn example() {}
        );
        let (resolutions, _) =
            build_scenario_diagnostics(&args, &item).expect("callable diagnostics should build");
        assert!(
            resolutions.errors().is_none(),
            "a plain callable scenario must not produce diagnostics errors"
        );
        assert!(
            !resolutions.findings().missing_attribute_policy,
            "a callable scenario without harness evidence has no policy finding"
        );
    }
}
