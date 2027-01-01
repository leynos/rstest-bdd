//! Scenario plan emission: static step declarations and the lowered plan.
//!
//! A generated scenario test carries its steps as static five-tuple rows —
//! keyword, executed text, optional docstring, optional table, and the step's
//! optional source line. The runtime bridge's `macro_plan` turns a
//! `MacroPlanSpec` over those rows into the owned `ScenarioPlan` the runner
//! executes. This module emits the declarations once per scenario shape, so
//! the plan the runner runs and the plan the precondition branch builds are
//! the same shape.
//!
//! The plan is built inside the test body (or the harness body) rather than
//! as a `static`, because `ScenarioPlan` owns cloned strings and `ScenarioTags`
//! is a per-case value; only the borrowable step data is static.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::{helpers::ProcessedStepTokens, runtime::types::ProcessedSteps};

/// Declarations for a regular scenario's static steps and step scope.
///
/// The declarations are `const` items, so they are visible in the generated
/// function body after the policy bindings and can be borrowed by
/// `macro_plan`. Each step's `Option<u32>` line is folded into the five-tuple
/// row that `MacroStepMetadata` names.
pub(in crate::codegen::scenario::runtime) fn generate_regular_plan_declarations(
    steps: &ProcessedSteps,
    scope: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let ProcessedSteps {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_lines,
        step_sources,
    } = steps;
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        const __RSTEST_BDD_STEPS: &[
            (#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>, Option<u32>)
        ] = &[#((#keyword_tokens, #values, #docstrings, #tables, #step_lines)),*];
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
            quote! {
                &[#((#keyword_tokens, #values, #docstrings, #tables, #step_lines)),*]
            }
        })
        .collect();
    let sources: Vec<TokenStream2> = all_rows_steps
        .iter()
        .map(|steps| {
            let step_sources = &steps.step_sources;
            quote! { &[#(#step_sources),*] }
        })
        .collect();
    quote! {
        const __RSTEST_BDD_STEP_SCOPE: #path::StepScope = #scope;
        const __RSTEST_BDD_ALL_STEP_SOURCES: &[&[(&str, &str)]] = &[#(#sources),*];
        const __RSTEST_BDD_ALL_STEPS: &[
            &[(#path::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>, Option<u32>)]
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
            #path::__macro_support::macro_plan(#path::__macro_support::MacroPlanSpec {
                scenario_name: __rstest_bdd_scenario_name,
                feature_path: __RSTEST_BDD_FEATURE_PATH,
                scenario_line: __RSTEST_BDD_SCENARIO_LINE,
                scope: __RSTEST_BDD_STEP_SCOPE,
                tags: &__rstest_bdd_tags,
                allow_skipped: __rstest_bdd_allow_skipped,
                steps: __rstest_bdd_steps,
            });
    }
}
