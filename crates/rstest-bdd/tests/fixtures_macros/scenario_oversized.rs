//! Compile-time fixture for a feature file over the raw size limit.
//!
//! The staged `oversized.feature` holds `MAX_FEATURE_RAW_BYTES + 1` bytes, so
//! the loader rejects it before parsing.
use rstest_bdd_macros::scenario;

#[scenario(path = "oversized.feature")]
fn oversized() {}

fn main() {}
