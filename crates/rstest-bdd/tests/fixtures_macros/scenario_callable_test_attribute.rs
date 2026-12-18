//! Compile-fail fixture: callable emission rejects a test-wrapper attribute.
use rstest_bdd_macros::scenario;

#[scenario(path = "basic.feature", attributes = [])]
#[test]
fn callable_test_attribute() {}

fn main() {}
