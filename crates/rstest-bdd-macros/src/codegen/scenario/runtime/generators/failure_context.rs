//! Failure-context rendering for deferred step panics.
//!
//! The generated step loop reports the `ExecutionError` display as its prefix
//! and appends a localized source block identifying the failing step's line,
//! owning rule and scenario, outline example values, and authored keyword and
//! executed text. Each line is resolved through the shared Fluent catalogue at
//! the panic boundary, so the block is built only on failure and cannot affect
//! normal execution. A decoder failure reports both the owning step line and
//! the `DocString` opening line, while every other failure reports only the
//! step line.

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

/// Localized line renderers used by the generated failure-context helper.
struct FailureLines {
    /// The step location line.
    at: TokenStream2,
    /// The `DocString` opening location line for decoder failures.
    docstring_at: TokenStream2,
    /// The owning rule line.
    rule: TokenStream2,
    /// The scenario line.
    scenario: TokenStream2,
    /// The outline example line.
    example: TokenStream2,
    /// The authored keyword and executed text line.
    step: TokenStream2,
    /// The note about decoder-relative positions.
    relative_note: TokenStream2,
}

impl FailureLines {
    /// Build every localized line renderer the context block can emit.
    fn new() -> Self {
        Self {
            at: rendered_line(
                "failure-context-at",
                &quote! { args.set("location", location); },
            ),
            docstring_at: rendered_line(
                "failure-context-docstring-at",
                &quote! { args.set("location", location); },
            ),
            rule: rendered_line(
                "failure-context-rule",
                &quote! { args.set("rule", __rstest_bdd_rule.to_owned()); },
            ),
            scenario: rendered_line(
                "failure-context-scenario",
                &quote! { args.set("scenario", scenario_name.to_owned()); },
            ),
            example: rendered_line(
                "failure-context-example",
                &quote! { args.set("example", __rstest_bdd_pairs.to_owned()); },
            ),
            step: rendered_line(
                "failure-context-step",
                &quote! {
                    args.set("keyword", __rstest_bdd_keyword.to_owned());
                    args.set("step", __rstest_bdd_text.to_owned());
                },
            ),
            relative_note: rendered_line(
                "failure-context-docstring-relative",
                &quote! { args.set("path", feature_path.to_owned()); },
            ),
        }
    }
}

/// Tokens that push the location and decoder note lines into `context`.
fn location_lines(lines: &FailureLines) -> TokenStream2 {
    let FailureLines {
        at,
        docstring_at,
        relative_note,
        ..
    } = lines;
    quote! {
        let __rstest_bdd_line = if is_argument_failure {
            step_line.or(docstring_line)
        } else {
            step_line
        };
        if let ::core::option::Option::Some(line) = __rstest_bdd_line {
            let location = format!("{feature_path}:{line}");
            #at
        }
        let __rstest_bdd_docstring_line = if is_argument_failure && step_line.is_some() {
            docstring_line
        } else {
            ::core::option::Option::None
        };
        if let ::core::option::Option::Some(line) = __rstest_bdd_docstring_line {
            let location = format!("{feature_path}:{line}");
            #docstring_at
        }
        if is_argument_failure {
            #relative_note
        }
    }
}

/// Tokens defining the generated argument-failure detector.
fn argument_failure_helper() -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        fn __rstest_bdd_is_argument_failure(error: &dyn ::core::any::Any) -> bool {
            matches!(
                error.downcast_ref::<#path::ExecutionError>(),
                ::core::option::Option::Some(#path::ExecutionError::HandlerFailed { error, .. })
                    if matches!(error.as_ref(), #path::StepError::DocStringDecode { .. })
            )
        }
    }
}

/// Tokens defining the generated `__rstest_bdd_failure_context` helper.
fn context_helper(lines: &FailureLines) -> TokenStream2 {
    let FailureLines {
        rule,
        scenario,
        example,
        step,
        ..
    } = lines;
    let locations = location_lines(lines);
    quote! {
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
            #locations
            if let ::core::option::Option::Some(__rstest_bdd_rule) = rule_name {
                #rule
            }
            #scenario
            if let ::core::option::Option::Some(__rstest_bdd_pairs) = example_pairs {
                #example
            }
            let (__rstest_bdd_keyword, __rstest_bdd_text) = step_sources
                .get(failing_index)
                .copied()
                .unwrap_or(("", ""));
            #step
            context
        }
    }
}

/// Emits the failure-context data constants and the
/// `__rstest_bdd_failure_context` helper used by the deferred panic.
pub(in crate::codegen::scenario::runtime) fn generate_failure_context(
    spec: FailureContextSpec<'_>,
) -> TokenStream2 {
    let rule_lit = optional_lit(spec.rule_name);
    let example_const = if spec.has_case_index {
        let example_tokens = example_pairs_tokens(spec.example_pairs);
        quote! {
            const __RSTEST_BDD_FAILURE_EXAMPLE_PAIRS: ::core::option::Option<&[&str]> = #example_tokens;
        }
    } else {
        TokenStream2::new()
    };
    let lines = FailureLines::new();
    let argument_failure = argument_failure_helper();
    let context_helper = context_helper(&lines);
    quote! {
        const __RSTEST_BDD_FAILURE_RULE_NAME: ::core::option::Option<&str> = #rule_lit;
        #example_const
        #argument_failure
        #context_helper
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
