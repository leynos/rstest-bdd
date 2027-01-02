//! Negative control S2: one seeded fault in the resolution proof tree.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-patterns/src/score.rs"]
mod score;
#[path = "s2_resolution.rs"]
mod resolution;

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
#[path = "../witnesses.rs"]
mod witnesses;

fn main() {}
