//! Negative control S0: the vacuity probe.
//!
//! The real proof tree is present, and the probe asserts `false` after using
//! the order lemmas and the resolution contract. A passing probe would mean
//! the proof context is contradictory.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-patterns/src/resolution.rs"]
mod resolution;
#[path = "../../../crates/rstest-bdd-patterns/src/score.rs"]
mod score;

#[path = "../contract_lemmas.rs"]
mod contract_lemmas;
#[path = "../fold_lemmas.rs"]
mod fold_lemmas;
#[path = "../max_indices_lemmas.rs"]
mod max_indices_lemmas;
#[path = "../order_lemmas.rs"]
mod order_lemmas;
#[path = "../spec.rs"]
mod spec;
#[path = "s0_probe.rs"]
mod s0_probe;

fn main() {}
