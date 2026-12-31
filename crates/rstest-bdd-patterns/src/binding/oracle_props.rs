//! Oracle property test comparing shared derivation to an independent walk.
//!
//! The oracle re-implements the binding rule directly from the issue's
//! decision table, so a mistake in the shared derivation's allocation helpers
//! is rejected by a differently structured reference. Keeping this property in
//! its own module keeps the main binding tests within the file length limit.

use proptest::prelude::*;

use super::{oracle, *};

proptest! {

    /// Given a placeholder sequence and a sequence of generated parameter
    /// spellings, the derivation reproduces an independent decision walk.
    #[test]
    fn derivation_matches_independent_oracle(
        placeholder_bodies in prop::collection::vec("[a-z][a-z0-9]{0,3}", 1..=4),
        placeholder_prefixes in prop::collection::vec(0usize..=2, 1..=4),
        params in prop::collection::vec(
            (
                0usize..=4,
                "[a-z][a-z0-9]{0,3}",
                prop::sample::select(vec![
                    "capture",
                    "excluded",
                    "gherkin",
                    "bundle",
                ]),
                0usize..=3,
            ),
            1..=5,
        ),
    ) {
        let placeholder_count = placeholder_bodies.len();
        let placeholders: Vec<String> = placeholder_bodies
            .iter()
            .zip(&placeholder_prefixes)
            .map(|(body, prefix)| format!("{}{body}", "_".repeat(*prefix)))
            .collect();
        let pattern = placeholders
            .iter()
            .map(|name| format!("{{{name}}}"))
            .collect::<Vec<_>>()
            .join(" ");
        let binding = PatternBinding::from_pattern(&pattern)
            .expect("generated pattern is valid");
        let mut parameters = Vec::with_capacity(params.len());
        for (underscores, body, role_name, explicit_pick) in &params {
            let ident = format!("{}{body}", "_".repeat(*underscores));
            let role = match *role_name {
                "excluded" => ParameterRole::Excluded,
                "gherkin" => ParameterRole::GherkinArgument,
                "bundle" => ParameterRole::Bundle,
                _ => ParameterRole::NamedCapture,
            };
            let mut facts = parameter(ident.clone(), role);
            if *explicit_pick > 0 {
                let explicit = choose_explicit(*explicit_pick, &placeholder_bodies, &placeholder_prefixes);
                facts = facts.with_explicit_name(explicit);
            }
            parameters.push(facts);
        }
        let derived = derive_bindings(&binding, &parameters);
        let expected = oracle::derive(&placeholders, &parameters);
        let actual: Vec<Allocation> = derived.allocations().cloned().collect();
        prop_assert_eq!(
            actual.as_slice(),
            expected.allocations.as_slice(),
            "pattern `{}` params {:?}",
            pattern,
            parameters
        );
        prop_assert_eq!(derived.unbound_placeholders(), expected.unbound.as_slice());
        prop_assert_eq!(derived.has_bundle(), expected.has_bundle);
        prop_assert_eq!(derived.parameter_count(), parameters.len());
        prop_assert_eq!(derived.all_placeholders_claimed(), expected.unbound.is_empty());
    }
}

/// Choose an explicit `#[from(name)]` spelling from a placeholder pair.
fn choose_explicit(choice: usize, bodies: &[String], prefixes: &[usize]) -> String {
    let Some(body) = bodies.first() else {
        return String::new();
    };
    let underscores = prefixes.first().copied().unwrap_or(0);
    match choice % 3 {
        0 => format!("{}{body}", "_".repeat(underscores)),
        1 => format!("_{}_{}", body.as_str(), body.as_str()),
        _ => format!("{}_explicit", body),
    }
}
