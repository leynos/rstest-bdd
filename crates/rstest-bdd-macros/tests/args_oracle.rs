//! Property test comparing the macro argument classifier with an independent
//! binding oracle for positional signatures.
//!
//! Both frontends share the binding derivation, but the macro classifier owns
//! the `syn`-adjacent parameter roles (`#[from]`, `DataTable`, `DocString`,
//! harness context, `#[step_args]`). This test drives the real
//! `extract_args` pipeline over generated positional signatures and checks
//! that placeholder claiming follows the decision table.

use std::collections::HashSet;

use proptest::prelude::*;
use rstest_bdd_patterns::step_pattern::compare_key;
use syn::parse_quote;

#[path = "../src/codegen/wrapper/args/mod.rs"]
#[expect(dead_code, reason = "test reuses only selected helpers")]
mod args_impl;

use args_impl::{Arg, extract_args};

/// Which parameter role a generated parameter plays.
#[derive(Debug, Clone, Copy)]
enum Role {
    /// A plain `name: Ty` parameter.
    Tier,
    /// A `#[from(name)]` parameter.
    Explicit,
    /// A harness context marker.
    Harness,
    /// A `datatable: Vec<Vec<String>>` parameter.
    DataTable,
    /// A `docstring: String` parameter.
    DocString,
}

/// Strategy generating a parameter: underscore run, base name, and role.
///
/// The base is filtered to a non-keyword identifier because the test parses
/// the parameter name with `syn::parse_str::<syn::Ident>`; a raw lower-case
/// generator could otherwise produce a reserved word such as `do`.
fn parameters() -> impl Strategy<Value = (usize, String, Role)> {
    (
        0usize..=3,
        "[a-z][a-z0-9]{0,4}".prop_filter("base must parse as a non-keyword identifier", |base| {
            syn::parse_str::<syn::Ident>(base).is_ok()
        }),
        prop::sample::select(vec![
            Role::Tier,
            Role::Explicit,
            Role::Harness,
            Role::DataTable,
            Role::DocString,
        ]),
    )
}

proptest! {
    #[test]
    fn macro_classifier_matches_the_shared_binding_rule(
        (underscores, base, role) in parameters(),
        placeholder_underscores in 0usize..=2,
        placeholder_base in "[a-z][a-z0-9]{0,4}",
    ) {
        let param = format!("{}{base}", "_".repeat(underscores));
        let placeholder = format!("{}{placeholder_base}", "_".repeat(placeholder_underscores));
        let pattern = format!("step {{{placeholder}}}");
        let name: syn::Ident = syn::parse_str(&param).expect("generated identifier");
        let func: syn::ItemFn = match role {
            Role::Tier => parse_quote!(fn step(#name: String) {}),
            Role::Explicit => parse_quote!(fn step(#[from(#name)] value: String) {}),
            Role::Harness => parse_quote!(fn step(#[harness_context] #name: Ctx) {}),
            Role::DataTable => parse_quote!(fn step(datatable: Vec<Vec<String>>) {}),
            Role::DocString => parse_quote!(fn step(docstring: String) {}),
        };
        let mut placeholders = HashSet::from([placeholder.clone()]);
        let mut func = func;
        let outcome = extract_args(&mut func, &mut placeholders);
        let expected_claims = match role {
            Role::Tier => compare_key(&param) == placeholder,
            Role::Explicit => param == placeholder,
            Role::Harness => false,
            Role::DataTable => placeholder == "datatable",
            Role::DocString => placeholder == "docstring",
        };
        let result = match outcome {
            Ok(extracted) => {
                prop_assert!(
                    expected_claims,
                    "macro accepted a signature the shared rule expects to leave unbound: pattern `{}` param `{}` role {:?}",
                    pattern,
                    param,
                    role
                );
                extracted
            }
            Err(err) => {
                prop_assert!(
                    !expected_claims,
                    "macro rejected a signature the shared rule expects to bind: {}",
                    err
                );
                prop_assert!(
                    err.to_string()
                        .contains("missing step arguments for placeholders"),
                    "unexpected rejection reason: {}",
                    err
                );
                return Ok(());
            }
        };
        let claimed: Vec<String> = result
            .args
            .iter()
            .filter_map(|arg| match arg {
                Arg::Step { placeholder, .. } => Some(placeholder.clone()),
                _ => None,
            })
            .collect();
        match role {
            Role::Tier | Role::Explicit => {
                let expected = if expected_claims { vec![placeholder.clone()] } else { vec![] };
                prop_assert_eq!(
                    claimed,
                    expected,
                    "pattern `{}` param `{}` role {:?}",
                    pattern,
                    param,
                    role
                );
            }
            Role::Harness => prop_assert!(result.step_args().next().is_none(), "harness never claims"),
            Role::DataTable | Role::DocString => prop_assert!(claimed.is_empty(), "Gherkin args claim only literal names"),
        }
    }
}
