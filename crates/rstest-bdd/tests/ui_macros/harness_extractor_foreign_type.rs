//! Compile-fail fixture for a lookalike `Harness` type without an opt-out.
//!
//! The generated wrapper routes the parameter through the sealed
//! `HarnessView` trait, whose `on_unimplemented` diagnostic names the
//! `#[from(..)]` opt-out.

#![allow(dead_code)]

use rstest_bdd_macros::when;

/// The harness context type.
struct Ctx;

/// A local type whose name looks like an extractor.
///
/// It carries an outer lifetime so the macro's `'_` insertion does not fail
/// with E0107 first: the failure under test is the missing `HarnessView`
/// implementation, not a malformed type.
struct Harness<'a, T>(&'a T);

#[when("a foreign harness type is not opted out")]
fn foreign(cx: Harness<Ctx>) { let _ = cx.0; }

fn main() {}
