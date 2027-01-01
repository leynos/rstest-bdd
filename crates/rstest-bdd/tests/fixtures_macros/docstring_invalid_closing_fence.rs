//! Compile-time fixture for a DocString closing fence with trailing text.
//!
//! The pinned parser rejects this feature before the DocString rewrite runs,
//! so the build reports the parse error for the feature path, never a
//! recovered later fence.
use rstest_bdd_macros::scenario;

#[scenario(path = "docstring_invalid_closing_fence.feature")]
fn invalid_closing_fence() {}

fn main() {}
