//! Compile-fail fixture: a `#[docstring]` marker on an extractor-shaped
//! target keeps its own conflict diagnostics.
//!
//! The explicit marker must claim the parameter before the harness-extractor
//! stage, so each genuinely conflicting marker combination is reported as a
//! `#[docstring]` conflict rather than as a harness extractor misuse.

use rstest_bdd_macros::given;

/// An application type whose final path segment reads like a harness
/// extractor.
#[expect(
    dead_code,
    reason = "compile-fail fixture names the extractor-shaped type in step signatures"
)]
struct Harness<T>(T);

/// A decoder whose output type is extractor-shaped.
fn decode(_document: rstest_bdd::DocStringRef<'_>) -> Result<Harness<String>, String> {
    Ok(Harness(String::new()))
}

#[given("a docstring conflicts with harness context")]
fn docstring_with_harness_context(
    #[docstring]
    #[harness_context]
    document: Harness<String>,
) {
    let _ = document.0;
}

#[given("a decoded docstring conflicts with harness context")]
fn decoded_docstring_with_harness_context(
    #[docstring(with = decode)]
    #[harness_context]
    document: Harness<String>,
) {
    let _ = document.0;
}

#[given("a docstring conflicts with a datatable")]
fn docstring_with_datatable(
    #[docstring]
    #[datatable]
    document: Harness<String>,
) {
    let _ = document.0;
}

#[given("a docstring conflicts with step args")]
fn docstring_with_step_args(
    #[docstring]
    #[step_args]
    document: Harness<String>,
) {
    let _ = document.0;
}

#[given("a docstring conflicts with an explicit fixture source")]
fn docstring_with_from(
    #[docstring]
    #[from(db)]
    document: Harness<String>,
) {
    let _ = document.0;
}

fn main() {}
