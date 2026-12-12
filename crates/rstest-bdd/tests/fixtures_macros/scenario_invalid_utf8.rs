//! Compile-time fixture for a feature file that is not valid UTF-8.
//!
//! The staged `invalid_utf8.feature` holds the bytes of
//! `invalid_utf8.feature.bytes`, which `std::fs::read_to_string` rejects.
use rstest_bdd_macros::scenario;

#[scenario(path = "invalid_utf8.feature")]
fn invalid_utf8() {}

fn main() {}
