//! Compile-fail fixture: a zero-case outline with a non-canonical adapter path.
//!
//! The aliased attribute policy would raise W001, but the empty outline
//! produces no tests and the expansion reports the no-scenarios error instead.
//! The error must suppress the warning on both channels, so the snapshot
//! contains only the no-scenarios diagnostic.
#![deny(deprecated)]

use rstest_bdd_macros::scenarios;

mod alias {
    //! Deliberately re-exports the Tokio harness crate so the macro receives a
    //! non-canonical path and would raise W001.

    // A rejected expansion never references the path, so expecting the unused
    // re-export keeps the snapshot to the boundary diagnostic alone and fails
    // if a future expansion starts using it.
    #[expect(
        unused_imports,
        reason = "a rejected expansion never references the aliased adapter path"
    )]
    pub use rstest_bdd_harness_tokio;
}

scenarios!(
    "empty_outline_alias_fallback.feature",
    attributes = alias::rstest_bdd_harness_tokio::TokioAttributePolicy,
);

fn main() {}
