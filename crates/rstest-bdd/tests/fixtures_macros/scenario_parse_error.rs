//! Compile-time fixture for a feature file the Gherkin parser rejects.
//!
//! The annotated docstring has no closing delimiter, so the source rewrite
//! fails to parse and the loader must report the feature path.
use rstest_bdd_macros::scenario;

#[scenario(path = "unclosed_docstring.feature")]
fn unclosed_docstring() {}

fn main() {}
