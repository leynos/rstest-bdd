//! Compile-time tag sets and skip policy for generated scenario cases.
//!
//! A scenario without Examples shares one tag set and one skip decision. A
//! scenario outline carries one pair per surviving Examples row, selected at
//! runtime by the hidden case index. Both shapes emit the same reporting
//! metadata type and never merge tag sets at runtime: the union of feature,
//! scenario, and Examples tags was computed during macro expansion.
//!
//! The selected tags flow through one binding into the report guard, its
//! bypassed-step record, and the skip record. Harness metadata receives the
//! same per-case tags, so adapters and in-process reporters agree about which
//! row ran.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Compile-time literals for the tag sets and skip decisions of one scenario.
#[derive(Debug)]
pub(super) enum CasePolicyLiterals {
    /// One tag set and skip decision shared by every generated case.
    Shared {
        /// Tags embedded in the reporting metadata.
        tag_literals: Vec<syn::LitStr>,
        /// Whether the scenario permits skipping.
        allow_literal: syn::LitBool,
    },
    /// One tag set and skip decision per Examples row, in case order.
    PerCase {
        /// Per-row tags embedded in the reporting metadata.
        tag_literals: Vec<Vec<syn::LitStr>>,
        /// Per-row skip decisions, in the same order.
        allow_literals: Vec<syn::LitBool>,
    },
}

/// Tokens that apply a [`CasePolicyLiterals`] to one generated test.
#[derive(Debug)]
pub(super) struct CasePolicyTokens {
    /// Item declarations emitted before the test body.
    pub(super) items: TokenStream2,
    /// Runtime bindings that select the current case's policy.
    pub(super) bindings: TokenStream2,
    /// Expression evaluating to the current case's reporting tags.
    pub(super) tags_expr: TokenStream2,
    /// Expression evaluating the current case's skip permission.
    ///
    /// A shared policy embeds its literal; a per-row policy indexes the
    /// generated decision array. The expression is valid wherever the hidden
    /// case index is in scope, including the harness precondition branch that
    /// runs before the runner closure.
    pub(super) allow_expr: TokenStream2,
    /// Expression evaluating to the tags supplied to harness metadata.
    pub(super) harness_tags_expr: TokenStream2,
}

/// Build the declarations, bindings, and tag expressions for a case policy.
pub(super) fn generate_case_policy(
    literals: &CasePolicyLiterals,
    path: &TokenStream2,
) -> CasePolicyTokens {
    match literals {
        CasePolicyLiterals::Shared {
            tag_literals,
            allow_literal,
        } => shared_case_policy(tag_literals, allow_literal, path),
        CasePolicyLiterals::PerCase {
            tag_literals,
            allow_literals,
        } => per_case_policy(tag_literals, allow_literals, path),
    }
}

/// Build tokens for a scenario whose cases share one tag set and policy.
fn shared_case_policy(
    tag_literals: &[syn::LitStr],
    allow_literal: &syn::LitBool,
    path: &TokenStream2,
) -> CasePolicyTokens {
    let items = quote! {
        static __RSTEST_BDD_SCENARIO_TAGS: std::sync::LazyLock<#path::reporting::ScenarioTags> =
            std::sync::LazyLock::new(|| {
                std::sync::Arc::<[String]>::from(vec![#(#tag_literals.to_string()),*])
            });
    };
    let bindings = quote! {
        let __rstest_bdd_allow_skipped: bool = #allow_literal;
    };
    CasePolicyTokens {
        items,
        bindings,
        tags_expr: quote! { __RSTEST_BDD_SCENARIO_TAGS.clone() },
        allow_expr: quote! { #allow_literal },
        harness_tags_expr: quote! { vec![#(#tag_literals.to_string()),*] },
    }
}

/// Build tokens that select one Examples row's tags and policy by case index.
fn per_case_policy(
    tag_literals: &[Vec<syn::LitStr>],
    allow_literals: &[syn::LitBool],
    path: &TokenStream2,
) -> CasePolicyTokens {
    let tag_sets = tag_literals.iter().map(|tags| {
        quote! {
            std::sync::Arc::<[String]>::from(vec![#(#tags.to_string()),*])
        }
    });
    let items = quote! {
        static __RSTEST_BDD_SCENARIO_TAGS_BY_CASE:
            std::sync::LazyLock<Vec<#path::reporting::ScenarioTags>> =
            std::sync::LazyLock::new(|| vec![#(#tag_sets),*]);
        const __RSTEST_BDD_ALLOW_SKIPPED_BY_CASE: &[bool] = &[#(#allow_literals),*];
    };
    let bindings = quote! {
        let __rstest_bdd_allow_skipped: bool =
            __RSTEST_BDD_ALLOW_SKIPPED_BY_CASE[__rstest_bdd_case_idx];
        let __rstest_bdd_scenario_tags: #path::reporting::ScenarioTags =
            __RSTEST_BDD_SCENARIO_TAGS_BY_CASE[__rstest_bdd_case_idx].clone();
    };
    CasePolicyTokens {
        items,
        bindings,
        // Cloned at each use: the precondition branch and the report guard
        // both name the row's tags, and `ScenarioTags` is an `Arc`.
        tags_expr: quote! { __rstest_bdd_scenario_tags.clone() },
        allow_expr: quote! { __RSTEST_BDD_ALLOW_SKIPPED_BY_CASE[__rstest_bdd_case_idx] },
        harness_tags_expr: quote! {
            __RSTEST_BDD_SCENARIO_TAGS_BY_CASE[__rstest_bdd_case_idx].to_vec()
        },
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for case-policy token generation.

    use proc_macro2::Span;
    use quote::quote;

    use super::{CasePolicyLiterals, generate_case_policy};

    fn literals(values: &[&str]) -> Vec<syn::LitStr> {
        values
            .iter()
            .map(|value| syn::LitStr::new(value, Span::call_site()))
            .collect()
    }

    #[test]
    fn shared_policy_emits_one_tag_set_and_decision() {
        let policy = CasePolicyLiterals::Shared {
            tag_literals: literals(&["@smoke"]),
            allow_literal: syn::LitBool::new(false, Span::call_site()),
        };

        let tokens = generate_case_policy(&policy, &quote!(::rstest_bdd));

        let items = tokens.items.to_string();
        assert!(
            items.contains("__RSTEST_BDD_SCENARIO_TAGS"),
            "shared policy should declare the scenario tags: {items}",
        );
        assert!(
            !items.contains("ALLOW_SKIPPED_BY_CASE"),
            "shared policy should not declare per-case arrays: {items}",
        );
        assert!(
            tokens.bindings.to_string().contains("false"),
            "shared policy should embed the skip decision",
        );
    }

    #[test]
    fn per_case_policy_selects_tags_and_decision_by_case_index() {
        let policy = CasePolicyLiterals::PerCase {
            tag_literals: vec![
                literals(&["@optional", "@allow_skipped"]),
                literals(&["@required"]),
            ],
            allow_literals: vec![
                syn::LitBool::new(true, Span::call_site()),
                syn::LitBool::new(false, Span::call_site()),
            ],
        };

        let tokens = generate_case_policy(&policy, &quote!(::rstest_bdd));

        let items = tokens.items.to_string();
        assert!(
            items.contains("__RSTEST_BDD_SCENARIO_TAGS_BY_CASE")
                && items.contains("__RSTEST_BDD_ALLOW_SKIPPED_BY_CASE"),
            "per-case policy should declare one tag set and decision per row: {items}",
        );
        let bindings = tokens.bindings.to_string();
        assert!(
            bindings.contains("__rstest_bdd_case_idx"),
            "per-case bindings must select by the hidden case index: {bindings}",
        );
        assert!(
            tokens.harness_tags_expr.to_string().contains("to_vec"),
            "harness metadata should receive the selected row's tags",
        );
    }
}
