//! Negative control N4: one seeded fault in the kernel.
//!
//! The production types are re-exported from the real kernel; the bad module
//! replaces only `first_harness_conflict`.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"]
mod real_kernel;
#[path = "n4_kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
