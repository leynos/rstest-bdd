//! Compile-pass fixture for the shared step-pattern compiler.
//!
//! Exercises duplicate placeholders, hints, escaped braces, doubled braces,
//! stray balanced braces, nested braces, non-name-start brace literals and
//! trailing body text after a hint-free name through real proc-macro
//! expansion.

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

#[given("digits {1x} and spaces { 1x}")]
fn non_name_start_braces() {}

#[given("trailing {name extra} and {name-extra}")]
fn trailing_body_text(name: String) {
    let _ = name;
}

fn main() {}
