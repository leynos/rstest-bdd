//! Unit tests for indexed parameter-role evidence.

use rstest::rstest;
use rstest_bdd_patterns::binding::{ParameterFacts, ParameterRole};

use super::*;

/// Classify the parameters of one signature source string.
fn classify(source: &str) -> syn::Result<StepParameterEvidence> {
    let func: syn::ItemFn = syn::parse_str(source)?;
    Ok(StepParameterEvidence::classify(&func.sig.inputs))
}

#[rstest]
#[case::plain("fn s(count: u32) {}", ParameterRole::NamedCapture, true)]
#[case::explicit_from(
    "fn s(#[from(count)] renamed: u32) {}",
    ParameterRole::NamedCapture,
    true
)]
#[case::explicit_from_reserved_name(
    "fn s(#[from(count)] datatable: Vec<Vec<String>>) {}",
    ParameterRole::GherkinArgument,
    true
)]
#[case::bare_from("fn s(#[from] count: u32) {}", ParameterRole::NamedCapture, true)]
#[case::datatable(
    "fn s(datatable: Vec<Vec<String>>) {}",
    ParameterRole::GherkinArgument,
    true
)]
#[case::docstring("fn s(docstring: String) {}", ParameterRole::GherkinArgument, true)]
#[case::datatable_attr(
    "fn s(#[datatable] rows: MyTable) {}",
    ParameterRole::GherkinArgument,
    true
)]
#[case::step_args(
    "#[allow(unused)] fn s(#[step_args] args: Args) {}",
    ParameterRole::Bundle,
    true
)]
#[case::harness_context("fn s(#[harness_context] cx: &Ctx) {}", ParameterRole::Excluded, true)]
#[case::extractor("fn s(cx: Harness<Ctx>) {}", ParameterRole::Excluded, true)]
#[case::extractor_mut("fn s(cx: HarnessMut<'_, Ctx>) {}", ParameterRole::Excluded, true)]
#[case::extractor_referenced("fn s(cx: &Harness<Ctx>) {}", ParameterRole::Excluded, false)]
#[case::extractor_opt_out_from(
    "fn s(#[from(other)] cx: Harness<Ctx>) {}",
    ParameterRole::NamedCapture,
    true
)]
#[case::extractor_bare_from("fn s(#[from] cx: Harness<Ctx>) {}", ParameterRole::NamedCapture, true)]
#[case::reserved_marker_reference(
    "fn s(#[harness_context] cx: &Harness<Ctx>) {}",
    ParameterRole::Excluded,
    true
)]
#[case::reserved_from_reference(
    "fn s(#[from(rstest_bdd_harness_context)] cx: &Harness<Ctx>) {}",
    ParameterRole::NamedCapture,
    true
)]
#[case::reserved_ident_reference(
    "fn s(rstest_bdd_harness_context: &Harness<Ctx>) {}",
    ParameterRole::NamedCapture,
    true
)]
#[case::reserved_from_owned(
    "fn s(#[from(rstest_bdd_harness_context)] cx: Harness<Ctx>) {}",
    ParameterRole::Excluded,
    false
)]
#[case::marker_with_owned_extractor(
    "fn s(#[harness_context] cx: Harness<Ctx>) {}",
    ParameterRole::Excluded,
    false
)]
#[case::extractor_named_datatable(
    "fn s(datatable: Harness<Ctx>) {}",
    ParameterRole::Excluded,
    false
)]
#[case::step_args_reference("fn s(#[step_args] args: &Args) {}", ParameterRole::Excluded, false)]
#[case::malformed_datatable(
    "fn s(#[datatable(x)] rows: MyTable) {}",
    ParameterRole::Excluded,
    false
)]
#[case::datatable_on_docstring(
    "fn s(#[datatable] docstring: String) {}",
    ParameterRole::Excluded,
    false
)]
#[case::static_extractor("fn s(cx: Harness<'static, Ctx>) {}", ParameterRole::Excluded, false)]
#[case::unsized_extractor("fn s(cx: Harness<str>) {}", ParameterRole::Excluded, false)]
#[case::borrowed_context("fn s<'a>(cx: Harness<&'a str>) {}", ParameterRole::Excluded, false)]
#[case::reserved_ident_wrong_type("fn s(datatable: u32) {}", ParameterRole::GherkinArgument, false)]
#[case::reserved_malformed_from(
    "fn s(#[from(a)] #[from(b)] docstring: String) {}",
    ParameterRole::Excluded,
    false
)]
#[case::wildcard("fn s(_: u32) {}", ParameterRole::Excluded, false)]
#[case::malformed_from("fn s(#[from = \"x\"] a: u32) {}", ParameterRole::Excluded, false)]
fn classifies_one_parameter(
    #[case] source: &str,
    #[case] role: ParameterRole,
    #[case] complete: bool,
) -> syn::Result<()> {
    let evidence = classify(source)?;
    assert_eq!(
        evidence.parameters().first().map(ParameterFacts::role),
        Some(role),
        "role for {source}"
    );
    assert_eq!(
        evidence.is_complete(),
        complete,
        "completeness for {source}"
    );
    Ok(())
}

#[test]
fn receiver_and_conflicting_attributes_are_incomplete() -> syn::Result<()> {
    assert!(
        !classify("fn s(self, a: u32) {}")?.is_complete(),
        "a receiver cannot be classified"
    );
    assert!(
        !classify("fn s(#[step_args] #[harness_context] cx: Ctx) {}")?.is_complete(),
        "conflicting role attributes are rejected by the macro"
    );
    assert!(
        !classify("fn s(#[from(a)] #[from(b)] x: u32) {}")?.is_complete(),
        "a duplicate #[from] is rejected by the macro"
    );
    assert!(
        !classify("fn s(#[step_args] #[step_args] args: Args) {}")?.is_complete(),
        "a duplicate #[step_args] marker is rejected by the macro"
    );
    assert!(
        !classify("fn s(#[step_args(x)] args: Args) {}")?.is_complete(),
        "a #[step_args] marker taking arguments is rejected by the macro"
    );
    assert!(
        !classify("fn s(#[harness_context] #[datatable] cx: Ctx) {}")?.is_complete(),
        "harness context and datatable markers conflict"
    );
    assert!(
        !classify("fn s(#[datatable] #[from(x)] rows: MyTable) {}")?.is_complete(),
        "#[datatable] cannot be combined with #[from]"
    );
    Ok(())
}

#[test]
fn explicit_from_name_is_recorded_verbatim() -> syn::Result<()> {
    let evidence = classify("fn s(#[from(_count)] renamed: u32) {}")?;
    let facts = evidence.parameters().first().expect("one parameter");
    assert_eq!(
        facts.binding_key(),
        Some("_count"),
        "explicit name must not be normalized"
    );
    Ok(())
}

#[test]
fn reserved_argument_keeps_an_explicit_from_override() -> syn::Result<()> {
    let evidence = classify("fn s(#[from(count)] datatable: Vec<Vec<String>>) {}")?;
    let facts = evidence.parameters().first().expect("one parameter");
    assert_eq!(
        facts.role(),
        ParameterRole::GherkinArgument,
        "the reserved identifier still classifies as a Gherkin argument"
    );
    assert_eq!(
        facts.binding_key(),
        Some("count"),
        "an explicit #[from] override is kept for the shared derivation"
    );
    Ok(())
}

#[test]
fn file_evidence_looks_up_steps_by_index() -> syn::Result<()> {
    let first = classify("fn a(x: u32) {}")?;
    let second = classify("fn b(y: u32) {}")?;
    let file = FileParameterEvidence::new(vec![first.clone(), second.clone()]);
    assert_eq!(file.len(), 2, "file evidence records both steps");
    assert_eq!(
        file.as_slice().first(),
        Some(&first),
        "the first step keeps source order"
    );
    assert_eq!(
        file.as_slice().get(1),
        Some(&second),
        "the second step follows in source order"
    );
    assert_eq!(
        file.as_slice().get(2),
        None,
        "there is no evidence beyond the two steps"
    );
    Ok(())
}
