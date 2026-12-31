//! Compile-fail fixture for the harness-extractor lifetime rules (D20).


use rstest_bdd::{Harness, HarnessMut};
use rstest_bdd_macros::when;

/// The harness context type.
struct Ctx<'a> {
    /// Borrowed data inside the context.
    borrowed: &'a str,
}

#[when("an extractor demands a static borrow")]
fn static_outer(cx: Harness<'static, Ctx<'static>>) { let _ = cx; }

#[when("an extractor's context names the step's lifetime")]
fn named_inner<'a>(cx: Harness<'a, Ctx<'a>>) { let _ = cx; }

#[when("an exclusive extractor's context names a lifetime")]
fn named_inner_mut<'a>(cx: HarnessMut<'a, Ctx<'a>>) { let _ = cx; }

fn main() { let _ = core::any::type_name::<Ctx<'static>>(); }
