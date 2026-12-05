# Migration guide: v0.10.0 to v0.11.0

## Who should read this

Read this guide before upgrading an application or library from OrthoConfig
v0.10.0 to v0.11.0. An application that derives its configuration can continue
to load it the same way. Review any integration code and generated metadata
tests listed below.

Review these areas before release:

- Rust code that builds documentation IR or an `AgentCommand` with a struct
  literal must name the new `renderer` field;
- test code that imports `ortho_config_test_helpers::figment` must move to
  injected sources; and
- authors who want to describe how a command renders can now adopt a
  `renderer(...)` declaration.

Readers of older JSON can continue to decode it. Snapshots and validators that
expect an exact set of keys should account for the `renderer` key in generated
agent context. Existing Fluent catalogues work with the upgraded application.

## Impact at a glance

| Priority             | Area                       | What to do                                                                   |
| -------------------- | -------------------------- | ---------------------------------------------------------------------------- |
| **Required**         | Dependency versions        | Update every OrthoConfig crate requirement to v0.11.0 together.              |
| **Required if used** | Documentation-IR literals  | Name `renderer: None`, or the declared records, when building `DocMetadata`. |
| **Required if used** | `AgentCommand` literals    | Supply `renderer: RendererContract::default()`.                              |
| **Optional**         | Renderer declarations      | Add `renderer(human(...), machine(...))` to a command that needs it.         |
| **Optional**         | Agent-native policy checks | Read the projected `renderer` block from agent context.                      |
| **Optional**         | Bridge-cache metrics       | Enable the `metrics` feature; the CLI exports the counters as `tracing`.     |
| **Optional**         | Test subprocesses          | Depend on `ortho_config_test_helpers` and call `run_with_deadline`.          |
| **Required if used** | Figment Jail test helpers  | Replace `figment::with_jail` and `figment_error` with injected sources.      |
| **Optional**         | Process-mutating helpers   | Replace `env::set_var`, `env::lock`, `cwd::set_dir` with a `MapEnv`.         |
| **Optional**         | Injected environment       | Load with `load_from_iter_with_env` and pin the directory on a `MapEnv`.     |

_Table 1: Application-facing work when moving from v0.10.0 to v0.11.0._

## 1. Update dependency versions

Update the runtime crate, and any direct macro or tooling dependency, as one
unit.

Before:

```toml
[dependencies]
ortho_config = { version = "0.10.0", features = ["yaml"] }
```

After:

```toml
[dependencies]
ortho_config = { version = "0.11.0", features = ["yaml"] }
```

## 2. Name `renderer` in documentation-IR literals

`ortho_config::docs::DocMetadata` and the `cargo-orthohelp` mirror of it gained
a `renderer` field. The field is optional and is omitted when undeclared, so
JSON written by an earlier release still deserializes, and a document that
declares nothing looks exactly as it did before.

Before:

```rust,no_run
let metadata = DocMetadata {
    ir_version: "2.0".to_owned(),
    app_name: "demo".to_owned(),
    // … the remaining fields, as before
};
```

After:

```rust,no_run
let metadata = DocMetadata {
    ir_version: "2.0".to_owned(),
    app_name: "demo".to_owned(),
    renderer: None,
    // … the remaining fields, as before
};
```

A document that does declare renderer metadata names both records instead.

```rust,no_run
let metadata = DocMetadata {
    ir_version: "2.0".to_owned(),
    app_name: "demo".to_owned(),
    renderer: Some(RendererMetadata {
        human: Some(RendererRecord {
            supported: Some(true),
            ..RendererRecord::default()
        }),
        machine: None,
    }),
    // … the remaining fields, as before
};
```

## 3. Supply a renderer contract on `AgentCommand`

`ortho_config::agent_context::AgentCommand` gained the same field, typed as
`RendererContract`. `AgentCommand` does not implement `Default`, so a struct
literal must now name the field:

After:

```rust,no_run
let command = AgentCommand {
    // … the remaining fields, as before
    renderer: RendererContract::default(),
};
```

`RendererContract::default()` is the legacy claim, not an observation: human
output supported, machine output not. Use it for a command that declares
nothing. If your code already declares renderer metadata, project that
declaration instead.

## 4. Review generated renderer metadata

The field is `#[serde(default)]` on both the authoring IR and the agent-context
wire. As a result:

- JSON produced by v0.10.0 still decodes without a `renderer` key;
- v0.11.0 agent context always includes `renderer` for each command, even when
  the application uses the default contract. Update snapshots and fixed-key
  validators to accept the extra key;
- documentation IR omits `renderer` when the command leaves it undeclared;
- unknown policy tokens still normalize to `unknown` on the tolerant
  agent-context side, and still fail on the strict authoring side.

Agent context stays at schema version 1 and documentation IR stays at 2.0.
Roadmap 13.1 tracks a constructor-based remedy for the Rust source break.

## 5. Optionally declare how a command renders

Adoption is a sibling attribute to `behaviour(...)`, scoped the same way.

```rust,ignore
use clap::Parser;
use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Debug, Parser, Deserialize, OrthoConfig)]
#[ortho_config(
    prefix = "DEMO",
    renderer(
        human(supported = true, colour = "auto", width = "terminal"),
        machine(supported = true, stdout = "structured")
    )
)]
struct DemoConfig {
    /// Recipient to greet.
    recipient: String,
}
```

The declaration is descriptive. It records what the author claims, and nothing
is inferred from command names, flags, terminal detection, or the locale. A
subcommand does not inherit its parent's declaration. The vocabulary, the
defaults, and the omission-versus-null rule live in
[ADR-0016](adrs/adr-0016-dual-renderer-metadata-surface.md), and the
[user's guide](users-guide.md#declare-how-a-command-renders-its-output) shows
the accepted keys with worked examples.

## 6. Collect bridge-cache metrics from the CLI

The `metrics` feature is new in `cargo-orthohelp` v0.11.0; the published
v0.10.0 package does not carry it. The feature emits
`cargo_orthohelp.bridge_cache.events` with the bounded `operation` and
`outcome` labels described in the
[user's guide](users-guide.md#collect-bridge-cache-metrics). The standalone
`cargo-orthohelp` binary installs a `tracing`-backed recorder at startup, so a
build with `--features metrics` exports each counter update to standard error
as a structured `tracing` event under the `cargo_orthohelp::metrics` target:

```console
RUST_LOG=cargo_orthohelp::metrics=debug cargo orthohelp --cache --package acme
```

Pass `--cache` to make repeated runs reuse the cached IR and emit the lookup
hit or miss event; without `--cache` or `--no-build`, an invocation consults no
cache and records no lookup.

A host that installs its own `metrics` recorder before starting the CLI keeps
it, because the CLI claims the process-wide recorder slot only when it is free.
Nothing is required to upgrade: the feature is off by default, and a build
without it behaves exactly as before.

## 7. Run test subprocesses through the shared helpers

The `ortho_config_test_helpers` crate publishes its bounded subprocess support
as `ortho_config_test_helpers::process`. A test that starts another process
calls `run_with_deadline` for a single budgeted command, or
`run_with_deadline_until` when an enclosing sequence owns the deadline. The
helpers own execution, capture, and descendant cleanup; the test keeps
responsibility for the command, its environment, serialization, and the
interpretation of the result.

Adoption is optional for downstream consumers and required inside this
repository, where the helpers are the only permitted process-tree
implementation in tests. See the
[user's guide](users-guide.md#run-test-subprocesses-under-a-deadline) for the
contract and the [developer's guide](developers-guide.md) for why the
repository routes Cargo, host-tool, and documented-binary commands through it.

## 8. Replace the Figment Jail helpers with injected sources

`ortho_config_test_helpers::figment` (`with_jail` and `figment_error`) is
removed, and the crate no longer depends on `figment`. A test that used a jail
to supply configuration files and environment variables now injects them:

- write the file into a temporary directory through a `cap_std` handle;
- build a `MapEnv` that names it with an absolute `CONFIG_PATH` selector (use
  the struct's own prefix, such as `APP_CONFIG_PATH`) and carries the variables
  the test needs; and
- call the derive-generated `load_from_iter_with_sources`,
  `compose_layers_from_iter_with_sources`, or
  `load_with_profile_from_iter_with_sources` with that map as both the
  discovery and merge source.

No jail, working-directory change, or process-environment write is then needed,
so the test no longer has to run serially. See the
[user's guide](users-guide.md#resolve-discovery-and-merging-without-process-state)
for the full pattern.

## 9. Stop changing the process in tests

The `ortho_config_test_helpers` helpers that change the process environment or
working directory are deprecated: `env::set_var`, `env::remove_var`,
`env::lock`, `env::scope`, `env::scope_with`, `env::scope_from_iter`,
`env::with_lock`, `EnvVarGuard`, `EnvVarLock`, `EnvScope`, `cwd::set_dir` and
`CwdGuard`. They still work, and warn. They force every test in a binary to run
one at a time, because the process environment is shared, so they leave runner
cores idle. Rust 2024 also makes `std::env::set_var` unsafe.

Replace them in one of two ways:

- **Inject the environment.** Build a `MapEnv` with the variables the test
  needs, pin the working directory with `MapEnv::with_current_dir`, and call a
  `_with_env` loader: `Config::load_from_iter_with_env`,
  `compose_layers_from_iter_with_env`, `load_with_profile_from_iter_with_env`,
  or `SubcmdConfigMerge::load_and_merge_with_env`. Name `XDG_CONFIG_HOME` and
  `XDG_CONFIG_DIRS` in the map when host configuration directories must stay
  out. Nothing then reads or writes the process, so the test runs concurrently.
- **Run a child process.** A test of a code path that reads the live process
  environment on purpose (`load_from_iter`, `load_and_merge`) re-runs the test
  binary with `std::process::Command`, giving it `env_clear`, the variables it
  needs, and `current_dir`. The parent changes nothing in its own process.

Add the matching lints to your own `clippy.toml` to keep it that way:

```toml
disallowed-methods = [
    { path = "std::env::set_var", reason = "mutates process-wide state" },
    { path = "std::env::remove_var", reason = "mutates process-wide state" },
    { path = "std::env::set_current_dir", reason = "mutates process-wide state" },
]
```

A site that must stay carries
`#[expect(clippy::disallowed_methods, reason = "...")]`. The helpers will be
removed in a later release.

## 10. Load with one injected environment

Nothing is required. The derive-generated `_with_sources` loaders keep working.
Tests and embedding applications that want the whole load off the process can
now use one `MapEnv` behind both layers:

- `Config::load_from_iter_with_env(args, Arc::new(env))` replaces
  `load_from_iter_with_sources(args, discovery, merge)` when one map serves
  both, and `compose_layers_from_iter_with_env`,
  `load_with_profile_from_iter_with_env` and the subcommand
  `load_and_merge_with_env` follow the same shape.
- `EnvSource` gains a defaulted `current_dir` method. Custom implementors need
  not change: the default reads the process working directory. Pin it on a map
  with `MapEnv::with_current_dir`, and name `XDG_CONFIG_HOME`,
  `XDG_CONFIG_DIRS` and `HOME` so no host directory contributes.
- A relative path the source names (a config-path selector, `XDG_CONFIG_HOME`,
  `HOME`) now resolves against the source's working directory, which for the
  process source is the process's own, so existing callers see no change. In
  subcommand path discovery a relative `HOME` counts as unset, like an empty
  one. Two Windows shapes are outside this rule in v0.11.0 and are defined in
  v0.12.0. In derived discovery a drive-less rooted path such as `\config.toml`
  is kept as written, so it lands on the process's current drive, and a
  drive-relative path such as `C:config.toml` is left to `Path::join`.
  Subcommand path discovery already refuses the drive-relative shape, because
  it has no root, but accepts the drive-less rooted one. See the
  [v0.12.0 migration guide](v0-12-0-migration-guide.md#4-review-windows-path-shapes-on-an-injected-working-directory).

See the
[user's guide](users-guide.md#use-one-environment-and-inject-the-working-directory).
