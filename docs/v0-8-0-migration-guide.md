# Migration guide: v0.7.0 to v0.8.0

## Who should read this

Read this guide when you upgrade from `v0.7.0` to `v0.8.0`.

- Callers that configure `cargo-bdd` through OrthoConfig environment keys are
  affected by the configuration-conflict check.
- Embedders that call the removed `ServerState` workspace-lifecycle accessors
  must move to the lifecycle accessors or to `handle_initialise` at startup.
- Users of the `rstest-bdd-lsp` binary need no code changes.

## Impact at a glance

| Priority           | Area                        | What to do                                                                               |
| ------------------ | --------------------------- | ---------------------------------------------------------------------------------------- |
| Required           | `cargo-bdd` configuration   | Remove a `__`-nested key under a boolean field or remove the scalar.                     |
| Required if called | `ServerState` task access   | Replace `replace_workspace_task` and `take_workspace_task` with the lifecycle accessors. |
| Required if called | `ServerState` folder access | Replace `workspace_folders` with `workspace_lifecycle().folders()`.                      |
| Required if called | `ServerState` folder setter | Supply startup folders through `handle_initialise`, or drop the call.                    |
| Optional           | New lifecycle surface       | Use `workspace_lifecycle()` and `workspace_lifecycle_mut()` directly.                    |
| Optional           | Non-unwinding skips         | Use `skip_unless` or `rstest_bdd::skipped` where `skip!` cannot unwind.                  |

_Table 1: Obligations when moving from v0.7.0 to v0.8.0._

## 1. Remove overlapping `cargo-bdd` environment keys

`cargo-bdd` now uses OrthoConfig v0.12.0. A configuration field key and a
nested key beneath it are a configuration error instead of being resolved by
enumeration order or silently ignored.

### Before: environment keys

```plaintext
CARGO_BDD_CMDS_STEPS_SKIPPED=true
CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED=true
```

### After: environment keys

```plaintext
CARGO_BDD_CMDS_STEPS_SKIPPED=true
```

The four `cargo-bdd` settings are boolean fields, so they have no nested
schema. Remove the nested key and keep the boolean scalar whenever its value is
intended, whether `true` or `false`. A `false` scalar is a valid override of a
`skipped = true` value from a discovered file. If the scalar was unintended,
remove it as well and set the intended flat boolean field directly, for example
`CARGO_BDD_CMDS_STEPS_JSON=true`; `steps` JSON also requires skipped steps, so
pair it with `CARGO_BDD_CMDS_STEPS_SKIPPED=true` or pass `--skipped`.

## 2. Replace the removed `ServerState` lifecycle accessors

`rstest-bdd-server` now keeps in-flight workspace-lifecycle state in
`WorkspaceLifecycle`, a `#[doc(hidden)]` sub-struct owned by `ServerState`. The
language server's runtime behaviour is unchanged, but four public `ServerState`
methods are removed.

`WorkspaceLifecycle` is reachable only because the server binary is a separate
crate from the library; it is not part of the supported embedding API. Use the
composition-root accessors below rather than constructing or storing the
sub-struct.

### Before: lifecycle accessors

```rust,no_run
use tokio::task::JoinHandle;

use rstest_bdd_server::server::ServerState;

fn folders(state: &ServerState) -> usize {
    state.workspace_folders().len()
}

fn install(state: &mut ServerState, task: JoinHandle<()>) {
    state.replace_workspace_task(task);
}

fn take(state: &mut ServerState) -> Option<JoinHandle<()>> {
    state.take_workspace_task()
}
```

### After: lifecycle accessors

```rust,no_run
use tokio::task::JoinHandle;

use rstest_bdd_server::server::ServerState;

fn folders(state: &ServerState) -> usize {
    state.workspace_lifecycle().folders().len()
}

fn install(state: &mut ServerState, task: JoinHandle<()>) {
    state.workspace_lifecycle_mut().replace_task(task);
}

fn take(state: &mut ServerState) -> Option<JoinHandle<()>> {
    state.workspace_lifecycle_mut().take_task()
}
```

`ServerState::set_workspace_folders` has no direct replacement. Folder
selection is language-server startup state, not an embedding hook. Supply
startup folders through `rstest_bdd_server::handlers::handle_initialise`, whose
`InitializeParams` carries the `workspace_folders` field. `handle_initialise`
returns `ServerError::AlreadyInitialised` when the server has already been
initialized, so call it once during startup and treat a repeat as an error.

## 3. Move skips that must not unwind to the new routes

`skip!` records a skip by raising a panic payload that a generated step wrapper
catches. A test profile compiled with `panic = "abort"`, or the Cranelift
backend shipped by rustup, cannot unwind, so `skip!` aborts the test process
instead of recording a skip. The new routes record the skip without a panic;
`skip!` remains the ergonomic default wherever unwinding is available.

### Before: skipping with a panic

```rust
#[given("credentials are configured")]
fn credentials_configured() {
    if std::env::var_os("SCALEWAY_ACCESS_KEY").is_none() {
        skip!("Scaleway credentials are not configured");
    }
}
```

### After: a precondition or a returned skip

A prerequisite decided before any step runs is a `skip_unless` predicate:

```rust
use rstest_bdd::prelude::*;

fn scaleway_available() -> Result<(), String> {
    if std::env::var_os("SCALEWAY_ACCESS_KEY").is_some_and(|value| !value.is_empty()) {
        Ok(())
    } else {
        Err("Scaleway credentials are not configured".to_owned())
    }
}

#[scenario(
    path = "tests/features/scaleway.feature",
    skip_unless = scaleway_available,
)]
fn scaleway_lifecycle() {}
```

A skip decided partway through a step returns `rstest_bdd::skipped` from a
`StepResult`:

```rust
use rstest_bdd::{StepResult, given, skipped};

fn permission_granted() -> bool { true }

#[given("the caller has permission")]
fn caller_has_permission() -> StepResult<()> {
    if permission_granted() {
        Ok(())
    } else {
        return skipped("permissions denied");
    }
}
```

Both routes honour `fail_on_skipped` and `@allow_skipped` exactly as `skip!`
does. A skip without `@allow_skipped` still fails when `fail_on_skipped` is
enabled; under `panic = "abort"` that deliberate failure terminates the build,
which is the retained contract rather than a regression. See the
[users' guide section](users-guide.md#skipping-without-unwinding) for the full
rules.

## What does not need to change

- The `rstest-bdd-lsp` command-line flags, help text, precedence, and
  no-configuration output are unchanged.
- The language server's diagnostics, navigation, and deferred-save replay are
  unchanged.
- The four `cargo-bdd` boolean flags keep their names, help text, and
  precedence.
- A relative or drive-less rooted `HOME` or `USERPROFILE` is still resolved
  against the discovery working directory before discovery.
- The dependency floor stays Rust 1.89 for `cargo-bdd`; the library crates stay
  at Rust 1.88.

## Migration checklist

- [ ] Search configuration files and CI for a `CARGO_BDD_CMDS_` boolean key and
      a `__`-nested key under the same path.
- [ ] Remove the nested key. Keep the boolean scalar if its value is intended;
      otherwise remove the scalar and set the intended flat boolean field.
- [ ] Replace `workspace_folders` with `workspace_lifecycle().folders()`.
- [ ] Replace `replace_workspace_task` and `take_workspace_task` with the
      lifecycle accessors.
- [ ] Move startup folder selection to `handlers::handle_initialise`, or remove
      the `set_workspace_folders` call.
- [ ] Re-run the command or embedding that previously used the removed API.
- [ ] Move skip sites that run under `panic = "abort"` or Cranelift to
      `skip_unless` or a returned `StepResult`.

## Common errors and fixes

- **Error:** ``failed to load configuration for `steps`: environment key
  `skipped` conflicts: found object and string``
  - **Fix:** Remove the `CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED` key, or remove
    the scalar as described in step 1.
- **Error:** `server already initialised`
  - **Fix:** Call `handlers::handle_initialise` once during startup. If startup
    folders change, restart the server instead of calling it again.

## References

- [Users' guide](users-guide.md) for routine use and the
  [cargo-bdd configuration rules](users-guide.md#diagnostic-tooling).
- [Skipping without unwinding](users-guide.md#skipping-without-unwinding) for
  the precondition and returned-skip forms.
- [Developers' guide](developers-guide.md) for the internal ownership model and
  the `WorkspaceLifecycle` composition rules.
- [Design document](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026)
  for the `cargo-bdd` configuration boundary rationale.
