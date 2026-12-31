//! Negative control N6 (sticky-spec parity): seeded fault in the scanner
//! specification. The filename deliberately does not end in `main.rs`, so the
//! prover-tools fake treats it as a negative control root rather than a
//! registered proof root.
//!
//! The production scanner is the real file; `spec_negative.rs` replaces the
//! independent specification with one whose escape parity sticks, so the
//! `scan_row` contract fails on a row with an even backslash run before a
//! pipe. That single seeded failure is the evidence the proof is not vacuous.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-patterns/src/examples/bounds.rs"]
mod bounds;
#[path = "../spec_negative.rs"]
mod spec;
#[path = "../../../crates/rstest-bdd-patterns/src/examples/scanner.rs"]
mod scanner;

// The production scan_row body cites these lemmas; the negative root shares
// the parent proof's lemmas so the seeded fault is the only change.
#[path = "../lemma_state.rs"]
mod lemma_state;

fn main() {}
