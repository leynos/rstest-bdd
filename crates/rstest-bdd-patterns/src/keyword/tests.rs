//! Unit tests for step keyword parsing and conversion.

use rstest::rstest;

use super::*;

#[rstest]
#[case("Given", StepKeyword::Given)]
#[case("given", StepKeyword::Given)]
#[case(" WhEn ", StepKeyword::When)]
#[case("THEN", StepKeyword::Then)]
#[case("AND", StepKeyword::And)]
#[case(" but ", StepKeyword::But)]
fn parses_case_insensitively(#[case] input: &str, #[case] expected: StepKeyword) {
    let Ok(parsed) = input.parse::<StepKeyword>() else {
        panic!("test input should parse to a valid keyword: {input}");
    };
    assert_eq!(parsed, expected);
}

#[test]
fn rejects_invalid_keyword() {
    let result = "invalid".parse::<StepKeyword>();
    assert!(result.is_err());
    let err = result.expect_err("expected parse error for invalid keyword");
    assert_eq!(err.0, "invalid");
}

#[rstest]
#[case(StepType::Given, StepKeyword::Given)]
#[case(StepType::When, StepKeyword::When)]
#[case(StepType::Then, StepKeyword::Then)]
fn maps_step_type(#[case] ty: StepType, #[case] expected: StepKeyword) {
    let Ok(keyword) = StepKeyword::try_from(ty) else {
        panic!("test StepType should convert to StepKeyword: {ty:?}");
    };
    assert_eq!(keyword, expected);
}

#[test]
fn as_str_returns_canonical_name() {
    assert_eq!(StepKeyword::Given.as_str(), "Given");
    assert_eq!(StepKeyword::When.as_str(), "When");
    assert_eq!(StepKeyword::Then.as_str(), "Then");
    assert_eq!(StepKeyword::And.as_str(), "And");
    assert_eq!(StepKeyword::But.as_str(), "But");
}

#[test]
fn resolve_returns_previous_for_conjunctions() {
    let mut prev = Some(StepKeyword::When);
    assert_eq!(StepKeyword::And.resolve(&mut prev), StepKeyword::When);
    assert_eq!(StepKeyword::But.resolve(&mut prev), StepKeyword::When);
    // prev unchanged for conjunctions
    assert_eq!(prev, Some(StepKeyword::When));
}

#[test]
fn resolve_updates_previous_for_primary_keywords() {
    let mut prev = Some(StepKeyword::Given);
    assert_eq!(StepKeyword::When.resolve(&mut prev), StepKeyword::When);
    assert_eq!(prev, Some(StepKeyword::When));
    assert_eq!(StepKeyword::Then.resolve(&mut prev), StepKeyword::Then);
    assert_eq!(prev, Some(StepKeyword::Then));
}

#[test]
fn resolve_defaults_to_given_when_unseeded() {
    let mut prev = None;
    assert_eq!(StepKeyword::And.resolve(&mut prev), StepKeyword::Given);
    assert_eq!(prev, None); // conjunctions don't update prev
}

#[rstest]
#[case::leading_wildcard("*", None, StepType::Given)]
#[case::wildcard_after_primary("*", Some(StepType::Then), StepType::Then)]
#[case::conjunction_after_reset("And", Some(StepType::When), StepType::When)]
#[case::leading_conjunction("And", None, StepType::Given)]
fn resolve_step_type_continues_the_primary_context(
    #[case] raw_keyword: &str,
    #[case] seeded: Option<StepType>,
    #[case] expected: StepType,
) {
    let mut last_primary = seeded;
    let resolved = resolve_step_type(raw_keyword, StepType::Given, &mut last_primary);
    assert_eq!(
        resolved, expected,
        "resolved type for {raw_keyword:?} with seed {seeded:?}",
    );
    assert_eq!(
        last_primary, seeded,
        "wildcards and conjunctions must not replace the recorded primary",
    );
}

#[test]
fn resolve_step_type_records_primary_keywords() {
    let mut last_primary = None;
    assert_eq!(
        resolve_step_type("When", StepType::When, &mut last_primary),
        StepType::When,
        "a primary keyword resolves to its parsed type",
    );
    assert_eq!(
        last_primary,
        Some(StepType::When),
        "a primary keyword becomes the context for later steps",
    );
}

#[test]
fn localized_conjunctions_are_treated_as_primary_keywords() {
    // The pinned parser types a localized conjunction as the preceding
    // step's type, and reports `Given` after a bullet reset. The resolver
    // only recognizes English conjunctions, so the localized keyword
    // becomes the recorded primary. This pins the documented limitation.
    let mut last_primary = None;
    assert_eq!(
        resolve_step_type("Alors", StepType::Then, &mut last_primary),
        StepType::Then,
        "a localized primary keyword resolves to its parsed type",
    );
    assert_eq!(
        resolve_step_type("*", StepType::Given, &mut last_primary),
        StepType::Then,
        "a bullet after a localized primary continues it",
    );
    assert_eq!(
        resolve_step_type("Et", StepType::Given, &mut last_primary),
        StepType::Given,
        "the parser's reset type is kept for a localized conjunction",
    );
    assert_eq!(
        last_primary,
        Some(StepType::Given),
        "the localized conjunction becomes the recorded primary",
    );
    assert_eq!(
        resolve_step_type("*", StepType::Given, &mut last_primary),
        StepType::Given,
        "a later bullet inherits the localized conjunction's reset type",
    );
}
