//! Property tests comparing indexed parameter evidence with an independent
//! role decision table.
//!
//! The server evidence classifier decides each parameter's role from the
//! indexed signature. This test generates positional signatures with plain,
//! `#[from]`, harness-context, and reserved Gherkin parameters and checks the
//! `derive_bindings` + `arity_check` outcome against the decision table.

use std::path::PathBuf;

use proptest::prelude::*;
use rstest_bdd_patterns::{
    CompiledPattern,
    binding::{ArityCheck, ParameterRole, PatternBinding, arity_check, derive_bindings},
};

use super::{super::parse_rust_source_with_bindings, *};

/// One generated parameter together with its expected facts.
#[derive(Debug, Clone)]
struct GeneratedParam {
    /// The rendered parameter source.
    source: String,
    /// The expected role.
    role: ParameterRole,
    /// The expected binding key when the parameter is a named capture.
    key: Option<String>,
}

/// Generate a positional signature and the shared facts it should yield.
fn param_spec() -> impl Strategy<Value = GeneratedParam> {
    prop_oneof![
        (0usize..=3, "[a-z][a-z0-9]{0,4}").prop_map(|(underscores, base)| {
            let ident = format!("{}{base}_p{underscores}", "_".repeat(underscores));
            let key = ident.strip_prefix('_').unwrap_or(&ident).to_owned();
            GeneratedParam {
                source: format!("{ident}: String"),
                role: ParameterRole::NamedCapture,
                key: Some(key),
            }
        }),
        // Prefix the generated name so `#[from(...)]` never names a Rust
        // keyword; the classifier rejects keyword paths as unprovable, which
        // the table case would otherwise mistake for a role error.
        "[a-z][a-z0-9]{0,4}".prop_map(|name| {
            let name = format!("arg_{name}");
            GeneratedParam {
                source: format!("#[from({name})] value_{name}: String"),
                role: ParameterRole::NamedCapture,
                key: Some(name),
            }
        }),
        Just(GeneratedParam {
            source: "#[harness_context] cx: &Ctx".to_owned(),
            role: ParameterRole::Excluded,
            key: None,
        }),
        Just(GeneratedParam {
            source: "datatable: Vec<Vec<String>>".to_owned(),
            role: ParameterRole::GherkinArgument,
            key: None,
        }),
        Just(GeneratedParam {
            source: "docstring: String".to_owned(),
            role: ParameterRole::GherkinArgument,
            key: None,
        }),
    ]
}

proptest! {
    #[test]
    fn server_evidence_matches_the_role_decision_table(
        params in prop::collection::vec(param_spec(), 1..=4),
        placeholder_bodies in prop::collection::vec("[a-z][a-z0-9]{0,4}", 1..=4),
        placeholder_underscores in prop::collection::vec(0usize..=2, 1..=4),
    ) {
        let signature = format!(
            "fn step({}) {{}}",
            params
                .iter()
                .map(|param| param.source.clone())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let func: syn::ItemFn = syn::parse_str(&signature).expect("generated signature");
        let evidence = StepParameterEvidence::classify(&func.sig.inputs);
        prop_assert!(evidence.is_complete(), "generated signature should be provable");
        let expected_roles: Vec<ParameterRole> = params.iter().map(|p| p.role).collect();
        let actual_roles: Vec<ParameterRole> = evidence
            .parameters()
            .iter()
            .map(ParameterFacts::role)
            .collect();
        prop_assert_eq!(actual_roles, expected_roles.clone());

        let placeholders: Vec<String> = placeholder_bodies
            .iter()
            .zip(&placeholder_underscores)
            .map(|(body, underscores)| format!("{}{body}", "_".repeat(*underscores)))
            .collect();
        let pattern = placeholders
            .iter()
            .map(|name| format!("{{{name}}}"))
            .collect::<Vec<_>>()
            .join(" ");
        let binding = PatternBinding::from_pattern(&pattern).expect("valid pattern");
        let derived = derive_bindings(&binding, evidence.parameters());
        let warning = matches!(arity_check(&derived), ArityCheck::Mismatch { .. });

        let mut claimed: Vec<String> = Vec::new();
        let mut has_bundle = false;
        for param in &params {
            match param.role {
                ParameterRole::Excluded | ParameterRole::GherkinArgument => {}
                ParameterRole::Bundle => has_bundle = true,
                ParameterRole::NamedCapture => {
                    if let Some(key) = &param.key {
                        let named = placeholders.iter().any(|name| name == key);
                        if named && !claimed.contains(key) {
                            claimed.push(key.clone());
                        }
                    }
                }
            }
        }
        let unclaimed = placeholders
            .iter()
            .filter(|name| !claimed.contains(name))
            .count();
        let expected_warning = !has_bundle && unclaimed > 0;
        prop_assert_eq!(
            warning,
            expected_warning,
            "signature `{}` pattern `{}` roles {:?}",
            signature,
            pattern,
            expected_roles
        );
    }

    #[test]
    fn indexed_step_evidence_agrees_with_the_role_table(
        params in prop::collection::vec(prop::sample::select(vec![
            "count: u32",
            "#[from(count)] amount: u32",
            "#[harness_context] cx: &Ctx",
            "datatable: Vec<Vec<String>>",
            "docstring: String",
            "#[step_args] args: Args",
            "value: String",
        ]), 0..=3),
        pattern_body in "[a-z][a-z0-9]{0,3}",
    ) {
        let pattern = format!("step {{{pattern_body}}}");
        let source = format!(
            "use rstest_bdd_macros::given;\n#[given(\"{pattern}\")]\nfn step({}) {{}}\n",
            params.join(", ")
        );
        let parsed = parse_rust_source_with_bindings(PathBuf::from("steps.rs"), &source)
            .expect("generated source should index");
        let evidence = parsed.parameter_evidence.as_slice().first().cloned();
        let Some(evidence) = evidence else {
            prop_assert_eq!(parsed.steps.index.step_definitions.len(), 0);
            return Ok(());
        };
        prop_assert!(evidence.is_complete());
        let compiled = parsed.steps.index.step_definitions.first().expect("one step");
        let compiled_pattern =
            CompiledPattern::compile(&compiled.pattern).expect("generated pattern compiles");
        let binding = PatternBinding::from_compiled(&compiled_pattern);
        let derived = derive_bindings(&binding, evidence.parameters());
        let warning = matches!(arity_check(&derived), ArityCheck::Mismatch { .. });
        let has_bundle = params.iter().any(|p| p.contains("step_args"));
        let names_placeholder = params.iter().any(|p| {
            p.starts_with(&format!("{pattern_body}:"))
                || p.starts_with(&format!("#[from({pattern_body})]"))
        });
        let expected_warning = !has_bundle && !names_placeholder;
        prop_assert_eq!(
            warning,
            expected_warning,
            "params {:?} pattern `{}`",
            params,
            pattern
        );
    }
}
