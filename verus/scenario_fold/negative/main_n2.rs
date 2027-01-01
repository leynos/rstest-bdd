//! Negative control N2: one seeded fault in `first_terminal_index`.
//!
//! The real specifications are present and the bad kernel replaces only
//! `first_terminal_index`, returning the index after the first terminal
//! instead of the terminal's own index.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod real_kernel;
#[path = "n2_kernel.rs"]
mod kernel;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
