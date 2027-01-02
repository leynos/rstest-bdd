//! Precedence rows for an explicit `#[docstring]` marker on an
//! extractor-shaped target.
//!
//! The marker claims the parameter before the harness-extractor stage, so a
//! decoder may return a type that merely looks like `Harness<T>` or
//! `HarnessMut<T>`. These rows pin that ownership and confirm the marker keeps
//! its own conflict diagnostics for every other harness attribute.

use std::collections::HashSet;

use rstest::rstest;

use super::{super::super::Arg, tests::extract};

/// Classify a step and return its error message.
fn extract_error(source: &str) -> String {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    let mut placeholders = HashSet::new();
    match super::super::super::extract_args(&mut func, &mut placeholders) {
        Ok(_) => panic!("classification should fail for {source}"),
        Err(err) => err.to_string(),
    }
}

#[rstest]
#[case("fn s(#[docstring] document: app::Harness<Ctx>) {}")]
#[case("fn s(#[docstring(with = decode)] value: app::Harness<Ctx>) {}")]
#[case("fn s(#[docstring(with = decode)] value: app::HarnessMut<Ctx>) {}")]
fn explicit_docstring_marker_claims_extractor_shaped_targets(#[case] source: &str) {
    let args = extract(source, &[]);

    let [arg] = args.args.as_slice() else {
        panic!("expected exactly one argument, got {}", args.args.len());
    };
    assert!(
        matches!(arg, Arg::DocString { .. }),
        "an explicit #[docstring] must win over extractor-shaped types, got {arg:?}"
    );
}

#[rstest]
#[case(
    "fn s(#[docstring] #[harness_context] value: Harness<Ctx>) {}",
    "#[harness_context]"
)]
#[case(
    "fn s(#[docstring] #[datatable] value: Harness<Ctx>) {}",
    "#[datatable]"
)]
#[case(
    "fn s(#[docstring] #[step_args] value: Harness<Ctx>) {}",
    "#[step_args]"
)]
#[case("fn s(#[docstring] #[from(db)] value: Harness<Ctx>) {}", "#[from]")]
fn explicit_docstring_marker_keeps_its_conflict_diagnostics(
    #[case] source: &str,
    #[case] expected_attribute: &str,
) {
    let message = extract_error(source);

    assert!(
        message.contains("docstring") && message.contains("cannot be combined"),
        "the DocString conflict diagnostic should win: {message}"
    );
    assert!(
        message.contains(expected_attribute),
        "the diagnostic should name {expected_attribute}: {message}"
    );
}
