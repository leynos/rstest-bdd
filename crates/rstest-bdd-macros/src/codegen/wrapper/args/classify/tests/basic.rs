//! Basic fixture and placeholder classification tests.

// Relative because `args/mod.rs` is included by `#[path]` in the standalone
// `tests/args.rs` crate, where `crate::codegen` does not exist.
use super::{super::super::harness_extractor::ParamLabel, *};

#[test]
fn context_new_links_borrows() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::from(["alpha".to_owned()]);
    {
        let ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
        ctx.placeholders.clear();
        ctx.extracted.push(Arg::DocString {
            pat: ident("docstring"),
            binding: crate::codegen::wrapper::args::DocStringBinding::Legacy,
        });
    }
    assert!(placeholders.is_empty());
    assert!(matches!(
        extracted.args.first(),
        Some(Arg::DocString { .. })
    ));
}

#[test]
fn classify_fixture_or_step_claims_placeholder_as_step() {
    assert_classifies_as_step(
        HashSet::from(["value".to_owned()]),
        quote!(value: String),
        "value",
        quote!(String),
    );
}

#[test]
fn classify_fixture_or_step_falls_back_to_fixture() {
    let (extracted, handled, _) =
        execute_classify_fixture_or_step(HashSet::new(), quote!(dep: usize), "dep", quote!(usize));
    let pat = ident("dep");
    let name = ident("dep");

    assert!(handled, "the argument should classify as a fixture");
    assert!(
        matches!(
            extracted.args.as_slice(),
            [Arg::Fixture { pat: fixture_pat, name: fixture_name, .. }]
            if matches!(fixture_pat, ParamLabel::Named(label_ident) if label_ident == &pat)
                && fixture_name == &name
        ),
        "expected one `dep` fixture with the label `dep`, got {} arguments",
        extracted.args.len()
    );
}
