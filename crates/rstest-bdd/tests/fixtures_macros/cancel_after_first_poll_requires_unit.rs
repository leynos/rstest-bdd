//! Compile-fail fixture: the cancellation attribute requires `()` output.
use rstest_bdd_test_macros::cancel_after_first_poll;

#[cancel_after_first_poll]
async fn fallible_test() -> Result<(), ()> { Ok(()) }

fn main() {}
