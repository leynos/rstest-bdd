//! Verus proof root for the escape-aware Examples row scanner.
//!
//! `scan_row` in `crates/rstest-bdd-patterns/src/examples/scanner.rs` is the
//! production function both the macro and the language server call. The proof
//! imports that file with `#[path]`, so the executable loop proved here is the
//! loop the crate ships. `spec.rs` defines escape parity and the separator
//! recursion; `lemma_state.rs` holds the loop-step lemmas the production body
//! calls; `lemma_spans.rs` proves the cell-span ordering; `witnesses.rs` shows
//! the contract is non-vacuous. The malformed-row recovery fallback in the
//! macro is outside any claim about valid AST construction.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-patterns/src/examples/bounds.rs"]
mod bounds;
#[path = "../../crates/rstest-bdd-patterns/src/examples/scanner.rs"]
mod scanner;
mod lemma_spans;
mod lemma_state;
mod spec;
mod witnesses;

fn main() {}
