//! Compile-fail fixture: callable emission cannot produce an async function.
//!
//! The rejection must happen against the annotated signature, before the
//! feature file is loaded.
use rstest_bdd_macros::scenario;

#[scenario(path = "basic.feature", attributes = [])]
async fn callable_async() {}

fn main() {}
