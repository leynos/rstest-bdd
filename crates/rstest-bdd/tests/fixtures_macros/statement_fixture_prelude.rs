//! A copied example fixture shape compiles without the unpublished helper.
//!
//! The example fixtures stay statement-shaped, import the facade prelude, and
//! need no `rstest_bdd_test_macros` allowance even with `unused_braces` denied.
#![deny(unused_braces)]

use rstest::fixture;
use rstest_bdd::prelude::*;

#[fixture]
fn value() -> u32 {
    let value = 1;
    value
}

#[given("a statement-shaped fixture")]
fn statement_shape(value: u32) {
    assert_eq!(value, 1, "the fixture should supply one");
}

fn main() {}
