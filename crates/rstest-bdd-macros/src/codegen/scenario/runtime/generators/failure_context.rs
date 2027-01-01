//! Failure-context rendering for deferred step panics.
//!
//! The generated step loop reports the `ExecutionError` display as its prefix
//! and appends a localized source block identifying the failing step's line,
//! owning rule and scenario, outline example values, and authored keyword and
//! executed text. Each line is resolved through the shared Fluent catalogue at
//! the panic boundary, so the block is built only on failure and cannot affect
//! normal execution.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Labels and data needed to render one scenario's failure context.
#[derive(Debug, Clone, Copy)]
pub(in crate::codegen::scenario::runtime) struct FailureContextSpec<'a> {
    /// Name of the owning `Rule:`, when the scenario is rule-owned.
    pub(in crate::codegen::scenario::runtime) rule_name: Option<&'a str>,
    /// Rendered `header = "value"` pairs per outline case, in case order.
    pub(in crate::codegen::scenario::runtime) example_pairs: Option<&'a [String]>,
    /// Whether the scenario uses the outline case index.
    pub(in crate::codegen::scenario::runtime) has_case_index: bool,
}

/// Quote an optional string literal for the rule name.
fn optional_lit(value: Option<&str>) -> TokenStream2 {
    value.map_or_else(
        || quote! { ::core::option::Option::None },
        |text| {
            let lit = syn::LitStr::new(text, proc_macro2::Span::call_site());
            quote! { ::core::option::Option::Some(#lit) }
        },
    )
}

/// Quote the per-case example pair array, if present.
fn example_pairs_tokens(pairs: Option<&[String]>) -> TokenStream2 {
    pairs.map_or_else(
        || quote! { ::core::option::Option::None },
        |pairs| {
            let literals: Vec<syn::LitStr> = pairs
                .iter()
                .map(|pair| syn::LitStr::new(pair, proc_macro2::Span::call_site()))
                .collect();
            quote! { ::core::option::Option::Some(&[#(#literals),*] as &[&str]) }
        },
    )
}

/// Render one localized line through a Fluent message id and argument closure.
fn rendered_line(id: &str, args: &TokenStream2) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        {
            let rendered = #path::localization::message_with_args(#id, |args| {
                #args
            });
            context.push_str("\n  ");
            context.push_str(&rendered);
        }
    }
}

/// Emits the failure-context data constants and the
/// `__rstest_bdd_failure_context` helper used by the deferred panic.
pub(in crate::codegen::scenario::runtime) fn generate_failure_context(
    spec: FailureContextSpec<'_>,
) -> TokenStream2 {
    let rule_lit = optional_lit(spec.rule_name);
    let example_tokens = example_pairs_tokens(spec.example_pairs);
    let example_const = if spec.has_case_index {
        quote! {
            const __RSTEST_BDD_FAILURE_EXAMPLE_PAIRS: ::core::option::Option<&[&str]> = #example_tokens;
        }
    } else {
        TokenStream2::new()
    };

    let at_line = rendered_line(
        "failure-context-at",
        &quote! { args.set("location", location); },
    );
    let rule_line = rendered_line(
        "failure-context-rule",
        &quote! { args.set("rule", __rstest_bdd_rule.to_owned()); },
    );
    let scenario_line = rendered_line(
        "failure-context-scenario",
        &quote! { args.set("scenario", scenario_name.to_owned()); },
    );
    let example_line = rendered_line(
        "failure-context-example",
        &quote! { args.set("example", __rstest_bdd_pairs.to_owned()); },
    );
    let step_line = rendered_line(
        "failure-context-step",
        &quote! {
            args.set("keyword", __rstest_bdd_keyword.to_owned());
            args.set("step", __rstest_bdd_text.to_owned());
        },
    );

    let relative_note = rendered_line(
        "failure-context-docstring-relative",
        &quote! { args.set("path", feature_path.to_owned()); },
    );
    let path = crate::codegen::rstest_bdd_path();

    quote! {
        const __RSTEST_BDD_FAILURE_RULE_NAME: ::core::option::Option<&str> = #rule_lit;
        #example_const

        fn __rstest_bdd_diagnostic_line(
            step_line: ::core::option::Option<u32>,
            docstring_line: ::core::option::Option<u32>,
            is_argument_failure: bool,
        ) -> ::core::option::Option<u32> {
            if is_argument_failure { docstring_line.or(step_line) } else { step_line }
        }

        fn __rstest_bdd_is_argument_failure(error: &dyn ::core::any::Any) -> bool {
            matches!(
                error.downcast_ref::<#path::ExecutionError>(),
                ::core::option::Option::Some(#path::ExecutionError::HandlerFailed { error, .. })
                    if matches!(
                        error.as_ref(),
                        #path::StepError::DocStringDecode { .. }
                    )
            )
        }

        #[expect(
            clippy::too_many_arguments,
            reason = "generated failure-context helper bridges macro data to the localized rendering",
        )]
        fn __rstest_bdd_failure_context(
            feature_path: &str,
            step_line: ::core::option::Option<u32>,
            docstring_line: ::core::option::Option<u32>,
            is_argument_failure: bool,
            scenario_name: &str,
            step_sources: &[(&str, &str)],
            failing_index: usize,
            rule_name: ::core::option::Option<&str>,
            example_pairs: ::core::option::Option<&str>,
        ) -> ::std::string::String {
            let mut context = ::std::string::String::new();
            let __rstest_bdd_line = __rstest_bdd_diagnostic_line(step_line, docstring_line, is_argument_failure);
            if let ::core::option::Option::Some(line) = __rstest_bdd_line {
                let location = format!("{feature_path}:{line}");
                #at_line
            }
            if is_argument_failure {
                #relative_note
            }
            if let ::core::option::Option::Some(__rstest_bdd_rule) = rule_name {
                #rule_line
            }
            #scenario_line
            if let ::core::option::Option::Some(__rstest_bdd_pairs) = example_pairs {
                #example_line
            }
            let (__rstest_bdd_keyword, __rstest_bdd_text) = step_sources
                .get(failing_index)
                .copied()
                .unwrap_or(("", ""));
            #step_line
            context
        }
    }
}

/// Return the expression selecting the current outline case's example pairs.
pub(in crate::codegen::scenario::runtime) fn example_argument(
    spec: &FailureContextSpec<'_>,
) -> TokenStream2 {
    if spec.has_case_index {
        quote! {
            __RSTEST_BDD_FAILURE_EXAMPLE_PAIRS
                .and_then(|pairs| pairs.get(__rstest_bdd_case_idx).copied())
        }
    } else {
        quote! { ::core::option::Option::None }
    }
}
