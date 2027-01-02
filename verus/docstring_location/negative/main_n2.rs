//! Negative control N2: one seeded fault in the DocString kernel.
//!
//! The specification is the real one; the bad module replaces only the
//! kernel under test.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "n2_kernel.rs"]
mod kernel;
#[path = "../spec.rs"]
mod spec;

fn main() {}
