//! Property tests comparing indexed parameter evidence with an independent
//! role decision table.
//!
//! The server evidence classifier decides each parameter's role from the
//! indexed signature. This test generates positional signatures with plain,
//! `#[from]`, harness-context, and reserved Gherkin parameters, chooses
//! placeholders both derived from each parameter's claimable name and
//! deliberately unrelated, and checks the derived allocations and
//! `derive_bindings` + `arity_check` outcome against the decision table.

use std::path::PathBuf;

use proptest::prelude::*;
use rstest_bdd_patterns::{
    CompiledPattern,
    binding::{
        Allocation,
        ArityCheck,
        ParameterRole,
        PatternBinding,
        arity_check,
        derive_bindings,
    },
};

use super::{super::parse_rust_source_with_bindings, *};

/// One generated parameter together with its expected facts.
#[derive(Debug, Clone)]
struct GeneratedParam {
    /// The rendered parameter source.
    source: String,
    /// The expected role.
    role: ParameterRole,
    /// The expected binding key when the parameter has an identifier.
    key: Option<String>,
    /// The literal placeholder name this parameter can claim, if any.
    claimable: Option<String>,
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
                claimable: Some(key.clone()),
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
                claimable: Some(name.clone()),
                key: Some(name),
            }
        }),
        Just(GeneratedParam {
            source: "#[harness_context] cx: &Ctx".to_owned(),
            role: ParameterRole::Excluded,
            key: None,
            claimable: None,
        }),
        Just(GeneratedParam {
            source: "datatable: Vec<Vec<String>>".to_owned(),
            role: ParameterRole::GherkinArgument,
            key: Some("datatable".to_owned()),
            claimable: Some("datatable".to_owned()),
        }),
        Just(GeneratedParam {
            source: "docstring: String".to_owned(),
            role: ParameterRole::GherkinArgument,
            key: Some("docstring".to_owned()),
            claimable: Some("docstring".to_owned()),
        }),
    ]
}

/// The placeholder names drawn for one generated pattern, in pattern order.
#[derive(Debug, Clone)]
struct Placeholders(Vec<String>);

impl Placeholders {
    /// Whether `name` appears in the generated pattern.
    fn contains(&self, name: &str) -> bool { self.0.iter().any(|known| known == name) }

    /// The placeholder matching `key`, if the pattern contains one.
    fn find(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|name| name.as_str() == key)
            .map(String::as_str)
    }

    /// Placeholder names in pattern order.
    fn names(&self) -> impl Iterator<Item = &str> { self.0.iter().map(String::as_str) }

    /// Record `name` unless the pattern already contains it.
    fn push_distinct(&mut self, name: String) {
        if !self.contains(&name) {
            self.0.push(name);
        }
    }
}

/// One generated parameter and the placeholder contributed for it.
fn params_with_placeholders() -> impl Strategy<Value = (Vec<GeneratedParam>, Placeholders)> {
    prop::collection::vec((param_spec(), any::<bool>(), "[a-z][a-z0-9]{0,4}"), 1..=4).prop_map(
        |entries| {
            let mut params = Vec::with_capacity(entries.len());
            let mut placeholders = Placeholders(Vec::new());
            for (param, matches, other) in entries {
                let chosen = if matches {
                    param.claimable.clone()
                } else {
                    None
                }
                .unwrap_or_else(|| format!("other_{other}"));
                placeholders.push_distinct(chosen);
                params.push(param);
            }
            (params, placeholders)
        },
    )
}

/// The allocation the role decision table expects for one parameter.
#[derive(Debug, Default)]
struct ExpectedWalk {
    /// Allocations in source order.
    allocations: Vec<Allocation>,
    /// Distinct claimable placeholder names already claimed.
    claimed: Vec<String>,
    /// Whether a bundle has claimed every placeholder.
    has_bundle: bool,
}

impl ExpectedWalk {
    /// Allocate one parameter by its role against `placeholders`.
    fn allocate(&mut self, param: &GeneratedParam, placeholders: &Placeholders) {
        let allocation = match param.role {
            ParameterRole::Excluded => Allocation::Unbound,
            ParameterRole::Bundle => self.claim_bundle(placeholders),
            ParameterRole::GherkinArgument => self.gherkin(param, placeholders),
            ParameterRole::NamedCapture => self.named(param, placeholders),
        };
        self.allocations.push(allocation);
    }

    /// Let a bundle claim every placeholder at once.
    fn claim_bundle(&mut self, placeholders: &Placeholders) -> Allocation {
        self.has_bundle = true;
        for name in placeholders.names() {
            if !self.claimed.iter().any(|known| known == name) {
                self.claimed.push(name.to_owned());
            }
        }
        Allocation::Bundle
    }

    /// Bind a Gherkin argument only when its literal name is a placeholder.
    fn gherkin(&mut self, param: &GeneratedParam, placeholders: &Placeholders) -> Allocation {
        let literal = param
            .claimable
            .as_deref()
            .is_some_and(|name| placeholders.contains(name));
        if literal {
            self.named(param, placeholders)
        } else {
            Allocation::Unbound
        }
    }

    /// Allocate a named capture through the shared comparison key.
    fn named(&mut self, param: &GeneratedParam, placeholders: &Placeholders) -> Allocation {
        let Some(key) = param.key.as_deref() else {
            return Allocation::Unbound;
        };
        let Some(found) = placeholders.find(key) else {
            return Allocation::Unbound;
        };
        if self.has_bundle {
            return Allocation::BundleConflict(found.to_owned());
        }
        if self.claimed.iter().any(|known| known == found) {
            return Allocation::Duplicate(found.to_owned());
        }
        self.claimed.push(found.to_owned());
        Allocation::Placeholder(found.to_owned())
    }
}

/// Whether a parameter claims the placeholder before any bundle appears.
///
/// A bundle claims every placeholder at once when it is reached, so only a
/// literal-name claim that precedes the bundle allocates `Placeholder`.
fn names_before_a_bundle(params: &[&str], pattern_body: &str) -> bool {
    let bundle = params.iter().position(|p| p.contains("step_args"));
    let claim = params
        .iter()
        .position(|p| claimable_literal(p) == Some(pattern_body));
    claim.is_some_and(|index| bundle.is_none_or(|bundle_index| index < bundle_index))
}

/// The literal placeholder name a fixed pool parameter can claim, if any.
fn claimable_literal(param: &str) -> Option<&'static str> {
    match param {
        "count: u32" | "#[from(count)] amount: u32" => Some("count"),
        "datatable: Vec<Vec<String>>" => Some("datatable"),
        "docstring: String" => Some("docstring"),
        "value: String" => Some("value"),
        _ => None,
    }
}

proptest! {
    #[test]
    fn server_evidence_matches_the_role_decision_table(
        (params, placeholders) in params_with_placeholders(),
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

        let pattern = placeholders
            .names()
            .map(|name| format!("{{{name}}}"))
            .collect::<Vec<_>>()
            .join(" ");
        let binding = PatternBinding::from_pattern(&pattern).expect("valid pattern");
        let derived = derive_bindings(&binding, evidence.parameters());

        let mut expected = ExpectedWalk::default();
        for param in &params {
            expected.allocate(param, &placeholders);
        }
        let actual: Vec<Allocation> = derived.allocations().cloned().collect();
        prop_assert_eq!(
            &actual,
            &expected.allocations,
            "signature `{}` pattern `{}` roles {:?}",
            signature,
            pattern,
            expected_roles
        );
        let warning = matches!(arity_check(&derived), ArityCheck::Mismatch { .. });
        let expected_warning = !expected.has_bundle
            && placeholders
                .names()
                .any(|name| !expected.claimed.iter().any(|known| known == name));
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
        pattern_body in prop_oneof![
            prop::sample::select(vec!["count", "value", "datatable", "docstring"])
                .prop_map(str::to_owned),
            "[a-z][a-z0-9]{0,3}",
        ],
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
        let named_placeholder = params
            .iter()
            .any(|p| claimable_literal(p) == Some(pattern_body.as_str()));
        let expected_warning = !has_bundle && !named_placeholder;
        prop_assert_eq!(
            warning,
            expected_warning,
            "params {:?} pattern `{}`",
            params,
            pattern
        );
        let any_placeholder = derived
            .allocations()
            .any(|allocation| matches!(allocation, Allocation::Placeholder(_)));
        let expected_placeholder = names_before_a_bundle(&params, &pattern_body);
        prop_assert_eq!(
            any_placeholder,
            expected_placeholder,
            "params {:?} pattern `{}`",
            params,
            pattern
        );
    }
}
