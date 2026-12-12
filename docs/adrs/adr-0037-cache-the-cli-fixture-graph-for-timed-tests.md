# Architectural decision record (ADR) 0037: read the CLI fixture graph from a preparation cache

## Status

Accepted (2026-12-11): the CLI preparation resolves the fixture's tree closure
and its `cargo metadata` evidence once, caches them under the target root, and
the timed tests read that record instead of spawning a package-resolving Cargo.
The record is admitted only for the family input hash, the target and host
selection, the build-relevant environment digest, the resolved Cargo and
compiler identities, and the configuration-selected target specifications. A
hit is read under either runner; a miss is refused by name under nextest, and a
miss under plain `cargo test` is resolved lazily and stored.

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
  source, lockfile or Cargo configuration edit, a target-selection change, or a
  toolchain change must make it stale.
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
3. **Cache keyed by the preparation input hash, target selection and build
   identity.** Accepted. The hash is the same one the build stamp records, so
   the record and the stamp share one staleness policy, and a matching record
   describes exactly the inputs a warm stamp describes. The target selection is
   part of the key because `cargo tree` filters the graph by the host target
   unless `CARGO_BUILD_TARGET` names another; when no target is named, the host
   the test binary was built for is part of the key. The stamp already records
   that variable as part of the build environment. When the variable names a
   target-specification file, the file's contents are hashed into the key too,
   because editing the specification changes the graph without changing its
   path. A digest of the build-relevant environment is part of the key as well:
   a different compiler or flags can change the resolved target's cfg set, and
   the workspace `rust-toolchain.toml` is hashed with the other build inputs.
   The resolved Cargo and compiler identities cover a toolchain selected
   without a build variable; the compiler probe follows Cargo's own selection
   order, `RUSTC` before `build.rustc` and its `CARGO_BUILD_RUSTC` environment
   alias, and then the compiler beside Cargo. The contents of every target
   specification named by Cargo configuration are hashed from the
   configuration's config-relative root (the parent of its `.cargo` directory),
   so an edit at the path Cargo uses changes the key.

## Decision outcome

The preparation test resolves the fixture's tree closure and its
`cargo metadata` evidence under its own budget and stores both in a record
under the target root. The record is keyed by the family input hash together
with the target selection the queries used — the host the binary was built for
when no target is named, the configured target list itself, and a named
target-specification file's contents — the build-relevant environment's digest,
the resolved Cargo and compiler identities, and the contents of every target
specification named by Cargo configuration. It carries a format version; a
record with another key or format is treated as absent, and one that cannot be
parsed is reported rather than read as absent. Publication and admission both
refuse a record whose closure is empty, whose metadata does not parse, whose
metadata does not contain the fixture package with a resolved graph rooted at
it, whose dependency edges name packages the metadata does not list or resolve
as nodes, whose closure names a package the resolved graph does not reach from
the fixture, whose target selection is empty, whose nodes carry dependency
lists that disagree, or whose closure omits a package a selected target
resolves. The record stores every effective target and the `rustc --print cfg`
lines the tree query used. The effective targets come from `CARGO_BUILD_TARGET`
and the `build.target` Cargo configuration value, merged as Cargo's reader
merges them: an environment value replaces a configured string and joins a
configured array, only the extensionless configuration is read when a directory
holds both spellings, joined arrays keep higher-precedence entries later, and
every relative specification resolves against the configuration that defined
the merged list. `host-tuple` is substituted with the compiler's host triple,
and a target-specification file is canonicalized and then named by its file
stem, as Cargo names it when matching dependency platforms. Validation walks
the metadata graph once per recorded target, keeping the target with each path
so a child gated to another target is not required, and unions the results; it
follows dev edges only from workspace members, evaluates build dependencies and
proc-macro packages against the recorded host cfg, queues each distinct active
unit when one package is both a normal and a build dependency, activates an
optional dependency only when the parent's enabled features do, and uses the
matched manifest dependency key for that lookup. The key also covers
`RUST_TARGET_PATH` and hashes a bare custom target's `<name>.json`, resolving a
relative lookup entry against the command's directory. The target and identity
probes share the caller's deadline, for initial admission and for the
publication recheck.

The timed gate and the ownership regression read the record. A matching key
describes exactly the graph the queries would resolve, so a hit is read rather
than re-queried under either runner. Under nextest a miss is refused with the
preparation command, because a timed test in its own process cannot prepare
without paying the cost the preparation exists to keep out of it. Under plain
`cargo test` a miss is resolved live and stored, which keeps lazy preparation
usable for `cargo-mutants` and single-test runs. `make prepare-nested-fixtures`
is unchanged: it runs the same preparation test, which now reuses a matching
record and writes one only on a miss.

## Known risks and limitations

- A target directory prepared before this decision has a stamp but no record,
  so the first filtered timed run after adoption refuses with the preparation
  remedy until the warm-up runs. The next successful preparation writes it.
- The record duplicates the fixture's graph, including the raw metadata JSON,
  under the target root. It is untracked build-adjacent data and is evicted
  with the directory; it is not a cache in the checkout.
- The lazy `cargo test` miss runs two queries instead of one. That path has no
  runner period and keeps the timed bound, so it can only report a named
  timeout more slowly; the primary nextest gate refuses before querying. A hit
  runs neither query.
- The key now spends two `-vV` probes on every admission. They resolve no
  packages and take no package-cache lock, so the timed path keeps its
  independence from other builds.
- A cache hit still hashes the family inputs, as the stamp gate already did.
  The hash is not additional I/O in a path that already paid it.
- The warm-up reuses a matching record. A change the key names — including a
  rustup default change or an in-place compiler replacement — makes the record
  a miss, and the next warm-up resolves and stores the new graph. A change
  outside every keyed dimension would still be reused.
- The key hashes target specifications named by `CARGO_BUILD_TARGET` and by
  Cargo configuration, resolving config-relative paths from the parent of the
  `.cargo` directory as Cargo does, so editing either in place changes the key.
  A specification reached through a discovery path this key does not model
  would not be covered.
- The compiler probe follows Cargo's selection order, which checks `RUSTC`
  before the `build.rustc` configuration value and its `CARGO_BUILD_RUSTC`
  environment alias, but a wrapper (`RUSTC_WRAPPER`) or an undocumented
  selection path could change the compiler without changing the identity the
  probe reads.
