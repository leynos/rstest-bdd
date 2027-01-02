//! Negative control N1: the real proof tree with one seeded kernel fault.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "n1_kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../../../crates/rstest-bdd-patterns/src/source/kernel.rs"]
mod real_kernel;
#[path = "../spec.rs"]
mod spec;

fn main() {}
