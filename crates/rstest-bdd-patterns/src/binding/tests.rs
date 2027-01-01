//! Unit tests for the shared binding-facts derivation.
//!
//! The naming table mirrors the macro's terminal classifier: a placeholder
//! name is matched literally, while a parameter's implicit name has at most one
//! leading underscore removed before matching. An explicit `#[from(name)]` is
//! matched verbatim.

use rstest::rstest;

use super::*;

/// Derive allocations for a pattern and an explicit list of facts.
fn facts_for(
    pattern: &str,
    params: &[ParameterFacts],
) -> Result<BindingFacts, crate::PatternError> {
    let binding = PatternBinding::from_pattern(pattern)?;
    Ok(derive_bindings(&binding, params))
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
fn naming_table(
    #[case] placeholder: &str,
    #[case] param: &str,
    #[case] expected: Allocation,
) -> Result<(), crate::PatternError> {
    let facts = facts_for(
        &format!("step {{{placeholder}}}"),
        &[parameter(param, ParameterRole::NamedCapture)],
    )?;
    assert_eq!(
        facts.allocation(0),
        Some(&expected),
        "placeholder `{{{placeholder}}}` vs parameter `{param}` should allocate {expected:?}"
    );
    Ok(())
}

#[test]
fn gherkin_argument_binds_only_when_the_identifier_literally_names_a_placeholder()
-> Result<(), crate::PatternError> {
    let reserved = facts_for(
        "rows {datatable}",
        &[parameter("datatable", ParameterRole::GherkinArgument)],
    )?;
    assert_eq!(
        reserved.allocation(0),
        Some(&Allocation::Placeholder("datatable".to_owned())),
        "a literal placeholder name preempts reserved-argument recognition"
    );
    let normalized = facts_for(
        "rows {_datatable}",
        &[parameter("_datatable", ParameterRole::GherkinArgument)],
    )?;
    assert_eq!(
        normalized.allocation(0),
        Some(&Allocation::Unbound),
        "a normalized name is not a literal hit, so the Gherkin argument stays excluded"
    );
    let unrelated = facts_for(
        "rows {count}",
        &[parameter("datatable", ParameterRole::GherkinArgument)],
    )?;
    assert_eq!(
        unrelated.allocation(0),
        Some(&Allocation::Unbound),
        "an unrelated Gherkin argument binds nothing"
    );
    assert_eq!(
        unrelated.unbound_placeholders(),
        ["count"],
        "the placeholder stays unclaimed"
    );
    Ok(())
}

#[test]
fn excluded_parameter_never_consumes_its_like_named_placeholder() -> Result<(), crate::PatternError>
{
    let facts = facts_for(
        "rows {datatable}",
        &[parameter("datatable", ParameterRole::Excluded)],
    )?;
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
    Ok(())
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
fn repeated_named_claim_is_a_duplicate_and_keeps_the_first() -> Result<(), crate::PatternError> {
    let facts = facts_for(
        "compare {x} with {x}",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("x", ParameterRole::NamedCapture),
        ],
    )?;
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Placeholder("x".to_owned())),
        "the first capture claims the placeholder"
    );
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::Duplicate("x".to_owned())),
        "the second capture is reported as a duplicate"
    );
    assert!(
        facts.all_placeholders_claimed(),
        "the first claim covers the placeholder even though a repeat was rejected"
    );
    Ok(())
}

#[test]
fn repeated_placeholder_with_one_parameter_is_claimed_once() -> Result<(), crate::PatternError> {
    let facts = facts_for(
        "I compare {x} with {x}",
        &[parameter("x", ParameterRole::NamedCapture)],
    )?;
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Placeholder("x".to_owned())),
        "one parameter claims a repeated name once"
    );
    assert!(
        facts.unbound_placeholders().is_empty(),
        "a repeated name is not left unclaimed"
    );
    Ok(())
}

#[test]
fn bundle_owns_every_placeholder_and_blocks_named_claims() -> Result<(), crate::PatternError> {
    let facts = facts_for(
        "I have {count} {colour}",
        &[
            parameter("args", ParameterRole::Bundle),
            parameter("count", ParameterRole::NamedCapture),
            parameter("_colour", ParameterRole::NamedCapture),
        ],
    )?;
    assert!(facts.has_bundle(), "the bundle must be recorded");
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Bundle),
        "the bundle parameter owns every placeholder"
    );
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::BundleConflict("count".to_owned())),
        "a named parameter matching a bundle placeholder is a conflict"
    );
    assert_eq!(
        facts.allocation(2),
        Some(&Allocation::BundleConflict("colour".to_owned())),
        "a normalized named parameter matching a bundle placeholder is a conflict"
    );
    assert!(
        facts.unbound_placeholders().is_empty(),
        "the bundle claims every placeholder"
    );
    Ok(())
}

#[test]
fn literal_placeholder_names_stay_distinct() -> Result<(), crate::PatternError> {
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
    )?;
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Placeholder("x".to_owned())),
        "the plain parameter claims the plain placeholder"
    );
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::Placeholder("_x".to_owned())),
        "a double-underscore parameter claims the underscore placeholder"
    );
    assert!(
        facts.unbound_placeholders().is_empty(),
        "each literal placeholder is claimed once, got {:?}",
        facts.unbound_placeholders()
    );
    Ok(())
}

#[test]
fn unnamed_parameter_is_unbound_and_leaves_placeholders() -> Result<(), crate::PatternError> {
    let facts = facts_for("hello {name}", &[ParameterFacts::unnamed()])?;
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Unbound),
        "an unnamed parameter binds nothing"
    );
    assert_eq!(
        facts.unbound_placeholders(),
        ["name"],
        "the placeholder remains unclaimed"
    );
    Ok(())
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
fn pattern_without_placeholders_leaves_every_parameter_unbound() -> Result<(), crate::PatternError>
{
    let facts = facts_for(
        "a literal step",
        &[
            parameter("x", ParameterRole::NamedCapture),
            parameter("args", ParameterRole::Bundle),
        ],
    )?;
    assert_eq!(
        facts.allocation(0),
        Some(&Allocation::Unbound),
        "a named capture claims nothing without placeholders"
    );
    assert_eq!(
        facts.allocation(1),
        Some(&Allocation::Bundle),
        "a bundle is recorded even for an empty pattern"
    );
    assert!(
        facts.all_placeholders_claimed(),
        "an empty pattern has no unclaimed placeholders"
    );
    Ok(())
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
