//! Re-exports shared `rstest-bdd` test support for integration tests.

pub use rstest_bdd::test_support::{compiled, expect_placeholder_syntax, poll_step_future};

// Each integration-test binary includes this module but uses only the helpers
// its own tests need. Naming all three keeps the unused re-exports from
// tripping `unused_imports` under `-D warnings` in the binaries that use
// fewer than three.
const _: () = {
    let _ = compiled;
    let _ = expect_placeholder_syntax;
    let _ = poll_step_future;
};
