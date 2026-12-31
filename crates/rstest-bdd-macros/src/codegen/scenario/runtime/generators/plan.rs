//! Scenario plan emission: static step declarations and the lowered plan.
//!
//! A generated scenario test carries its steps as static data — keyword,
//! executed text, optional docstring, optional table — plus one optional
//! source line per step. The runtime bridge's `macro_plan` turns those
//! declarations into the owned `ScenarioPlan` the runner executes. This module
//! emits the declarations once per scenario shape, so the plan the runner runs
//! and the plan the precondition branch builds are the same shape.
//!
//! The plan is built inside the test body (or the harness body) rather than
//! as a `static`, because `ScenarioPlan` owns cloned strings and `ScenarioTags`
//! is a per-case value; only the borrowable step data is static.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::helpers::ProcessedStepTokens;

/// Declarations for a regular scenario's static steps and step scope.
///
/// The declarations are `const` items, so they are visible in the generated
/// function body after the policy bindings and can be borrowed by
/// `macro_plan`. `step_lines` is one `Option<u32>` token per step.
pub(in crate::codegen::scenario::runtime) fn generate_regular_plan_declarations(
    keyword_tokens: &[TokenStream2],
    values: &[TokenStream2],
    docstrings: &[TokenStream2],
    tables: &[TokenStream2],
    step_lines: &[TokenStream2],
    step_sources: &[TokenStream2],
    scope: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[#(#step_lines),*];
        const __RSTEST_BDD_STEPS: &[
            (#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>)
        ] = &[#((#keyword_tokens, #values, #docstrings, #tables)),*];
        const __RSTEST_BDD_STEP_SOURCES: &[(&str, &str)] = &[#(#step_sources),*];
    }
}

/// Declarations for an outline's per-row step arrays and step scope.
///
/// Each row's step table is a `const` slice; the hidden case index selects
/// the row at runtime. `step_sources` is the per-row authored
/// `(keyword, text)` table the failure context reads, kept as a `const` so it
/// can be borrowed by `FailureReporting`.
pub(in crate::codegen::scenario::runtime) fn generate_outline_plan_declarations(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
    scope: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let rows: Vec<TokenStream2> = all_rows_steps
        .iter()
        .map(|steps| {
            let ProcessedStepTokens {
                keyword_tokens,
                values,
                docstrings,
                tables,
                ..
            } = steps;
            quote! { &[#((#keyword_tokens, #values, #docstrings, #tables)),*] }
        })
        .collect();
    let sources: Vec<TokenStream2> = all_rows_steps
        .iter()
        .map(|steps| {
            let step_sources = &steps.step_sources;
            quote! { &[#(#step_sources),*] as &[(&str, &str)] }
        })
        .collect();
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        const __RSTEST_BDD_STEP_LINES: &[Option<u32>] = &[#(#step_lines),*];
        const __RSTEST_BDD_ALL_STEP_SOURCES: &[&[(&str, &str)]] = &[#(#sources),*];
        const __RSTEST_BDD_ALL_STEPS: &[
            &[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>)]
        ] = &[#(#rows),*];
    }
}

/// Binds the selected row's step slice and authored sources for an outline.
pub(in crate::codegen::scenario::runtime) fn generate_outline_row_binding() -> TokenStream2 {
    quote! {
        let __rstest_bdd_steps = __RSTEST_BDD_ALL_STEPS[__rstest_bdd_case_idx];
        let __rstest_bdd_step_sources = __RSTEST_BDD_ALL_STEP_SOURCES[__rstest_bdd_case_idx];
    }
}

/// Binds the regular scenario's declared steps and authored sources.
pub(in crate::codegen::scenario::runtime) fn generate_regular_row_binding() -> TokenStream2 {
    quote! {
        let __rstest_bdd_steps = __RSTEST_BDD_STEPS;
        let __rstest_bdd_step_sources = __RSTEST_BDD_STEP_SOURCES;
    }
}

/// Declarations for the failure-context reporting data.
///
/// Outline example pairs are a per-case array indexed by the hidden case
/// index, so they are declared once as a `const` and selected in the body. A
/// regular scenario has no example pairs and emits nothing.
pub(in crate::codegen::scenario::runtime) fn generate_reporting_declarations(
    example_pairs: Option<&[String]>,
) -> TokenStream2 {
    example_pairs.map_or_else(TokenStream2::new, |pairs| {
        let literals: Vec<syn::LitStr> = pairs
            .iter()
            .map(|pair| syn::LitStr::new(pair, proc_macro2::Span::call_site()))
            .collect();
        quote! {
            const __RSTEST_BDD_EXAMPLE_PAIRS: &[&str] = &[#(#literals),*];
        }
    })
}

/// Build the `FailureReporting` value for one generated scenario case.
///
/// A regular scenario has no example pairs; an outline selects its row's
/// rendered pairs by the hidden case index. Both read the selected row's
/// authored step sources from `__rstest_bdd_step_sources`.
pub(in crate::codegen::scenario::runtime) fn generate_reporting_binding(
    rule_name: Option<&str>,
    has_example_pairs: bool,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let rule = optional_lit(rule_name);
    let example = if has_example_pairs {
        quote! {
            ::core::option::Option::Some(__RSTEST_BDD_EXAMPLE_PAIRS[__rstest_bdd_case_idx])
        }
    } else {
        quote! { ::core::option::Option::None }
    };
    quote! {
        let __rstest_bdd_reporting = #path::__macro_support::FailureReporting {
            rule_name: #rule,
            example_pairs: #example,
            step_sources: __rstest_bdd_step_sources,
        };
    }
}

/// Quote an optional string literal.
fn optional_lit(value: Option<&str>) -> TokenStream2 {
    value.map_or_else(
        || quote! { ::core::option::Option::None },
        |text| {
            let lit = syn::LitStr::new(text, proc_macro2::Span::call_site());
            quote! { ::core::option::Option::Some(#lit) }
        },
    )
}

/// Build the lowered plan from the static declarations.
///
/// The plan is the single value the runner executes, the precondition branch
/// hands over on rejection, and the conversion validates against, so it is
/// built once per generated test body.
pub(in crate::codegen::scenario::runtime) fn generate_plan_binding() -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        let __rstest_bdd_plan: #path::runner::ScenarioPlan =
            #path::__macro_support::macro_plan(
                __rstest_bdd_scenario_name,
                __RSTEST_BDD_FEATURE_PATH,
                __RSTEST_BDD_SCENARIO_LINE,
                __RSTEST_BDD_STEP_SCOPE,
                &__rstest_bdd_tags,
                __rstest_bdd_allow_skipped,
                __rstest_bdd_steps,
                __RSTEST_BDD_STEP_LINES,
            );
    }
}
