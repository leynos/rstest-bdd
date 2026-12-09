# v0.8.0 migration guide

This guide covers user-facing changes made after the `v0.7.0` tag and before
`v0.8.0`. It groups the changes by the migration work they require: the
breaking changes, the behaviour that needs no action, and a checklist. Read the
[users' guide](users-guide.md)
for routine use and the [developers' guide](developers-guide.md) for the
internal ownership model.

## Breaking changes

### Overlapping `cargo-bdd` environment keys are rejected

`cargo-bdd` now uses OrthoConfig v0.12.0. A configuration field key and a
nested key beneath it are a configuration error instead of being resolved by
enumeration order or silently ignored.

Before v0.8.0, setting both variables below kept `skipped = true` and ignored
the nested key:

```plaintext
CARGO_BDD_CMDS_STEPS_SKIPPED=true
CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED=true
```

From v0.8.0 the same environment exits with status 1, writes nothing to stdout,
and reports the conflict on stderr:

```plaintext
failed to load configuration for `steps`: environment key `skipped` conflicts: found object and string
```

The wrapper text may vary; the conflict diagnostic names the dotted key and
both value types.

The four `cargo-bdd` settings are boolean fields, so they have no nested
schema. A `__`-nested key under one of them is never a valid way to set the
field, and removing the scalar alone leaves an object where a boolean is
required. To migrate, remove the nested key and keep the boolean scalar
whenever its value is intended, whether `true` or `false`:

- Remove `CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED`. Keep
  `CARGO_BDD_CMDS_STEPS_SKIPPED` when its value is intended. A `false` scalar
  is a valid override of a `skipped = true` value from a discovered file, so do
  not treat `false` as unintentional merely because the file says `true`.
- If the scalar was unintended, remove it as well and set the intended flat
  boolean field directly, for example `CARGO_BDD_CMDS_STEPS_JSON=true`; do not
  replace it with a nested key. `steps` JSON also requires skipped steps, so
  pair it with `CARGO_BDD_CMDS_STEPS_SKIPPED=true` or pass `--skipped`.
- Apply the same rule to any `CARGO_BDD_CMDS_` boolean parent and `__`-nested
  child pair.

### `ServerState` workspace-lifecycle accessors

`rstest-bdd-server` now keeps in-flight workspace-lifecycle state in
`WorkspaceLifecycle`, a `#[doc(hidden)]` sub-struct owned by `ServerState`. The
language server's runtime behaviour is unchanged, but four public `ServerState`
methods are removed:

| Removed method                        | Replacement                                                 |
| ------------------------------------- | ----------------------------------------------------------- |
| `ServerState::workspace_folders`      | `ServerState::workspace_lifecycle().folders()`              |
| `ServerState::replace_workspace_task` | `ServerState::workspace_lifecycle_mut().replace_task(task)` |
| `ServerState::take_workspace_task`    | `ServerState::workspace_lifecycle_mut().take_task()`        |
| `ServerState::set_workspace_folders`  | No direct replacement; see the note below.                  |

`WorkspaceLifecycle` is `#[doc(hidden)]`: it is reachable only because the
server binary is a separate crate from the library, and it is not part of the
supported embedding API. Code that used `set_workspace_folders` should treat
workspace-folder selection as language-server startup state rather than an
embedding hook; folder changes remain part of the internal
`begin_workspace_initialization` transaction.

## No action required

- `cargo-bdd` resolves a relative or drive-less rooted `HOME` or `USERPROFILE`
  against the discovery working directory before discovery, preserving the
  earlier file locations.
- The four boolean flags, their help text, their precedence and the
  no-configuration output are unchanged.
- The dependency floor stays Rust 1.89 for `cargo-bdd`; the library crates stay
  at Rust 1.88.
- The language server's command-line behaviour, diagnostics, navigation,
  and deferred-save replay are unchanged.

## Checklist

- [ ] Search configuration files and CI for a `CARGO_BDD_CMDS_` boolean key and
      a `__`-nested key under the same path.
- [ ] Remove the nested key. Keep the boolean scalar if its value is intended,
      whether `true` or `false`; otherwise remove the scalar as well and set
      the intended flat boolean field.
- [ ] Re-run the command that previously failed with the same environment.

See the [users' guide](users-guide.md) for the
[cargo-bdd configuration rules](users-guide.md#diagnostic-tooling) and the
[design document](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026)
for the boundary's rationale.
