//! Compile-pass fixture pinning the GPUI 0.3 `#[gpui::test]` expansion hooks.
//!
//! The attribute macro expands a test function into a `gpui::run_test` closure
//! that cleans each injected context up with `run_until_parked`,
//! `forbid_parking`, and `quit`, then calls `dispatcher.drain_tasks()`. This
//! fixture compiles that expansion against the workspace shim, so a missing
//! `TestAppContext::run_until_parked` or `TestDispatcher::drain_tasks` breaks
//! the build instead of being caught only by the published end-to-end run.
#![deny(deprecated)]

#[gpui::test]
fn gpui_test_with_mutable_context(context: &mut gpui::TestAppContext) {
    context.run_until_parked();
    let dispatcher = context.dispatcher();
    dispatcher.drain_tasks();
    dispatcher.forbid_parking();
    let _ = context.executor();
}

fn main() {}
