//! Re-exports shared `rstest-bdd` test support for integration tests.
//!
//! Each integration binary includes this module and imports only the helpers
//! its own tests call. A glob keeps the facade from naming helpers the binary
//! does not use; naming them would leave unused re-exports in every binary
//! that needs fewer than all of them.

pub use rstest_bdd::test_support::*;
