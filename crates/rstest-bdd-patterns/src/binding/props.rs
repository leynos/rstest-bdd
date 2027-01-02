//! Property tests for the shared binding-facts derivation.
//!
//! The generated cases are compared against direct decision-table properties:
//! a placeholder binds through the shared single-leading-underscore comparison
//! key, an excluded parameter never claims, and a bundle conflicts with later
//! like-named parameters.

use proptest::prelude::*;

use super::*;
use crate::binding::facts::compare_key;

proptest! {
    /// Comparing keys removes at most one leading underscore.
    #[test]
    fn comparison_key_removes_at_most_one_underscore(
        underscores in 0usize..=4,
        base in "[a-z][a-z0-9]{0,4}",
    ) {
        let name = format!("{}{base}", "_".repeat(underscores));
        let key = compare_key(&name);
        let removed = name.len().saturating_sub(key.len());
        prop_assert!(
            removed <= 1,
            "`{}` lost {} characters",
            name,
            removed
        );
        prop_assert!(
            name.ends_with(key),
            "the comparison key `{}` is a suffix of `{}`",
            key,
            name
        );
    }

    /// A placeholder with `k` leading underscores binds a parameter with `m`
    /// leading underscores exactly when the parameter's comparison key equals
    /// the literal placeholder name, which holds when `m == k` or `m == k + 1`.
    #[test]
    fn placeholder_binds_through_the_shared_comparison_key(
        k in 0usize..=3,
        m in 0usize..=4,
        body in "[a-z][a-z0-9]{0,4}",
    ) {
        let placeholder = format!("{}{body}", "_".repeat(k));
        let param = format!("{}{body}", "_".repeat(m));
        let binding = PatternBinding::from_pattern(&format!("step {{{placeholder}}}"))
            .expect("generated pattern is valid");
        let facts = derive_bindings(
            &binding,
            &[parameter(param.clone(), ParameterRole::NamedCapture)],
        );
        let expected_bound = compare_key(&param) == placeholder;
        let is_bound = matches!(facts.allocation(0), Some(Allocation::Placeholder(_)));
        prop_assert_eq!(
            is_bound,
            expected_bound,
            "placeholder `{{{}}}` and param `{}`",
            placeholder,
            param
        );
        let expected_unbound = usize::from(!expected_bound);
        prop_assert_eq!(
            facts.unbound_placeholders().len(),
            expected_unbound,
            "placeholder `{{{}}}` and param `{}`",
            placeholder,
            param
        );
    }

    /// An excluded parameter never consumes a placeholder, whatever its name.
    #[test]
    fn excluded_record_never_claims(body in "[a-z][a-z0-9]{0,4}", underscores in 0usize..=2) {
        let name = format!("{}{body}", "_".repeat(underscores));
        let binding = PatternBinding::from_pattern(&format!("step {{{name}}}"))
            .expect("generated pattern is valid");
        let facts = derive_bindings(
            &binding,
            &[parameter(name.clone(), ParameterRole::Excluded)],
        );
        prop_assert_eq!(
            facts.allocation(0),
            Some(&Allocation::Unbound),
            "excluded parameter `{}` must bind nothing",
            name
        );
        prop_assert_eq!(
            facts.unbound_placeholders(),
            [name],
            "the placeholder remains unclaimed"
        );
    }

    /// A bundle claims every placeholder and makes any later like-named
    /// parameter a conflict instead of a second claim.
    #[test]
    fn bundle_conflicts_with_later_named_parameters(
        first in "[a-z][a-z0-9]{0,3}",
        second in "[a-z][a-z0-9]{0,3}",
    ) {
        let binding = PatternBinding::from_pattern(&format!("{{{first}}} {{{second}}}"))
            .expect("generated pattern is valid");
        let facts = derive_bindings(
            &binding,
            &[
                parameter("args", ParameterRole::Bundle),
                parameter(format!("_{first}"), ParameterRole::NamedCapture),
            ],
        );
        prop_assert_eq!(
            facts.allocation(0),
            Some(&Allocation::Bundle),
            "the bundle owns every placeholder"
        );
        prop_assert_eq!(
            facts.allocation(1),
            Some(&Allocation::BundleConflict(first.clone())),
            "a later named capture conflicts with the bundle"
        );
        prop_assert!(
            facts.unbound_placeholders().is_empty(),
            "the bundle claims every placeholder"
        );
    }
}
