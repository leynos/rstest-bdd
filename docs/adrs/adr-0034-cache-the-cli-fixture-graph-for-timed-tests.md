# Architectural decision record (ADR) 0034: read the CLI fixture graph from a preparation cache

## Status

Accepted (2026-12-11): the CLI preparation resolves the fixture's tree closure
and its `cargo metadata` evidence once, caches them under the target root, and
the timed tests read that record instead of spawning a package-resolving Cargo.
The record is admitted only for the input hash the build stamp records together
with the target selection the queries used; a miss is refused by name under
nextest and resolved lazily under `cargo test`.

## Date

2026-12-11.

## Context and problem statement

The `cargo-bdd::cli` binary asserts on the CLI's diagnostic output against the
minimal fixture. Its preparation builds the fixture's dependency graph before
the timed assertions run, and the timed ownership test separately resolves the
fixture's graph so it can hold the family's declaration to an independent
`cargo metadata` view. That resolution used `cargo tree` and `cargo metadata`
inside the timed binary.

Both commands take the shared Cargo package-cache lock. On a development host
shared with other agents the lock is held for long periods, and a timed
assertion that waits for it can outlast the binary's 180 s nextest period while
the fixture itself is perfectly resolvable. Repeated local `make test` runs
reached 2487 of 2488 executed tests with the ownership case as the sole
failure, killed at its documented 120 s bound; hosted CI stayed green because
its cache is not contended. The failure was an environment bound, not an
assertion about the candidate, but it still failed the local commit gate.

## Decision drivers

- A timed assertion must not depend on the shared package-cache lock for a
  condition unrelated to the change under test.
- A cached graph must never be used for inputs it was not resolved for; a
  source, lockfile or Cargo configuration edit, or a target-selection change,
  must make it stale.
- Existing target directories must acquire the record without a migration or
  a manually run command; the next successful preparation writes it.
- The preparation lane's budgets and the Nextest periods must not grow.
- A cache miss must diagnose itself and name the remedy rather than hang or
  silently resolve the graph in a timed assertion.

## Options considered

1. **Raise the timed bound.** Rejected. The lock wait is unbounded in practice
   and the runner's 180 s period is the ceiling; a larger per-query bound only
   changes which timeout reports the failure.
2. **Cache keyed only by the fixture lockfile hash.** Rejected as the sole
   key. The closure also depends on the workspace manifests and Cargo
   configuration that feature selection and path overrides read. A lockfile key
   would admit a graph resolved before such an edit, which is the stale
   declaration the ownership test exists to catch.
3. **Cache keyed by the preparation input hash and target selection.**
   Accepted. The hash is the same one the build stamp records, so the record
   and the stamp share one staleness policy, and a matching record describes
   exactly the inputs a warm stamp describes. The target selection is part of
   the key because `cargo tree` filters the graph by the host target unless
   `CARGO_BUILD_TARGET` names another; when no target is named, the host the
   test binary was built for is part of the key. The stamp already records that
   variable as part of the build environment. When the variable names a
   target-specification file, the file's contents are hashed into the key too,
   because editing the specification changes the graph without changing its
   path. A digest of the build-relevant environment is part of the key as well:
   a different compiler or flags can change the resolved target's cfg set, and
   the workspace `rust-toolchain.toml` is hashed with the other build inputs.

## Decision outcome

The preparation test resolves the fixture's tree closure and its
`cargo metadata` evidence under its own budget and stores both in a record
under the target root. The record is keyed by the family input hash together
with the target selection the queries used — the host the binary was built for
when no target is named, and a named target-specification file's contents — and
carries a format version; a record with another key or format is treated as
absent, and one that cannot be parsed is reported rather than read as absent.

The timed gate and the ownership regression read the record. Under nextest a
miss is refused with the preparation command, because a timed test in its own
process cannot prepare without paying the cost the preparation exists to keep
out of it. Under plain `cargo test` the graph is always resolved live: no stamp
check precedes that read, and the resolved toolchain is not part of the key, so
a cached closure must not stand in for the current compiler.
`make prepare-nested-fixtures` is unchanged: it runs the same preparation test,
which now also writes the record.

## Known risks and limitations

- A target directory prepared before this decision has a stamp but no record,
  so the first filtered timed run after adoption refuses with the preparation
  remedy until the warm-up runs. The next successful preparation writes it.
- The record duplicates the fixture's graph, including the raw metadata JSON,
  under the target root. It is untracked build-adjacent data and is evicted
  with the directory; it is not a cache in the checkout.
- The lazy `cargo test` miss runs two queries instead of one. That path has no
  runner period and keeps the timed bound, so it can only report a named
  timeout more slowly; the primary nextest gate refuses before querying.
- A cache hit still hashes the family inputs, as the stamp gate already did.
  The hash is not additional I/O in a path that already paid it.
- The preparation always re-resolves the graph, so a change the key cannot
  name — a global rustup default, for example — is reflected in the record on
  the next successful warm-up rather than reused from a cache hit.
- The key covers target selection expressed by `CARGO_BUILD_TARGET` and the
  Cargo configuration files themselves. A target-specification file referenced
  by `build.target` inside a configuration is not hashed: editing that file in
  place, without changing the configuration or another hashed input, can leave
  a record describing the previous specification. The supported lanes do not
  use such a configuration; a selection change in the configuration itself is
  caught by the input hash.
