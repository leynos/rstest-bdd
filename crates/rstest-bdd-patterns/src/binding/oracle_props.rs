//! Oracle property test comparing shared derivation to an independent walk.
//!
//! The oracle re-implements the binding rule directly from the issue's
//! decision table, so a mistake in the shared derivation's allocation helpers
//! is rejected by a differently structured reference. Keeping this property in
//! its own module keeps the main binding tests within the file length limit.

use proptest::prelude::*;

use super::{oracle, *};

/// Derive allocations for a pattern and an explicit list of facts.
fn facts_for(
    pattern: &str,
    params: &[ParameterFacts],
) -> Result<BindingFacts, crate::PatternError> {
    let binding = PatternBinding::from_pattern(pattern)?;
    Ok(derive_bindings(&binding, params))
}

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
        let mut expected_unbound = expected.unbound.clone();
        expected_unbound.dedup();
        prop_assert_eq!(
            derived.unbound_placeholders(),
            expected_unbound.as_slice(),
            "unbound placeholders for `{}` params {:?}",
            pattern,
            parameters
        );
        prop_assert_eq!(
            derived.has_bundle(),
            expected.has_bundle,
            "bundle detection for `{}` params {:?}",
            pattern,
            parameters
        );
        prop_assert_eq!(
            derived.parameter_count(),
            parameters.len(),
            "parameter count for `{}`",
            pattern
        );
        prop_assert_eq!(
            derived.all_placeholders_claimed(),
            expected_unbound.is_empty(),
            "all-claimed predicate for `{}` params {:?}",
            pattern,
            parameters
        );
        // Hand-counted from the oracle's own allocation kinds so a mutation
        // that changes a derived predicate is caught here.
        let duplicate_claims = derived
            .allocations()
            .filter(|allocation| matches!(allocation, Allocation::Duplicate(_)))
            .count();
        let bundle_conflicts = derived
            .allocations()
            .filter(|allocation| matches!(allocation, Allocation::BundleConflict(_)))
            .count();
        prop_assert_eq!(
            derived.has_duplicate_claims(),
            duplicate_claims > 0,
            "duplicate claims for `{}`",
            pattern
        );
        prop_assert_eq!(
            derived.has_bundle_conflicts(),
            bundle_conflicts > 0,
            "bundle conflicts for `{}`",
            pattern
        );
        let expected_check = if expected.has_bundle || expected_unbound.is_empty() {
            ArityCheck::Satisfied
        } else {
            ArityCheck::Mismatch {
                occurrence_count: binding.occurrence_count(),
                claimed_parameters: expected
                    .allocations
                    .iter()
                    .filter(|allocation| {
                        matches!(allocation, Allocation::Placeholder(_) | Allocation::Bundle)
                    })
                    .count(),
                unclaimed: expected_unbound.clone(),
            }
        };
        prop_assert_eq!(
            arity_check(&derived),
            expected_check,
            "arity check for `{}`",
            pattern
        );
    }
}

proptest! {

    /// The single-lookup rule returns the requested placeholder only for a
    /// named capture whose comparison key the caller's set contains.
    #[test]
    fn requested_placeholder_matches_the_single_lookup_rule(
        body in "[a-z][a-z0-9]{0,3}",
        underscores in 0usize..=3,
        explicit in prop::option::of(0usize..=2),
        present in prop::collection::vec("[a-z][a-z0-9]{0,3}", 0..=3),
    ) {
        let ident = format!("{}{body}", "_".repeat(underscores));
        let mut facts = parameter(ident.clone(), ParameterRole::NamedCapture);
        if let Some(pick) = explicit {
            let name = if pick == 0 {
                body.clone()
            } else {
                format!("_{body}")
            };
            facts = facts.with_explicit_name(name);
        }
        let key = facts
            .binding_key()
            .expect("named capture has a key")
            .to_owned();
        let mut set: Vec<String> = present.clone();
        set.push(key.clone());
        let first = facts.clone().with_role(ParameterRole::Excluded);
        let excluded = requested_placeholder(&first, &|name| set.iter().any(|s| s == name));
        prop_assert_eq!(excluded, None, "excluded facts `{:?}`", first);
        let hit = requested_placeholder(&facts, &|name| set.iter().any(|s| s == name));
        prop_assert_eq!(hit, Some(key.clone()), "requested key for `{:?}`", facts);
        let miss = requested_placeholder(&facts, &|name| name == "absent_key");
        prop_assert_eq!(miss, None, "absent key for `{:?}`", facts);
    }
}

#[test]
fn bundle_named_parameter_is_a_conflict_not_a_claim() -> Result<(), crate::PatternError> {
    let facts = facts_for(
        "I have {count} {colour}",
        &[
            parameter("args", ParameterRole::Bundle),
            parameter("count", ParameterRole::NamedCapture),
        ],
    )?;
    assert!(facts.has_bundle_conflicts(), "the named parameter collides");
    assert!(
        !facts.has_duplicate_claims(),
        "a collision is a bundle conflict, not a duplicate claim"
    );
    assert_eq!(
        facts.bound_parameter_count(),
        1,
        "only the bundle claims the pattern; the conflicting parameter does not"
    );
    Ok(())
}

#[test]
fn named_captures_without_repeats_report_no_duplicate_claims() -> Result<(), crate::PatternError> {
    let facts = facts_for(
        "I have {count} {colour}",
        &[
            parameter("count", ParameterRole::NamedCapture),
            parameter("_colour", ParameterRole::NamedCapture),
        ],
    )?;
    assert!(
        !facts.has_duplicate_claims(),
        "distinct placeholders are each claimed once"
    );
    assert!(!facts.has_bundle_conflicts(), "there is no bundle");
    assert_eq!(facts.bound_parameter_count(), 2, "both captures bind");
    assert_eq!(
        arity_check(&facts),
        ArityCheck::Satisfied,
        "every placeholder is claimed"
    );
    Ok(())
}

#[test]
fn unclaimed_placeholder_fails_arity_with_the_proven_shortfall() -> Result<(), crate::PatternError>
{
    let facts = facts_for(
        "I have {count} {colour}",
        &[parameter("count", ParameterRole::NamedCapture)],
    )?;
    assert_eq!(
        arity_check(&facts),
        ArityCheck::Mismatch {
            occurrence_count: 2,
            claimed_parameters: 1,
            unclaimed: vec!["colour".to_owned()],
        },
        "one capture cannot satisfy two distinct placeholders"
    );
    Ok(())
}

#[test]
fn bundle_satisfies_arity_but_duplicate_claims_report_only_named_parameters()
-> Result<(), crate::PatternError> {
    let bundle = facts_for(
        "I have {count} {colour}",
        &[parameter("args", ParameterRole::Bundle)],
    )?;
    assert_eq!(
        arity_check(&bundle),
        ArityCheck::Satisfied,
        "a bundle supplies every placeholder"
    );
    let repeated = facts_for(
        "compare {x} with {x}",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("x", ParameterRole::NamedCapture),
            parameter("other", ParameterRole::Excluded),
        ],
    )?;
    assert!(repeated.has_duplicate_claims(), "the repeat is recorded");
    assert_eq!(
        repeated.bound_parameter_count(),
        1,
        "only the first capture claims the placeholder; the excluded parameter does not"
    );
    let mixed = facts_for(
        "compare {x} with {x}",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("x", ParameterRole::NamedCapture),
        ],
    )?;
    assert!(mixed.has_duplicate_claims(), "the repeat is recorded");
    assert_eq!(mixed.bound_parameter_count(), 1, "one parameter claims");
    Ok(())
}

/// Choose an explicit `#[from(name)]` spelling from a placeholder pair.
fn choose_explicit(choice: usize, bodies: &[String], prefixes: &[usize]) -> String {
    let Some(body) = bodies.first() else {
        return String::new();
    };
    let underscores = prefixes.first().copied().unwrap_or(0);
    match choice.checked_rem(3) {
        Some(0) | None => format!("{}{body}", "_".repeat(underscores)),
        Some(1) => format!("_{body}_{body}"),
        _ => format!("{body}_explicit"),
    }
}
