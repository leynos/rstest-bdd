//! Unit and property tests for the shared binding-facts derivation.
//!
//! The naming table mirrors the macro's terminal classifier: a placeholder
//! name is matched literally, while a parameter's implicit name has at most one
//! leading underscore removed before matching. An explicit `#[from(name)]` is
//! matched verbatim.

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::binding::facts::compare_key;

/// Derive allocations for a pattern and an explicit list of facts.
fn facts_for(pattern: &str, params: &[ParameterFacts]) -> BindingFacts {
    let binding = PatternBinding::from_pattern(pattern).expect("pattern should compile");
    derive_bindings(&binding, params)
}

#[rstest]
#[case::plain("param", "param", Allocation::Placeholder("param".to_owned()))]
#[case::single_underscore_param("param", "_param", Allocation::Placeholder("param".to_owned()))]
#[case::double_underscore_param("param", "__param", Allocation::Unbound)]
#[case::underscore_placeholder_plain("_param", "param", Allocation::Unbound)]
#[case::underscore_placeholder_single("_param", "_param", Allocation::Unbound)]
#[case::underscore_placeholder_double(
    "_param",
    "__param",
    Allocation::Placeholder("_param".to_owned())
)]
#[case::double_underscore_placeholder_double("__param", "__param", Allocation::Unbound)]
#[case::double_underscore_placeholder_triple(
    "__param",
    "___param",
    Allocation::Placeholder("__param".to_owned())
)]
#[case::double_underscore_placeholder_plain("__param", "param", Allocation::Unbound)]
fn naming_table(#[case] placeholder: &str, #[case] param: &str, #[case] expected: Allocation) {
    let facts = facts_for(
        &format!("step {{{placeholder}}}"),
        &[parameter(param, ParameterRole::NamedCapture)],
    );
    assert_eq!(
        facts.allocation(0),
        Some(&expected),
        "placeholder `{{{placeholder}}}` vs parameter `{param}` should allocate {expected:?}"
    );
}

#[test]
fn gherkin_argument_binds_only_when_the_identifier_literally_names_a_placeholder() {
    let reserved = facts_for(
        "rows {datatable}",
        &[parameter("datatable", ParameterRole::GherkinArgument)],
    );
    assert_eq!(
        reserved.allocation(0),
        Some(&Allocation::Placeholder("datatable".to_owned())),
        "a literal placeholder name preempts reserved-argument recognition"
    );
    let normalized = facts_for(
        "rows {_datatable}",
        &[parameter("_datatable", ParameterRole::GherkinArgument)],
    );
    assert_eq!(
        normalized.allocation(0),
        Some(&Allocation::Unbound),
        "a normalized name is not a literal hit, so the Gherkin argument stays excluded"
    );
    let unrelated = facts_for(
        "rows {count}",
        &[parameter("datatable", ParameterRole::GherkinArgument)],
    );
    assert_eq!(unrelated.allocation(0), Some(&Allocation::Unbound));
    assert_eq!(unrelated.unbound_placeholders(), ["count"]);
}

#[test]
fn excluded_parameter_never_consumes_its_like_named_placeholder() {
    let facts = facts_for(
        "rows {datatable}",
        &[parameter("datatable", ParameterRole::Excluded)],
    );
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Unbound),
        "an excluded role must not bind even when its name matches"
    );
    assert_eq!(
        facts.unbound_placeholders(),
        ["datatable"],
        "the placeholder must remain unclaimed"
    );
}

#[test]
fn explicit_from_name_is_matched_verbatim() {
    let pattern = PatternBinding::from_pattern("step {foo}").expect("valid");
    let verbatim = derive_bindings(
        &pattern,
        &[ParameterFacts::identifier("state").with_explicit_name("_foo")],
    );
    assert!(
        verbatim.unbound_placeholders() == ["foo"]
            && verbatim.allocation(0) == Some(&Allocation::Unbound),
        "explicit `#[from(_foo)]` must not claim `foo`: {verbatim:?}"
    );
    let exact = derive_bindings(
        &pattern,
        &[ParameterFacts::identifier("state").with_explicit_name("foo")],
    );
    assert_eq!(
        exact.allocation(0),
        Some(&Allocation::Placeholder("foo".to_owned())),
        "explicit `#[from(foo)]` claims `foo` exactly"
    );
}

#[test]
fn repeated_named_claim_is_a_duplicate_and_keeps_the_first() {
    let facts = facts_for(
        "compare {x} with {x}",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("x", ParameterRole::NamedCapture),
        ],
    );
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Placeholder("x".to_owned()))
    );
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::Duplicate("x".to_owned()))
    );
    assert!(
        facts.all_placeholders_claimed(),
        "the first claim covers the placeholder even though a repeat was rejected"
    );
}

#[test]
fn repeated_placeholder_with_one_parameter_is_claimed_once() {
    let facts = facts_for(
        "I compare {x} with {x}",
        &[parameter("x", ParameterRole::NamedCapture)],
    );
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Placeholder("x".to_owned())),
        "one parameter claims a repeated name once"
    );
    assert!(
        facts.unbound_placeholders().is_empty(),
        "a repeated name is not left unclaimed"
    );
}

#[test]
fn bundle_owns_every_placeholder_and_blocks_named_claims() {
    let facts = facts_for(
        "I have {count} {colour}",
        &[
            parameter("args", ParameterRole::Bundle),
            parameter("count", ParameterRole::NamedCapture),
            parameter("_colour", ParameterRole::NamedCapture),
        ],
    );
    assert!(facts.has_bundle(), "the bundle must be recorded");
    assert_eq!(facts.allocation(0), Some(&Allocation::Bundle));
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::BundleConflict("count".to_owned()))
    );
    assert_eq!(
        facts.allocation(2),
        Some(&Allocation::BundleConflict("colour".to_owned()))
    );
    assert!(
        facts.unbound_placeholders().is_empty(),
        "the bundle claims every placeholder"
    );
}

#[test]
fn literal_placeholder_names_stay_distinct() {
    // `{x}` and `{_x}` are distinct literal placeholder names: a parameter `x`
    // claims only `{x}`, and a parameter `_x` normalizes to `x` and also only
    // claims `{x}` unless it was a duplicate. The second placeholder needs a
    // parameter that normalizes to `_x`.
    let facts = facts_for(
        "{x} and {_x}",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("__x", ParameterRole::NamedCapture),
        ],
    );
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Placeholder("x".to_owned()))
    );
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::Placeholder("_x".to_owned()))
    );
    assert!(
        facts.unbound_placeholders().is_empty(),
        "each literal placeholder is claimed once, got {:?}",
        facts.unbound_placeholders()
    );
}

#[test]
fn unnamed_parameter_is_unbound_and_leaves_placeholders() {
    let facts = facts_for("hello {name}", &[ParameterFacts::unnamed()]);
    assert_eq!(facts.allocation(0), Some(&Allocation::Unbound));
    assert_eq!(facts.unbound_placeholders(), ["name"]);
}

#[test]
fn distinct_names_keep_literal_spelling_and_occurrences_keep_hints() {
    let binding = PatternBinding::from_pattern("{x:u32} and {_x:string}").expect("valid");
    assert_eq!(
        binding.distinct_names(),
        ["x", "_x"],
        "distinct names keep their literal spelling"
    );
    let occurrences: Vec<_> = binding
        .occurrences()
        .iter()
        .map(|occ| (occ.name(), occ.hint()))
        .collect();
    assert_eq!(
        occurrences,
        vec![("x", Some("u32")), ("_x", Some("string"))],
        "occurrences keep their own names and hints in order"
    );
}

#[test]
fn pattern_without_placeholders_leaves_every_parameter_unbound() {
    let facts = facts_for(
        "a literal step",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("args", ParameterRole::Bundle),
        ],
    );
    assert_eq!(facts.allocation(0), Some(&Allocation::Unbound));
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::Bundle),
        "a bundle is recorded even for an empty pattern"
    );
    assert!(facts.all_placeholders_claimed());
}

#[rstest]
#[case("param", None, "param", true)]
#[case("_param", None, "param", true)]
#[case("__param", None, "param", false)]
#[case("param", None, "_param", false)]
#[case("_param", None, "_param", false)]
#[case("__param", None, "_param", true)]
#[case("renamed", Some("param"), "param", true)]
#[case("renamed", Some("_param"), "param", false)]
#[case("renamed", Some("_param"), "_param", true)]
#[case("renamed", Some("__param"), "_param", false)]
#[case("renamed", Some("__param"), "param", false)]
fn placeholder_requests_follow_the_comparison_table(
    #[case] ident: &str,
    #[case] explicit: Option<&str>,
    #[case] placeholder: &str,
    #[case] expected: bool,
) {
    assert_eq!(
        parameter_requests_placeholder(ident, explicit, placeholder),
        expected,
        "parameter `{ident}` explicit {explicit:?} vs placeholder `{placeholder}`"
    );
    let mut facts = parameter(ident, ParameterRole::NamedCapture);
    if let Some(name) = explicit {
        facts = facts.with_explicit_name(name);
    }
    assert_eq!(
        facts.requests(placeholder),
        expected,
        "ParameterFacts::requests must match the shared predicate"
    );
}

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
        prop_assert!(removed <= 1, "`{name}` lost {removed} characters");
        prop_assert!(name.ends_with(key));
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
        prop_assert_eq!(facts.unbound_placeholders().len(), expected_unbound);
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
        prop_assert_eq!(facts.allocation(0), Some(&Allocation::Unbound));
        prop_assert_eq!(facts.unbound_placeholders(), [name]);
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
        prop_assert_eq!(facts.allocation(0), Some(&Allocation::Bundle));
        prop_assert_eq!(
            facts.allocation(1),
            Some(&Allocation::BundleConflict(first.clone()))
        );
        prop_assert!(facts.unbound_placeholders().is_empty());
    }
}
