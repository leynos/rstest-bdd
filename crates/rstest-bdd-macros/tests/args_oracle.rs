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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// One generated case: the parameter spelling, its role, and the placeholder.
#[derive(Debug)]
struct Case {
    /// Leading underscores on the generated identifier.
    underscores: usize,
    /// Identifier base, filtered to a non-keyword.
    base: String,
    /// Parameter role.
    role: Role,
    /// Whether the placeholder is chosen to match the parameter.
    matches: bool,
    /// Unrelated base used for a deliberately non-matching placeholder.
    other: String,
}

impl Case {
    /// The generated parameter identifier, including its underscore run.
    fn ident(&self) -> String { format!("{}{}", "_".repeat(self.underscores), self.base) }

    /// The identifier the role actually declares in the signature.
    fn declared(&self) -> String {
        match self.role {
            Role::DataTable => "datatable".to_owned(),
            Role::DocString => "docstring".to_owned(),
            _ => self.ident(),
        }
    }

    /// The placeholder chosen for this case.
    fn placeholder(&self) -> String {
        if !self.matches {
            return format!("not_{}", self.other);
        }
        match self.role {
            Role::Tier => compare_key(&self.ident()).to_owned(),
            Role::Explicit => self.ident(),
            Role::Harness => format!("not_{}", self.other),
            Role::DataTable => "datatable".to_owned(),
            Role::DocString => "docstring".to_owned(),
        }
    }

    /// Whether the shared rule expects this case to claim the placeholder.
    fn expects_claim(&self) -> bool {
        match self.role {
            Role::Tier => compare_key(&self.ident()) == self.placeholder(),
            Role::Explicit => self.ident() == self.placeholder(),
            Role::Harness => false,
            Role::DataTable => self.placeholder() == "datatable",
            Role::DocString => self.placeholder() == "docstring",
        }
    }
}

/// Strategy generating a case with a matching and a non-matching placeholder.
///
/// The base is filtered to a non-keyword identifier because the test parses
/// the parameter name with `syn::parse_str::<syn::Ident>`; a raw lower-case
/// generator could otherwise produce a reserved word such as `do`.
fn cases() -> impl Strategy<Value = Case> {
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
        prop::bool::weighted(0.5),
        "[a-z][a-z0-9]{0,4}",
    )
        .prop_map(|(underscores, base, role, matches, other)| Case {
            underscores,
            base,
            role,
            matches,
            other,
        })
}

proptest! {
    #[test]
    fn macro_classifier_matches_the_shared_binding_rule(case in cases()) {
        let param = case.declared();
        let placeholder = case.placeholder();
        let pattern = format!("step {{{placeholder}}}");
        let name: syn::Ident = syn::parse_str(&param).expect("generated identifier");
        let func: syn::ItemFn = match case.role {
            Role::Tier => parse_quote!(fn step(#name: String) {}),
            Role::Explicit => parse_quote!(fn step(#[from(#name)] value: String) {}),
            Role::Harness => parse_quote!(fn step(#[harness_context] #name: Ctx) {}),
            Role::DataTable => parse_quote!(fn step(datatable: Vec<Vec<String>>) {}),
            Role::DocString => parse_quote!(fn step(docstring: String) {}),
        };
        let mut placeholders = HashSet::from([placeholder.clone()]);
        let mut func = func;
        let outcome = extract_args(&mut func, &mut placeholders);
        let expected_claims = case.expects_claim();
        let result = match outcome {
            Ok(extracted) => {
                prop_assert!(
                    expected_claims,
                    "macro accepted a signature the shared rule expects to leave unbound: pattern `{}` param `{}` role {:?}",
                    pattern,
                    param,
                    case.role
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
        if case.role == Role::Harness {
            prop_assert!(result.step_args().next().is_none(), "harness never claims");
        } else {
            let expected = if expected_claims { vec![placeholder.clone()] } else { vec![] };
            prop_assert_eq!(
                claimed,
                expected,
                "pattern `{}` param `{}` role {:?}",
                pattern,
                param,
                case.role
            );
        }
    }
}
