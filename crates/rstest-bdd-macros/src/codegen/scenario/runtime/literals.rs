//! Literal construction and the shared display-name binding.
//!
//! Scenario titles are rendered at macro-expansion time. This module turns the
//! prepared metadata into the literals embedded in generated tokens and emits
//! the one scoped `__rstest_bdd_scenario_name` binding that every assembly
//! path reads.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;

use super::types::{ScenarioLiterals, ScenarioLiteralsInput};

/// Convert scenario metadata into literals embedded in generated test tokens.
pub(super) fn create_scenario_literals(input: ScenarioLiteralsInput<'_>) -> ScenarioLiterals {
    let span = Span::call_site();
    let allow_literal = syn::LitBool::new(input.allow_skipped, span);
    let feature_literal = syn::LitStr::new(input.feature_path.as_str(), span);
    let declaration_name_literal = syn::LitStr::new(input.scenario_name.as_str(), span);
    let display_name_literals = input.display_names.map(|names| {
        names
            .iter()
            .map(|name| syn::LitStr::new(name, span))
            .collect()
    });
    let scenario_line_literal = syn::LitInt::new(&input.scenario_line.to_string(), span);
    let tag_literals = input
        .tags
        .iter()
        .map(|tag| syn::LitStr::new(tag, span))
        .collect();

    ScenarioLiterals {
        allow_literal,
        feature_literal,
        declaration_name_literal,
        display_name_literals,
        scenario_line_literal,
        tag_literals,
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
