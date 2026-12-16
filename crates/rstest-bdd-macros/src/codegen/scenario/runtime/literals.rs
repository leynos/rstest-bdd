//! Literal construction and the shared display-name binding.
//!
//! Scenario titles are rendered at macro-expansion time. This module turns the
//! prepared metadata into the literals embedded in generated tokens and emits
//! the one scoped `__rstest_bdd_scenario_name` binding that every assembly
//! path reads.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;

use super::{
    case_policy::CasePolicyLiterals,
    types::{ScenarioLiterals, ScenarioLiteralsInput},
};

/// Convert one tag list into string literals for generated tokens.
fn tag_literals(tags: &[String], span: Span) -> Vec<syn::LitStr> {
    tags.iter().map(|tag| syn::LitStr::new(tag, span)).collect()
}

/// Convert scenario metadata into literals embedded in generated test tokens.
///
/// A scenario with Examples carries one tag set, skip decision, and rendered
/// title per row; one without carries a single shared pair and the declaration
/// title alone.
pub(super) fn create_scenario_literals(input: ScenarioLiteralsInput<'_>) -> ScenarioLiterals {
    let span = Span::call_site();
    let feature_literal = syn::LitStr::new(input.feature_path.as_str(), span);
    let declaration_name_literal = syn::LitStr::new(input.scenario_name.as_str(), span);
    let scenario_line_literal = syn::LitInt::new(&input.scenario_line.to_string(), span);

    // The per-row tags, skip decisions, and rendered titles are all drawn from
    // the same `cases` slice, so the three literal arrays share one order and
    // the hidden case index selects a consistent quadruple.
    let case_policy = input.cases.map_or_else(
        || CasePolicyLiterals::Shared {
            tag_literals: tag_literals(input.tags, span),
            allow_literal: syn::LitBool::new(input.allow_skipped, span),
        },
        |cases| CasePolicyLiterals::PerCase {
            tag_literals: cases
                .iter()
                .map(|case| tag_literals(&case.tags, span))
                .collect(),
            allow_literals: cases
                .iter()
                .map(|case| syn::LitBool::new(case.allow_skipped, span))
                .collect(),
        },
    );
    // Emit the per-row name array only when at least one row's rendered title
    // differs from the declaration title. A placeholder-free outline renders
    // the declaration name unchanged for every row, so it needs no array and
    // binds that one literal directly.
    let display_name_literals = input.cases.and_then(|cases| {
        let declaration = input.scenario_name.as_str();
        let names: Vec<syn::LitStr> = cases
            .iter()
            .map(|case| syn::LitStr::new(&case.display_name, span))
            .collect();
        cases
            .iter()
            .any(|case| case.display_name != declaration)
            .then_some(names)
    });

    ScenarioLiterals {
        case_policy,
        feature_literal,
        declaration_name_literal,
        display_name_literals,
        scenario_line_literal,
    }
}

/// Emit the runtime display-name binding for one scenario.
///
/// Substitution happens at macro-expansion time, so the runtime never rewrites
/// a title. A regular scenario binds the declaration title directly; an
/// outline selects its row's rendered title from generated literals by the
/// hidden case index. Every assembly path exposes the same scoped
/// `__rstest_bdd_scenario_name` binding, so the step loops, report guard, skip
/// handler, harness metadata, and failure context cannot disagree.
pub(super) fn generate_scenario_name_binding(literals: &ScenarioLiterals) -> TokenStream2 {
    let declaration = &literals.declaration_name_literal;
    literals.display_name_literals.as_ref().map_or_else(
        || {
            quote! {
                let __rstest_bdd_scenario_name: &'static str = #declaration;
            }
        },
        |names| {
            quote! {
                const __RSTEST_BDD_SCENARIO_NAMES: &[&str] = &[#(#names),*];
                let __rstest_bdd_scenario_name: &'static str =
                    __RSTEST_BDD_SCENARIO_NAMES[__rstest_bdd_case_idx];
            }
        },
    )
}
