//! Basic fixture and placeholder classification tests.

use super::*;

#[test]
fn context_new_links_borrows() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::from(["alpha".to_owned()]);
    {
        let ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
        ctx.placeholders.clear();
        ctx.extracted.push(Arg::DocString {
            pat: ident("docstring"),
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

    assert!(handled);
    assert!(matches!(
        extracted.args.as_slice(),
        [Arg::Fixture { pat: fixture_pat, name: fixture_name, .. }]
        if fixture_pat == &pat && fixture_name == &name
    ));
}
