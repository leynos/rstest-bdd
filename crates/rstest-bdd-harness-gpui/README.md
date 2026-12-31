# rstest-bdd-harness-gpui

GPUI harness adapter and attribute policy for the `rstest-bdd` workspace.

This crate provides:

- `GpuiHarness`, which executes scenario runners inside GPUI's test harness.
- `GpuiAttributePolicy`, which emits `#[rstest::rstest]` and `#[gpui::test]`.

`rstest-bdd-harness-gpui` 0.7.0 requires `gpui ^0.3.0`. Declare GPUI with
`default-features = false, features = ["test-support"]` and leave the `stacker`
feature disabled so the dependency graph does not pull in the `stacksafe` and
`proc-macro-error2` chain. The adapter requires Rust 1.100 or newer because
GPUI 0.3.0's resolved dependencies and source set that stable floor.
