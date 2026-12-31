# Architectural decision record (ADR) 0044: Retain the vendored GPUI test shims

## Status

Accepted (2026-12-30): the workspace keeps its `vendor/gpui` and
`vendor/gpui-macros` shims, aligned to the GPUI 0.3.0 test surface, while the
standalone published fixtures verify the real crates.io crate and the component
dependency graph.

## Date

2026-12-30.

## Context and problem statement

`rstest-bdd-harness-gpui` consumes a small part of GPUI's test-support surface:
`#[gpui::test]`, `run_test`, `TestDispatcher`, `TestAppContext`, and, for the
stateful regression suite, the durable `Entity<T>` and `AnyWindowHandle`
handles. The workspace resolves that surface through the publish-excluded
`vendor/gpui` and `vendor/gpui-macros` shims, so ordinary builds and tests run
without GPUI's graphics and windowing stack and without the nightly toolchain
its own fixture pins.

GPUI 0.3.0 changes the dependency graph that motivated this issue. It makes
`stacksafe` optional behind the non-default `stacker` feature, so a consumer
can leave the `stacksafe` 0.1 line and its `proc-macro-error2` future
incompatibility warning. It also keeps the test-support items the harness uses,
with the same names and `test-support` gating, though `TestDispatcher` gains
scheduler methods and the `#[gpui::test]` expansion changes its cleanup order
and absolute `::gpui::` paths.

The deliberate choice left to this repository is whether the workspace shims
should be retired in favour of the real crate or retained and aligned to 0.3.0.
Retiring them would change the ordinary workspace test suite: `stateful_window`
asserts the shim's typed `EntityError` and foreign-window rejection, and the
shim returns owned `VisualTestContext` values and `Option`/`Result` wrappers
where published GPUI returns borrowed contexts and bare values. It would also
add native-system requirements to every contributor workspace. The published
fixtures already provide a compile-checked and executable boundary against the
real crate.

## Decision drivers

- Preserve the existing behavioural suites and their documented shim API.
- Prove the published harness resolves and runs against real GPUI 0.3.x.
- Keep the ordinary workspace build free of GPUI's native dependencies.
- Keep the shim small, rather than expanding it into a general GPUI runtime.
- Record the deliberate API differences so downstream readers are not misled.

## Requirements

- The workspace resolves `gpui` and `gpui-macros` at 0.3.0 through the shims,
  with caret semver requirements and `test-support` enabled.
- The `stacker` feature remains off, so `stacksafe` cannot re-enter the graph.
- The shim exposes the 0.3.0 signatures and macro cleanup behaviour the harness
  uses, without claiming full GPUI compatibility.
- The standalone fixtures resolve real crates.io `gpui 0.3.0` and a
  `gpui-component` 1.0.0 consumer graph with a single GPUI node and no
  `stacksafe` or `proc-macro-error2` chain.
- The users' guide and design document carry the updated mapping table.

## Options considered

### Option A: Retire the shims and use crates.io GPUI in the workspace

Rejected for this release. The shim is part of the `stateful_window` and
harness test contracts: its owned `VisualTestContext`, `Option`/`Result` return
values, typed `EntityError`, `Copy` entity handles, and foreign-window
rejection are asserted directly. Rewriting those suites and adding native
window libraries to every workspace build is a larger behavioural change than
the dependency adoption. The published fixtures already exercise the real crate.

### Option B: Keep the shims and align them to GPUI 0.3.0

Accepted. Bump both shim package versions and the workspace requirement to
0.3.0, keep `default-features = false` with `test-support`, leave `stacker`
disabled, and add only the dispatcher/context hooks and cleanup call that the
0.3.0 macro surface uses. Record the window/entity shape differences in the
mapping table and this record. Verify the real crate through the published API
fixture, the published end-to-end fixture, and the component compatibility
graph check.

### Option C: Keep the shims at 0.2.2 while publishing the harness against 0.3

Rejected. The workspace manifest and the published manifest would disagree, and
the dependency-graph regression could not be exercised through the workspace
build.

## Decision outcome

The workspace keeps `gpui` and `gpui-macros` as path dependencies at version
0.3.0, with `gpui`'s `test-support` feature enabled and its defaults disabled.

`vendor/gpui` keeps its minimal test surface. `TestDispatcher` matches the
0.3.0 constructor and exposes the `drain_tasks` and `forbid_parking` hooks, and
`TestAppContext` exposes `run_until_parked`. The shim's window and entity API
deliberately remains its own: `add_window_view` takes a one-argument closure
and returns an owned `VisualTestContext`, `VisualTestContext::from_window`
returns an `Option`, entity reads and updates return `Option`/`Result`, and
`Entity<T>` is `Copy`. These differences are documented in the
vendored-to-published mapping tables in `docs/users-guide.md` and
`docs/rstest-bdd-design.md`, which now name published GPUI 0.3.0.

The shim's `#[gpui::test]` macro keeps the harness-used shape: one iteration,
no retries, optional `on_fail_fn`, context construction before the test body,
and cleanup that drains, forbids parking, quits, and drains again before
`dispatcher.drain_tasks()`. It is not expanded into a general GPUI macro and
does not accept the upstream attribute arguments.

The published checks remain the proof of the real crate: the API fixture
compiles against crates.io `gpui 0.3.0`, the end-to-end fixture runs stateful
scenarios against it through the staged 0.7.0 harness, and the staged package
manifest check rejects a path, Git override, `stacker` feature, missing
`test-support`, or non-caret registry requirement.

## Consequences

- Ordinary workspace tests keep their current shim behaviour and need no
  native GPUI libraries; the shim must be kept in step with each future GPUI
  version that the harness supports.
- The published fixtures and the staged component graph check are the places
  where the real crate and its dependency graph are verified.
- Downstream readers must still consult the mapping table when translating
  vendored stateful snippets to published GPUI.
