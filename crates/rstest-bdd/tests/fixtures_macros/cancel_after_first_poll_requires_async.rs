//! Compile-fail fixture: the cancellation attribute requires an `async fn`.
use rstest_bdd_test_macros::cancel_after_first_poll;

#[cancel_after_first_poll]
fn blocking_test() {}

fn main() {}
