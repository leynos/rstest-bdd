# Architectural decision record (ADR) 0033: Validate the fixture package cache once per test invocation

## Status

Accepted (2026-12-10): one `make test` invocation validates the locked, offline
fixture package cache once and hands its Nextest children an invocation-scoped
receipt. Setup commands reuse the receipt only while the resolved Cargo home,
the Cargo configuration, every covered manifest, and every covered lockfile
still match; every other case revalidates offline.

## Date

2026-12-10.

## Context and problem statement

ADR-0030 makes the prefetch the only online step in the test route and has the
Nextest setup scripts validate the warmed cache with
`cargo fetch --locked --offline` before any test binary starts. Each of those
fetches takes Cargo's package-cache lock, which every repository and agent on
the host shares.

`make test` runs four Nextest invocations: a preparation pass and a test pass
for the all-features workspace, then the same pair for the `rstest-bdd`
`--no-default-features` lane. Nextest applies the default profile's setup
scripts to every invocation, so one `make test` executed the nine fetches 36
times. At revision `359aa95f` the first nine took 872.682 s (14m33s) on a
contended development host, with package-cache lock waits in the log; the same
nine completed in 1.794 s total on a quiet Linux host. The fetches download
nothing when the cache is warm and build nothing, so the cost is almost
entirely lock waiting.

The question is how to validate once per `make test` without weakening the
standalone cold-cache guard, introducing a persistent "cache is warm" marker,
or allowing a missing or stale marker to skip validation.

## Decision drivers

- A direct `cargo nextest run` against a cold cache must still fail before any
  test starts, and a missing dependency must never become a pass.
- Every Cargo invocation made at test time must remain locked and offline.
- The hand-off must be scoped to one invocation and must match the inputs that
  decide whether the warmed cache answers the same resolution.
- Missing, unreadable, or mismatched evidence must revalidate, not skip.
- Nextest reads a static configuration; the solution cannot depend on a
  generated profile or a flag that silently removes the scripts.
- The four Nextest passes and both feature selections must not change.

## Options considered

### Option A: a profile or flag that skips the setup scripts

Rejected. Nextest inherits `profile.default.scripts` into custom profiles, and
a skip that is not input-sensitive would also remove the guard from direct runs
that use the same profile. A generated configuration could be made
invocation-scoped, but it would duplicate or replace the repository
configuration and would leave no evidence that the cache the children use is
the one that was validated.

### Option B: a persistent cache-warm marker

Rejected. A marker that outlives the invocation can attest to a different Cargo
home, a different manifest, or a lockfile that changed after it was written.
Treating it as sufficient would turn a stale file into a skipped check.

### Option C: an invocation-scoped receipt checked by the setup commands

Accepted. The commands are the only extension point Nextest offers at run time,
and they can read the process environment. One owner writes the evidence, and
every consumer compares it with the inputs it is about to rely on.

## Decision outcome

`make test` validates the workspace root and every spawned fixture once, before
its first Nextest invocation, by running the locked offline fetch for each and
then writing an atomic JSON receipt. The receipt records a schema version, the
resolved Cargo home, a random per-invocation token, a digest over every
workspace and local path-dependency manifest, a digest of the repository's, its
ancestors', and the Cargo home's configuration files, and, for each covered
manifest, the repository-relative POSIX path and SHA-256 digest of both the
manifest and its sibling `Cargo.lock`. The configuration matters because source
replacement, registry, and environment settings can change how the same locked
package set is fetched; ignoring it would let a receipt vouch for a resolution
the changed configuration no longer supports.

The Makefile derives one receipt path and one random token per invocation and
attaches both to the `test` target as target-specific exported variables.
Recursive `make` calls and the Nextest children inherit them; standalone
targets such as `make prepare-nested-fixtures` and `make nextest-run` do not,
so their setup commands report no receipt and validate as before. The `test`
recipe removes the receipt after its last gate, and the validator starts a
detached watcher that removes it when the owning make process exits, so a
failed or interrupted run does not leave evidence behind. The receipt records
the invocation token, so a leftover file is reusable only by a run that exports
the same token.

Each of the nine Nextest setup commands now invokes
`scripts/validate_fixture_cache.py --setup-command --manifest-path <manifest>`.
The validator loads the receipt named by `RSTEST_BDD_FIXTURE_CACHE_RECEIPT` and
compares the recorded Cargo home, invocation token, workspace digest, and
configuration digest, then the entry for the one manifest the command covers:
its path, its digest, and its sibling lockfile's path and digest. On a match it
exits without launching Cargo. On absence, malformation, or any mismatch it
prints the reason and runs the same
`cargo fetch --locked --offline --manifest-path <manifest>` the setup script
ran before. A changed entry for a different manifest does not affect this
command, because that manifest's own setup command owns its evidence; the owner
compares the whole set before it writes the receipt, so a partial validation
cannot produce one. No path through the validator skips that fetch without
matching evidence, and no path reaches the network.

The manifest set is `discover_prefetched_manifests` in
`fixture_lockfile_discovery.py`: the workspace root plus every discovered
fixture a test route spawns, excluding the published-GPUI fixture no test
builds. The literal Nextest list and the offline contract test use the same
helper, so the owner cannot validate a different set from the one the children
check. Discovery prunes the uv caches because they hold unpacked third-party
trees and made the owner's one scan take hundreds of milliseconds instead of
tens.

The setup commands launch the repository's pinned Python 3.14 through
`uv run --no-project --offline`, so the shared modules load on every supported
host and uv cannot download an interpreter during validation. The Makefile
already requires both tools for `prefetch-fixture-deps`.

The owner compares each manifest's pre- and post-fetch evidence with the exact
evidence it intends to publish, and compares a fingerprint of every manifest's,
lockfile's, and configuration file's size, modification time, and change time
around each fetch, then recomputes the whole content set and the fingerprint
before writing. A change from A to B after the initial read fails even if B
persists through the fetch and A returns before the final read; an edit that
changes to B and restores A inside the fetch usually moves the fingerprint and
fails. Detection is best-effort: filesystem timestamps can be coarse enough to
hide a rapid edit and revert, and a writer that restores the content and every
recorded timestamp on a filesystem whose metadata it can rewrite can evade it.
On POSIX the change time cannot be restored by user code, so an ordinary edit
and revert is caught; the owner does not claim a proof against a writer that
can rewrite filesystem metadata. A token-less invocation is refused, and the
owner reports success only after the detached watcher writes a readiness
acknowledgement. A watcher that cannot start or exits before acknowledging
leaves the receipt removed and the validation failed. The watcher uses a
platform-appropriate liveness probe; on Windows it uses the Win32 wait API
rather than signal 0.

Every Cargo build or test the suite runs after the prefetch passes `--offline`
explicitly. `.cargo/config.toml`'s `[env]` default applies to Cargo's children,
not to the outer Cargo running the build or test, so an omitted flag could let
a package that disappeared after validation be downloaded. The lockfile gate
`make check-fixture-lockfiles` remains online by design, because it compares
against the full registry view.

Validation emits one machine-readable metrics record with the manifest count,
the failure count, the run's elapsed milliseconds, and the outcome. The
duration covers the offline validation only; it does not include nested
compilation, compile admission, or the test runs that follow, so the two costs
can be reported separately.

## Consequences

A single `make test` executes the nine offline fetches once instead of 36
times. On a contended host the saving is proportional to the lock waits the
repeated invocations would have paid; on a quiet host it is small, and no
fourfold saving is claimed from the one measured batch.

A standalone `cargo nextest run` behaves as it did: no receipt is present, so
each setup command performs its own locked offline fetch. The coverage lanes
and the mutation lane, which do not run `make test`, keep the same standalone
behaviour.

The setup commands now depend on `uv` and Python 3.14. Both are already
required by the prefetch that must precede them, and the repository does not
run Nextest on Windows, so no new platform is affected. A cache purge between
the owner's validation and a child's run is not observable from hashes; the
child's own offline Cargo call then fails without reaching the network rather
than producing a false pass. The receipt's workspace digest is conservative:
changing any workspace or path-dependency manifest invalidates every covered
manifest's evidence, which costs a revalidation rather than risking a stale
resolution.

## References

- [Issue 1042](https://github.com/leynos/rstest-bdd/issues/1042).
- [ADR-0030](adr-0030-offline-nested-cargo-test-contract.md).
- [Developers' guide: test-spawned Cargo must run offline](../developers-guide.md#test-spawned-cargo-must-run-offline-adr-0030).
- [Execution plan](../execplans/issue-1042-test-validate-the-offline-fixture-package-cache-once-per-make-test.md).
