//! Negative control N1: one seeded fault in `terminal_of`.
//!
//! The real specifications are present and the bad kernel replaces only
//! `terminal_of`, treating a passed record as a skip.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod real_kernel;
#[path = "n1_kernel.rs"]
mod kernel;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
