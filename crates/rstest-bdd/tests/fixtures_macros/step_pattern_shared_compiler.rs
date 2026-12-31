//! Compile-pass fixture for the shared step-pattern compiler.
//!
//! Exercises duplicate placeholders, hints, escaped braces, doubled braces,
//! stray balanced braces, and nested braces through real proc-macro expansion.

use rstest_bdd_macros::given;

#[given("first {x} then {x} and {n:u32}")]
fn duplicates_and_hints(x: String, n: u32) {
    let _ = (x, n);
}

#[given(r"escaped \{brace\} and {{doubled}} {value}")]
fn escaped_and_doubled(value: String) {
    let _ = value;
}

#[given("stray { literal } and {name}")]
fn stray_braces(name: String) {
    let _ = name;
}

#[given("nested {outer {inner}} tail")]
fn nested_body(outer: String) {
    let _ = outer;
}

fn main() {}
