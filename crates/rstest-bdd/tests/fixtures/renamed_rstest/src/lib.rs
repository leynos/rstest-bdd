//! Standalone fixture crate for the renamed-`rstest` claim.
//!
//! Its purpose is its manifest and its integration test: the package
//! depends on `rstest-bdd` and on `rstest` under the alias `my_rstest`, and
//! both `#[scenario]` and `scenarios!` must emit `#[my_rstest::rstest]`. The
//! library is deliberately empty.
