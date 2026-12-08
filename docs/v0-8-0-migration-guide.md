# v0.8.0 migration guide

This guide covers user-facing changes made after the `v0.7.0` tag and before
`v0.8.0`. It groups the changes by the migration work they require: one
breaking change, the behaviour that needs no action, and a checklist. Read the
[users' guide](users-guide.md) for routine use.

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

To migrate, keep one spelling and remove the other:

- If the nested key is a typo, remove `CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED`.
- If the scalar is unintended, remove `CARGO_BDD_CMDS_STEPS_SKIPPED` and use
  only the nested keys.
- Apply the same rule to any `CARGO_BDD_CMDS_` parent and `__`-nested child
  pair.

## No action required

- `cargo-bdd` resolves a relative or drive-less rooted `HOME` or `USERPROFILE`
  against the discovery working directory before discovery, preserving the
  earlier file locations.
- The four boolean flags, their help text, their precedence and the
  no-configuration output are unchanged.
- The dependency floor stays Rust 1.89 for `cargo-bdd`; the library crates stay
  at Rust 1.88.

## Checklist

- [ ] Search configuration files and CI for a `CARGO_BDD_CMDS_` parent key and
      a `__`-nested key under the same path.
- [ ] Keep the intended spelling and remove the other.
- [ ] Re-run the command that previously failed with the same environment.

See the [users' guide](users-guide.md) for the
[cargo-bdd configuration rules](users-guide.md#diagnostic-tooling) and the
[design document](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026)
for the boundary's rationale.
