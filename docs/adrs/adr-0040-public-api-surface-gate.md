# Architectural decision record (ADR) 0040: Gate public-API changes on a recorded surface

## Status

Accepted (2026-12-08): `make public-api` checks the `rstest-bdd`,
`rstest-bdd-harness`, and `rstest-bdd-patterns` public surfaces against the
recordings in `tools/public-api/*.api`, fails an unrecorded change, and reports
each surface's delta against the last published release. A deliberate change is
recorded with `make update-public-api` in the same pull request.

## Date

2026-12-08.

## Context and problem statement

`rstest_bdd::prelude` is a glob-import target. The failure the gate guards is a
name that a downstream crate supplies through two distinct glob imports: if the
crate glob-imports its own module and the prelude, and the prelude later starts
exporting a name that module also exports, using that name becomes ambiguous on
a patch release. A locally defined item is a different case — it shadows a
glob-imported name rather than colliding with it — but it is still surprising
when the prelude quietly adds a neighbour. The Cargo Book classifies an added
public item as a minor change while noting that it "may cause compile-time
errors due to glob imports", so `cargo-semver-checks` does not report the
hazard. Until this decision the repository had no public-API gate at all, and
ADR-0028 recorded the absence as a known risk mitigated only by a written
admission bar and a changelog note.

The prelude is not the only surface that can grow, and the problem is not
confined to additions. A removal or a changed signature is a breaking change
that review can miss, and a patch release can carry it. The question is how to
make every public-API change a recorded, reviewable decision without making the
main test suite depend on the network or on a particular nightly compiler.

## Decision drivers

- An addition to a glob-imported module is a real downstream failure, even
  though SemVer tooling treats it as minor.
- The gate must fail the pull request, not merely print a warning that nobody
  reads.
- A deliberate change must remain possible, and its rationale must be visible
  in the review diff.
- The check must be reproducible: the same tool, toolchain, crate, and feature
  selection must produce the same recording.
- Ordinary builds, tests, and the offline test contract must keep their current
  behaviour; only the new gate may reach the registry.
- The Rust dependency graph and the published crate's dev-dependencies must not
  grow for a repository-only check.

## Requirements

### Functional requirements

- Record the public surface of the `rstest-bdd` crate in the repository.
- Compare the working tree with the recording and fail when they differ.
- Compare the working tree with the last published release and report the
  delta, including additions to `rstest_bdd::prelude`.
- Provide one command that records a deliberate change:
  `make update-public-api`.
- Fail with an actionable status when the gate cannot run, distinct from the
  status for an unrecorded change.
- Never write the recording during a check.

### Technical requirements

- Pin the `cargo-public-api` version and the nightly toolchain that supplies
  rustdoc JSON; refuse to run on a different tool version.
- Apply the same feature selection to the working tree and the published
  crate, so the comparison is like for like.
- Set `CARGO_NET_OFFLINE=false` only for the gate's own `cargo public-api`
  children.
- Keep the recording deterministic across repeated runs.
- Run the gate in CI on Linux, where the pinned nightly and registry access are
  available, without adding it to every platform's `make lint`.

## Options considered

### Option A: adopt `cargo-semver-checks` and stop there

Rejected. It is the right tool for removals and signature changes, but its
model follows the Cargo Book's classification, which treats an added re-export
as minor. The specific failure this decision addresses is therefore invisible
to it.

### Option B: add a snapshot test with the `public-api` library

Rejected. The recommended library recipe adds `public-api`, `rustdoc-json`, and
`rustup-toolchain` to the crate's dev-dependencies, installs a nightly
toolchain at test time, and asserts against a snapshot from a `cargo test`
case. It would put a repository-only verification into the published crate's
dependency graph, make the ordinary test suite depend on rustdoc JSON, and
duplicate toolchain management that the repository already pins for formatting.

### Option C: record the full surface and derive the published delta

Accepted. `scripts/check_public_api.py` invokes the pinned `cargo public-api`
CLI, compares the result with `tools/public-api/rstest-bdd.api`, and separately
runs its `diff` subcommand against the version in `tools/public-api/gate.toml`.
The recording is the full surface, so once its Cargo dependencies are cached it
can be reproduced without the registry, and the review sees exactly what
changed. The published delta is derived on every run, so the review also sees
the cumulative change since the release. The subprocess boundary launches every
child through `run_bounded` in `scripts/public_api_bounded.py`, whose
`public_api_process_start` helper uses `subprocess.Popen` to own the process
tree, ends it at the deadline, and reports unconfirmed cleanup as a gate error.
The start request may carry an optional POSIX pre-exec hook that runs after the
new session exists and before `exec`; the cleanup tests use it to publish a
child's process-group id before the program can stall. It takes the
repository's established fixed argv lists, as
`scripts/fixture_lockfile_cargo.py` does, rather than adding a Python
dependency for the gate.

The gate separates commands, effectful input acquisition, and the read-only
decision. `record_surface` is the command that rewrites a recording.
`acquire_and_decide_surface` acquires its inputs through named steps:
`build_working_tree_listing` checks the tool version and produces the
working-tree listing, which builds rustdoc JSON under Cargo's target and cache
directories and can access the network when Cargo needs missing dependencies;
`fetch_published_comparison` runs the published-release diff, which may reach
the registry and write the separate injected published-comparison cache; all of
these gate children run with `CARGO_NET_OFFLINE=false`. `decide_surface`
receives those pre-acquired inputs and only reads the recording to return a
structured outcome; it writes no file. `PublicApiInvocation` builds `diff_argv`
as a pure argv builder and carries the child environment captured once at the
CLI edge, with the target directory resolved first through
`public_api_cache.cache_base` and a `CacheEnvironment` captured at the same
edge. `ReapBounds` in `public_api_timeout` carries the monotonic clock and
sleep used by `public_api_bounded` and `public_api_windows`, so expiry and
polling are deterministic in tests. Structured outcomes are rendered by
`public_api_report` at the CLI edge rather than inside the decisions that
produce them.

### Option D: record only the diff against the published release

Rejected. It ties the record to a moving baseline, makes the reviewed artefact
a diff of a diff, and requires the registry to interpret the recording. The
full-surface recording plus a derived delta gives the same information with a
stable artefact.

## Decision outcome

### The recorded surface and its settings

`tools/public-api/gate.toml` records the package, the last published version,
and the feature selection. The surface is recorded beside it as
`tools/public-api/rstest-bdd.api`, one item per line. The settings are reviewed
repository data, not command-line defaults: moving the baseline is a release
decision, and changing the feature selection changes what the recording means.
`tools/public-api/harness.toml` records `rstest-bdd-harness` the same way, so
the definitions the facade re-exports with `#[doc(inline)]` — which rustdoc
stops emitting under `rstest_bdd` — stay reviewed.
`tools/public-api/patterns.toml` records `rstest-bdd-patterns` for the same
reason: its `StepKeyword` enum is re-exported but its variants are not recorded
under the facade. `CONFIGURATION_PATHS` names all three, and a new inline
re-export of another crate needs its own entry.

The default, non-simplified listing is deliberate. `cargo public-api` can omit
blanket, auto-trait, and auto-derived implementations with `-sss`, but those
are part of the surface a consumer can observe, and the pinned tool and
toolchain make them deterministic. A pin bump may therefore require refreshing
the recording; that refresh is itself a reviewed change.

### The check

`make public-api` runs the gate in check mode over every configured surface:
`rstest-bdd` in `gate.toml`, `rstest-bdd-harness` in `harness.toml`, and
`rstest-bdd-patterns` in `patterns.toml`. All are checked, and any difference
fails the run. The script, `scripts/check_public_api.py`, exits `0` when every
recording matches and each published comparison ran, `1` when any surface
differs from its recording and every published comparison succeeded, and `2`
when the gate could not run: bad configuration, a mismatched tool version, an
empty listing, a failed listing, or a failed published comparison. A surface
difference together with a failed published comparison therefore exits `2`,
never `1`. GNU Make does not preserve a recipe's status, so `make public-api`
itself exits `2` for either a `1` or a `2` from the script; a caller that needs
the distinction runs the script directly. A difference prints a unified diff
and names `make update-public-api`; prelude additions carry the glob-import
warning and the changelog requirement from the admission bar.

### Recording a decision

`make update-public-api` regenerates the recording atomically. The resulting
`rstest-bdd.api` diff is the decision record and is reviewed with the code
change. Recording twice with the same inputs is byte-identical, and the tool
version check prevents an unpinned upgrade from rewriting the surface.

### Pins, network, and CI

The `cargo-public-api` version is a Makefile variable repeated in CI and
protected by the existing tool-version contract test. The toolchain is the same
nightly the repository already installs for rustfmt. The working-tree listing
builds rustdoc JSON under Cargo's target and cache directories and can also
access the network when Cargo needs missing dependencies. The published
comparison is a separate effectful operation: it may reach the registry and
writes its own published-comparison cache outside the workspace. The gate sets
`CARGO_NET_OFFLINE=false` for all its own children, leaving the repository's
offline default intact for every other process. CI runs the gate in the hosted
`lint` job beside `make lint`, outside `make lint` itself.

`cargo-public-api` publishes no prebuilt release binaries, so CI installs the
pinned crate with `cargo install --locked`. The workflow contract that
otherwise forbids source builds carries one exact exception for that command,
including its version pin and lock. The detector flags any other executable
line that names `cargo` and then `install` as words, rejects assignments to
`CARGO_PUBLIC_API_VERSION` in a `run` script (including `+=`), and rejects a
step-level `env:` entry for that variable; it cannot detect an install
assembled at run time from another shell variable.

## Known risks and limitations

- `cargo-public-api` renders a generic alias without its default type
  parameter, so `pub type StepResult<T, E = StepError>` is recorded as
  `StepResult<T, E>`. A change to that default (say to `Box<StepError>`) would
  not change the recording. Callers that name the type explicitly are
  unaffected; callers relying on the default would see a compile error, which
  the ordinary test suite exercises.
- The recording is the all-features surface. It catches a removal or change of
  any item an opt-in feature reaches, but not a change in which features are
  default: dropping `diagnostics` from `default` would leave
  `rstest_bdd::dump_registry` in the recording while breaking a default-feature
  import. The `--no-default-features` test leg covers that contract: its
  positive probe fails when `diagnostics` is absent from the default graph. A
  default-feature recording is a possible later addition if the gap matters.
- `cargo-public-api` reports items from rustdoc JSON. Macro re-exports are not
  guaranteed to appear as distinct prelude paths, so the gate is not the sole
  guard for macro additions. `scripts/check_prelude_exports.py` already fails
  when `prelude.rs` and the users' guide disagree, including the attribute and
  derive macros, and the admission bar requires a changelog note for every
  prelude addition.
- An `#[doc(inline)] pub use` re-export inlines the target in rustdoc, so the
  facade records only the `pub use` line and not the re-exported definitions. A
  changed signature on the target would then be invisible to the facade's
  recording. The gate therefore also records the defining crate — currently
  `rstest-bdd-harness`, which holds `localization` — so those signatures stay
  reviewed. A new inline re-export of another crate needs its own entry in
  `CONFIGURATION_PATHS`; the gate does not discover them.
- The recording is only comparable while the tool and nightly pins hold. The
  gate fails closed on a tool mismatch rather than reporting spurious drift.
- The published comparison needs registry access. A registry failure is a gate
  error with the failed command and standard error, not a silent pass.
- The nightly rustdoc JSON build is slower than the stable build and is not
  shared with the ordinary test cache. The cost is confined to one Linux lane
  and one target.
- The tool is compiled from source because upstream publishes no binaries. The
  exception is pinned to one exact command with a fixed version and `--locked`.
  The binary installs into `~/.cargo/bin`, which the Linux tool cache carries.
  Its pin is named in the cache key on Linux only, so a tool bump invalidates
  the Linux archive that holds the binary without disturbing the Windows key,
  where no step installs the tool. A cold Linux cache pays the build cost.
- The gate records `rstest-bdd`, `rstest-bdd-harness`, and
  `rstest-bdd-patterns`. Other publishable crates may need their own recording
  if their public surfaces grow glob-imported modules or are re-exported with
  `#[doc(inline)]`; the configuration names the package, so extending it is
  additive.

## Architectural rationale

The repository already separates policy gates into small Python scripts under
`scripts/`, tests them against temporary fixtures, and wires the cheap ones into
`make lint`. This gate follows that shape but stays out of `make lint` because
its inputs are expensive and network-backed. Recording the surface as
repository data keeps the decision in the repository's reviewable history
rather than in a tool's cache, and deriving the published delta satisfies the
SemVer concern without making the recording depend on crates.io.
