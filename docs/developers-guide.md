# Developer guide

For engineers and contributors working on the rstest-bdd codebase.  This guide
covers workspace tooling, test infrastructure, macro internals, and the
patterns used across crates — it is not a user-facing tutorial.

## GitHub Actions runner placement

Linux build-matrix jobs run on Ubicloud managed runners whenever the pull
request comes from a branch of this repository. Windows jobs, the
delayed-comment workflow, and every scheduled or administrative job stay on
GitHub-hosted runners. Ubicloud offers Linux runners only, and the
GitHub-hosted Windows queue has not been the contention problem this migration
targets.

| Workflow label        | Provider      | Operating system | Machine shape | Intended workload                              |
| --------------------- | ------------- | ---------------- | ------------- | ---------------------------------------------- |
| `ubicloud-standard-2` | Ubicloud      | Ubuntu 24.04     | 2 vCPU, 8 GB  | Linux build-and-coverage matrix                |
| `windows-latest`      | GitHub-hosted | Windows Server   | 4 vCPU, 16 GB | Windows build-and-coverage matrix              |
| `ubuntu-latest`       | GitHub-hosted | Ubuntu           | 2 vCPU, 7 GB  | Fork fallback, delayed comment, API-bound work |

*Table: runner labels used directly by rstest-bdd workflows.*

The `build-test` matrix resolves `runs-on` from `matrix.os`. The single Linux
feature lane resolves its own label; both Windows feature lanes use
`windows-latest`. The feature sets, default-feature policy, coverage behaviour,
and Windows `use-nextest: false` deadlock mitigation stay unchanged.

### The Linux lane's label is an expression

A pull request from a fork cannot obtain an Ubicloud runner, so a fixed
`ubicloud-standard-2` label would leave such a pull request with no Linux lane
at all. A pull request Dependabot opened takes the hosted arm too: hosted
minutes cost nothing on a public repository, and Dependabot opens many pull
requests, which therefore build cold. The guard tests the pull request's
author, not `github.actor`, because the actor is whoever triggered the run, so
a person pushing to a Dependabot branch would flip the runner. The Linux matrix
leg resolves its label from the head repository and the author instead:

```yaml
- os: >-
    ${{ (github.event.pull_request.head.repo.fork
    || github.event.pull_request.user.login == 'dependabot[bot]')
    && 'ubuntu-latest' || 'ubicloud-standard-2' }}
```

The expression also carries `vars.UBICLOUD_RUNNERS == 'off'` as the first term
of its guard. `UBICLOUD_RUNNERS` is a repository Actions variable: unset or
`on` changes nothing, and `off` sends the Linux lane to `ubuntu-latest`. The
same term guards the two `coverage-main.yml` jobs, `coverage-baseline` and
`coverage-warmup`, which write the cache and baseline that lane restores. Two
tests that pinned the exact label and expression were deleted under the waiver
on tests that pin runner labels or placement.

The Linux lane wires the Ubicloud cache proxy by hand, so a hosted run needs
the local sccache directory. `off` selects it too: the workflows derive local
mode from the same variable, so there is nothing else to set.

Every other event reaches Ubicloud exactly as before. A `push` to `main` or a
dispatch leaves both properties as empty strings (falsy). A pull request from
this repository by a person sets the fork property to `false` and the author
login to that person, which is not `dependabot[bot]`. Three rules follow from
the label being an expression, and a green run demonstrates none of them:

- Keep the continuation at the same indent as the first line. A continuation
  indented one level deeper keeps its line break, so the folded scalar parses
  to a label with a newline inside the expression. The document still parses,
  `actionlint` still passes, and GitHub evaluates the newline-bearing
  expression anyway.
- Key a conditional step on `runner.os`, never on a runner label. `matrix.os`
  is now whichever arm the event selected, so a step naming one literal label
  switches off on the other arm and skips its work without failing anything.
  The coverage steps are keyed on `runner.os`, which selects the same single
  Linux lane on either arm. CodeScene is no longer named in `ci.yml` at all;
  see "CodeScene publication belongs to main".
- Declare the job name explicitly, from dimensions that carry no behaviour.
  GitHub derives a matrix job's check name from its matrix values with `os`
  first, so a derived name changes with the event: a fork pull request would
  report `build-test (ubuntu-latest, ...)` while branch protection waits for
  `build-test (ubicloud-standard-2, ...)`. `build-test` declares
  `build-test (${{ matrix.platform }}, ${{ matrix.feature-set }})`, which
  renders `build-test (linux, default features)`,
  `build-test (windows, default features)` and
  `build-test (windows, strict-compile-time-validation)`. Renaming a lane means
  editing the required contexts in the `main-required-checks` ruleset, which is
  a repository-settings change and not something a pull request can make;
  sequence the two deliberately or every pull request blocks.

`tests/workflow_contracts/job_name_shape_test.py` holds the naming rule in four
parts: a matrix job declares a name, that name shares no expression reference
with anything that chooses the runner, it embeds no runner label, and its
matrix rows render distinct names. The last part is what stops two lanes
reporting as one context and hiding a red leg behind a green one.

"Anything that chooses the runner" is wider than `runs-on`. This job's
`runs-on` reads `matrix.os`, and the value behind that key reads the head
repository's `fork` field, so a name reading that field directly would render
differently on a fork's pull request and on an internal one while sharing no
reference with `runs-on` at all. The contract therefore follows `runs-on` into
the matrix values it resolves, and is proved narrow against the sibling
`private` field, which reads almost identically and which the label does not
branch on.

`tests/workflow_contracts/runner_label_shape_test.py` holds the other two. It
reads every job's raw `runs-on` and every matrix `os` value from the parsed
document, refuses an embedded line break, asserts the guard field and both arms
after collapsing folding whitespace, and refuses any step whose condition reads
`matrix.os` or names either label the lane can resolve to. The reference is
what is refused rather than the comparison, because a rule matching
`matrix.os ==` admits `matrix.os != 'ubuntu-latest'` and the same comparison
written the other way round. A runner reassignment must therefore move the
arms, the `runner.os` guards, and those contracts together. ADR 0013's
2026-09-16 addendum records the same constraint.

The Linux lane sits on `ubicloud-standard-2`, the recipe's starting shape. The
constraint that shape imposes is disk, not memory or vCPUs: it offers 72 GB
against 145 GB on `ubicloud-standard-4`, and after the runner image and the
reclaim step about 31 GB remains against 104 GB.

Two silent job deaths were traced to that limit. `Publish dry run` produced no
output for roughly fifteen minutes and the step then failed with no error text
and no annotation, twice, both times on `ubicloud-standard-2`. The same
workload passed on `ubicloud-standard-4`. Three runs separate the variables:
the smaller shape failed both with sccache broken and with it working at a 94
percent hit rate, and the larger shape passed. Peak memory was 2,841 MiB and
3,294 MiB, so memory was never close to pressure on either.

The cause is several full build trees held at once. The coverage run builds an
instrumented tree, the no-default-features step builds a debug tree, and
`make publish-check` then compiles the workspace again into `target/package`.
The lint and type check once left a debug tree here too, and the published-GPUI
fixtures added two more; they now build in the separate hosted `lint` and
`published-gpui` jobs, so this lane never holds them. Neither of the first two
has a consumer once the coverage report exists, so the lane discards both
before the publish build starts, printing the disk before and after so the
saving is measured. sccache holds every object the publish build could have
reused from them, so nothing is recompiled that would not have been.

Every Linux job samples memory and disk every fifteen seconds from just after
checkout and reports the peak used memory, the peak used disk, and the least
free disk to both the job log and the job summary, even when the job fails.
Escalate to `ubicloud-standard-4`, and set the vCPU constant to 4, only if the
sampler shows the reclaimed shape still peaking within 5 GB of a full disk.

The reclaimed lane has never come close to that. Five consecutive runs on
2026-09-04, three on the pull request and two dispatched on trunk, measured:

| Run         | Peak used disk | Least free disk | Peak memory |
| ----------- | -------------- | --------------- | ----------- |
| 33853939331 | 60,315 MiB     | 12,995 MiB      | 1,911 MiB   |
| 33862077644 | 60,312 MiB     | 12,998 MiB      | 1,789 MiB   |
| 33866984348 | 60,244 MiB     | 13,066 MiB      | 2,007 MiB   |
| 33884577115 | 60,875 MiB     | 12,435 MiB      | 1,932 MiB   |
| 33888769029 | 60,875 MiB     | 12,435 MiB      | 1,975 MiB   |

*Table: sampler peaks on `ubicloud-standard-2` after the discard step landed.*

Each of those runs reclaimed about 10 GB, taking the root filesystem from 83
percent to 69 percent full immediately before the publish build. The trees
measured 5.7 GB for the instrumented coverage tree, 1.9 GB for the
published-GPUI end-to-end fixture, 1.6 GB for `target/debug`, and 993 MB for
the API fixture. Discarding the coverage tree alone would have left most of the
pressure in place.

`ubicloud-standard-2` is registered in `.github/actionlint.yaml` under
`self-hosted-runner.labels`. GitHub-hosted labels need no registration, and the
contracts require the registered set to match the labels the matrix names.

### Workflow-contract support modules

Two support modules carry the parsing these placement contracts rest on.
`runner_label_support` reads a declared runner label, raw and parsed, and
answers whether a step condition is keyed on one. `job_name_support` reads a
declared job name, renders it against a matrix row, and works out which
references can choose a job's runner. Their scope and re-use policy:

- **Ownership.** Both belong to the runner-placement contracts. They parse
  workflow documents that `workflow_support` has already loaded and own no
  input or output of their own. A contract that only needs a workflow document
  takes `workflow_support` directly.
- **Permitted call sites.** `runner_label_shape_test`, `job_name_shape_test`
  and `runner_placement_test`, which shares the label constants. A new
  placement contract may use them; anything not about where a job runs should
  not.
- **Composition.** Each takes parsed workflow fragments and returns values, so
  a contract composes them rather than re-parsing. They raise
  `WorkflowShapeError` subclasses rather than asserting, which is why they
  carry no blanket lint suppression. They exist as separate modules because
  `workflow_support` and `workflow_queries` were both already near the
  repository's 400-line module ceiling.

### Cache ownership

Ubicloud destroys each runner's disk at the end of the job, so there is no
persistent volume and every cache is an archive. Each mutable path therefore
has exactly one owner and one explainable key. Every key carries an explicit
schema generation (the compiler cache is at `v4` on Linux, `v3` on Windows and
`v2` for the publish dry run) plus the operating system, architecture, and
`runner.environment`, so a self-hosted Ubicloud archive can never be restored
onto a GitHub-hosted image with a different GNU C Library baseline. The one key
that carries only `runner.os` is the published-GPUI fixture cache, because its
job always runs on the one GitHub-hosted `ubuntu-24.04` image and no Ubicloud
archive can reach it. The one recorded exception is `.sccache`, which the two
compiler-cache families share for the reason given in the "Compiler cache"
section; `runner_cache_test.py` names that pair and that path and nothing else.

| Cache                          | Paths                                                                                                                       | Key inputs                                                                                                 |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Cargo registry                 | `~/.cargo/registry`, `~/.cargo/git`                                                                                         | toolchain, `Cargo.lock`, scope                                                                             |
| CI tool binaries               | `~/.cargo/bin`, `~/.local/bin`, `~/.cache/uv`, `~/.local/share/uv`, `~/.cache/merman`, `.ci-tools`                          | every tool version pin, scope                                                                              |
| Lint registry and Whitaker     | `~/.cargo/registry`, `~/.cargo/git`; `~/.local/share/whitaker`                                                              | `lint-cargo-v1` and `lint-whitaker-v1`, scope, toolchain, `Cargo.lock`, installer version, `dylint.toml`   |
| Compiler cache                 | `.sccache`                                                                                                                  | toolchain, `Cargo.lock`, scope                                                                             |
| Publish dry-run compiler cache | `.sccache`, Windows only                                                                                                    | toolchain, `Cargo.lock`, scope                                                                             |
| Published-GPUI fixtures        | `~/.cargo/registry`, `~/.cargo/git`, `tests/fixtures/published-gpui-api/target`, `tests/fixtures/published-gpui-e2e/target` | `published-gpui-v3`, `runner.os`, both toolchain pins, both fixture lockfiles, `Cargo.lock`, crate sources |

The published-GPUI fixture cache moved to its `v3` generation when the
`rstest-bdd-patterns` `docstring` and `source` modules were added: a pull
request restored a `v2` archive through the prefix `restore-keys`, whose stale
`rstest_bdd_patterns` rlib lacked the new modules and failed the packaged
`rstest-bdd-macros` and `rstest-bdd` builds with `E0432`. The archive is
written only by a push to `main`, so the stale `v2` prefix is never replaced;
bumping the generation keeps a pre-`docstring` archive from being restored
again, and trunk seeds the new generation.

sccache is installed by the shared `install-tool` action, pinned to a full
shared-actions commit SHA, with `tool: sccache`,
`version: ${{ env.SCCACHE_VERSION }}` and
`bin-dir: ${{ github.workspace }}/.ci-tools`. The action owns the executable
only: its manifest pins the digest, which is verified before extraction, and
the step that follows still owns the wrapper, the offline-proof socket and the
counter reset. A warm cache hit is only a version probe and does not
authenticate restored bytes, so the tool cache key is at `ci-tools-v2` and was
raised from `v1` when the installer changed, so that entries an earlier
installer wrote are never restored. To bump sccache, first move the
`install-tool` SHA, at every `uses:` line, to a shared-actions commit whose
manifest carries the new version (the action reads the manifest at the pinned
commit, and refuses a version or target it lacks), then change every
`SCCACHE_VERSION` definition: `ci.yml` once and `coverage-main.yml` three
times. Bump the key generation only if the installer changes again. Bash steps
take `steps.sccache.outputs.posix-path`; Cargo's `RUSTC_WRAPPER` takes
`steps.sccache.outputs.path`, which differ on Windows.

Every lane, the `lint` and `published-gpui` jobs included, use
`actions/cache/restore` and `actions/cache/save` pinned to v6.1.0. Ubicloud's
transparent cache intercepts that revision: the Ubicloud cache listing on
2026-09-03 showed Linux keys from it reaching Ubicloud storage, while v4.3.0
left nothing there and Windows keys land on GitHub as expected. The deprecated
`ubicloud/cache` fork is therefore unused, and one action with one pin serves
both providers.

uv reports a tool as installed from its environment store alone, so the
download store, the environment store, and the shim directory are restored
together by one owner rather than as three independent caches. The Whitaker
cache belongs to the hosted `lint` job and mounts only the installer-managed
suite directory; the installer binary itself is installed by the shared action
into `~/.cargo/bin` on every run, and the cache key includes the installer
version so the two cannot disagree. The `lint` job's registry and Whitaker keys
use their own `lint-` prefixes and the hosted scope, so they never meet a key
the Ubicloud lane writes.

Caches are restored on every run. They are saved only on a `push` to `main`,
and only when the restore missed, by the default-features lane and by the
`published-gpui` and `lint` jobs. Every key carries `runner.os`, so that gives
one writer per key: the Linux build-test lane owns the Linux keys and the
Windows lane owns the Windows keys. The compiler cache is the exception,
written by `coverage-main.yml` for the reason given in the "Compiler cache"
section, while the Windows default-features lane writes the publish dry-run
family. The `published-gpui` and `lint` jobs follow the same rule: each
restores on every run and saves its caches (the fixture trees, or the registry
and the Whitaker suite) only on a `push` to `main`, when the exact key missed,
so trunk is their single writer and a pull request uploads nothing.
Pull-request runs therefore waste no time uploading archives they are not
allowed to publish, and `Unable to reserve cache` stampedes cannot occur.
`ci.yml` triggers on `push` to `main` for this reason: while it ran only on
pull requests and manual dispatch, nothing could ever populate a trusted
generation, so every lane was legitimately cold.

### The test target fetches first

`make test` begins with `cargo fetch --locked`, before the build and either
test runner. It validates the committed `Cargo.lock` and warms the package
cache, so the tests that start a nested `cargo` resolve nothing while holding
the shared package-cache lock. A failed fetch fails the target before any test
starts.

### One all-features test execution per platform

The coverage job is the only all-features test execution on Linux. It runs
`cargo llvm-cov nextest --workspace --all-targets --all-features` under
`RUSTFLAGS=-D warnings`, followed by one cheap
`cargo test --doc --workspace --all-features` step, because
`cargo llvm-cov nextest` does not run doctests and nothing else in CI did.
There is no uninstrumented workspace test run beside it, and a contract rejects
one.

One deliberately narrower execution sits beside it. `diagnostics` is a default
feature of `rstest-bdd`, and every coverage lane enables it: the Linux step
passes `--all-features`, and both Windows steps name `rstest-bdd/diagnostics`
in the action's `features` list. The Linux `build-test` job therefore runs
`cargo test -p rstest-bdd --all-targets --no-default-features` on pull
requests, first with the `nested_fixture_preparation` filter and then over the
crate's whole suite. The package selection is load-bearing: a workspace-wide
`--no-default-features` leaves `diagnostics` on, because the other members
depend on `rstest-bdd` with its defaults and Cargo unifies the feature back on.
Two `cargo tree` probes make the leg self-checking: the default graph must show
the `diagnostics` marker before the no-default graph is asserted free of it.

The leg is a step of the required `build-test (linux, default features)` check,
so it can red a pull request. It is not a duplicate of the coverage run: it
selects one crate and a feature graph no coverage lane builds.
`runner_placement_test.py` permits this one direct runner and rejects any other.
`feature_off_lane_test.py` holds the contracts over the real workflow,
`feature_off_lane_negative_test.py` the lane, command, and guard negatives, and
`feature_off_shell_negative_test.py` the probe and shell negatives; together
they cover the command, guard, budget, and detector. Like the Windows strict
lane, it runs on pull requests only, so a semantic merge conflict that breaks
the feature-off graph after the checks passed is not re-tested on the trunk;
the PR check is the gate.
[ADR-0013](adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md#addendum-2026-12-09-the-linux-build-gate-runs-a-no-default-features-step)
and
[ADR-0028](adrs/adr-0028-publish-a-facade-prelude.md#2026-12-09-a-blocking-gate-builds-with-the-feature-off)
carry dated addenda recording that this lane supersedes their earlier
statements that no bespoke Linux test step exists and that no blocking gate
builds with the feature off.

| Lane                        | Platform | Executed set                                                                                                                                                            |
| --------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| build-test, Linux           | Linux    | `llvm-cov nextest --workspace --all-targets --all-features`; doctests; `cargo test -p rstest-bdd --all-targets --no-default-features`; Python suite; workflow contracts |
| build-test, Windows default | Windows  | `llvm-cov` without nextest, default features plus the diagnostics set                                                                                                   |
| build-test, Windows strict  | Windows  | `llvm-cov` without nextest, `--no-default-features` plus strict validation                                                                                              |

*Table: what each surviving lane executes.*

There is no longer a Linux `strict-compile-time-validation` lane.
`strict-compile-time-validation = ["compile-time-validation"]` is purely
additive: it implies `compile-time-validation` and makes macro-expansion
warnings hard errors. It conflicts with no other feature, so `--all-features`
already enables it and a separate Linux lane executed nothing new. The Windows
lanes keep their split, because Windows uses a different driver and is not
covered by the Linux run.

### CodeScene publication belongs to main

`coverage-main.yml` owns both persistent coverage outputs: the CodeScene upload
and the ratchet baseline. `ci.yml` generates coverage on a pull request only,
for its own ratchet check, and carries no CodeScene action, no `cs-coverage`
command and no `CS_ACCESS_TOKEN` at all. That is the estate rule CV-005.

`make test-workflow-contracts` holds the rule by running
`cv005-contracts check`, the shared contract library in `leynos/shared-actions`
(`packages/cv005-contracts`), from the full commit named by
`CV005_CONTRACTS_REF` in the Makefile, before the remaining pytest contracts. A
fix to a rule reaches this repository as a pin bump. The target needs `uv`,
which fetches the Python 3.14 the library runs under here, and
`.github/cv005.toml` holds the repository's parameters, including the lane
pairings described below. `tests/workflow_contracts/cv005_wiring_test.py` fails
if the pin is not a full commit, the target stops running the pinned checker,
the repository parameter is wrong, `make all` drops the target, or CI stops
running it (on the matrix cell that installs the tools). The decision is
recorded in
[ADR-0023](adrs/adr-0023-adopt-the-shared-cv005-contract-library.md).

This reverses an earlier decision recorded here, and the reason is worth
keeping. `coverage-main.yml` was removed once because it duplicated the Linux
lane's executed set on every merge. That objection is answered rather than
accepted: every coverage step in `ci.yml` now runs on a pull request only, so
the trunk executes the workspace suite exactly once, here. The merge gate still
runs on a push for its other gates, the publish dry run and its cache saves; it
simply does not test the same commit a second time.

What the earlier reasoning did not price was the cost of putting a third-party
service inside the merge gate. Between 2026-09-16 and 2026-09-18 an unpinned
`cs-coverage` could not parse its own cobertura output, and because the check
ran as a step of the required `build-test` job, every pull request in this
repository was blocked on a failure that had nothing to say about the change
under review, and that no pull request could fix. A lane that cannot contact
CodeScene cannot be stopped by CodeScene.

The trunk runs each platform's suite once, in `coverage-main.yml`: the Linux
suite in `coverage-upload` and the Windows default-features suite in
`coverage-baseline-windows`. The strict-validation Windows lane runs on pull
requests only, so what the trunk no longer detects is a failure specific to
that feature selection on Windows introduced by a semantic merge conflict.
Leaving the `ci.yml` Windows legs testing on a push would detect it, at the
cost of the duplicate run the rule exists to remove.

Each ratcheting lane must measure what the trunk job writing its baseline
measures, or the comparison is between two different measurements.
`make test-workflow-contracts` holds this through the `[[pairing]]` tables in
`.github/cv005.toml`: the Linux lane pairs with `coverage-upload`, and the
Windows default-features and strict-validation lanes pair with
`coverage-baseline-windows`. The shared checker resolves the pull-request lane's
`${{ matrix.* }}` references against the matrix cell each pairing names, holds
every input either side declares equal, and requires each lane's `if:` to be
the pull-request guard plus exactly the pairing's `guards`. A pairing lists
what legitimately differs, which is now only the strict lane's features and
default-features flag. Both sides read the toolchain from
`rust-toolchain.toml`, so no pairing lists it. Inputs that name or ship the
report, such as `publish-artefact`, are not compared: every pull-request lane
declines the artefact, and the publisher keeps the default.

The upload passes no `installer-checksum`. From shared-actions `f68e8e2e` the
shared action pins `cs-coverage` through its own manifest and rejects a
non-empty value for that input; `archive-checksum` replaces it. That pin is
what fixed the parse break, and a repin without the input change is a red lane.

The token is in no `env` on the publisher. A
`Check CodeScene token availability` step (id `codescene_token`) runs exactly
`echo "available=${{ secrets.CS_ACCESS_TOKEN != '' }}" >> "$GITHUB_OUTPUT"`,
with no `if:` and no `env`. GitHub evaluates the expression before the shell
starts, so the command writes a literal `true` or `false` and the token enters
no process. The upload's condition reads
`steps.codescene_token.outputs.available == 'true'` beside the main-ref guard,
and the upload takes `access-token: ${{ secrets.CS_ACCESS_TOKEN }}` directly.
The token used to sit in the `coverage-upload` job's `env`, which exported it
into every step of the instrumented build, and even a step-level binding would
reach every nested step of the composite upload action. The shared checker
(`make test-workflow-contracts`) holds the shape, and states the token's places
exactly, so deleting it cannot pass for keeping it out of an `env`. A merge
made by the Dependabot automerge workflow's `GITHUB_TOKEN` fires no push event,
so it publishes nothing until a dispatch or the next push to `main`; that is a
known exception (see
[shared-actions issue 518](https://github.com/leynos/shared-actions/issues/518)).

Every lane ratchets, Windows included. This reverses a platform exception
recorded here briefly: the two Windows lanes did not ratchet, on the reasoning
that comparing them against a baseline the Linux lane wrote would compare two
platforms. That reasoning was sound about the comparison and wrong about the
mechanism. `generate-coverage` keys its baseline cache by `runner.os`, so a
Windows lane never reads the Linux baseline; it reads a Windows one, and before
this there was none, so the action created a zero and the lane passed whatever
its coverage was. An exception was not what the repository had. What it had was
a ratchet that could not fail, which is worse, because it looks configured.

`coverage-main.yml` therefore runs a Windows job as well as the Linux one. It
writes the Windows baseline and uploads nothing: CodeScene reads the Linux
report, so keeping the credential out of that job leaves `coverage-upload` as
the single CodeScene contact in the repository. The pairings hold the two sets
equal, so a lane that ratchets on a platform the trunk does not run fails here
rather than passing against a zero.

One thing the mechanism cannot give. The cache key carries `runner.os` and
nothing finer, so both Windows lanes read the one Windows baseline, and the
trunk writes it from the default-features configuration. The strict lane is
therefore measured against a figure produced under a different feature
selection. It is the closest the action's keying allows, and if the strict
lane's coverage sits below the default-features figure it will say so on the
second trunk run rather than silently.

The baseline is written only on a push to `main`. Every run restores it and
measures against it, but a pull request, and a manual dispatch, publish
nothing. That guard lives in the pinned shared action rather than in a
workflow, which is why `coverage-main.yml`'s `workflow_dispatch` trigger can
measure this lane without moving the baseline. Before it, each pull request
advanced the baseline it was then measured against, which a green run cannot
show: a ratchet comparing a branch against itself passes while coverage falls.

One Linux step looks like a test run but is not part of the workspace suite,
and stays: `make test-workflow-contracts` exercises the Python contracts in
this directory and is not reachable from `--workspace`. The standalone
published-GPUI fixtures (`make check-published-gpui` and
`make e2e-published-gpui`), which build packaged crates to prove the published
surface, no longer run in this lane at all: they run in the hosted
`published-gpui` job. Likewise `make lint` and `make typecheck`, with
Whitaker's installation, run in the hosted `lint` job (see "Hosted lint job"
below).

The Linux step sets the coverage action's `all-features`, `all-targets`, and
`doctests` inputs. The action's own documentation gives `doctests` exactly this
purpose: it runs the uninstrumented doc-test pass with the same feature
selection so one coverage job can be a repository's only test execution. Passing
`all-features` together with a `features` list is rejected by the action, so
the Linux step names neither `features` nor `with-default-features`.

### Compiler cache

`sccache` writes to `SCCACHE_DIR`, which every workflow pins to
`${{ github.workspace }}/.sccache`, because the default location differs per
platform and is awkward to cache.

The Linux lanes use `sccache`'s GitHub Actions cache backend, pointed at
Ubicloud's runner-local cache proxy. A plain `run:` step never sees the Actions
cache credentials, because the runner exposes them to JavaScript actions only,
so a pinned `actions/github-script` step re-exports `ACTIONS_CACHE_URL` and
`ACTIONS_RUNTIME_TOKEN` and clears `ACTIONS_CACHE_SERVICE_V2` before the
workflow's own `sccache` server starts. The re-export must precede the
`Configure sccache` step, which starts the server when it zeroes the counters,
so that step must find in its own environment every variable the server needs:
`SCCACHE_DIR` and `SCCACHE_CACHE_SIZE` from the job, `SCCACHE_GHA_ENABLED` from
the parallelism step, the three `ACTIONS_*` credentials from the re-export, and
`SCCACHE_SERVER_UDS`, which the step exports in its own shell as well as to
`GITHUB_ENV`. A variable set by a later step never reaches that server.

That backend exists only on Ubicloud runners. A GitHub-hosted Linux runner
(every Linux lane while `UBICLOUD_RUNNERS` is `off`, and Dependabot and fork
pull requests at any time) holds GitHub's retired v1 cache address in the same
variables, which answers 400 and stops the server from starting. On
`runner.environment == 'github-hosted'` the configure step therefore sets
`SCCACHE_GHA_ENABLED=false` and skips the credential re-export, so sccache uses
the local `.sccache` directory like the Windows lanes, bounded by
`SCCACHE_CACHE_SIZE`. Those runs are cold and the store counts against the
runner's disk, because nothing archives it, unless `UBICLOUD_RUNNERS` is `off`:
`coverage-warmup` then saves `.sccache` and later jobs restore it, which uses
repository cache quota. The same step gives a GitHub-hosted Linux runner its 4
vCPUs instead of Ubicloud's 2.

Exporting `ACTIONS_RESULTS_URL` instead does not work, and the workflow must
not: that variable addresses GitHub's own results service rather than the
proxy, and every `sccache` write failed against it. Clearing
`ACTIONS_CACHE_SERVICE_V2` selects the v1 API that the proxy serves. The proof
that this reaches Ubicloud is `sccache/*` entries under the branch scope in
`ubi gh leynos/rstest-bdd list-cache-entries`.

The shared Rust setup is called with `use-sccache: false` on every lane, and on
the Linux lanes that is load-bearing rather than incidental. Measured on
`ubicloud-standard-2`, a later `run:` step does see the credentials the
re-export publishes; what breaks the backend is the shared action's own
`sccache` wiring. Its last act re-exports `ACTIONS_CACHE_SERVICE_V2=on`
together with GitHub's results URL and token to `GITHUB_ENV`, which clobbers
the re-export for every step that follows, so the `sccache` server then
addresses GitHub's results service and its writes fail. Keeping that step out
of the job is what makes the backend reach Ubicloud. Do not set
`use-sccache: true` here on the assumption that the workflow's own installer is
merely a duplicate.

The Windows lane has no backend of that kind because nothing else wires one. It
uses the workspace directory, restored by the cache action with a
`restore-keys` prefix. Setting the `UBICLOUD_RUNNERS` repository variable to
`off` moves the Linux lanes onto that same local directory, on GitHub-hosted
runners. The repository runs that way to save money, so it is the normal Linux
path; unsetting the variable returns the lanes to Ubicloud. The compiler-cache
step is guarded so that exactly one mechanism owns the directory on any given
lane.

Linux trunk coverage is split three ways, because Ubicloud keeps its own cache
store and nothing a GitHub-hosted job saves reaches an Ubicloud lane. The
upload is not something agent work waits for, so `coverage-upload` runs on a
GitHub-hosted runner: it measures, uploads to CodeScene, saves nothing, and
compiles without a compiler cache. It hands its ratchet figures on as an
artefact (`publish-baseline: never` with `baseline-artefact-name`). A ratchet
there could never fail, since GitHub's store never holds the baseline the
Ubicloud lane reads, so the comparison lives in `coverage-baseline`, on the
smallest Ubicloud runner: it restores the current baseline, ratchets the figure
and saves under the key the pull-request lane restores, and it runs only if
`coverage-upload` passed. `coverage-baseline-hosted` does the same on
`ubuntu-latest` from the same artefact, so that GitHub's store holds a baseline
for the hosted Linux lane: fork and Dependabot pull requests, and every pull
request while `UBICLOUD_RUNNERS` is `off`. Each store is ratcheted on its own,
from the same figures. `coverage-warmup`, also on Ubicloud and independent of
test results, compiles the instrumented build without running it (`build-only`)
and so keeps the compiler cache the pull-request lane reads warm. Windows is
unchanged: it already runs on a GitHub-hosted runner, whose store its
pull-request lanes read.

The instrumented build alone leaves out what the suite compiles from inside its
own tests: the trybuild, fixture and macro-expansion crates. `coverage-warmup`
therefore also runs the `nested_fixture_preparation` tests as the pull-request
coverage step runs them (`cargo llvm-cov nextest`, all features). Those tests
build fixtures and assert no behaviour; a failed experiment is recorded, not
raised. The no-default-features preparations are left out, because warming them
costs more trunk minutes than it saves. The step runs on both kinds of runner.
On GitHub's runners the archive it saves is capped at 2 GB
(`SCCACHE_CACHE_SIZE` on that job), and the Linux key is at generation `v4` and
the Windows key at `v3`. Judge it by the compiler-cache hit rate of a new pull
request's first run against that of its later runs.

The first run after the split measured the shape. On Ubicloud,
`coverage-warmup` took 4 minutes and `coverage-baseline` 14 seconds, against
13.6 to 16 minutes for the single job before; the warm-up's compiler cache read
375 hits and no misses. The hosted `coverage-upload` took 21 minutes. The
baseline cache key now carries the interpreter (`py3.14-`), so the first
publication started from zero and seeded itself from the measured figures.

That directory archive is written by `coverage-main.yml`, not by `ci.yml`:
`coverage-baseline-windows` for Windows, and `coverage-warmup` for Linux while
`UBICLOUD_RUNNERS` is `off`. Once the merge gate stopped running coverage on a
push, its trunk run built only the publish dry run, and an archive written
there would have left every pull-request coverage build to start cold. The
publisher jobs run the instrumented all-targets build the pull-request lanes
read. The key moved to a `v2` schema generation with the change, because a `v1`
archive already saved for the current lockfile is immutable and the new writer
would otherwise never replace it.

Environment variables a job exports must not start `CARGO_` unless Cargo itself
reads them. sccache hashes every such variable into each Rust compile key,
apart from the few it skips. The registry cache key was once exported as
`CARGO_CACHE_KEY`, which carries the lockfile hash, so any lockfile change made
every crate miss. It is now `REGISTRY_CACHE_KEY`. Removing it moved every
compiler cache family up one schema generation, because the archives saved
before the change match no compile.

The instrumented archive holds nothing the publish dry run can reuse: the dry
run's package-verification builds are not instrumented, so every object hashes
differently. While it was the only Windows archive, the pull-request Windows
`Publish dry run` step averaged 862 seconds over four legs, against 678 seconds
over six legs before, about 184 seconds more per leg and six minutes per pull
request (rstest-bdd#803, read from the jobs API). The publish dry run therefore
has an archive family of its own, `sccache-publish-v2`, keyed like the
instrumented one:

- `ci.yml`'s Windows default-features lane writes it on a push to `main`,
  after `Publish dry run` and only when its restore missed. That lane is the
  one trunk job that runs `make publish-check` on Windows, and its trunk run
  restores the publish family alone, so the archive holds the dry run's objects
  and not a copy of the instrumented archive.
- Both Windows pull-request lanes restore both families into `.sccache`
  before the `sccache` server first compiles, so one server reads the
  instrumented objects for the coverage step and the dry run's for the publish
  step. The instrumented restore runs for pull requests only, because only
  their coverage steps build that shape in `ci.yml`.
- Neither family's `restore-keys` prefix is a prefix of the other's key, so a
  fallback restore cannot cross families either.

Two owners therefore share one path, the single exception
`runner_cache_test.py` records;
[ADR-0022](adrs/adr-0022-separate-compiler-cache-family-for-the-publish-dry-run.md)
records the alternatives and why this one was chosen.
`coverage_publisher_setup_test.py` holds each family to one writer per
platform, and `publish_dry_run_cache_test.py` evaluates the guards for every
leg and event to hold the writer to the trunk miss, keep every writer's run to
its own family's restore, and run both key scripts to show the prefixes cannot
cross. The two archives share the `SCCACHE_CACHE_SIZE` budget on a pull-request
lane: the instrumented archive measured 1.17 GB on 2026-09-23, so the union
stays inside 4 GB unless the publish archive exceeds about 2.8 GB.

`SCCACHE_CACHE_SIZE` is 4 GB, sized for two build shapes while leaving room in
Ubicloud's 30 GB weekly per-repository quota for the registry, the tool
directory, and the Whitaker suite. Each lane zeroes the counters immediately
after installing `sccache`, and the final step publishes `sccache --show-stats`
in text and JSON to the job summary alongside every cache key, hit result, and
the backend in use.

#### What the release dry run does, and what it costs

`make publish-check` runs `lading publish` against the workspace. Its phases,
in order, are: validate that every tracked `Cargo.lock` is fresh under
`--locked`; run a pre-flight of `cargo check --workspace --all-targets` and then
`cargo test`, both into a throwaway target directory under the system
temporary directory; copy the workspace to a staging root; run `cargo package`
for each publishable crate in the `lading.toml` order; and run
`cargo publish --dry-run` for each. Only the last two prove what the gate
exists to prove, that each crate packages and would publish.

Until 2026-09-14 the pre-flight was most of the step. The three runs below were
measured from the step logs, in seconds.

| Run         | Lane             | check | test | stage | package and publish | step |
| ----------- | ---------------- | ----- | ---- | ----- | ------------------- | ---- |
| 34771459730 | Ubicloud         | 151   | 937  | 22    | 38                  | 1154 |
| 34771459730 | Windows, default | 91    | 632  | 140   | 54                  | 946  |
| 34771459730 | Windows, strict  | 92    | 650  | 145   | 52                  | 965  |
| 34792361006 | Ubicloud         | 123   | 760  | 15    | 33                  | 936  |
| 34792361006 | Windows, default | 77    | 583  | 129   | 72                  | 891  |
| 34792361006 | Windows, strict  | 111   | 665  | 124   | 39                  | 967  |
| 34795056294 | Ubicloud         | 123   | 968  | 16    | 752                 | 1864 |
| 34795056294 | Windows, strict  | 113   | 587  | 135   | 615                 | 1475 |
| 34795056294 | Windows, default | 151   | 769  | 130   | 737                 | 1817 |

On a warm compiler cache the pre-flight was 94 percent of the Linux step and 74
to 80 percent of each Windows step, against 33 to 72 seconds of packaging. Run
34795056294 met a cold cache: its 752 seconds of Linux packaging were real, 630
of them `rstest-bdd-harness-gpui`, and that cost is inherent to a cold store
rather than a defect.

The workflow therefore sets `LADING_SKIP_PREFLIGHT` to `true` on the publish
step, which lading v0.3.1 added for this (leynos/lading#261). lading reads the
variable through Cyclopts, so `1`, `true`, `t`, `yes` and `y` all enable the
skip, case insensitively, and `0`, `false`, `f`, `no` and `n` all disable it;
anything else, including `on` and the empty string, is refused and fails the
step rather than being guessed at. The equivalent flags are `--skip-preflight`
and `--no-skip-preflight`, and precedence runs flag, then environment, then the
`lading.toml` setting. The skip drops the auxiliary builds and the
`cargo check` and `cargo test` pair. It does not drop the working-tree
cleanliness guard or the `Cargo.lock` freshness guard, which cost seconds and
check things no test run covers.

What the skip removes was measured across two warm runs on the same branch,
[34897826160](https://github.com/leynos/rstest-bdd/actions/runs/34897826160)
with the narrowed pre-flight and
[34905225038](https://github.com/leynos/rstest-bdd/actions/runs/34905225038)
with it skipped, reading the phase boundaries from lading's own timestamped
`Running external command` lines. Seconds.

| Lane             | check | test | pre-flight | step, before | step, after |
| ---------------- | ----- | ---- | ---------- | ------------ | ----------- |
| Ubicloud         | 130   | 117  | 246        | 750          | 486         |
| Windows, default | 105   | 164  | 269        | 966          | 665         |
| Windows, strict  | 79    | 112  | 191        | 808          | 783         |

The pre-flight column goes to zero on every lane, which is 706 seconds of
runner time per run. Whole-step totals move by less, and on the strict Windows
lane by almost nothing, because staging and packaging vary with the state of
the compiler cache from run to run: that lane staged in 214 seconds against 144
and packaged in 553 against 437. Read the phase, not the step total, when
attributing a change to this setting.

What the skip removes is the repeated `cargo check` and `cargo test` pair, and
what it keeps is per-crate packaging. That distinction is the whole point of
the gate. `cargo package` builds each crate from its own packaged sources, so a
symbol a crate uses internally but never exports from its root compiles
throughout a workspace build and fails only here. Run
[34877820839](https://github.com/leynos/rstest-bdd/actions/runs/34877820839) is
the case in point: all three lanes failed in the publish dry run alone, on
`rstest_bdd_patterns::RwLockExt` missing from the crate root in two dependent
crates, while `cargo test --workspace` and Clippy passed on the same tree.
Pruning this step further, or reducing it to a workspace-wide check, would
remove the only thing in CI that sees what a published crate exports.
`publish_preflight_scope_test.py` holds that line from both ends: the step's
command must be `make publish-check`, and that target's recipe must invoke
`lading publish` rather than any other subcommand.

The variable is set on the step rather than in `lading.toml`, because a
configuration file cannot tell a CI run from a local one. On a workstation
nothing has run the suite before `make publish-check`, so the pre-flight is the
only thing checking that the workspace builds and its unit tests pass before
packaging, and it still runs there in full. That is also the command to reach
for when reproducing a CI publish failure: run `make publish-check` with the
variable unset and the pre-flight comes back.

What makes the skip safe is a property of the workflow rather than a
convention, and `publish_preflight_scope_test.py` pins all of it: the
variable's value, the absence of the equivalent `lading.toml` setting, one test
step per lane with its own selecting condition, and each of those steps ahead
of the publish step.

For the local case `lading.toml` sets `preflight.unit_tests_only`, which
narrows the pre-flight's `cargo test` to `--lib --bins`. The check keeps
`--all-targets`, so every target is still compiled inside the dry run; what
stops is a second execution of a suite the lane has already run. The lane order
is what makes that safe, and `publish_preflight_scope_test.py` asserts it: each
lane's `Test and Measure Coverage` step precedes the dry run, so moving the dry
run earlier fails the contract rather than the release.

The pre-flight's plain `cargo test` ran the cargo-spawning tests without the
nextest test-groups and slow-timeout tiers `.config/nextest.toml` sizes for
them, and one of its test binaries alone took 630 seconds. Narrowing removes
the less controlled of the two runs, not the controlled one.

Narrowing it also uncovered something the pre-flight had been hiding. The two
Windows coverage steps carried `continue-on-error`, so a failing Windows test
left the job green; what actually failed those lanes was the pre-flight running
the same tests later in the same job. The enforcement was real but accidental,
and it came from a step whose purpose is publishing. Both markings are gone, so
each lane's own test step gates its own lane. That is a deliberate reversal of
a flag set on purpose: the evidence for it is twenty consecutive CI runs in
which the Windows coverage steps recorded 32 successes, two cancellations and
no failures. If one later reds for a tooling reason, the seam is the thing to
fix. `workspace_test_gating_test.py` asserts that no step running the workspace
suite, whether through a script or through the coverage action, carries
`continue-on-error`, and that the workflow still contains such steps for it to
judge.

#### Attributing the publish step's share

The end-of-job report is job-wide, so it cannot say what any one step spent.
That matters most for the publish dry run, which is the longest step in the
lane and, until lading v0.3.0, attributed nothing at all to its compiler cache.

Setting `LADING_SCCACHE_STATS_JSON` on that step makes lading read `sccache`
around each packaged build and write the results to a file, uploaded as the
`sccache-publish-*` artefact. The figures are differenced around each
invocation rather than obtained by zeroing the counters, so the end-of-job
report keeps its meaning; a tool that zeroed them would silently make every
later reading a partial one.

##### Reading the report

The artefact holds four things. `baseline` and `final` are whole
`sccache --show-stats` snapshots taken either side of the publish pipeline, so
`final` minus `baseline` is what the whole step's packaged builds cost.
`crates` is a row per crate per subcommand, `package` then `publish`, with that
crate's wall-clock seconds and its requests, hits and misses. `delta` is the
pipeline total, and should agree with the difference between the two snapshots.

The baseline is taken after the pre-flight, deliberately, so the rows describe
packaging alone. Reading the artefact without that in mind makes the step look
nearly free: in run 34771459730 the rows sum to 38 seconds against a step of 19
minutes. To attribute the rest, read the step log, where lading logs each
external command it runs with a timestamp.

A row's `requests` counts the compilations `cargo package` asked for while
verifying that crate, so a crate whose dependency closure is already in the
cache shows a small number of hits and under a second of wall clock, and the
same crate on a cold store shows hundreds of misses and minutes. Run
34795056294 is the clearest example: `rstest-bdd-harness-gpui` took 630 seconds
with 466 misses, against 0.79 seconds and no requests at all on the two warm
runs. A row with zero requests has not skipped anything; it means
`cargo package` found everything it needed already built in the staged target
directory.

A `hits` figure that stays at zero across every row on a lane where the
end-of-job report shows hits is the signal worth acting on. It means the
packaged builds are addressing a different cache from the rest of the job,
which is what the wrapper and backend wiring above exists to prevent.

The variable is set on the workflow step rather than in the Makefile, so a local
`make publish-check` stays quiet and the file lands where the upload step
expects it. That the publish step asks for the statistics, that the upload
collects the same path the publish step writes, that reading and collecting
follow the writing, and that the report steps still run on a failed Linux run,
is asserted by `publish_report_shape_test.py`, because a file written into the
runner's temporary directory and never collected is discarded with the runner.

A verification step sits between the two. It reads the report the publish step
wrote, parses it, and prints it to the log, and where the file is absent, empty
or unparsable it says which and why. That distinction is the point: an absent
report and a report nobody opened look identical in the artefact list, so a
lading that stopped writing the file would read as an uneventful run. The step
never fails the job, because the report is evidence about a build rather than
the build itself, and a publish that failed before lading ran has already
failed on its own account.

Both it and the upload carry `${{ always() }}`, and nothing narrows them by
operating system. Without `always()` the run whose cost is most worth reading,
the failed one, would upload nothing. The earlier Linux guard rested on a
premise the logs disprove: every lane writes the report, and the Windows lanes
had been writing one since the first run that set the variable, only for both
steps to skip there and the file to be discarded with the runner.
`publish_report_shape_test.py` asserts the condition, and that the upload's
`if-no-files-found` is `warn` rather than `ignore`, so an absent report is
surfaced rather than swallowed.

The branching itself lives in `scripts/report_publish_statistics.py`, not in
the step. The reader takes the report's path from the environment, so the
backslashed path a Windows runner produces never has to survive shell quoting,
and its four outcomes are tested directly in `scripts/tests/`. The step keeps
one decision of its own: the Ubicloud image names the interpreter `python3` and
the GitHub Windows image names it `python`, so the fragment resolves whichever
is present and warns, rather than failing the lane, when neither is.

`publish_verification_script_test.py` runs that step rather than reading it for
substrings. It extracts the Bash fragment the workflow's
`Verify publish-step compiler-cache statistics` step declares, writes it to a
file, and runs it as `bash <file>`, the way a runner executes a step. Five
cases run against it in turn: a missing report, an empty one, malformed JSON, a
valid one, and a `PATH` with no interpreter on it at all. Each must exit
successfully, the valid report printing without `::warning`. The cases are
driven by `workflow_queries.run_verification`, which puts the report outside
the script's working directory and names both the report and the reader
absolutely, so a step that resolved either relative to its working directory
fails the contract here rather than on the runner.

`make publish-check` depends on `check-published-workspace-dependencies`, which
depends on `stage-published-gpui-e2e`. Staging packages into a directory of its
own (`target/published-gpui-e2e-package`, passed as `--target-dir`) and so
works under any `CARGO_TARGET_DIR` or `build.target-dir`. The intermediate
target then runs `scripts/check_published_workspace_dependencies.py`, which
reads the generated manifest of every package in the `lading.toml` release
train and rejects an internal dependency lower bound older than the workspace
release. Five other paths in the Makefile, including the `target/%/$(APP)`
build rules, still name the target directory literally, so none of them work
under a `CARGO_TARGET_DIR` that points outside the tree. Run those targets
without such an override. Making them read the directory from `cargo metadata`
would be a Makefile-wide change rather than a fix to one recipe, and is worth
doing only if the shared-cache layout is wanted here.

lading is pinned four times: in `ci.yml`, in the Makefile's `LADING_REF`, in
`pyproject.toml`'s `python-tools` dependency group for a bare `uv run lading`,
and in `uv.lock`. `lading_pin_test.py` asserts that all four agree and that the
pin is a commit rather than a tag. Drift would be quiet: every side keeps
working while validating publish readiness against different versions.

The project group is the easiest of the four to forget. `make publish-check`
runs lading through a `--with "$(LADING_SPEC)"` overlay built from the
Makefile's own `LADING_REF`, so it resolves the Makefile's pin whatever the
group holds, and the group can sit generations behind without any command
failing, which is exactly where it was found. `uv.lock` determines what a bare
`uv run` installs: the group states a commit and the lock records the one
resolution chose, so the two can disagree only through an incomplete bump, and
the failure is silent because the lock file wins.

Check each `main` run with `ubi gh leynos/rstest-bdd list-cache-entries`. It
must show the archive keys and the `sccache` objects on Ubicloud's side before
any warm-cache measurement is trustworthy. That was verified on 2026-09-03 at
23:15 UTC: 385 `sccache/*` objects sat under this branch's scope, and the same
run reported 2,372 hits, a 34 percent hit rate, and 5 write errors in 4,601.
The preceding run, which exported `ACTIONS_RESULTS_URL`, had failed all 6,934
of its writes and left nothing in either store.

### Parallelism and prerequisites

The workflow declares named vCPU constants for both shapes,
`UBICLOUD_LINUX_VCPUS` and `GITHUB_WINDOWS_VCPUS`, and derives
`CARGO_BUILD_JOBS` and `NEXTEST_TEST_THREADS` from the constant matching the
current runner. Nothing uses an unconstrained `-j auto`. The Python coverage
suite remains serial because its lockfile and Makefile contracts invoke Cargo,
and parallel xdist workers would otherwise contend on Cargo's package-cache
lock. Ubicloud jobs declare `timeout-minutes` because they register as
just-in-time self-hosted runners, to which GitHub's six-hour hosted limit does
not apply.

Both runner images derive from GitHub's `actions/runner-images` templates, so
the tool inventory is close to identical, but neither ships `uv`, `sccache`, or
`cargo-binstall`. The pinned setup actions install Rust, `uv`, and
`cargo-binstall`; the workflow installs `sccache` through the shared
`install-tool` action, which verifies a digest pinned in its manifest, because
`cargo-binstall`'s signed-source path no longer serves a signature; and the
`published-gpui` job, which runs on GitHub-hosted compute, installs its
development libraries explicitly and takes `uv` from the pinned `setup-uv`
action, because staging validates the packaged manifest through
`$(PROJECT_PYTHON)`. The `lint` job, also hosted, takes its Rust and `uv` from
the pinned setup action. The GitHub-hosted Windows image ships Git, Git Bash,
and Chocolatey but not GNU Make, which `make publish-check` needs on every
lane, so the Windows lane installs it before anything else. MinGW's POSIX
recipe shell cannot read a drive-qualified Windows path, so the Makefile's
`shell_safe_path` helper converts the `uv` and `uvx` paths, whether found on
`PATH` or supplied through the environment or command line, through `cygpath`,
or the MSYS `/drive/...` form when `cygpath` is absent, leaving POSIX paths
untouched. The lane names no toolchain: it reads `rust-toolchain.toml`, and the
runner's default Rust host is MSVC. A GNU host would lack the profiler runtime
coverage needs, so the lane's coverage step is the check that the default holds.

The Linux tools lanes use `leynos/shared-actions/.github/actions/install-nixie`
to install Nixie 1.1.0 and Merman 0.7.0. The action uses Cargo Binstall with
source builds disabled and checks the binary's reported version. It caches the
binary under `~/.cache/merman`. Locally and in CI, `make nixie` selects
`--renderer merman` so a missing binary fails validation without downloading a
browser renderer.

The Ubicloud GitHub App is granted for every repository in the account, so no
per-repository provisioning step precedes a migration. The Ubicloud console
lists only repositories that have already run a job, so an absent entry means
this repository has not run one yet, not that the grant is missing. Do not
treat a missing entry as a configuration fault.

The job log header of an Ubicloud run prints `Ubicloud Managed Runner`, the
label, the image release, and the console URL, which is the admission evidence.
Correlate it with the GitHub jobs API for queue and execution timing, and with
the Ubicloud cache-entries listing to prove that an archive reached Ubicloud
storage rather than GitHub's. If a job on a `ubicloud-*` label has still not
picked up a runner after about five minutes, stop and investigate rather than
retrying: check the label spelling, the repository's self-hosted runner
settings, and the project's concurrency quota, because an over-quota job waits
silently and looks like an ordinary GitHub queue.

The mutation-testing and Dependabot auto-merge jobs call SHA-pinned reusable
workflows in `leynos/shared-actions`. Their callees continue to own runner
selection; callers must not add `runs-on`. The workflow contract suite protects
that ownership boundary alongside the matrix assignments, cache ownership, and
prerequisite ordering.

The hosted `lint` job calls the SHA-pinned shared `install-whitaker` action.
That action owns installer download and verification, validates and normalizes
the Cargo home, and invokes the installer by its absolute path. Keep this
boundary rather than recreating the install script inline: it makes the tool
location explicit across runner images and preserves the shared failure
metrics. The current Whitaker dependency releases require the GNU C Library
baseline supplied by Ubuntu 24.04, which is `ubicloud-standard-2`'s default
image. An Ubuntu 22.04 shape cannot execute those release binaries, and adding
the XDG user binary directory to `PATH` would only make an incompatible binary
shadow Whitaker's Cargo fallback.

## Workspace dependency policy

Keep workspace-local development and crates.io publication on the same manifest
surface by declaring shared dependencies in the root `[workspace.dependencies]`
table. First-party crates must use both `version` and `path` there, then
consume the dependency with `.workspace = true` from member manifests. The
`path` keeps local builds on the current checkout after a version has been
published, while the `version` gives Cargo the crates.io requirement it needs
when packaging a crate.

Publishable first-party crates must keep their package-time dependency graph
acyclic across normal, build, and development dependencies. `cargo package`
resolves development dependencies while preparing a crate, so a dev-dependency
cycle can block a live release even when the runtime dependency graph is
acyclic. When cross-crate tests need both the runtime API and procedural
macros, place those tests in the crate that already depends downstream, or in
an existing non-publishable example/test harness. Do not add a reverse
dev-dependency to a lower-level crate to host integration coverage.

Use the existing dependency-load-bearing crates before introducing or widening
edges. `rstest-bdd-patterns` owns shared pattern parsing, `rstest-bdd-policy`
owns shared runtime and attribute-policy classification, and
`rstest-bdd-harness` owns adapter contracts, test-staging helpers, and the
shared Fluent catalogue behind its optional `localization` feature. With that
feature the harness exposes `rstest_bdd_harness::panic_message` and the
`rstest_bdd_harness::localization` module; the runtime re-exports both at their
existing paths. The module's documented `language_loader()` constructor builds
a loader from the embedded `i18n.toml`, and the runtime's tests and doctests
use it instead of keeping a duplicate runtime configuration. A harness adapter
that reports panic diagnostics therefore enables `features = ["localization"]`
on `rstest-bdd-harness` and must not add `rstest-bdd` to its normal
dependencies. The catalogue and `i18n.toml` live under
`crates/rstest-bdd-harness/`, and the shipped `rstest-bdd-harness-gpui` adapter
demonstrates the boundary. The procedural macro crate may depend on those
shared crates, but it must not depend on `rstest-bdd`; macro/runtime
integration tests live under `rstest-bdd` instead.

The facade edge runs the other way, and only that way. `rstest-bdd` depends on
`rstest-bdd-macros`, re-exports its step attributes and scenario macros at its
crate root, and publishes `rstest_bdd::prelude` as a documented subset of that
root. `rstest-bdd-macros` must stay free of `rstest-bdd` in `dependencies`,
`dev-dependencies`, and `build-dependencies` alike, and
`crates/rstest-bdd/tests/prelude_surface.rs` parses the macro crate's manifest
so the suite fails if a reverse edge appears. See
[ADR-0028](adrs/adr-0028-publish-a-facade-prelude.md) for why the edge is
unconditional rather than feature-gated.

### The prelude admission bar

`rstest_bdd::prelude` is a glob-import target, so a name added to it can break
a downstream crate that already has that name in scope. An item enters the
prelude only when a step signature, a `#[derive]`, or an attribute in
`examples/*/tests/*.rs` needs it, or when it is required to make such an item
usable (a trait whose derive is exported, or an error type named in an exported
alias). The prelude never adds a name that is not also reachable at the
`rstest_bdd` crate root.

Removing or renaming a prelude item is a breaking change. Adding one is
permitted within a minor line, but it must be recorded in `docs/CHANGELOG.md`
and noted as potentially requiring disambiguation for glob importers. The
founding bindings named by roadmap 11.2.2 are grandfathered by that entry.

The typed data table set is a recorded exception to the example test, agreed in
issue #955. `DataTable`, `DataTableRow`, `Rows`, and `DataTableError` enter as
one indivisible group because a step that receives a table names all four
across its signature (`Rows<T>` or a `DataTable` wrapper), its derive or trait
implementation (`DataTableRow`), and its failure type (`DataTableError`). No
example currently receives a table, so the exception rests on the step surface
rather than on an example; admitting only part of the group would leave a
data-table step reaching past the prelude for the remainder. The specialized
helpers (`RowSpec`, `HeaderSpec`, `truthy_bool`, `CachedTable`) stay in
`rstest_bdd::datatable` because they are an advanced parsing surface rather
than names a step signature declares.

Do not restore root-level `[patch.crates-io]` entries for normal development.
Patches make local resolution differ from publish-time resolution and can hide
registry-only failures. If a temporary patch is required for a one-off
diagnostic, remove it before committing or configure `lading.toml` so
`lading publish` strips it from staged release workspaces.

The GPUI test shim follows the same pattern. The workspace dependency for
`gpui` points at `vendor/gpui` with a matching crates.io version, so local
tests use the stable-compatible shim. `lading publish` stages the workspace and
strips local patch entries before packaging, so the staged release surface uses
the upstream `gpui` dependency declaration before publication.

## Prelude documentation and facade-import gates

`make lint` runs two Python checks that keep the facade's public surface and
the documentation that describes it in step with each other. Both print one
line per violation to standard error, exit non-zero when they find one, and
treat an empty scan as a violation, so neither can pass by matching nothing.

### Prelude export drift (`scripts/check_prelude_exports.py`)

This check compares Rust source with three documents: the users' guide's
`## Importing rstest-bdd` section, whose item table and spelled import must
agree with `crates/rstest-bdd/src/prelude.rs`, and the READMEs, whose braced
imports must name real crate-root exports. The table row for a prelude item
must also state the item's kind and its canonical path, because a name that
resolves at the root but is documented under a module path teaches the wrong
shape.

The comparison is split across modules so each half can be tested on its own:
`prelude_exports.py` parses the `pub use` leaves from `prelude.rs` and the
crate root, `prelude_docs.py` locates the guide section and reads its Markdown
tables and fenced blocks, and `prelude_drift.py` turns both into violations.
`scripts/tests/test_check_prelude_exports.py` exercises each disagreement
against fixtures rather than the live documents.

The section's two fenced examples carry `tested-example` markers, so the code
the drift gate parses is the same code the compiled-example suite runs.

### Example imports (`scripts/check_example_imports.py`)

The examples are the code users copy, so an import the facade makes unnecessary
teaches the wrong shape, and a dependency that is not published leaves the copy
unresolvable. The check makes five claims. No example manifest may declare
`rstest-bdd-macros`, because declaring it is what lets a downstream crate reach
past the facade, or `rstest-bdd-test-macros`, which is unpublished. Nor may a
manifest rename the facade dependency: the source half looks for imports of
`rstest_bdd`, so a local key such as `bdd` would hide every import it makes.

Every example source that writes a scenario or step attribute, under any
imported name, or invokes the `scenarios!` macro is step-bearing. A
step-bearing source must import the facade's prelude and must not reach the
facade crate root; `use rstest_bdd::given;` fails both claims, because it
imports the root without the prelude. A source that writes no scenario or step
attribute is out of scope for those two claims unless it invokes the facade's
`scenarios!` macro or names `rstest_bdd_macros`; either brings it into scope so
the crate-root and prelude claims can report the import that reaches past the
facade. Separately, no example source may name `rstest_bdd_test_macros` at all:
a copied file cannot resolve an unpublished crate, so the examples keep their
fixture bodies statement-shaped instead. An example that declares either
forbidden crate is reported even when it never uses an attribute.

The comparison is split across modules so each half can be tested on its own:
`check_example_imports.py` owns the manifest checks and the report,
`example_dependencies.py` resolves dependency keys, `example_sources.py` owns
the example inventory and source-side copyability rules, `example_aliases.py`
resolves facade and step aliases, `rust_source_blanking.py` blanks comments and
literals, `rust_source_syntax.py` finds facade paths and use-tree members,
`rust_use_trees.py` reads prelude imports, and `rust_attribute_syntax.py`
detects step attributes. Each helper has a test module under `scripts/tests/`.

## Public-API surface gate

`make public-api` compares each configured crate's public surface with its
reviewed recording, and compares it with the last published release named in
the same configuration. It exists because `rstest_bdd::prelude` is a
glob-import target: adding a name can make a downstream
`use rstest_bdd::prelude::*;` ambiguous, and the Cargo Book classifies that
addition as a permitted minor change, so `cargo-semver-checks` does not report
it. The recorded surface makes every addition a visible decision in review.

There are three configurations. `tools/public-api/gate.toml` records
`rstest-bdd` in `rstest-bdd.api`. `tools/public-api/harness.toml` records
`rstest-bdd-harness` in `rstest-bdd-harness.api`: the facade re-exports the
harness's `localization` module with `#[doc(inline)]`, which stops rustdoc
emitting those members under `rstest_bdd`, so the defining crate is recorded to
keep their signatures reviewed. `tools/public-api/patterns.toml` records
`rstest-bdd-patterns` in `rstest-bdd-patterns.api`, whose `StepKeyword` enum
the facade re-exports, so a new or removed variant is reviewed before it can
break an exhaustive match. A new inline re-export of another crate needs its
own configuration and an entry in `CONFIGURATION_PATHS`; the gate does not
discover them. Every configured surface is checked, and any difference from a
recording fails the run. A difference from the published release is reported as
a summary, but does not by itself fail the gate.

The gate runs `cargo public-api` with the pinned `CARGO_PUBLIC_API_VERSION` on
`PUBLIC_API_TOOLCHAIN`. The tool version is defined in the `Makefile` and
repeated in CI; the toolchain is the same nightly the repository installs for
rustfmt. The gate refuses to run when the installed tool's version differs from
the pin, so a tool upgrade cannot silently rewrite the surface. The
working-tree listing builds rustdoc JSON in Cargo's target and cache
directories and can access the network when Cargo needs missing dependencies.
The published comparison is a separate effectful operation: it may reach the
registry and writes its own selection-keyed published-comparison cache
directory outside the workspace. The Python gate sets `CARGO_NET_OFFLINE=false`
for all of its `cargo public-api` children only. An absolute `XDG_CACHE_HOME`
whose complete published target leaf resolves outside the workspace is used
when present, otherwise the user's home cache is used, and a relative,
in-workspace, or symlinked-into-workspace candidate is ignored or refused. If
neither yields a cache target outside the workspace, the gate reports an
actionable error and exits `2` rather than handing Cargo an in-workspace build
root.

Each child runs under a finite wall-clock bound (`CHILD_TIMEOUT_SECONDS`, 900
seconds by default, overridden by `--timeout`, which must be a positive finite
number no greater than `MAX_CHILD_TIMEOUT_SECONDS` (86,400 seconds, one day)).
A larger finite value would overflow the platform wait before any deadline
could be established, so it is rejected before a child starts. When the bound
expires or the gate is interrupted, the child's whole process tree is ended
before the error or interrupt is reported. On POSIX the child starts in a
process group of its own and that group is signalled. On Windows the child
starts suspended inside a Job Object created with `KILL_ON_JOB_CLOSE`, joins
the job before it can run, and is resumed only after the assignment succeeds;
termination clears breakaway rights, sets a zero active-process limit,
terminates every member, and waits boundedly for each member and each captured
pipe reader. A tree, member, or reader that cannot be confirmed gone within the
deadline is reported as a gate error rather than waited for, and closing a
captured pipe from the Windows side is avoided while a reader thread may still
be blocked on it.

A difference from the recording makes the script exit `1` and prints a unified
diff when every published comparison succeeded; the reported delta against the
published release does not itself make the script fail. A failed published
comparison raises the exit to `2` even when the recording also differs, so a
network, timeout, or cache failure is never reported as an unrecorded API
decision. A deliberate change is recorded in the same pull request with
`make update-public-api`; the recording diff is the decision. An addition to
`rstest_bdd::prelude` must also be noted in `docs/CHANGELOG.md` as a possible
disambiguation for glob importers. The script exits `2` when it cannot run: bad
configuration, a mismatched tool version, an empty listing, or a failed listing
or published comparison. A failed check never writes. Because Make does not
preserve a recipe's status, `make public-api` exits `2` for either a `1` or a
`2` from the script; run `scripts/check_public_api.py` directly to tell them
apart.

The target is deliberately outside `make lint`: it needs a nightly rustdoc JSON
build, the pinned tool binary, and network access. CI runs it in the hosted
`lint` job, which also runs `make lint` and the type check. The recording
contract, exit statuses, and release-time baseline bump are documented in
[`tools/public-api/README.md`](../tools/public-api/README.md).

The gate's Python modules split by responsibility. `public_api_timeout` owns
the child's wall-clock bound constants, validation, and the shared `ReapBounds`
record carrying the grace period, poll interval, monotonic clock, and sleep
function. `public_api_bounded` runs one fixed child under a finite, positive
wall-clock bound and ends its process tree on timeout or interruption.
`public_api_process_start` builds that child's start request and supports an
optional POSIX pre-exec hook that runs after the new session exists and before
`exec`. `public_api_windows` owns that tree through a Job Object, with closing
and drain waits using the same injected clock and sleep, against the kernel32
bindings in `public_api_win32` and the Win32 constants and ctypes layouts in
`public_api_win32_types`. `public_api_cache` validates each XDG and home cache
root and its resolved published target leaf for the published comparison, and
names the failure when neither is usable or a path cannot be resolved. It takes
the environment mapping and home directory explicitly; `check_public_api`
captures them at the CLI edge. `public_api_invocation` builds each fixed
`cargo public-api` argv and resolves the published target directory through the
injected cache environment. `public_api_commands` owns the command boundary,
including the pinned tool-version check and the `CARGO_NET_OFFLINE=false`
override for every gate child; each `PublicApiInvocation` carries the
environment captured once at the CLI edge, and `_run` copies that mapping
rather than the ambient process environment. The listing builds rustdoc JSON in
Cargo's target and cache directories and can access the network when Cargo
needs missing dependencies, while the published diff may reach the registry and
write its separate published cache. `public_api_inputs` obtains the generated
listing and the published comparison; `build_working_tree_listing` and
`fetch_published_comparison` are the explicit effectful steps, with
`fetch_published_comparison` returning a structured comparison or failure.
`public_api_configuration` validates each TOML document, including explicit
SemVer 2.0.0 with ASCII digits. `public_api_gate` separates `record_surface`,
the command that rewrites a recording, from `acquire_and_decide_surface`, which
acquires the effectful inputs, and from `decide_surface`, the read-only
decision over those inputs and the recording; it also combines per-surface
outcomes. `public_api_outcome` holds the exit codes, `GateOutcome`, and the
structured reports the decisions return. `public_api_report` renders those
reports into operator messages. `public_api_surface` compares listings and
parses the published-release diff. `public_api_write` performs the atomic
recording write, creating its temporary with explicit mode `0o666` so the
kernel applies the caller's umask without probing or changing process-wide
state. `cyclopts` is a `python-tools` dependency loaded only when
`check_public_api` runs as a script, so the in-process tests do not instrument
it in the coverage measurement.

The gate's tests split by what they need.
`scripts/tests/test_check_public_api.py` drives the script through `main` in
process, with `cargo` replaced at the subprocess seam by a fake that records
the argv and the `CARGO_NET_OFFLINE` value it received, so every exit status,
message, and written recording is checked on every platform.
`scripts/tests/test_check_public_api_process.py` keeps the promises that need a
real child: that the script parses its own command line, that a spawned process
inherits the environment the gate set, and, against the real gate script, that
a stalled child and the descendant holding its captured pipes are ended within
a bounded time and reported, on both POSIX and Windows. Its stand-in is a
Python program behind a `.cmd` or `sh` launcher, so it runs on every platform.
`scripts/tests/test_public_api_gate.py` drives recording, checking, and
combination over replaced input seams, checks that the effectful orchestration
passes acquired inputs to `decide_surface`, and calls `decide_surface` twice
with pre-acquired inputs and an unchanged recording to assert that every file
under the temporary directory is untouched; `public_api_gate_seams.py` supplies
those shared seam helpers. `scripts/tests/test_public_api_inputs.py` and
`test_public_api_report.py` cover the structured input failures and their
rendering, while `test_check_public_api_main.py` covers option resolution and
stream selection. `scripts/tests/test_public_api_bounded_logic.py` states the
POSIX termination rules against a recorded operating system and an injected
clock on every platform, `scripts/tests/test_public_api_bounded_windows.py`
covers the Windows platform dispatch, injected-clock deadline, reader wait, and
abandonment rules, and `scripts/tests/test_public_api_win32.py`,
`test_public_api_windows.py`, and `test_public_api_windows_start.py` drive the
kernel32 bindings and Job Object lifecycle against stand-ins and an injected
clock on every platform. `scripts/tests/test_public_api_cache.py` passes the
cache environment and home directory directly to check the published build
directory stays outside the workspace, and
`scripts/tests/test_public_api_cargo_stand_in.py` pins both launcher formats
and runs the stand-in from a directory holding shell-expansion characters.
`scripts/tests/test_public_api_bounded.py` proves the POSIX rules against real
process groups: an interrupted run ends the whole tree, including a descendant
holding the captured pipes open, and a tree that cannot be confirmed gone is
reported rather than waited for; a finished run returns its captured output for
both zero and non-zero statuses.
`scripts/tests/test_public_api_bounded_supervisor.py` enforces a deadline from
a separate supervisor process, kills a stalled runner, and cleans up a runner
whose PID publication fails. The bounded child publishes its process-group id
from its POSIX `preexec` hook before `exec`, independently of both the program
and the runner. A child that cannot publish aborts before starting, so no gate
program runs without a recorded id. If the pre-exec hook itself stalls before
writing its file, only the forked hook process exists in the unrecorded group;
with discovery also unavailable, that process cannot be identified, so cleanup
cannot be guaranteed in that pre-publication window, and no gate program has
started in it. The runner also records the child's id after spawning it, so a
child stopped before its program writes a PID, or whose program publication
fails, still leaves the group reclaimable. If both recorded files are
unavailable, supervisor cleanup finds the child group from the runner's direct
children in the process table. If discovery is unavailable or outlives the
supervisor's grace period, the outer wrapper reads the recorded ids and, when
the runner is still present, discovers its child groups; it reclaims a started
child and its descendants using the recorded id when available, or through
discovery otherwise. `scripts/tests/test_public_api_supervisor_discovery.py`
covers unavailable, stalled, and slow empty supervisor discovery, including
unavailable discovery in both the supervisor and the outer wrapper, plus a
failed pre-exec publication that aborts before the program starts. The
supervisor test modules are listed in `POSIX_ONLY_MODULES` in
`scripts/tests/conftest.py`, so they are left uncollected rather than skipped
where process groups do not exist; a skipped module's lines still count as
uncovered, which would pull a platform's coverage figure down by the size of
the module.

## Staging fixtures for trybuild tests

The `rstest-bdd-harness` crate exposes a `#[doc(hidden)]` module
`trybuild_staging` with two public helpers:

- `copy_file(source, destination)` — copies a single file, creating parent
  directories as needed.
- `copy_dir_tree(source, destination)` — recursively copies a directory tree,
  replacing `destination` if it already exists. Symlinks under `source` are
  rejected with an `InvalidInput` error to prevent escape or copy loops.

Both helpers are intended for use by `macro_compile` integration tests in the
Tokio and GPUI harness crates to stage `.feature` files into the trybuild
scratch directory before `TestCases::pass` / `compile_fail` are called. Do not
use these helpers outside test code.

`copy_dir_tree` rejects overlapping source and destination trees before it
removes or creates the destination. The overlap check canonicalizes
destinations whose final path does not exist yet by walking to the nearest
existing ancestor and replaying the missing tail. Missing parent chains and
parent-directory components such as `missing/../dst` must therefore preserve
their logical meaning, so a destination that resolves back to the source tree
is rejected even when part of the destination path is not yet present.

## Macro expansion snapshot helpers (`macrotest_support`)

The `rstest-bdd-harness` crate exposes a `#[doc(hidden)]` module
`macrotest_support`, compiled only with the harness's `test-support` feature,
that provides shared helpers for the `macro_compile` integration suites in the
Tokio and GPUI harness crates. Both suites run `macrotest` against committed
`.expanded.rs` snapshots and need a common way to gate snapshot refresh,
perform substring assertions over snapshot contents, and resolve per-crate
trybuild scratch directories. The module is not part of the supported public
surface of `rstest-bdd-harness`.

### Snapshot refresh gating

`snapshot_refresh_is_enabled()` gates `macrotest::expand_without_refresh`, so
snapshot comparisons are skipped in ordinary CI and local development and only
exercised during deliberate snapshot-refresh workflows. It returns `Ok(true)`
only when three things hold: `RSTEST_BDD_RUN_MACROTEST` is set, offline mode
already holds (`CARGO_NET_OFFLINE` is `true` or `1`), and
`cargo expand --version` succeeds. It returns `Ok(false)` when the route was
not requested, and when the probe starts but exits non-zero (for example,
because the subcommand is not installed). A failure to spawn the probe is
returned as an `io::Error`, so a broken toolchain is not mistaken for an
unavailable command.

The offline condition is a refusal, not a skip. `macrotest` starts its own
Cargo, which inherits this process's environment, so an opted-in run with
`CARGO_NET_OFFLINE=false` would resolve against the network from a test body.
That case panics with both remedies rather than returning `Ok(false)`, because
a silently skipped comparison looks exactly like a passing one.

The decision itself is the pure `refresh_decision(opted_in, offline)`, which
returns `NotRequested`, `Allowed` or `Refused`. The public function is the
command half: it reads the environment and passes those values to the private
`refresh_is_enabled_with(opted_in, offline, probe)` seam, which injects a
one-shot probe returning the command's `io::Result<ExitStatus>`. Unit tests
drive every outcome through that seam, including an original `io::Error` for a
spawn failure and a synthetic exit status per platform, without mutating the
process environment or starting a process. `macrotest_guard` still exercises
the refusal through the public function in a child process.

Callers previously received a `bool`; they now handle the `io::Result<bool>`
with `?` from a fallible caller, or with a contextual `expect` that names
`cargo expand --version` at a test boundary. The Tokio and GPUI `macro_compile`
suites use the latter, so a spawn failure fails the test with the underlying
error. Both callers were migrated with that change in
[#965](https://github.com/leynos/rstest-bdd/issues/965).

### Snapshot substring assertions

- `assert_snapshot_contains(path, needles)` — asserts that each needle
  substring appears at least once in the snapshot file at `path`. Panics on I/O
  failure or when any needle is absent from the snapshot contents.
- `assert_snapshot_omits(path, needle)` — asserts that `needle` does not
  appear anywhere in the snapshot file at `path`. Panics on I/O failure or when
  the needle is found in the snapshot contents.

Both functions read the full snapshot into memory and use substring matching,
so they are intended for small, human-readable `.expanded.rs` snapshots.

### Trybuild crate root resolution

`trybuild_target_root(manifest_path)` resolves the directory `trybuild` builds
every generated crate in: it queries `cargo metadata` for the workspace
`target` directory and appends `tests/trybuild`. That is deliberately the
shared root rather than a per-crate path, because `trybuild` sets the nested
build's `CARGO_TARGET_DIR` to exactly this directory. Resolution goes through
`cargo metadata` for the same reason: metadata reads `CARGO_TARGET_DIR` from
the environment, so preparation and the timed case describe the same tree.

`trybuild_crate_root(manifest_path, target_subdir)` joins that root with
`target_subdir`, which is the per-crate scratch directory holding the generated
`Cargo.toml` and the staged `.feature` files. It is consumed by
`stage_trybuild_support_files` in each harness crate's `macro_compile.rs` test.

The core `rstest-bdd` trybuild support derives its target root from the running
test executable because `cargo metadata` cannot see a `cargo llvm-cov`
`--target-dir` override. It recognizes Cargo's usual `debug/deps` layout and
the Windows coverage layout `debug/build/<package>/<hash>/out`. The
`derives_target_root_from_test_executable` contract covers both; keep this
layout handling private to
`crates/rstest-bdd/tests/trybuild_macros/staging/target_root.rs`.

### Trybuild tree preparation

`TrybuildTree::new(crate_root, target_subdir, family, variant)` describes one
crate's trybuild tree for the shared preparation policy in
`rstest_bdd_harness::nested_cargo`. `prepare_now` runs a caller-supplied
closure only when the stamp and the artefacts it vouches for do not already
match, then stamps the shared directory; `ensure_prepared_building` fails fast
under nextest when the stamp is missing or stale and prepares lazily behind a
process-wide lock under plain `cargo test`. The runner decision is resolved at
this boundary — `TrybuildTree::ensure_prepared` calls
`nested_cargo::running_under_nextest()` and passes the answer in — because the
gate itself reads no environment. `generated_crate_root` returns the per-crate
scratch directory the caller stages support files into.

The repository's targets for running this policy by hand are described under
[the preparation Make targets and their roles](#the-preparation-make-targets-and-their-roles).

The `family` argument must be distinct per crate, and `variant` must record the
feature selection the test binary was built with: `trybuild` propagates that
selection to the generated crate, so a different set of features is a different
dependency graph. Both feed the stamp's fingerprint, which also covers the
build-relevant environment, the toolchain identity and the workspace inputs.

The toolchain identity is resolved by running `-vV` twice and keeping each
result's `release:`, `commit-hash:` and `host:` lines. The first probe is
`cargo -vV`; the second is the compiler Cargo will invoke, chosen with Cargo's
selectors and then the probe's identification fallback:

1. `RUSTC` from the nested environment.
2. `CARGO_BUILD_RUSTC`, the environment form of `build.rustc`.
3. `build.rustc` in the nearest Cargo configuration file the nested build
   reads.
4. Otherwise the probe identifies the `rustc` shipped beside the `cargo` being
   run. That sibling rule is the probe's own; Cargo itself resolves a bare
   `rustc` through `PATH`, subject to its rustup optimization.

A relative environment value resolves against the directory the nested build
runs in. A relative configuration value resolves against the configuration's
anchor, which is the parent of the directory holding the file: the project root
for `.cargo/config.toml`, and the Cargo home's parent for
`$CARGO_HOME/config.toml`. A bare name is searched on `PATH`. Cargo treats a
backslash as a separator for a direct `RUSTC` on every platform, but for a
configuration value only on Windows; the resolver mirrors both rules. On
Windows the selector names are matched case-insensitively, as the OS matches
environment variables. Cargo selects and fingerprints its compiler
independently, so a compiler replaced at a fixed path leaves `cargo -vV`
reporting the same text; without the second probe the stamp would admit a timed
assertion whose first nested build then recompiled the dependency graph inside
its own deadline. The two identities occupy separate lines, so a Cargo identity
cannot be spelled to look like a compiler one.

The compiler identity is the probe's complete `rustc -vV` output as printed,
which is what Cargo hashes in its own rebuild fingerprint. A replacement that
keeps `release`, `commit-hash` and `host` but changes another reported line —
an LLVM version, for example — therefore invalidates the stamp exactly as it
invalidates Cargo's fingerprint, and trailing output is preserved for the same
reason. A replacement whose complete output is identical is indistinguishable
to both, so the guarantee covers a changed reported toolchain identity rather
than byte-level differences.

Cargo also applies its merged `[env]` configuration to the `rustc -vV`
invocation it fingerprints. The probe applies the same effective values after
the filtered child environment. Cargo merges the configuration tables
recursively before it reads an entry, so the probe merges the `[env]` data the
same way: a nearer file's `value` keeps an ancestor's `force` or `relative`,
and a scalar keeps the nearer file's value. A relative value is anchored at the
merged entry's definition, which is the nearest file that defines the entry,
whatever file supplied the `value` or `relative`. A table/scalar pair Cargo
refuses to merge refuses the preparation.

Cargo also lets configuration variables override an `[env]` entry. A whole-entry
`CARGO_ENV_<key>` keeps the map key's spelling, because Cargo builds its
variable name from the key with its case-sensitive form, and it is looked up
exactly as Cargo looks it up. The override replaces the whole entry with a
plain string, so the file's `force` and `relative` no longer apply, and it wins
before the entry's shape is examined: an options table with no `value` is
replaced rather than refused. `true`, `false` and integers are typed values an
`[env]` entry cannot hold, so Cargo fails to read such a table and the probe
refuses it too.

Option fields follow different rules, all checked against Cargo 1.88. A field's
override is `CARGO_ENV_<key>_<field>` with the field's own lowercase spelling
(`CARGO_ENV_<key>_force`, never `_FORCE`), and it applies only to a field the
table defines: a table that omits `force` keeps `false` however the environment
spells an override, and a table that omits `value` is still an error. `value`
is untyped, so `_value=3` supplies the string `"3"`, while `force` and
`relative` are read as booleans. The file's own field is parsed before any
override is compared, so a non-boolean `force` or `relative` in the file fails
preparation even when the environment holds a usable override — Cargo refuses
that configuration rather than building with the override.

A key Cargo refuses to set from `[env]`, or a value whose shape the probe
cannot reproduce, refuses the preparation rather than identifying a compiler
under a different environment.

The probes run on each fingerprint computation rather than being cached: they
are cheap beside the stamp read they accompany, and a cached value would
survive a toolchain change within the same process. Each probe receives exactly
the nested environment, clearing the inherited one, so only variables the build
itself will see decide what is identified. `HOME`/`USERPROFILE` are normally in
that environment, so a `rustup` shim still finds its toolchains; if the child
omits them, the probe does not read this process's unrelated home. The
configuration walk starts at the nested build's working directory and reads the
child's `CARGO_HOME`, so a fixture that redirects either is identified against
the compiler its build would actually run. Every applicable configuration file
is parsed, even when an environment selector wins, because Cargo loads the
whole hierarchy; a file that cannot be parsed, or whose `build.rustc` is not a
string, is a preparation error rather than a silent fallback. A selector value
Cargo cannot read as UTF-8 is ignored, matching Cargo's UTF-8-only environment
snapshot and its fall-through to the configuration. A toolchain that cannot be
identified is a preparation error rather than an `"unknown"` fingerprint field:
that placeholder is identical on every host where identification fails, so a
stamp written under it would survive a toolchain change, which is exactly the
invalidation the field exists to force.

The inputs hashed are the workspace manifest and lockfile, the `crates/` tree,
`vendor/`, and the workspace's Cargo configuration. Hashing `crates/` walks
roughly 900 files, about 7 MB, once per preparation family; that is the
deliberate trade for a stamp that cannot survive a change to a workspace crate
the generated manifest depends on.

### Trybuild fixture staging rules

The core `rstest-bdd` staging has five rules for a new compile-fail case.

- A committed `.stderr` snapshot that contains `$WORKSPACE/target` must be
  listed in `TARGET_ROOT_SNAPSHOTS` in
  `crates/rstest-bdd/tests/trybuild_macros/staging/snapshots.rs`. Coverage
  selects a different target root for the comparison, and the guard rewrites
  only the listed files. The regression test
  `every_snapshot_naming_the_target_root_is_rewritten` in `staging/tests.rs`
  fails locally when a snapshot is missing from the list.
- A feature fixture that is deliberately not valid UTF-8 is committed with a
  `.bin` suffix and renamed to `.feature` while staging, through
  `INVALID_UTF8_SOURCE` and `INVALID_UTF8_STAGED` in `staging/fixtures.rs`.
  Staging reads every staged `*.feature` as text, and the spelling gate decodes
  the files it checks, so neither can see the raw fixture.
- A feature fixture that is too large to commit, such as the one-byte-over
  `oversized.feature` fixture for the raw cap, is generated in
  `stage_trybuild_support_files` beside the staged fixture sources so the
  binary-sized input never enters the repository.
- Feature fixtures are committed with LF line endings and staged as LF on every
  platform: `collect_feature_files` in `staging/filesystem.rs` reads through
  `read_normalized_fixture` in `trybuild_macros/text_io.rs`, which folds CRLF
  to LF. A Windows checkout with `core.autocrlf` converts tracked `.feature`
  files to CRLF, and the pinned Gherkin parser counts the `\r` into parse-error
  columns (`7:8` instead of `7:9` for `docstring_invalid_closing_fence`), so
  without folding the diagnostic snapshot differs by platform even though
  trybuild itself normalizes output line endings. Do not commit a `.feature`
  fixture that depends on CRLF bytes; parser-level CRLF coverage lives in the
  macro unit tests.
- A compile-fail expectation whose Gherkin parse error renders an unordered
  expected-token set must use `compile_fail_with_normalized_output` with
  `normalize_gherkin_expected_tokens`: registration lives in
  `trybuild_macros/normalized.rs` and the normalizer in `wrappers.rs`.
  `gherkin::ParseError` renders a `HashSet`, so the raw token order varies
  between calls. Loader diagnostics that underline a whole macro invocation
  also use that normalized path, whose `normalize_caret_underline` folds
  platform-dependent underline widths. The `scenario_oversized` snapshot
  additionally passes `normalize_source_size_limits`, which replaces the
  concrete `source is too large: <len> bytes exceeds the raw limit <limit>`
  byte counts with `<len>` and `<limit>` placeholders so a change to
  `MAX_FEATURE_RAW_BYTES` does not break the snapshot; the exact counts stay
  pinned by macro unit tests.
- A fixture whose diagnostic names the trybuild target root can move with a
  wrapper's target redirection: `mbx` and similar wrappers leave `target` as a
  symlink to a cache directory, so the nested compiler reports the physical
  cache path while `CARGO_TARGET_DIR` names the lexical root. The runner
  resolves that root once through `effective_target_root` in
  `staging/target_root.rs`, and `normalize_effective_target_root` in
  `wrappers/effective_root.rs` folds only paths under
  `<effective root>/tests/trybuild` back to `$WORKSPACE/target`, using forward
  slashes on every host. Path-only diagnostics use
  `compile_fail_with_normalized_output` with `target_path_normalizer`;
  `scenario_missing_file`, `scenarios_autodiscovery_invalid_path`, and
  `scenarios_missing_dir` are registered as path-only fixtures, while
  `scenario_parse_error`, `scenario_invalid_utf8`, and
  `docstring_invalid_closing_fence` use the shared normalizer set, and
  `scenario_oversized` adds `normalize_source_size_limits`, in
  `trybuild_macros/normalized.rs`. Relative paths, unrelated absolute paths,
  already-normalized output, and an ordinary external `--target-dir` keep their
  existing behaviour.

### Stamps live inside the artefact directory

A preparation stamp is only meaningful if it is evicted together with the
artefacts it vouches for. That is why every family stamps the **resolved**
target directory rather than a fixed workspace path: a nested build preserves
an inherited `CARGO_TARGET_DIR`, so under `cargo llvm-cov` the artefacts land
in the coverage driver's target, and a stamp left in the workspace `target/`
would survive an eviction of that directory and keep matching.
`Preparation::new` therefore takes the directory the artefacts actually occupy,
and the harnesses resolve theirs from the same environment snapshot they hand
the child (`process::child_target_directory` for the rebuild suite,
`NestedCargoEnv::target_directory` for the CLI suite).

`CARGO_TARGET_DIR` is resolved to an absolute path exactly once, inside
`NestedCargoEnv::from_vars`, so the value the child receives and the path a
stamp is derived from are the same place. A relative inherited value would
otherwise be read twice against two different working directories — the test
process's and the fixture directory the nested build runs in — and the stamp
would guard a tree the build never writes. `absolute_target_directory` is the
shared resolver; `process::child_env_from_vars` applies it to its own snapshot
for the same reason, because that harness keeps a separate byte-identical
environment rather than using `NestedCargoEnv` directly.

The rebuild suite keeps two stamps with two jobs, and they are not
interchangeable: the preparation stamp records which *artefacts* exist, while
the scratch `.stamp` in `fixtures` records which *fixture source* the scratch
copy was made from. Evicting the target directory must invalidate the first
without disturbing the second.

### A stamp only vouches for inputs and environment

A matching stamp answers "the inputs and the environment have not changed", not
"the compiled units are still there". For the scratch families those are
different directories: the stamp lives under `<target>/tests/<family>`, while
the dependency graph lands in `<target>/debug`, so a `cargo clean`, a plain
`rm -rf <target>/debug`, or any tool that evicts only the profile removes the
work while leaving the stamp intact.

`Preparation::artefacts` records the directories a stamp vouches for, and
`ensure_prepared_building` requires every one of them to hold the artefacts the
stamp records before it admits a timed assertion. `Preparation::new` derives
the list as `<resolved target>/debug` (`DEFAULT_PROFILE`). The trybuild and
UI-lint families stamp the directory that *is* their child's
`CARGO_TARGET_DIR`, so there the profile is a descendant of the stamp root
rather than a sibling — either way, the gate names it.

The check does not stop at `is_dir()`. A profile directory can exist and be
empty, or keep existing after `rm -rf <target>/debug`, and in both cases Cargo
must rebuild the dependency graph the next time anything links against it. What
the gate requires is what Cargo itself needs to skip that rebuild: a directory
holding compiled units, and a non-empty store of the fingerprint records Cargo
reads to decide those units are current. Evicting either one refuses the
preparation, which is the behaviour
`evicting_either_required_half_alone_invalidates_the_preparation` pins in the
shared policy and in the rebuild harness, alongside
`an_empty_profile_directory_is_not_a_prepared_family`.

Those directories are discovered rather than named. Cargo's build-directory
layout is explicitly not a stable interface and has changed under this
repository already: one release moved every compiled unit from `<profile>/deps`
to `<profile>/build/<pkg>/<hash>/out`, kept nothing in `deps`, and offered no
stable opt-out. A check that named `deps` therefore refused every preparation
on the newer toolchain. The `layout` module walks the profile instead, and keys
on rustc's own invariant rather than Cargo's placement: rustc writes a unit's
dep-info record into the `--out-dir` holding that unit's outputs, so a
directory with `.d` records is a directory holding units wherever Cargo put it.
Both shapes are covered by `both_cargo_layouts_are_discovered` and, end to end,
by the CLI preparation test against a real build.

A non-empty unit directory is still not evidence that the work survived, and
neither is a rule about the form of its file names. The gate therefore records
what the preparation actually produced. After the preparation command succeeds,
the module lists the outputs described by the dep-info records it discovered
and writes those names into the stamp — each qualified by the directory holding
it, since two units in different directories can share a stem — and the gate
then requires every one of them to still be present, reporting the ones that
have gone.

The record exists because no naming rule can decide the question. Removing only
`lib<stem>.rlib` while `lib<stem>.rmeta` survives makes Cargo recompile that
unit — measured against a real crate — and the tree left behind is the same
shape a `cargo check` leaves for a genuine metadata-only unit, which Cargo does
reuse. Two states with identical file names, one reusable and one not, so any
predicate over names is either wrong or a guess about a toolchain this code
does not control. Earlier versions tried both shapes and each refused a genuine
tree in CI: the first accepted only `rlib` and rejected metadata-only units
(the commonest form in this workspace's own `target/debug/deps` — 1,061 `rmeta`
against 739 `rlib`), and the second listed `so` and `dylib` and rejected
Windows proc-macro units, which are `.dll`.

`is_output_of` survives only to *discover* which entries belong to which
record, never to decide that a tree is usable: it matches
`lib<stem>.<extension>` for a library and `<stem>` or `<stem>.<extension>` for
a linked binary, and refuses to let a record witness itself.
`pairing_is_by_stem_with_a_separator` pins the rule,
`a_metadata_only_unit_is_accepted` pins that a crate type emitting only
metadata is not refused, and
`a_recorded_output_that_was_removed_is_an_eviction` pins the state no naming
rule can decide — an `.rlib` gone while its `.rmeta` stayed, recorded as gone
rather than accepted because a sibling output happens to pair.

The stamp records the names because the profile need not be inside the stamp
root, so it is one file rather than two: a single rename publishes the
fingerprint and the names it vouches for together, and no reader can see a new
fingerprint beside a stale name list. The record is taken from what the command
left, not from what it was expected to leave.

Reading a stamp back must be exactly the inverse of writing it, and the only
whitespace the two are allowed to lose is the one line break that terminates
the fingerprint. `escape` already keeps every recorded value on one line, so
the terminating break is the whole of the difference between the text `compose`
produced and the text stored before the separator. Normalizing further — with
`trim_end`, which the first implementation used — also discards trailing spaces
belonging to the last field, and the last field is `inputs`. A stamp written
for an input hash of `h` then admitted a build whose hash was `h` (with one
trailing space), so a changed fixture kept its prepared artefacts. The
resolution is deliberately narrow: `strip_line_break` removes that single
character and nothing else, and
`a_trailing_space_in_the_inputs_does_not_reuse_another_build_s_stamp` pins it.

The order of the two reads matters as much as their strictness. `parse`
consumes the expected fingerprint first and only then the separator; it does
not split on the separator and compare what came before it. Splitting first
lets a value spell the delimiter, because `render` writes `inputs` verbatim
ahead of the separator line: an input hash containing `@@ recorded-artefacts`
split inside the fingerprint itself, and the gate refused the stamp it had
written moments earlier, so every run prepared the family again.
`a_stamp_admits_a_fingerprint_that_spells_the_separator` pins that, and the
property generator draws the delimiter as a value so the round trip is tested
against it rather than only against well-behaved text.

Consuming the fingerprint is only half of it: the newline after it must be
**required**, not skipped when absent. `render` always writes that newline,
whether or not the fingerprint already ends with one, so treating it as
optional is never more permissive than the writer. It is, however, reachable
from a value, and that is the whole danger. A stamp written for an `inputs` of
`h@@ recorded-artefacts` offers the parser, after `inputs: h`, the value's own
remaining text — which still starts with the delimiter's spelling. An optional
newline therefore let that stamp satisfy a fingerprint for plain `h`, and the
longer build's recorded artefacts were still on disk, so the gate accepted a
preparation whose inputs had genuinely changed.
`a_stamp_for_inputs_ending_in_the_separator_does_not_admit_the_prefix` pins
that direction, and the mismatch property derives its second value by appending
to the first rather than drawing both independently: two independent values are
almost never related as a value and one of its prefixes, so drawing them
separately leaves the case unreachable however many cases run.

Two rules decide whether a recorded name is still there, and they answer
different questions. Both run over the directories the discovery walk found,
never over a literal `deps` path: a profile may lay a unit out under `deps` or
under `build/<crate>/<hash>/out`, and both are supported.

The first is the **structural** rule, and it is what a gate call with no stamp
can answer: some discovered unit directory and some discovered fingerprint
store must still be populated. It says a profile has the right *shape*, not
that any particular file survived.

The second is the **recorded-name** rule, and it is what a stamp adds: every
name recorded from a dep-info stem must still be present in the directory it
was recorded from. That rule pairs a `.d` record with the outputs rustc named
for its stem, but the pairing only *discovers* which names belong together — it
never decides that a tree is usable.

The rule is exact, and that is deliberate. A unit name's metadata hash is a
digest of the *compilation request* — features, compiler, profile, rustflags,
dependencies — rather than of a rebuild generation, so an unchanged request
reproduces its hash and a different hash names a different request. Measured on
`rstest-bdd-policy`: `cargo build`, `cargo clean -p rstest-bdd-policy`, then
`cargo build` reproduced the same `librstest_bdd_policy-<hash>.rlib`, and the
second build did recompile. An earlier version treated a same-stem,
same-suffix, same-directory name under another hash as the recorded name's
rebuild. That is unsound: two feature variants of one crate in a shared profile
differ only in the hash, so the surviving variant would satisfy a gate meant to
prove the evicted one was built, and the timed assertion behind it would pay
for the missing build inside its own deadline. The rule was introduced before
`owned_packages` existed, when a sibling's designed `cargo clean -p` looked
like an eviction; scoping each stamp to the packages its own preparation built
removed that case. Regressions pin both directions:
`a_surviving_feature_variant_does_not_answer_for_an_evicted_one` fixes the
refusal at the artefact layer over the classic layout, and
`two_feature_variants_in_one_profile_admit_only_the_recorded_request` fixes the
same refusal over real Cargo builds while
`an_unchanged_request_reproduces_its_recorded_paths` fixes the rebuild the rule
must still admit. Those last two read a versioned record that the binary's
`nested_fixture_preparation` test publishes after running both real Cargo
experiments; they never compile a fixture themselves, and a missing or stale
record fails with the focused `make prepare-nested-fixtures` command.
`make check-variant-admission-workflow` proves that split end to end by
counting fixture commands at the command boundary in an isolated target root.

`.fingerprint` is covered by **both**, which is worth being precise about
because it is easy to understate. It is checked for being populated, as part of
the structural rule. It is also *recorded*: `record_names` walks every per-unit
fingerprint directory a store contains and takes the name of every entry in it,
flat files included — `lib-<crate>` and the other direct records Cargo writes
beside the per-unit subdirectories. So a tree with a populated `.fingerprint`
whose individual records have been removed is refused by the recorded-name
rule, not waved through by the structural one. Re-deriving what those records
*mean* would duplicate Cargo's own format; noting which of them existed is not
the same thing, and it is what the stamp does.

Consequently `cargo clean -p <package>` **does** make the gate refuse, and that
is correct rather than something to work around. It removes that package's `.d`
records and their outputs from `deps`, so names this module recorded are
genuinely gone. The rebuild harness relies on this: it consults the gate once
per process, through `ensure_rebuild_prepared`, *before* its experiment runs,
and the experiment's own `clean_fixture_units` then deliberately evicts the
fixture's units to force the baseline rebuild it measures. A later process
reaches `ensure_prepared_building` with a stamp that no longer describes the
tree and is refused, which is why the named preparation test must run first.

The failure message names at most five artefacts before summarizing the rest:
one `cargo clean` can take hundreds at once, and an earlier version of this
check printed 108 KB of names in a single line.

`prepare_now` and the lazy path both re-check after the preparation command and
before writing the stamp. A command that exits zero while leaving no usable
artefacts is an error naming the missing paths, not a stamp advertising a
prepared family: Cargo can succeed while a concurrent `cargo clean` takes the
tree away again.

Both entry points identify the toolchain before the preparation callback runs,
because the identity is part of the fingerprint the stamp is compared with. A
family whose callback creates its own working directory therefore stages it
first, through `prepare_now_staged` and `ensure_prepared_building_staged`: the
rebuild-invalidation families copy their scratch fixture as `Family::stage`, so
a relative `RUSTC` or a toolchain file in the copy is in place when the cold
identity is taken. The staged gate does not stage under nextest, where it may
not build either; there it refuses a family whose working directory is absent,
naming the preparation command, before it identifies anything. Staging runs
under the preparation lock, because it replaces a tree that another caller's
nested build may be reading. A `trybuild` family cannot stage this way, because
`trybuild` creates the generated crate itself; that crate holds no toolchain
file and no compiler, so its cold identity is taken from the nearest existing
ancestor as before.

An empty `artefacts` list is treated as satisfied: a caller that described no
artefact directories leaves the stamp as the whole gate.

`prepare_now` is idempotent, and that is the point of the separate
`make prepare-nested-fixtures` target: a warm tree costs the toolchain probes,
the stamp comparison and one directory scan per named profile, however many
times it runs. A preparation test therefore does not need to know whether CI
gave it a cold or a warm cache; it prepares only when the fingerprint, the
dependency artefacts or the paired outputs say the tree is not usable. The scan
is bounded by the profile's `deps` entry count, which is a few thousand files
for this workspace.

### What a stamp may speak for in a shared profile

A family that builds into a profile other families write to must say which
units are its own, or its stamp vouches for work it never did. It names them in
two lists on `Preparation`, and the gate treats a recorded name as the family's
when it matches either.

- `owned_packages` is a claim the preparation is held to. Every name must have
  contributed a recorded artefact, so a misspelled or stale name fails the
  preparation and cannot leave units silently unowned. Use it for a list that
  is true on every host: the workspace crates a fixture depends on, or a
  closure resolved with `cargo tree`, which filters by the host's target.
- `owned_if_built` owns a name's units when the build produced them and excuses
  it when the build did not. Use it for a list that names more than one host
  builds. The rebuild-invalidation families read theirs from the fixture's
  committed lockfile, which lists every package for every platform; resolving
  the host's subset would need a subprocess before every timed gate.

Ownership is by name, not by which build produced a unit. In a shared profile a
family therefore records every present unit that carries one of its names,
including units another family or the workspace build wrote there. Removing
those units later makes this family's gate refuse its stamp, although its own
work is intact. That is the safe direction, and it costs a preparation. Keep it
rare by listing only names the family's own build produces, and give families
that share a lockfile but must not disturb each other separate target
directories.

A name is a Cargo target name as well as a package name, because a unit's
output is named for its target. The CLI family lists its fixture's two test
targets beside its closure for that reason. Leave both lists empty only for a
family that owns its whole target directory.

### Cargo configuration as a preparation input

Cargo discovers configuration by walking from a command's working directory up
to the filesystem root, so a nested fixture build beneath the workspace applies
the committed `.cargo/config.toml`. That file sets development-profile options
and the Linux linker flags, and changing either rebuilds dependency artefacts
without changing a fixture source. Every family therefore includes it through
`nested_cargo::cargo_config_inputs`, which reports `.cargo/config.toml` and the
legacy `.cargo/config` from every `.cargo` directory Cargo's walk would read —
the workspace root and each of its ancestors — plus `$CARGO_HOME/config.toml`
when `CARGO_HOME` is set. A missing file is skipped, but a path that exists and
cannot be inspected — a permission denial or a symlink loop — is an error
rather than an absence: reporting it absent would drop the configuration from
the input hash and let a stamp survive a change the build notices.

Configuration deeper in the tree needs no separate entry — every caller already
hashes `crates/` and its own fixture directory, and `input_hash` walks both.
Host configuration is included because ignoring it was unsound: a `CARGO_HOME`
setting such as a target-directory or build-flag override changes what the
nested build produces, and a stamp that never saw the file would survive the
change. Its cost is that the stamp is no longer reproducible from the checkout
alone; it is reproducible from the checkout *plus* the configuration Cargo
would actually read, which is the property the stamp has to have.

### The preparation Make targets and their roles

Three targets wrap the prepared-fixture workflow. They are not interchangeable,
and the difference is what environment each one establishes.

`make prepare-nested-fixtures` runs `cargo nextest` with the
`nested_fixture_preparation` filter. It uses the same `RUSTFLAGS` and build
settings as the timed tests, because the same Makefile variables own both, so
the stamp it writes describes the tree the timed tests will read. Its package
and feature selection comes from `PREPARE_FLAGS`, which defaults to
`$(CARGO_FLAGS)`. `make test` runs it before each nextest pass: once with the
default flags, and once with
`PREPARE_FLAGS="-p rstest-bdd --all-targets --no-default-features"` before the
D4 leg, which builds a different feature graph that the first preparation does
not warm. Preparation therefore keeps cold compilation outside the timed
assertion bodies. It is not exempt from limits: commands that run through the
harness's bounded runner keep their `PREPARATION_COMMAND_TIMEOUT` bound, while
trybuild-driven preparation, which spawns its own nested `cargo`, is bounded
only by the preparation test's nextest `slow-timeout`. Without `cargo-nextest`
the target runs the same selection under `cargo test`.

The CLI preparation also caches its fixture's resolved graph — the `cargo tree`
closure and the independent `cargo metadata` evidence — under the target root.
Both queries take the shared package-cache lock, so the timed CLI gate and the
ownership regression read the record instead of spawning them. The record is
admitted only for the same input hash the stamp records, the target and host
selection the queries used, a digest of the build-relevant environment, the
resolved Cargo and compiler identities, and the contents of every target
specification those configurations name, so a source, lockfile, target,
compiler or specification change makes it stale together with the stamp. A hit
is a local file read under both runners; a miss under nextest is refused by
name with the preparation command, while plain `cargo test` resolves it live
and stores the result. A clean target directory evicts the record with the
artefacts, and the next successful preparation writes it again.

`make prepare-nested-fixtures DEEP_QUEUE_PREPARE=1` selects
`profile.local-deep-queue` for that pass, which raises the preparation period
to 480 m and the run ceiling to 1,440 m. A command-line setting reaches both
preparation calls that `make test` makes. The opt-in applies to the warm-up
only: the timed passes keep `profile.local`, so no assertion inherits a
preparation ceiling. It also applies only to the `cargo-nextest` branch; the
`cargo test` fallback has no profile selection and ignores
`DEEP_QUEUE_PREPARE`. See
[nextest configuration](#nextest-configuration-confignextesttoml) for the
profile's limits and when to use it.

`make nextest-run EXPR=...` runs a filtered selection in that same environment
— the one the stamp records. **Filtered runs must use this target.** A
hand-typed `cargo nextest run` inherits the ambient `RUSTFLAGS`, which is
normally unset, while the stamp that preparation wrote records the gate's
`-D warnings` and linker flags. The fingerprint covers `RUSTFLAGS`, so a stamp
written under one and read under the other does not match, and the run is
refused as unprepared — correctly, but unhelpfully if the invocation was only
meant to select a few tests.

`make check-prepared-fixture-workflow` runs
`scripts/check_prepared_fixture_workflow.py`. It verifies the *workflow
definition* rather than the tree: that a timed test refuses an unprepared
directory, that the remedy prepares it, that the same timed test then passes
without recompiling, and that an edited fixture source invalidates the stamp.
The third of those reads a per-run nested-build report and requires **one line
from each of two producers**, the gate and the timed `cargo bdd steps` command,
and requires every count to be zero. Both are needed because they witness
different facts: the gate's line says the run reached the gate and no
preparation ran, and the timed line is the only evidence about the command the
gate exists to protect. Its output cannot carry that: the spawning helper
discards the capture on success and nextest suppresses a passing test's output,
so the report is a file whose path is named by
`RSTEST_BDD_NESTED_BUILD_REPORT`. Two consequences follow. `make test` does
**not** run it, so a green test suite says nothing about it. And it starts from
an empty private target directory, so it pays a cold build every time — it is a
release-and-PR gate, not a routine edit-time check. The Linux pull-request step
in `.github/workflows/ci.yml` runs it when `matrix.tools` is set; see
[Trybuild tree preparation](#trybuild-tree-preparation) for the policy it
exercises and [nextest configuration](#nextest-configuration-confignextesttoml)
for the budgets its steps spend.

The check no longer runs in `ci.yml`: it took 1,880 s of the Linux `build-test`
job on Ubicloud. `.github/workflows/prepared-fixture-workflow.yml` runs it once
a day (03:37 UTC) on a GitHub-hosted runner, and on dispatch. To qualify a
candidate ref, run
`gh workflow run prepared-fixture-workflow.yml --ref <branch>`. It is not a
pull request check and not a required check. Run
`make check-prepared-fixture-workflow` locally when changing the preparation,
the stamp or either target.

`make check-variant-admission-workflow` runs
`scripts/check_variant_admission_workflow.py` for the variant-admission
binary's own workflow. It starts from an isolated target root and counts the
fixture build and clean invocations the binary makes at the command boundary,
so the outer compilation of the test binary is never mistaken for fixture
compilation. It requires the assertion-only selection and the whole binary to
refuse an empty preparation with the focused
`make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness --test
variant_admission'`
command under both nextest and plain Cargo, with no record published and zero
fixture commands; the focused preparation to perform the real builds, the
`cargo clean -p` and both forced recompiles; the assertion-only selection to
pass with zero fixture commands under `make nextest-run`, the default nextest
profile and plain Cargo with the Makefile's pinned `RUSTFLAGS`; the whole
binary to pass warm under both default nextest and plain Cargo with every case
reported, zero fixture commands and the record bytes unchanged; and a second
preparation to reuse the record with zero commands. It also makes the published
record stale through a real scratch `[build] jobs = 1` Cargo configuration with
the JSON bytes left untouched, requires every reader route to refuse, then
removes the configuration and requires the unchanged record to be accepted
again; corrupts and deletes the record in turn, requiring the Make consumer and
both direct runner routes to refuse with zero fixture commands; makes the key
probe fail with an unparsable Cargo configuration, requiring the failed
preparation to leave no current record; and runs two interruption controls. The
first interrupts a fresh preparation through a `build.rustc` stand-in that
acknowledges `-vV` and blocks, requiring the record to be invalidated, the
process tree to be terminated and reaped, no record to be published, zero
fixture commands, and both direct readers to refuse once the configuration is
restored. The second interrupts a fixture command through a compile-gating
stand-in that delegates compiler queries to the real `rustc` and blocks on
compiling the fixture crate, requiring the command-boundary report to hold the
command's `phase=started` attempt and no `phase=finished` completion, the
previous record to be discarded and not republished, the stand-in to be gone,
and the readers to refuse with zero new commands once the configuration is
restored. A failed probe and an interruption are different failures, so neither
control stands in for the other.

Both stand-ins record their arguments, process id, process group and session in
a scratch acknowledgement file. The bounded Rust runner starts every probe and
command in a new process group, and an ambient compiler wrapper may launch the
compiler in a group of its own, so signalling the preparation's Make group does
not reach a stand-in; the controls terminate the recorded stand-in by its own
group when it leads that group (`pgid == pid`) and by process id otherwise, and
require it to be gone. Each control's cleanup runs on every failure path: once
the preparation has started, any raised error, including a failed assertion,
attempts both terminations — the started process tree and the recorded stand-in
— even when the first raises, and the seeded files are restored on every path.
When either process cannot be confirmed gone the control raises
`UnknownTerminationError`, which the driver does not treat as an ordinary step
failure: it keeps the isolated target root, because a process that may still be
running may still be writing into it. A preparation whose Make leader has
already exited is still checked: a descendant may remain in the leader's
process group, so the group is probed (never signalled, because the reaped
leader's id may have been reused) and a group that still has a member raises
`TreeSurvivedError`, which likewise keeps the isolated target root. The driver's
`Runner.interrupt` is bounded too: when the preparation's tree cannot be
confirmed empty it abandons the pipes and raises rather than waiting for a
survivor with no bound.

Each fixture command records its working directory and manifest path the same
way the record key resolves them: the command runs from the stable scratch root
with an explicit `--manifest-path`, so a relative `CARGO_HOME` and the Cargo
configuration ancestry resolve identically for the build and the key probe. The
driver's step timeout is the preparation's own 75-minute deadline plus the
assertion steps' two-hour bound, which also covers the outer test binary build
each first step pays for in the empty isolated root on a contended host, so a
preparation that legitimately spends its deadline is not killed earlier by the
checker than by the policy it validates; the interruption controls' wait for a
stand-in acknowledgement uses that same whole-step allowance, because the
started preparation builds the outer test binary against the isolated root
before reaching the stand-in, and its combined output is written to
`variant-admission-interrupted-preparation.log` under the isolated root so a
failed control quotes the log tail rather than an undrained pipe.

Its helper modules are `scripts/variant_admission_workflow_step.py` (commands,
environment and step timeout),
`scripts/variant_admission_workflow_execution.py` (starting steps and clearing
inherited activation), `scripts/variant_admission_workflow_routes.py` (reader
route tables and their judgements),
`scripts/variant_admission_workflow_report.py` (the command-boundary report
grammar, reader and renderer),
`scripts/variant_admission_workflow_judgements.py` (outcome rules),
`scripts/variant_admission_workflow_records.py` (record guards),
`scripts/variant_admission_workflow_standin.py` (the stand-in compiler scripts
and acknowledgement record), `scripts/variant_admission_workflow_processes.py`
(terminating and verifying a recorded stand-in),
`scripts/variant_admission_workflow_controls.py` (the shared interruption
control lifecycle, including its failure-path cleanup) and
`scripts/variant_admission_workflow_interrupt.py` (the two interruption
controls). `RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT` is the environment
variable the binary appends its `variant-admission-command:` lines to; the
driver (`scripts/variant_admission_workflow_execution.py`) sets its path and
`scripts/prepared_fixture_step.py` owns the line grammar, so a different report
path or grammar must change both sides and their unit tests. A report line is
`variant-admission-command: step=<step> verb=<verb> phase=started` before the
bounded wait or
`variant-admission-command: step=<step> verb=<verb> phase=finished compiling=<n>`
once the command returns; the judgement requires every attempt in a completed
preparation to pair with its completion, so an unpaired attempt is evidence of
an interruption and a completion without an attempt is a corrupted report. It
is not a leg of `make test` and is not a required check; run it when changing
the variant-admission preparation, record or shared preparation policy.

### The variant-admission preparation record

`crates/rstest-bdd-harness/tests/variant_admission/record.rs` publishes one
versioned record, `.variant-admission-record.json`, under `CARGO_TARGET_TMPDIR`
(Cargo's integration-test scratch root for the resolved target directory), so
it is removed with the target tree and is shared by the preparation test and
the two assertion cases of the same binary. `FORMAT_VERSION` is `2`; any other
`format` value is a miss, and so is a record whose key differs. Its key is
`compose_key` over four length-prefixed parts: the `input_hash` of the harness
and repository inputs (workspace `Cargo.toml`, `Cargo.lock`,
`crates/rstest-bdd-harness/Cargo.toml`, the harness `src` and the
variant-admission test sources), the Cargo configuration for both the workspace
ancestry and the fixture scratch ancestry (through `cargo_config_inputs_from`),
the effective nested build settings (the sorted build-relevant variables from
`build_settings`) and the resolved toolchain identity probed from the scratch
root. Scratch paths (`CARGO_TARGET_DIR`, `CARGO_TARGET_TMPDIR`) and runner-only
variables such as `NEXTEST_RUN_ID` and `LLVM_PROFILE_FILE` are excluded, and
the walk hashes only named files and directories and skips any directory
carrying Cargo's `CACHEDIR.TAG` signature, so publishing the record and writing
build output beneath a hashed source tree cannot invalidate the key even when a
custom target directory is not named `target`. Publication is atomic: the
previous record is removed before the key probe runs, the observation is
written to a temporary sibling and renamed into place only after both
experiments finish, and a failed or interrupted preparation leaves no current
record. A current record is written back without re-running the experiments, so
a repeat warm-up is a local file read.

When a key input changes, the record is stale and the assertion cases refuse
with the focused preparation command; run it again. A contributor who changes
the harness source, the fixture manifest, the Cargo configuration, a
build-relevant environment variable (including `RUSTFLAGS`), the Cargo or
`rustc` toolchain, or `compose_key`'s shape, must rebuild the record through
`make prepare-nested-fixtures` rather than editing it: `FORMAT_VERSION` is the
one field to bump when the stored `Observed` shape changes, and the record is
never checked in. `nested_fixture_preparation` is gated on the exact
command-local value `RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1`. Without it the
hook returns success immediately, so an unfiltered Nextest or plain Cargo run
cannot start the fixture builds inside the suite and cannot race a reader
against the record's discard-before-probe window.
`make prepare-nested-fixtures` sets the marker as a command-local assignment in
both its nextest and plain Cargo branches; both Linux coverage
`prepare-command`s and the trunk fixture warm-up do the same. The marker is
excluded from the record key and from the timed consumer environment. The
record guards in the workflow check
(`scripts/variant_admission_workflow_records.py`) mirror these rules against an
isolated target root.

The same workflow runs the `stable-cases` job. Users on stable Rust receive
policy warnings through deprecated items, a route compiled only under
`cfg(not(rstest_bdd_nightly))`, so the pinned nightly never tests it. The job
runs the `rstest-bdd-macros` unit tests and the `macro_compile` binaries of the
Tokio and GPUI harnesses on current stable, after removing `-Zthreads` from its
copy of `.cargo/config.toml`. It leaves out `rstest-bdd`'s `trybuild_macros`,
whose snapshots record how nightly renders errors. It is not a pull request
check and not a required check. To run it on a branch, dispatch the workflow on
that ref. A `.stderr` mismatch that changes only compiler wording means stable
moved; a missing or altered warning is a fault for users.

### A bound must bound its own bookkeeping

`run_bounded_with_timeout` pipes both streams and drains them on background
threads, because a chatty cold build would otherwise fill a pipe buffer and
deadlock. Draining to EOF is the natural terminator and is wrong on the timeout
path: killing the direct child does not reap its grandchildren, they inherit
the pipe write ends, and a join waits for *them* rather than for the bound.

This was observed directly: a 540 s preparation bound expired on schedule, the
nested `rustc` went on writing for another five minutes, and the test runner
killed the whole test at its own limit with no timeout error in the log — so
the diagnostic that motivated the bound was never produced.

`nested_cargo::drain::Drain` therefore collects through a channel and stops at
EOF **or** at a fixed post-kill grace period. Captured output is a *possibly
truncated prefix*, on both the success and the timeout path — including when
the direct child exits, because a descendant may still hold the pipe. Only EOF
promises complete output. That is why the grace period costs nothing on the
normal path while still capping the path that used to hang, and why a caller
must not read the captured text as the whole of what the child wrote. Any
future bounded spawner over a process that forks needs the same treatment; the
shared helper is the only implementation so the rule is applied once rather
than rediscovered per suite.

`run_bounded_with_timeout_and_output_limit` additionally caps what the reader
retains per stream. `Drain::spawn_with_limit` reads and drains the pipe past
the cap but sends nothing further, so a noisy child never blocks on a full
pipe. The cap is opt-in: `run_bounded` and `run_bounded_with_timeout` keep
whole streams, because a caller that parses structured output cannot recover a
record that was discarded. Cap only a capture that is read as a report.

A capped reader also has to be stoppable. Once it stops sending, the channel
can no longer report that the receiver was dropped, so a surviving descendant
that keeps writing would keep it draining forever. Dropping `Drain` sets a
shared flag that ends the reader at its next read. A reader already blocked in
`read` still cannot observe the flag until the next byte arrives; that
limitation predates the cap and is recorded in the ExecPlans that rely on it.

## Rust documentation policy and gates

The workspace denies missing documentation on Rust items and crate roots. It
also denies `clippy::missing_errors_doc`, `clippy::missing_panics_doc`, and
`clippy::missing_docs_in_private_items` through `[workspace.lints.clippy]`, and
denies broken or private intra-doc links, bare URLs, invalid HTML tags, invalid
code-block attributes, and unescaped backticks through `[workspace.lints.rust]`
and `[workspace.lints.rustdoc]` in `Cargo.toml`. Workspace crates inherit these
lints with `lints.workspace = true`; keep new modules and public APIs
documented instead of suppressing a lint.

`make lint` builds the workspace documentation after Clippy with:

```makefile
RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" $(CARGO) doc --workspace --no-deps
```

The Makefile exposes the flag value as
`RUSTDOC_FLAGS ?= --cfg docsrs -D warnings`, so callers may override it for
diagnostics. The committed default enables `docsrs`-conditional documentation
and promotes every Rustdoc warning to an error. `--workspace` checks every
member crate, while `--no-deps` keeps the gate focused on documentation owned
by this repository.

## Canonical documentation standard for public API

The examples rule in the assistant instructions applies to **public API
functions**: non-`#[doc(hidden)]` crate-root re-exports, locally-defined `pub`
functions in any crate root's `lib.rs` (the `crates/` and `examples/` workspace
members alike), and procedural-macro entry points. Types, constants, and
functions reachable only through a module path remain subject to `missing_docs`
and, where fallible, `missing_errors_doc`, but are out of scope for the
examples checker. The scope and its rationale are recorded in
[ADR-0042](adrs/adr-0042-scope-documentation-examples-to-public-api.md).

- **Ownership:** `[workspace.lints.clippy]` in `Cargo.toml` owns the `# Errors`
  and `# Panics` requirements through `missing_errors_doc` and
  `missing_panics_doc`. `scripts/check_doc_examples.py` owns the examples rule
  and runs from `make lint`. Widening or narrowing the checker's surface is a
  policy change recorded in ADR-0042, not a local script edit.
- **Permitted call-sites:** every public API function must carry a fenced code
  block, conventionally under an `# Examples` heading. Every public function
  that returns `Result` must carry an `# Errors` section describing the failure
  conditions, whether or not the function is a crate-root export. Every public
  function that can panic must carry a `# Panics` section.
- **Composition rules:** add the example or error section to the item's own
  `///` block; do not move the contract into a module document where the
  generated item page cannot show it. When a `Result`-returning function has no
  meaningful error contract, place
  `#[expect(clippy::missing_errors_doc, reason = "...")]` on that item with a
  specific reason; crate-level or module-level suppression is forbidden. Record
  a known examples gap in `scripts/doc-examples-allowlist.txt` as
  `<repository-relative path>:<item name>`, one entry per line, using `#`
  comments to name the tracking work. The checker's integrity pass fails when
  an entry no longer matches a violation, so adding an example requires
  deleting its entry in the same change. Prefer writing the example over
  extending the allowlist.

The checker reports every violation on standard error and exits non-zero; it
does not rewrite sources. Its unit and command-line behaviour are pinned by
`scripts/tests/test_check_doc_examples.py` and
`scripts/tests/test_check_doc_examples_cli.py`.

## Rust formatting and workspace lints (ADR-0016)

The repository's formatter configuration is the root
[`.rustfmt.toml`](../.rustfmt.toml). It enables unstable options, including
`unstable_features`, import grouping, comment wrapping, and single-line
function formatting. Stable `rustfmt` ignores those options and can propose a
different workspace-wide reformat, so it must not be used for repository
formatting.

Install the pinned formatter toolchain before running formatting commands:

```bash
rustup toolchain install nightly-2026-08-07 --profile minimal --component rustfmt
```

The Makefile sets `FMT_TOOLCHAIN` to `nightly-2026-08-07` and runs
`$(CARGO) +$(FMT_TOOLCHAIN) fmt`. Use `make fmt` to apply formatting and
`make check-fmt` to verify it. Editor integrations and format-on-save must
invoke the same dated nightly `rustfmt`. `rust-toolchain.toml` pins a different
nightly, `nightly-2026-12-03`, for builds, tests and Clippy, so an editor that
follows it formats with a different `rustfmt` from the one `make check-fmt`
runs.

CI installs this toolchain explicitly and runs `make check-fmt` in the tools
lane. Keep the installation command, `FMT_TOOLCHAIN`, and editor configuration
in sync when changing the pinned date. This policy is recorded in
[ADR-0016](adrs/adr-0016-pinned-nightly-rustfmt.md).

The root `Cargo.toml` owns the workspace Clippy, Rust, and Rustdoc lint policy.
Every workspace member, including each example, must inherit it by declaring
the following in its `Cargo.toml`:

```toml
[lints]
workspace = true
```

Do not replace workspace inheritance with a copied lint table. New lint
exceptions must be narrow, justified, and kept in the appropriate source or
workspace configuration so that `make lint` and `make typecheck` exercise the
same policy across libraries, test-support crates, and examples.

`make test` separately compiles and runs documentation examples for every
workspace crate with all features enabled:

```makefile
RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) test --doc --workspace --all-features $(BUILD_JOBS)
```

Keep the documentation build and all-feature doctest commands distinct: the
former validates generated documentation and links under the docs.rs
configuration, while the latter verifies that executable examples compile and
behave as documented.

`make test-skip-abort` proves that the non-unwinding skip routes work in a
build that aborts on panic. Cargo cannot apply `panic = "abort"` to a test
target on stable, so the target sets `CARGO_PROFILE_TEST_PANIC=abort` and runs
two dedicated test binaries with nightly `-Z panic-abort-tests`. It reuses the
pinned `FMT_TOOLCHAIN` nightly; `ABORT_TEST_TOOLCHAIN` overrides it. The Linux
continuous-integration tools lane runs the target after installing that nightly
for formatting. The lane is deliberately narrow: the workspace suite contains
`#[should_panic]` and `catch_unwind` tests that require unwinding, so the whole
suite must not move to abort semantics.

`skip_without_unwinding` covers the tagged, `@allow_skipped` routes with
`fail_on_skipped` enabled. `skip_without_unwinding_untagged` covers the default
policy instead: an untagged skip is recorded without forcing a failure, and it
stops both the steps that follow it and the scenario body. Keep both binaries
free of `#[should_panic]`, `catch_unwind`, and deliberate panics.

`make test-skip-cranelift` runs the same binaries through the opt-in Cranelift
configuration (`DEV_FAST_TOOLCHAIN` and `DEV_FAST_CONFIG`). Continuous
integration does not install the Cranelift component, so this is the local
smoke proof for the other backend that cannot unwind. It runs without
`--include-ignored`: the `panic = "abort"` guard is ignored in an unwinding
build and must not run there.

`make test-doc-compile-fail` runs the `rstest-bdd` doctests with the pinned
nightly rustdoc. Stable rustdoc treats an error number after `compile_fail` as
plain text, so only nightly verifies that the skip probe's two examples fail
with E0034, the ambiguous-method diagnostic, rather than for an unrelated
reason. The Linux tools lane runs it after the abort proof;
`DOC_COMPILE_FAIL_TOOLCHAIN` overrides the nightly.

For documentation changes, run `make fmt`, `make markdownlint`,
`make spellcheck`, and `make nixie`. `make markdownlint` also runs the spelling
gate.

## Fast development builds

Use `make dev-build` to compile debug binaries and `make dev-test` to run the
workspace tests with the opt-in Cranelift backend. Both targets pass
`tools/dev-fast/config.toml` explicitly to Cargo with `--config`; Cargo must
not discover this fragment through its automatic configuration paths.

The targets use the pinned `nightly-2026-08-16` toolchain and require the
`rustc-codegen-cranelift-preview` component. Install them with:

```sh
rustup toolchain install nightly-2026-08-16 \
  --component rustc-codegen-cranelift-preview
```

`DEV_FAST_CONFIG` overrides the configuration fragment path, and
`DEV_FAST_TOOLCHAIN` overrides the selected nightly when invoking either Make
target. On Linux, `mold` must also be available on `PATH`.

Cranelift is configured for debug development builds only. It trades runtime
performance for faster compilation; release, coverage, CI, and verification
builds continue to use the default LLVM backend and platform linker. Do not
copy this fragment into `.cargo/config.toml`, because Cargo applies that file
automatically to every build.

### Cranelift in default builds

Exception: Cranelift is not the development-profile backend. The repository
pins a dated nightly, which would permit it, but the estate standard is LLVM
(Cranelift is disabled estate-wide until its May 2027 review), so the default
profile stays on LLVM. The opt-in `make dev-build` and `make dev-test` targets
above are the supported route to Cranelift, on their own pinned nightly.

The default build standard is the parallel `rustc` frontend (`-Zthreads=8`) on
every target and the `mold` linker on Linux;
[ADR 0035](adrs/adr-0035-pinned-nightly-build-toolchain.md) records the
decision. Both are defaults in `.cargo/config.toml`: the frontend in `[build]`
and again in the Linux-only table, because Cargo selects one `rustflags` source
rather than merging them, and the linker in the Linux-only table alone. The
frontend is nightly-only, which is why `rust-toolchain.toml` pins
`nightly-2026-12-03`; the CI matrix and `coverage-main.yml` name no toolchain
and read the file, and `tests/workflow_contracts/pinned_toolchain_test.py`
fails if any workflow restates a dated nightly. Stable survives only in the
`msrv` job and in `cargo +<version>` calls. The `msrv` job exports
`-D warnings -Clink-arg=-fuse-ld=mold`, the standard flags without `-Zthreads`,
because a stable compiler rejects that flag and a bare `-D warnings` would
replace the Cargo configuration and drop the linker flag. Install `mold` before
a default Linux build (for example `sudo apt-get install mold`, or a release
from the `mold` project): without it `cargo build` and `make test` fail at link
time. To build without it for a one-off, assign `RUSTFLAGS` yourself, which
replaces the configuration (`RUSTFLAGS="-D warnings" cargo build`), or run the
gates with `make test STANDARD_RUSTFLAGS=`. Assigning `RUSTFLAGS` replaces every
`rustflags` source, so the gate recipes in the `Makefile` add the frontend and
linker flags through `STANDARD_RUSTFLAGS`; the Whitaker route takes none of it.
The coverage lanes state the same flags through the job-level `RUSTFLAGS` (the
`rustflags` matrix entry in `ci.yml`), which the coverage pairing in
`.github/cv005.toml` holds equal to the publisher's. CI installs `mold` through
`install-mold` on `setup-rust`, and
`tests/workflow_contracts/build_standard_test.py` holds the configuration and
the recipes. Release and package builds are not development builds; they use
the pinned nightly with the flags the release jobs assign.

## Development build footprint (`.cargo/config.toml`)

The Concordat `rust-dev-build-footprint` rule keeps default development builds
small. `.cargo/config.toml` sets `incremental = false` and `debug = 0` in
`[profile.dev]`, and the test profile inherits both, so builds keep no
incremental compilation state and no debug information. The trade-off is that a
debugger sees no symbols or line tables in a default development build and
every rebuild recompiles whole crates. To debug, run with
`CARGO_PROFILE_DEV_DEBUG=true`; to rebuild incrementally, set
`CARGO_INCREMENTAL=1`. This repository does not set the rule's unstable
metadata key. `tests/workflow_contracts/build_footprint_test.py` holds both
settings.

## nextest configuration (`.config/nextest.toml`)

cargo-nextest reads its configuration from `.config/nextest.toml` at the
workspace root; this is the only nextest configuration file the runner loads.
The file sets the timeout policy for the test suite:

- The default profile kills any test that runs past a 60 s `slow-timeout`
  (`terminate-after = 1`, 5 s grace period) and applies a 140 m
  `global-timeout` to the whole run. This gives the cargo-spawning group room
  for nested builds without relaxing any per-test limit. The global timeout
  must stay above the largest per-test budget below, or the run is killed
  before a test with that budget can finish;
  `trybuild_nextest_override_preserves_timeout_contract` enforces the ordering.
  The workflow contract that compares it with the largest per-test budget reads
  only the default profile and its overrides, because a profile's overrides
  apply only to runs under that profile, and those runs carry the profile's own
  `global-timeout`.
- The first `[[profile.default.overrides]]` entry gives the named
  `nested_fixture_preparation` tests an 80 m `slow-timeout` and the highest
  scheduling `priority`, `100`. Those tests compile the dependency graphs the
  nested-Cargo suites would otherwise compile inside their own timed bodies: the
  `cargo-bdd` fixture, the trybuild tree, the UI-lint tree, and the
  rebuild-invalidation and feature-addition scratch fixtures. This is the one
  place in the file where a cold dependency build is meant to spend a test's
  budget, and it is sized for that job rather than for an assertion: with every
  nested target empty, the most expensive family took 864.239 s on the
  development host, and the trybuild binary's two graphs took 645.412 s. Both
  figures sit behind a shared compile-admission pool that the CI runner does
  not use, so they bound compiler time rather than a two-vCPU lane's queueing.
  They were taken on an idle host. On a loaded one the queueing dominates:
  `make test` failed five times running in the `rstest-bdd::trybuild_macros`
  preparation, twice at the former 30-minute period and three times at the
  former nine-minute command bound, with up to 464 compile requests queued
  ahead of it. The period is therefore 80 m, comfortably inside the 140 m
  `global-timeout` that must also cover the assertions which follow, and every
  nextest pass the Makefile runs uses the longer `local` profile described
  below.

  Two properties of nextest make its position load-bearing. Override precedence
  is first match in file order, not `priority`, so the entry must come before
  the per-binary overrides below — each preparation test lives in the same test
  binary as the assertions it prepares, and would otherwise inherit their 180
  s, 20 m or 600 s budget and fail while doing exactly the work that rescues
  them. `priority` is scheduling instead: it gets the preparations started
  early. The top-level `nextest-version = "0.9.115"` is what makes nextest read
  `priority` at all — 0.9.91 introduced it, and the pin is now higher for the
  setup-script and profile-inheritance floors described above — and
  `preparation_nextest_override_preserves_timeout_contract` pins the position,
  the period, the group, the priority and the version.

  Inside that period, each nested preparation command the repository spawns
  itself carries its own bound, `nested_cargo::PREPARATION_COMMAND_TIMEOUT`,
  currently 25 minutes. The two are ordered deliberately: the worst preparation
  test runs `nested_cargo::MAX_SEQUENTIAL_COMMANDS` (three) commands in
  sequence — the rebuild-invalidation test compiles one fixture, then runs the
  addition fixture's metadata preflight and its compile — so `3 × 25 m = 75 m`
  must stay below the 80 m period, and
  `preparation_command_bound_fires_before_the_runner_kills_the_test` recomputes
  that inequality from the parsed configuration and both constants. The reason
  the ordering matters is diagnostic: the per-command path is the only one that
  reports a wedged command by name with the child's captured stdout and stderr,
  and a bound at or above the period would let nextest kill the test first and
  throw that output away.

  One preparation path is not bounded this way. `trybuild` spawns its own nested
  `cargo`, and its API offers no hook to bound or capture that child, so for
  the trybuild families the preparation period (80 m, 240 m under the `local`
  profile, or 480 m under the opt-in `local-deep-queue` profile) is the only
  bound and a wedged build is reported as a runner slow-timeout without
  captured output.
- The second override raises the `slow-timeout` to 180 s
  for `cargo-bdd::cli` and `cargo-bdd::invocation`. The smoke tests spawn
  `cargo` to build fixture crates and can legitimately exceed 60 s on cold
  caches; the invocation test also checks Cargo's external-subcommand dispatch,
  and both use the `cargo-spawning` group.
- The third override raises the `slow-timeout` to 20 minutes for the
  trybuild-based compile-test binaries:
  `rstest-bdd-harness-tokio::macro_compile`,
  `rstest-bdd-harness-gpui::macro_compile`, `rstest-bdd::trybuild_macros`, and
  `rstest-bdd-server::workspace_discovery_compile`. These tests invoke
  `cargo build` against a large dependency tree, so their runtime tracks
  compiler-cache warmth rather than anything about the tests. Measured on
  `ubicloud-standard-2`, `step_macros_compile` exceeded the former 10-minute
  allowance with nothing in `sccache`, took 386.8 s with a partial cache, and
  about 190 s against a full one. The allowance permits the full fixture set to
  rebuild on a cold cache without treating slow, healthy compiler work as a
  hung test. It stays at 20 minutes, because the cold dependency graph now
  belongs to the `nested_fixture_preparation` tests above: what remains in
  these bodies is a timed assertion against a graph the preparation test has
  already warmed. The 1119.268 s figure that once argued for a 30-minute period
  — measured on the development host with the shared compile-admission pool
  saturated, capacity 4 and all held — was *cold compile* work, which is
  exactly what moved. It sizes the preparation period rather than this one, and
  widening this period would hide a timed body that had started compiling again
  instead of reporting it. That holds for CI, which keeps the 20 m period. On a
  development host whose compile queue is hundreds of requests deep it does
  not: each warm fixture's `rustc` call still waits for a compile slot, and
  `step_macros_compile` was measured compiling steadily when 20 m expired. The
  `local` profile below gives the Makefile's passes 120 m instead. The strict
  60 s default remains in force elsewhere.
- A further override raises the `slow-timeout` to 600 s for
  `rstest-bdd::feature_rebuild_invalidation`, whose three scenarios cover
  dependency tracking, rebuilding, and file addition. The scenarios compile
  nothing under nextest. The binary's `nested_fixture_preparation` test runs
  the three experiments, fixture recompiles included, and writes one record per
  experiment beside its family's stamp. Its commands share one 75-minute
  deadline, so it stays inside the preparation period. A record is keyed by the
  stamp's compiler, environment and input identity and by
  `docs/users-guide.md`, and a scenario that finds no current record says to run
  `make prepare-nested-fixtures`. Plain `cargo test` has no per-test limit, so
  a scenario there always runs its experiment itself and reads no record.
- Another override raises the `slow-timeout` to 600 s for
  `rstest-bdd-harness::variant_admission`, whose assertion cases read the
  observations the binary's `nested_fixture_preparation` test recorded. The
  preparation test builds two feature variants into one shared profile, evicts
  one selectively, rebuilds the first request directly, and runs the separate
  `cargo clean -p` control; every spawn is capped by the shared 25-minute
  `PREPARATION_COMMAND_TIMEOUT` and one 75-minute deadline across both
  experiments. The preparation override is first in the file, so nextest gives
  the preparation test its 80 m period and priority instead of this binary's
  600 s assertion period. The 600 s period is a hang detector for the reads on
  CI, not a budget for a cold build.
- All eight overrides also place matching tests, including
  `variant_admission`, in a `cargo-spawning` test group (`max-threads = 1`), so
  nested Cargo builds do not contend with each other. The 140 m
  `global-timeout` is an operational ceiling sized for the nested-fixture lane.
  R-6 takes the one cold compile from the preparation override, where it is now
  paid, rather than from the compile tests' 20 m hang-detector periods:
  `4,800 + 180 + 180 + 600 × 3 + 600 = 7,560 s` for preparation, one cold CLI
  invocation, the `binary_test_support_cargo` example build, the rebuild lane's
  three scenarios and the prelude fixtures. The projected cold-cache increase
  is about 19 s for each of twelve nested invocations, or 7,788 s total. The
  configured 140 m ceiling is 8,400 s, which leaves 612 s above that
  projection, exceeding the required 600 s reserve.
  `nested_cargo_run_retains_cold_build_reserve` reads every period from the
  parsed configuration, so raising an override re-sizes the requirement it
  enforces. It does not rewrite this paragraph: the figures above are a
  snapshot that must be recalculated by hand when a period changes. A smaller
  raise can therefore pass the test while leaving the prose stale.

  The `variant_admission` override is outside that projection: it is a harness
  self-test whose fixture builds run in its `nested_fixture_preparation` hook
  under the first preparation override, so R-6 does not count a separate cold
  build for it. Its 600 s default period is a hang detector for the assertion
  cases that read the record, and the `local` profile's 150 m period exists
  only for the shared development queue.

  The `nested_cargo_env` contract joins the same serialized group, but it
  spawns shell stubs rather than a fixture build, so its period is a hang
  detector and the projection above does not include it. The issue that asked
  for the registration described a second fixture-copying harness; the helper
  now has one implementation, and its own tests exercise that implementation
  with synthetic environments.

  Milestone 1 of that risk measured a cold nested-fixture build before and
  after the alignment work. The "before" figure is a fixture resolving 30
  registry packages the workspace did not: `rebuild_invalidation` compiled 92
  crates in 27.4 s. Its "after" figure, with the same manifests resolving only
  within the workspace graph, compiled 0 crates in 132 ms against a warm
  workspace `target/`, and `feature_addition` compiled 4 — its own build-script
  and test units, nothing borrowed. The duplicate units were not merely slower;
  they were a second copy of crates the workspace had already built. The
  numbers are from one host and one cache state, so treat the ratio, not the
  absolute seconds, as the part that generalizes.

  The targets that run a filtered selection under these budgets are described
  under
  [the preparation Make targets and their roles](#the-preparation-make-targets-and-their-roles).

  The overrides apply per test. The CLI binary contains nine smoke tests and
  two target-environment regressions. The four compile-test binaries also
  include helper and nightly tests, so binary counts do not describe the number
  of tests using an override. The group serializes matching tests; it does not
  cap their combined duration.

The feature-rebuild fixture-manifest rewriter is the sole owner of TOML
basic-string encoding for its rewritten absolute dependency paths. It must
escape backslashes and double quotes so the copied fixture remains valid on
Windows; use a TOML serializer for any broader configuration-writing need.

- A `long` profile (`--profile long`) relaxes the limits further (180 s
  `slow-timeout`, 30 m `global-timeout`) for deliberately slow local runs.
- A `local` profile (`--profile local`) is the one every timed nextest
  invocation in the Makefile selects: both passes of `make test` and
  `make nextest-run`. `make prepare-nested-fixtures` also selects it unless the
  deep queue opt-in below is set. Neither coverage workflow runs those recipes.
  The profile raises the run's `global-timeout` to 360 m and, through its own
  `[[profile.local.overrides]]` entries, the preparation tests' `slow-timeout`
  to 240 m, the `rstest-bdd-harness::variant_admission` assertion cases' to 150
  m, and the four compile-test binaries' to 120 m. The variant-admission
  preparation test matches the local preparation override first and runs its
  fixture builds under the shared 25-minute command cap and 75-minute deadline;
  the 150 m entry covers only the assertion reads. nextest checks a profile's
  own overrides before `profile.default.overrides`, so those entries win over
  the default ones for the tests they match; everything else, including the 60
  s hang detector, the other per-binary periods and the `cargo-spawning` group,
  is inherited from the default profile.

  The profile exists for development hosts whose shared compile-admission queue
  is hundreds of requests deep. Every nested `rustc` waits there for a slot,
  and nextest counts the wait. Measured on such a host with up to 359 requests
  queued ahead, the preparation pass took 8,807 s, the
  `rstest-bdd::trybuild_macros` preparation alone took 3,292 s, and the warm
  `step_macros_compile` timed out at the default 20 m while still compiling.
  The default profile cannot carry these limits itself, because its
  `global-timeout` is the innermost of the four CI tiers described in the next
  section, and raising it would move the CI watchdog and job timeouts with it.
  The local limits remain hang detectors rather than targets: a warm tree
  stamps in seconds, and an idle host finishes the compile tests in minutes.
  `local_profile_outlasts_the_default_preparation_budget` and
  `local_profile_outlasts_the_default_compile_test_budget` pin the values and
  require each to exceed the default profile's.

  When even 240 m is not enough, an operator can opt the preparation pass into
  `profile.local-deep-queue` with `make test DEEP_QUEUE_PREPARE=1` (or
  `make prepare-nested-fixtures DEEP_QUEUE_PREPARE=1`). That profile inherits
  the default profile's setup scripts and unrelated settings, and sets only two
  ceilings: a 480 m `slow-timeout` for the preparation tests and a 1,440 m
  `global-timeout`. The opt-in is exact — only `1` selects it — and it applies
  to `prepare-nested-fixtures` alone; both timed passes and `make nextest-run`
  keep `profile.local`. Both deeper ceilings still count admission wait, and
  the run ceiling is shared by the preparation tests that the `cargo-spawning`
  group serializes. The opt-in cannot extend the 25 m
  `PREPARATION_COMMAND_TIMEOUT`, the three-command limit it is sized against,
  or any timed test's period. If the warm-up still fails under the deeper
  ceilings, retry when the host is less busy and record the queue depth and
  per-family timings rather than raising the limits again; no supported queue
  depth is claimed.
  `deep_queue_profile_outlasts_both_standard_preparation_budgets` and
  `deep_queue_preparation_period_keeps_the_command_bound_below_it` pin the
  values and the ordering.

The `nextest_config` integration contract reads profiles through one generalized
`profile_global_timeout` reader in its support module, which serves the
default, long, local and local-deep-queue profiles and builds the dotted-path
error a missing or mistyped key needs. `profile_overrides` reads a named
profile's override list the same way. Keep those readers within the test module
rather than reusing them for unrelated configuration or production code.

When adding a test binary that shells out to `cargo`, extend the relevant
override's `filter` expression rather than raising the default `slow-timeout`:
the tight default is what surfaces genuinely hung tests quickly.

## Test timeouts: four tiers, outermost last

Four independent timers can end a test run, and they are set in four different
places. A run that dies without an obvious cause is nearly always one of them,
so it is worth knowing which is which and in what order they can fire.

The preparation budget is not a fifth tier in that ladder: it bounds a
different test, and it sits below the global timeout rather than above the
assertion budget. It is listed so that a reader who meets the 80 m period in
`.config/nextest.toml` can see that no assertion inherited it.

| Tier                     | What it bounds                     | Where it is set                                                                         | Current value                                                                |
| ------------------------ | ---------------------------------- | --------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| Per-test `slow-timeout`  | one assertion                      | `.config/nextest.toml`                                                                  | 60 s default; 20 m (120 m under `local`), 600 s or 180 s under the overrides |
| Preparation budget       | one preparation test               | `.config/nextest.toml`                                                                  | 80 m; 240 m under `local`; 480 m under `local-deep-queue`                    |
| nextest `global-timeout` | the whole test run                 | `.config/nextest.toml`                                                                  | 140 m; 360 m under `local`; 1,440 m under `local-deep-queue`                 |
| Cargo watchdog           | one `cargo` invocation, wall clock | `RUN_RUST_CARGO_WAIT_TIMEOUT` on the coverage steps in `ci.yml` and `coverage-main.yml` | 9,900 s (165 m)                                                              |
| Job `timeout-minutes`    | the whole job                      | the `build-test` matrix in `ci.yml`; the coverage jobs in `coverage-main.yml`           | 330 m on every `ci.yml` matrix lane; 240 m in `coverage-main.yml`            |

The hosted `published-gpui` and `lint` jobs are outside this ladder: they run
no coverage or test suite from the workspace and each carries its own 60-minute
`timeout-minutes`.

The `local` values apply only to the Makefile's own nextest runs, which no
coverage lane makes, so the watchdog and job tiers are sized against the
default-profile values alone. The `local-deep-queue` values apply only to the
opt-in preparation pass and are not part of the CI ladder.

Each tier must sit above the one before it. If the watchdog sits below the
nextest global timeout, as it did until this was written, the run is killed
before the budget nextest was given can be used, and the failure looks like an
infrastructure problem rather than a slow test.

### The clocks do not start together

Comparing the configured numbers is not enough because two of the four timers
start at different moments and cover different work.

The watchdog starts when `cargo` starts, so it covers the build as well as the
test run. nextest's global timeout starts only once tests begin. A watchdog
merely larger than the global timeout is still pre-empting it whenever the
build takes longer than the difference between them.

The far end matters as well, though less than it first appears. Hitting the
global timeout does not stop the run instantly: nextest follows its ordinary
termination procedure, signalling the process group on Unix and waiting
`slow-timeout.grace-period`, five seconds here, before killing it. On Windows,
termination is immediate, and the grace period is ignored for timeouts. So the
allowance is seconds rather than minutes, but it is not zero, and the contract
reads it from the configuration so a profile that raises it raises the
requirement too.

The watchdog is therefore sized as the global timeout, plus a termination
allowance, plus a cold-build allowance: 140 m + 65 s + 15 m = 9,365 s. Both
coverage workflows declare 9,900 s (165 m) instead, because the shared
compile-admission pool can stretch a cold instrumented build far beyond the
measured 15 minutes and the watchdog is the tier that must never fire first.
The termination allowance is derived, not fixed: the largest configured grace
period, five seconds here, or nextest's ten-second default when none is named,
plus a sixty-second margin for the teardown and report writing that follow. The
build phase inside `cargo` measured 3 m 31 s on run 33966769942 with a nearly
cold cache, so the 15 minutes is generous on purpose, and the extra minutes of
rounding cost nothing because the watchdog only fires on an overrun.

`coverage-warmup` runs `build-only`, so nextest's per-test and global timers
never start there. It nonetheless declares the same watchdog and job ceiling as
the other coverage lanes: the action's 1,800-second default is invisible, which
is the fault this contract exists to remove, and a cold instrumented compile
must not be killed by a timer nobody chose.

An earlier version of this section claimed that a test already running when the
global timeout expires is allowed to finish, and sized the middle term at the
20-minute trybuild allowance. That was wrong: nextest terminates the run when
the global timeout expires. The correction originally left the configured
numbers unchanged; later shared-cache runs required the larger current budgets
documented above.

The job timer starts when the job starts, long before coverage and long after
it finishes. On the Linux lane, formatting runs first, and the publish dry run
follows; the lint, the type check and the published-GPUI checks run in their
own hosted jobs and no longer count against this lane's timer. Measured across
runs rather than one: 14 m 03 s before coverage and 36 m 41 s after on run
33971821695, against 37 m 34 s before and 30 m 59 s after on a cold run, which
then included the published-GPUI fixture check and end-to-end scenario (8 m 19
s and 13 m 07 s rather than about three minutes each). Just over 68 minutes of
that job lay outside the watchdog's window. The coverage lane's ceiling is
therefore 165 m + 75 m = 240 m.

The blocking `--no-default-features` leg runs after coverage and outside the
watchdog's window, so the job ceiling adds its own 90-minute `timeout-minutes`:
240 m + 90 m = 330 m. That step budget is the outermost bound for the leg; the
job timer stays above it, so an overrun is reported by the step rather than as
a cancelled job whose log is discarded. The ceiling belongs to the shared
`build-test` job, so the two Windows lanes inherit it; their own 165-minute
coverage watchdog still bounds their runs, and neither carries the feature-off
step.

### The cargo watchdog is the tier nobody expects

The first three tiers are nextest's and the repository's. The watchdog belongs
to the shared `generate-coverage` action, which wraps the `cargo` invocation
and kills it after a wall-clock budget. It defaults to 1,800 s and it is easy
to forget, because nothing in `.config/nextest.toml` mentions it.

When it fires the step prints:

```text
::error::cargo did not exit within 9900s; killing. This is a budget, not a
detected hang: raise the cargo-wait-timeout input, or
RUN_RUST_CARGO_WAIT_TIMEOUT, if the build is legitimately slower. A cold
sccache store makes the first run on a branch compile everything inside this
budget.
```

The message is worth taking at its word. Nothing was detected as hung. A budget
expired, and on a cold compiler cache that is the expected outcome rather than
a symptom.

### What the current values are sized against

The Linux coverage step was measured on `ubicloud-standard-2`:

| Run                   | Step duration | Cache   |
| --------------------- | ------------- | ------- |
| 33966133264           | 11 m 20 s     | warm    |
| 33975538044           | 22 m 16 s     | typical |
| 33971821695           | 30 m 33 s     | cold    |
| this change's own run | 42 m 02 s     | cold    |

Those are historical measurements from before the current timeout policy. Each
of the first three was the coldest run available when it was taken, and each
was beaten. At 1,800 s this run would have been killed with twelve minutes of
work left; the job itself took 1 h 50 m, so the former 90 minute job ceiling
would have cancelled it even with a larger watchdog in place.

A dependabot bump to `syn` on 2026-09-05 served 9 % of Rust compile requests
from the cache and was killed by the watchdog at 1,800 s with 1,894 of 1,897
tests complete. The run immediately before it took 1,833 s and passed, because
the watchdog times `cargo` rather than the step. At 1,800 s the lane was not
close to its budget, it was straddling it, and whether a run survived was
decided by a few seconds of job setup.

`timeout_ordering_test.py` asserts the ordering by value, including the two
allowances above, so a change to any one tier that inverts it fails on the pull
request rather than in a run three weeks later. The job ceiling is compared per
job rather than against the tightest budget in the file because an unrelated
job's ceiling has nothing to say about this one. It also requires every step
that invokes the shared coverage action to set the watchdog explicitly: a step
that loses its override inherits the action's 1,800 s default, which is how
this went wrong in the first place.

The arithmetic behind those assertions lives in `timeout_budgets.py`, beside
the contract: nextest's duration strings and the watchdog rule itself. The
configuration reading it works from lives in `nextest_config.py`, which derives
the termination allowance from the largest configured grace period. Between
them, they own that reading for the workflow contracts and nothing else, and
both take text rather than paths, so a test stays in charge of what it is
asserting about. A new tier belongs there beside the others rather than inline
in a contract module.

It is separated because the contract alone cannot exercise it. Every
`grace-period` in `.config/nextest.toml` is five seconds, so the contract sees
one value and would pass with the reading replaced by that constant.
`timeout_budgets_test.py` drives the derivations with controlled configurations
instead: a grace period above the margin, one below it, one equal to it, none
at all, several profiles disagreeing, and a watchdog sized the way the
superseded two-term rule would have sized it.

The configuration is parsed with `tomllib` rather than matched as text. A text
match finds a key inside a comment, inside a `filter` string, or in a table
nextest never consults, and reports a budget the runner does not use. The
commented-out `global-timeout` is the case that matters most, because the
contract requires that tier to be present: a scraping reader would go on
reporting a budget somebody had switched off. Parsing also keeps a profile's
own table apart from its overrides, which is what lets the base allowance be
asserted on its own: an override bounds the tests its filter matches, and a
profile whose only `terminate-after` sat in one would leave every unmatched
test with no bound at all while the largest budget still read comfortable.

`terminate-after` is optional, and nextest treats its absence as no
termination: the test is reported slow, once per period, and runs on. The
reading refuses that form rather than counting it as one period. It also counts
the multiplier, which it did not before: the budget is `period` multiplied by
`terminate-after`, and every multiplier here is one, so the old reading agreed
with a correct one against this file and would have been wrong the moment
somebody raised one. `nextest_config_test.py` drives all of it with
configurations this repository does not have.

The termination allowance is itself two terms added, not a floor over them: the
largest configured grace period, or nextest's ten-second default when none is
named, plus a sixty-second margin for the teardown and report writing that
follow. A floor absorbs every grace period below it, so raising this file's
five seconds to thirty would demand nothing more of the watchdog above it, and
the saving would look free until the run it cancelled.

## `#[serial]`, `#[file_serial]`, and nextest test-groups

Stateful GPUI scenarios keep `#[serial]` even though this repository's
`make test` target runs under cargo-nextest. The annotation is required for
`cargo test`, where all tests in one binary share a process and the
`serial_test` mutex prevents stateful scenarios from interleaving on the same
test thread. Under nextest each test runs in its own process, so `#[serial]` is
redundant-but-harmless and exists for runner compatibility rather than nextest
scheduling.

Do not add a live test-group to `.config/nextest.toml` for the current stateful
GPUI suite. The repository has no shared cross-process resource that needs a
nextest-level mutex; process-per-test isolation is enough for the local
thread-local state. Add a test-group only when a new test resource is genuinely
global across processes or binaries, and keep the filter as narrow as the
resource allows.

Treat `#[file_serial]` as adopter guidance, not a repository dependency. It is
useful when a consuming workspace wants the exclusion to live on Rust tests
rather than in nextest configuration, but it requires `serial_test`'s
`file_locks` feature and does not mutually exclude `#[serial]` tests because
the two attributes use different lock mechanisms. If a future repository test
does need cross-process exclusion, choose one convention for that resource and
document the choice beside the test or nextest override.

### Two gate runs in one worktree: the trybuild `wip` race

The trybuild compile-fail fixtures are selected by two mechanisms — `#[serial]`
and a nextest test-group — and **both constrain a single test process**.
Neither constrains two `make test` runs executing concurrently in the same
worktree, which is what a stop hook, a sub-agent, or a delegated gate sweep
will do if their schedules overlap. Do not run a second `make test` in a
worktree that already has one in flight, and treat "one gate run per worktree
at a time" as part of the gate discipline rather than a courtesy.

The failure this produces is misleading, and worth recognizing rather than
re-diagnosing. `compile_fail_with_normalized_output` in
`crates/rstest-bdd/tests/trybuild_macros.rs` deliberately **deletes** the
tracked `.stderr` expectation, so that trybuild is forced down its `CreatedWip`
branch, then restores the file and performs its own normalized comparison. For
the duration of each such fixture the expectation is therefore absent from
disk, and a second process inspecting trybuild's verdict in that window sees
`successfully created new stderr files for N test cases` — the panic at
`trybuild-1.0.121/src/run.rs:106` — as a hard failure, while the owning process
swallows its own panic because the normalized comparison agreed.

Two consequences for reading evidence. The `wip/` lines in the log are a
*consequence* of the race, not a fingerprint of it: nextest suppresses stdout
for passing tests, so a clean run prints none of them either way, and their
presence or absence distinguishes nothing on its own. And because the per-gate
logs at `/tmp/<gate>-rstest-bdd-<branch>.out` are *shared* paths, each run
silently overwrites its predecessor; establish a log's revision by reading its
`REV_START`/`REV_END` trailers, never by its filename or its modification time.

## nextest on Windows: trybuild deadlock

nextest wraps test binaries in Windows Job Objects. Child `cargo` processes
spawned by `trybuild` and `cargo_metadata` inherit the write end of nextest's
capture pipe. Because Windows pipe semantics keep the read end open until all
holders of the write end have closed it, and because rustc spawns many
short-lived child processes that also inherit the handle, the pipe never closes
and nextest waits until its slow-timeout fires.

Mitigation:

- Continuous Integration (CI) sets `use-nextest: false` for all Windows
  matrix legs (see `.github/workflows/ci.yml`). Windows coverage runs use
  `cargo llvm-cov test` (libtest) instead.
- `step_macros_compile` (`crates/rstest-bdd/tests/trybuild_macros.rs`) guards
  its early return with `cfg!(windows) && env::var_os("NEXTEST_RUN_ID")`, so it
  only skips its trybuild and Clippy UI fixtures under nextest on Windows,
  where this deadlock applies. On Linux and macOS the fixtures run under
  nextest like any other test.
- `.config/nextest.toml` raises the `slow-timeout` for the trybuild
  compile-test binaries (including both `macro_compile` binaries,
  `rstest-bdd::trybuild_macros`, and
  `rstest-bdd-server::workspace_discovery_compile`) to 20 minutes as a
  local-development safety net. This does not fix the deadlock; it only delays
  termination to allow the build to complete on fast machines. The cold
  dependency graph those bodies used to compile is now built by the
  `nested_fixture_preparation` tests, so this period no longer has to cover a
  cold compile.
- `.config/nextest.toml` also places the `cargo-bdd::cli`,
  `cargo-bdd::invocation`, and trybuild binaries in a `cargo-spawning` test
  group with `max-threads = 1`, so these cargo-spawning tests run one at a time
  rather than contending for the package-cache lock and build parallelism.
- Do not add `macro_compile`-style tests (tests that spawn `cargo` via
  `trybuild` or `cargo_metadata`) to nextest-managed binaries intended to run
  on Windows.

## Users-guide link validation (`scripts/check_users_guide_links.py`)

`docs/users-guide.md` is vendored into consumer projects, so its
cross-references to other documents in this repository use absolute GitHub URLs
(collected as reference-style definitions at the bottom of the file) rather
than relative paths. Where those links point is recorded once, in
`scripts/users_guide_links.py`: the repository URL, the default branch, and the
documentation root, from which the canonical base URL is derived. The guide's
reference block is generated from them, so a branch rename, a repository move,
or a documentation relocation is one constant and one command rather than an
edit to every definition.

`make update-users-guide-links` rewrites the reference block in place.
`scripts/check_users_guide_links.py`, run automatically by `make lint` without
`--fix`, fails while the committed block disagrees with what that command would
write. The check enforces that each repository link

- uses the canonical base URL, naming the remedy when it does not;
- resolves to an existing file under `docs/`; and
- where a `#` fragment is present, matches a heading anchor in the target
  document (anchors are derived with GitHub's slug rules; prefer heading
  fragments over `#L<n>` line anchors, which silently break on reflows).

It also fails if the guide contains no repository references at all, so a
reformat cannot silently defang it. Non-repository URLs (for example docs.rs
links) are ignored.

Recovering a block that predates a move is what makes the single constant work.
A definition shaped like a view URL on the canonical host whose final path
segment names a file in the documentation tree is repaired whatever base URL it
was written against, so definitions written before a branch rename are brought
forward rather than rejected. A definition that already carries the canonical
base URL is returned as written, which keeps a target that has gone missing
reportable rather than masked by a rewrite. Definitions under the repository
prefix that name no document — an issue link, say — are reported rather than
passed off as a third party's link.

### Running the checker

Run it directly during development:

```bash
python3 scripts/check_users_guide_links.py [--root PATH] [--fix]
```

Without `--root`, the checker derives the repository root relative to the
script itself, so it validates this checkout wherever it is invoked from.
`--root` exists to support the temporary-tree CLI integration tests and to
validate another checkout locally. `--fix` rewrites the guide in place and then
reports whatever is still invalid, so regeneration cannot hide a missing
document. `make lint` runs the checker using its normal default root, so the
gate always covers the working repository.

### Module split

Each module stays inside the 400-line budget.

- `scripts/users_guide_links.py` records where the links point, and derives
  from that both the canonical form of a definition and the reference block
  that generation writes.
- `scripts/markdown_references.py` holds the Markdown mechanics: GitHub heading
  anchors and reference-definition parsing.
- `scripts/check_users_guide_links.py` validates a block against the tree and
  provides the command-line entry point.

### Test split

- Unit and Hypothesis property tests for link identity, recovery, and
  generation live in `scripts/tests/test_users_guide_links.py`; slug generation
  and definition parsing live in `scripts/tests/test_markdown_references.py`.
  Hypothesis exercises the slug-generation invariants (anchors stay lowercase,
  contain no spaces, use only word characters and hyphens, and are idempotent)
  and fenced-code heading handling, where generated headings expose parser edge
  cases that example-based cases miss. Generation is held to idempotence and
  line-count preservation.
- Checker unit tests live in
  `scripts/tests/test_check_users_guide_links.py`, one case per violation the
  checker can report.
- CLI integration tests live in
  `scripts/tests/test_check_users_guide_links_cli.py`. They call `main()`
  in-process against a temporary tree and assert exit status, standard output,
  and standard error, covering `--fix`, the no-repository-links tripwire, and
  the default-root fallback.
- `scripts/tests/test_users_guide_links_makefile_contract.py` pins the Makefile
  wiring, because the acceptance criterion is a command that regenerates the
  block plus a gate that notices when it has not been run.

The test-tooling rule for this script, and for scripts like it: use Hypothesis
for property and invariant coverage wherever generated inputs expose parser or
normalization edge cases; drive command-line behaviour through the entry point
rather than re-implementing it in the test; and use Cuprum, not Python's
`subprocess` module, when a test genuinely needs process-level behaviour.

### Intentional scope

The validator is deliberately retained and deliberately narrow. It is retained
because `docs/users-guide.md` is vendored into consumer projects, so a broken
absolute link can ship downstream undetected; manual review does not give
deterministic drift detection. Its scope is limited to repository-reference
link definitions in `docs/users-guide.md`, rather than expanding to every
documentation cross-reference in the repository. See
[ADR-0014](adrs/adr-0014-retain-users-guide-link-validator.md) for the decision
to retain it, and
[ADR-0021](adrs/adr-0021-single-source-base-url-for-users-guide-links.md) for
the decision to generate the reference block from one recorded base URL.

## GPUI mapping-table validation (`scripts/check_gpui_mapping_table.py`)

The vendored-to-published GPUI mapping table is duplicated in
`docs/users-guide.md` and `docs/rstest-bdd-design.md`. Update both copies
together whenever a GPUI test API shape changes. `make lint` runs
`scripts/check_gpui_mapping_table.py`, which anchors each table by its
surrounding heading and compares the four data rows after whitespace
normalization, so doc-vs-doc drift fails locally and in Continuous Integration
(CI).

This check does not prove the published column against crates.io. Local
workspace builds resolve `gpui` to `vendor/gpui`, while release validation now
runs through `lading publish`, which strips local patch entries in the staged
workspace. When the workspace bumps GPUI, re-verify the published column from
the published crate source before editing the table. One reproducible path is:

```bash
mkdir -p /tmp/rstest-bdd-gpui-check
curl -L https://static.crates.io/crates/gpui/gpui-${VERSION}.crate \
  -o /tmp/rstest-bdd-gpui-check/gpui-${VERSION}.crate
tar -xf /tmp/rstest-bdd-gpui-check/gpui-${VERSION}.crate \
  -C /tmp/rstest-bdd-gpui-check
sed -n '1,220p' \
  /tmp/rstest-bdd-gpui-check/gpui-${VERSION}/src/app/test_context.rs
```

If the crate's embedded repository commit is needed for cross-checking, inspect
the extracted manifest metadata and compare the relevant files against the Zed
repository with `git show <commit>:crates/gpui/src/app/test_context.rs`. Unit
tests for the table checker live in
`scripts/tests/test_check_gpui_mapping_table.py`.

## Hosted lint job (`make lint` and `make typecheck`)

`make lint` first runs `make yamllint` over every tracked YAML file and
`make actionlint`, so both tools, with ShellCheck, must be on `PATH`. CI
installs them with the shared `install-yaml-lint` action; locally,
`uv tool install yamllint` and the upstream actionlint and ShellCheck releases
provide them.

`make lint` and `make typecheck` run in the `lint` job of
`.github/workflows/ci.yml`, not in the paid `build-test` lanes. It is a
GitHub-hosted `ubuntu-24.04` job that needs only the config-only classifier, so
it starts beside `build-test` and not after it, and it carries its own 60-minute
`timeout-minutes`. Its steps are the checkout, the pinned shared Rust setup
(which provides `uv` for the Python linters and `mold` for proc-macro linking),
the shared `install-whitaker` action, `make lint`, `make typecheck`, an
"Install cargo-public-api" step, and a "Public API surface" step running
`make public-api`, with the registry and Whitaker caches described in the cache
section above. The install step checks the installed version and runs
`cargo install cargo-public-api --version "${CARGO_PUBLIC_API_VERSION}"
--locked`
only when it differs from the pin; the tool binary installs on stable and the
invocation selects `PUBLIC_API_TOOLCHAIN`. The "Public API surface" step is the
one gate in this lane allowed to reach the registry, because it builds the
working-tree listing and diffs it against the last published release; both
Cargo invocations can access the network, and the install step may also fetch
on a cache miss. It uses no compiler cache: the work is a check-mode build that
a hosted runner compiles cold, and a hosted run needs no Ubicloud quota.

`make typecheck` runs `cargo check` and `ty check` over the Python targets. It
stays in this job, after the lint, so that its Cargo half can reuse the
dependency build the lint leaves in `target`; the `ty` half needs only `uv`.
The job reports the disk before and after the two make targets, so the cost of
the shared tree is measured on every run.

The job's check name is `lint`. A config-only pull request skips the job, and
`lint-config-only` publishes the same name, so the context is always reported.
`tests/workflow_contracts/lint_job_test.py` holds the arrangement: neither
target runs in `build-test`, each runs in `lint` as a step's whole command with
no condition and no tolerated failure, the type check follows the lint, the
public-API install and surface steps follow them, the job is hosted and needs
only `changes`, and the job and its twin split on the classifier under one
name. A change to the lint recipe itself stays covered by
`build_standard_test.py` and the other Makefile contracts.

Each cache restore and save step reads the `LINT_*` key variable of its own
family through `env`, so the Cargo registry pair uses `LINT_CARGO_CACHE_KEY`
and the Whitaker suite pair uses `LINT_WHITAKER_CACHE_KEY`; the contract
refuses a pair whose restore and save disagree or borrow another family's key.
The paid `build-test` steps must not invoke `make lint` or `make typecheck` at
all, including inside longer shell scripts, arithmetic expansions and commands,
executable command substitutions anywhere in a step (such as inside
double-quoted text, redirection operands, or unquoted heredoc bodies), and
commands nested in those substitutions. Inert comments, quoted diagnostics, and
quoted heredoc data may mention the targets without counting as invocations;
only the hosted `lint` job owns both targets.

## Published GPUI fixture check (`make check-published-gpui`)

`docs/users-guide.md` carries a "Published gpui 0.3.0 stateful step variants"
subsection whose snippets target the crates.io `gpui` crate rather than the
`vendor/gpui` shim. `tests/fixtures/published-gpui-api/` is a compile-checked
mirror of those snippets, so the published call shapes cannot silently drift
from the guide. Compare the vendored snippets, which are mirrored by the
executable regression suite
`crates/rstest-bdd-harness-gpui/tests/stateful_window.rs`.

Run the check with:

```bash
make check-published-gpui
```

which invokes:

```makefile
check-published-gpui: ## Compile the published gpui 0.3.0 documentation fixture
	# This nested workspace bypasses the root workspace's vendored gpui path.
	$(CARGO) check --locked --manifest-path \
		tests/fixtures/published-gpui-api/Cargo.toml
```

The fixture declares its own empty `[workspace]` table so that `gpui` resolves
from crates.io rather than inheriting the root workspace's path dependency. The
root `Cargo.toml` pins the shim:

```toml
gpui = { version = "0.3.0", path = "vendor/gpui", default-features = false, features = ["test-support"] }
```

so any crate inside the root workspace would otherwise pull it in. One
consequence: because `rstest-bdd-harness-gpui` depends on
`gpui.workspace = true` (the shim), the fixture cannot use `GpuiHarness`; it
declares bare `#[given]`/`#[when]`/`#[then]` steps that take
`#[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext`
directly.

The fixture commits its own `tests/fixtures/published-gpui-api/Cargo.lock`,
separate from the root workspace lockfile, and the target passes `--locked`, so
the check is reproducible and a dependency bump has to be an explicit, reviewed
lockfile change rather than a silent resolution drift.

The check is deliberately `cargo check` only: the fixture is never executed, so
the `assert_eq!` calls inside its steps document the expected published
semantics but do not run. The real crates.io `gpui` pulls in the full graphics
and windowing stack (`blade-graphics`, Wayland and X11 client libraries,
`cosmic-text`, `bindgen`), none of which CI provisions; the `vendor/gpui` shim
exists exactly so the executable suite can run without them. Anyone changing
the fixture should treat compilation, not assertion, as the gate.

Unlike the GPUI mapping-table check described above, this is a dedicated CI
step invoked directly, not part of `make lint` or `make test`. It runs, with
the end-to-end scenario below, in the `published-gpui` job of
`.github/workflows/ci.yml`: a GitHub-hosted `ubuntu-24.04` job that needs only
the config-only classifier, so it starts beside the paid `build-test` lanes and
not after them. The job's check name is `published-gpui`; a failure in either
target fails it, and a config-only pull request skips it, with
`published-gpui-config-only` publishing the same name.

Consequently it does not run in a plain local `make lint`; developers touching
the published snippets should run it by hand.

## Published GPUI end-to-end scenario (`make e2e-published-gpui`)

`tests/fixtures/published-gpui-e2e/` executes the two scenarios from the
stateful GPUI playbook through `rstest_bdd_harness_gpui::GpuiHarness`. In
particular, `Reconstruct visual context from durable handles` opens a published
GPUI window, mutates its `Entity<CounterView>` through a reconstructed
`VisualTestContext`, and asserts both the incremented value and durable handle
identity. It therefore verifies the published `gpui 0.3.0` runtime behaviour,
rather than only compiling the documented call shapes.

Run the gate with:

```bash
make e2e-published-gpui
```

### Linux prerequisites

The published GPUI build requires these Linux development packages. Install
them before running the gate locally:

```text
libfontconfig1-dev
libwayland-dev
libx11-dev
libx11-xcb-dev
libxcb-render0-dev
libxcb-shape0-dev
libxcb-xfixes0-dev
libxkbcommon-dev
libxkbcommon-x11-dev
libxrandr-dev
pkg-config
```

Continuous Integration installs these packages only in the `published-gpui`
job; they are not prerequisites for the ordinary workspace checks.

Its target first stages the packaged crates, then invokes the fixture from its
own directory:

```makefile
e2e-published-gpui: stage-published-gpui-e2e
	cd $(PUBLISHED_GPUI_E2E_DIR) && RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) test --locked
```

The target packages `rstest-bdd-patterns`, `rstest-bdd-policy`,
`rstest-bdd-harness`, `rstest-bdd-macros`, `rstest-bdd`,
`rstest-bdd-harness-gpui`, `rstest-bdd-harness-tokio`, and `cargo-bdd` in
dependency order, then extracts their normalized artefacts below
`target/published-gpui-e2e/`. Each `.crate` archive is extracted with
`tar -xzmf`, whose `-m` flag stamps the extracted files with the current time.
`cargo package` writes every archive member with a fixed 2006 modification
time, so without `-m` a restored fixture target cache can treat a previous
revision's `rstest_bdd_patterns` rlib as fresh and link it against the newly
staged macros (`E0432` unresolved import). Do not remove the `-m` flag; the
behavioural guard `scripts/tests/test_published_gpui_staging_mtime.py` stages a
stand-in archive with the 2006 mtime and fails if the staged files do not carry
a fresh mtime. Cargo removes workspace path dependencies when packaging, so the
staged GPUI harness manifest keeps `gpui = "0.3.0"` without the `vendor/gpui`
path. The fixture's `[patch.crates-io]` table points only the rstest-bdd crates
at those extracted artefacts; its own `gpui` dependency remains the crates.io
package. After extraction, `stage-published-gpui-e2e` runs
`scripts/check_staged_gpui_dependency.py` over the normalized harness manifest,
which rejects a missing caret `0.3.0` requirement, enabled defaults, a feature
list other than `["test-support"]`, a path or Git override, or an enabled
`stacker` feature.

The fixture has an empty `[workspace]` table and a local `rust-toolchain.toml`
pinned to `nightly-2026-12-03`, the workspace pin. GPUI 0.3.0 uses unstable
`trim_prefix_suffix` and `slice_as_array` APIs that earlier nightlies reject,
so the fixture shares the build pin rather than an older date. The target
changes into the fixture before running `cargo test --locked`, allowing rustup
to discover that local override. This is deliberately separate from
`make test`: the root workspace remains stable-Rust compatible and continues to
use the vendored shim for ordinary runtime coverage. Continuous Integration
installs the same nightly plus the Wayland, X11, and xkbcommon development
libraries only in the `published-gpui` job, which installs them once for both
published-GPUI checks.

Its committed `Cargo.lock` is refreshed with
`make update-published-gpui-e2e-lock`, which stages the artefacts first, lets
Cargo regenerate the lockfile, and then repins `gpui-component` to the 1.0.0
baseline with `cargo update -p gpui-component --precise 1.0.0`:
`cargo generate-lockfile` upgrades opt-in optional dependencies, while the
manifest keeps its caret `1.0.0` requirement. Because the fixture patches
crates.io names onto `target/` artefacts, the discovery-based fixture gate
cannot see it; the aggregate `make check-fixture-lockfiles` and
`make update-fixture-lockfiles` targets therefore depend on the dedicated
`check-published-gpui-e2e-lock` and `update-published-gpui-e2e-lock` targets,
keeping the staged lockfile inside both the validation and the Dependabot
refresh sets. A dependency bump that stales the fixture fails
`cargo metadata --locked` in the check target before any behavioural suite can
mask it.

The fixture also declares `gpui-component = "1.0.0"` as an optional normal
dependency behind the non-default `component-compat` feature, and its lockfile
is pinned to the 1.0.0 baseline.
`scripts/tests/test_published_gpui_e2e_lockfile_contract.py` prepares the
staged fixture and its committed lockfile online, then runs
`cargo metadata --locked --offline --format-version 1 --features component-compat`
from the fixture. `scripts/published_gpui_graph.py` walks the resolved graph
by package ID and requires the fixture, the staged 0.7.0 harness, and the
`gpui-component` 1.0.0 baseline each to reach the same single crates.io
`gpui 0.3.x` node with `test-support` enabled and `stacker` disabled, and
rejects any other resolved component version. It also rejects any `stacksafe`,
`stacksafe-macro`, `proc-macro-error2`, or `proc-macro-error-attr2` package.
The default `make e2e-published-gpui` run leaves `component-compat` off, so the
executable scenario keeps its smaller graph.

## Vendored GPUI test shim (`vendor/gpui`)

`vendor/gpui` and `vendor/gpui-macros` are small, publish-excluded stand-ins
for the parts of GPUI the harness needs at runtime, so the workspace builds
without the real crate (and without the toolchain that crate's own fixture
pins) while the published end-to-end scenario exercises it. Both shims are
aligned to the GPUI 0.3.0 test surface, and
[ADR-0044](adrs/adr-0044-retain-vendored-gpui-test-shims.md) records why they
are retained and which API shapes deliberately differ from the published crate.
They are organized by concern:

- `lib.rs` holds the public boundary. `run_test` is what the generated GPUI
  test wrapper and `rstest_bdd_harness_gpui` call; it delegates to
  `run_test_with`, which takes the environment lookup as a parameter.
  `run_test` passes the process environment, and the tests pass a lookup that
  answers nothing, so a seed expectation never depends on an ambient `SEED` or
  `ITERATIONS` value and no test mutates process state. `TestDispatcher`
  matches the 0.3.0 constructor and exposes `drain_tasks` and `forbid_parking`,
  and `TestAppContext` exposes `run_until_parked`; each is a no-op on the shim
  that exists for source compatibility with the GPUI 0.3.0 `#[gpui::test]`
  expansion.
- `gpui-macros/src/lib.rs` owns the `#[gpui::test]` expansion. After the test
  body returns, each injected context is cleaned up in the 0.3.0 order: drain,
  forbid parking, quit, drain again, then `dispatcher.drain_tasks()`.
- `test_window.rs` owns the window and entity helpers. `VisualTestContext`'s
  `from_window` keeps the shim's `Option` shape, whereas published GPUI 0.3.0
  takes `&TestAppContext` and returns a `VisualTestContext` directly.
- `seeds.rs` owns seed resolution. An `ITERATIONS` override replaces the
  caller's default with a floor of one, a `SEED` override takes precedence over
  explicit seeds, and explicit seeds are appended to the generated range. A
  generated range that would overflow `u64` truncates and reports why, and an
  exhausted range still runs once.
- The retry controller in `lib.rs` runs each seed through `RunSeedContext`,
  retrying up to `max_retries` times, reporting one terminal failure through
  `on_fail_fn`, and resuming the final attempt's payload unchanged.
- `retry_tests.rs` covers the retry and seed boundaries. Its probes are
  thread-local counters and logs rather than process-wide state, so the tests
  stay parallel-safe, and the single-seed cases are one table whose rows state
  each boundary explicitly.

Seed selection is a range invariant over an unbounded start seed, so the tests
check it with `proptest`: both the start seed and the iteration count are
unconstrained, and the generated range is lazy, so the test consumes a bounded
prefix and compares the iterator's own length hint rather than materializing
it. Lengths are computed in `u128` because a range starting at zero holds
`u64::MAX + 1` seeds. Explicit-seed appending and the multi-seed flag are
property-checked the same way, and the overflow boundaries stay explicit as
named cases. A separate test drives the public `run_test` entry point and
asserts the retry policy for whichever seeds the environment selects, without
depending on which those are.

## `#[serial]`/nextest matrix validation (`scripts/check_serial_nextest_matrix.py`)

The runner matrix for `#[serial]`, cargo-nextest, `#[file_serial]`, and nextest
test-groups is duplicated in `docs/users-guide.md` and
`docs/rstest-bdd-design.md`. Update both copies together whenever the
repository changes its runner guidance. `make lint` runs
`scripts/check_serial_nextest_matrix.py`, which anchors both copies by the
"Test-runner parallelism and scenario state" heading and compares the two data
rows after whitespace normalization.

The check only enforces doc-vs-doc parity. It does not validate nextest or
`serial_test` behaviour directly; verify those facts from the upstream nextest
and docs.rs references before changing the matrix. Unit tests for the checker
live in `scripts/tests/test_check_serial_nextest_matrix.py`.

Link-checker and table-checker tests run with the Python suite in `make test`.
The users-guide reference block is generated from one recorded base URL by
`make update-users-guide-links`; see the users-guide link validation section
above.

## Python tooling environment (`make build-python`)

`make build-python` runs `uv sync --python 3.14 --group python-tools`, and
`make test-workflow-contracts` passes `--python 3.14` to its `uv run` too. Both
must name the baseline interpreter: `pyproject.toml` sets only a `>=3.14`
floor, so an unpinned `uv sync` builds `.venv` for the newest release uv
resolves. A later `uv run --python 3.14` then removes and recreates that
environment. In the workflow-contract suite, `pylint_gate_test` runs Make
targets that expand `$(PYLINT)`, whose recipe names Python 3.14. Once that
recreated `.venv` mid-run, a later test's lazy import from the deleted
`site-packages` tree raised `ModuleNotFoundError`, and CPython 3.15's traceback
formatter raised `FileNotFoundError` while reporting it. Pinning both commands
keeps one environment in step;
`tests/workflow_contracts/python_baseline_test.py` protects the pins.

## Python lint gate (Pylint on CPython 3.14)

`make lint` runs the standard Pylint pass over `scripts` and
`tests/workflow_contracts` on the interpreter those sources are written for:

```make
PYLINT_PYTHON ?= 3.14
PYLINT_CPUS ?= $(shell nproc)
PYLINT_JOBS ?= $(shell n=$(PYLINT_CPUS); jobs=$$((n / 10)); [ $$jobs -lt 2 ] && jobs=2; echo $$jobs)
PYLINT = $(UV_ENV) $(UV) run --python $(PYLINT_PYTHON) pylint -j $(PYLINT_JOBS)
```

`PYLINT_PYTHON` is the one place the interpreter is chosen, so a later baseline
move changes a single variable. The pass previously ran on managed PyPy, whose
grammar lags the CPython 3.14 syntax these sources use. A module it could not
parse produced no output at all — no score banner, no `syntax-error`, and
therefore no `too-many-lines` — so it escaped every message, including the
budget. Running the pass on CPython 3.14 and moving `syntax-error` into the
enabled set in `pyproject.toml` closes both gaps: a module the pass cannot read
is now a failure rather than a silent pass.

The budget itself stays Pylint's: `[tool.pylint.main] max-module-lines = 400`
with `too-many-lines` enabled, so there is no second length checker to keep in
step.

The worker pool is one job per ten CPUs with a floor of two, so a large runner
cannot spawn a worker per core and a small one still gets a pool. `PYLINT_CPUS`
carries the count the rule is computed from, which lets the arithmetic be
exercised at a chosen width rather than only at the width of the machine
running the tests. `tests/workflow_contracts/pylint_gate_test.py` runs the
configured command over probe modules that break the budget and that no parser
accepts, and checks the pool rule at both ends of the machine range. It runs
the pass rather than reading the configured values, because a pool pinned to
one worker still satisfies every string assertion.

The df12 pass (`$(DF12_PYLINT)`) uses the same pool rule. It runs
`df12-python-lints` pinned by `DF12_PYTHON_LINTS_REF` to commit
`390ab091270cc3f70ac013deee8ed16f5180d802`, the revision that registers the
plugin's checkers once, so a multi-worker run reports each message once instead
of once per worker. The gate test expands the command and requires the `-j`
flag it carries, and runs the pass over six probe modules at a width that gives
two workers, requiring exactly one `C9102` per module.

## Python docstring coverage (interrogate)

`make lint-python` first runs `make interrogate`, which requires a docstring on
every definition in `scripts` and `tests/workflow_contracts`, nested helpers
and test doubles included:

```make
INTERROGATE_VERSION ?= 1.7.0
INTERROGATE_TARGETS ?= scripts tests/workflow_contracts
INTERROGATE_FLAGS ?= -vv --fail-under 100
```

Interrogate measures docstring presence and Ruff keeps docstring style. The run
prints every definition (`-vv`) and the target fails on any `MISSED` row,
because interrogate rounds its percentage to one decimal and so passes a lone
gap in a large repository. No ignore flag and no exclusion is configured.
`scripts/tests` sits under `scripts`, so it is covered. A new Python directory
is added to `INTERROGATE_TARGETS`.

`tests/workflow_contracts/interrogate_gate_test.py` holds the contract: `lint`
reaches `interrogate` through `lint-python`, the tool is pinned and run through
`uv tool run`, the flags demand `--fail-under 100` and `-vv` with no ignore
flag, and every directory holding Python source is a target. It also runs the
target against a stub tool to prove that a clean report passes, a failing tool
status is kept, and a `MISSED` row that the rounded percentage hid fails it.

## Workflow-contract helper modules (`tests/workflow_contracts`)

The contracts in `tests/workflow_contracts` assert against workflow YAML and
repository configuration. Every module in the directory is bound by the same
400-line ceiling as the rest of the Python sources, enforced by PyLint's
`[tool.pylint.main] max-module-lines` running on the CPython 3.14 interpreter
the sources are written for. A `*_test.py` module that approaches the ceiling
moves its shared logic into a sibling module rather than growing past it, which
is why a layer of `*_support.py` and `*_queries.py` modules sits beside the
test files.

The helper modules — `workflow_support`, `cache_step_support`,
`workflow_queries`, `publish_report_support`, `lockfile_refresh_support`,
`lading_pins`, `timeout_budgets`, `nextest_config`, `strict_workflow_loader`,
`pull_request_reach`, `guard_conditions`, `feature_off_lane`,
`feature_off_commands`, `feature_off_probes`, `feature_off_shell`,
`feature_off_fixtures`, `coverage_support`, `coverage_lane_pairs`,
`runner_label_support`, `job_name_support`, `source_build_support`,
`lint_command_support`, `lint_command_substitutions`, `lint_command_heredoc`,
and `lint_command_parens` — are private to the directory. They are importable
only because pytest puts the test directory on `sys.path`, and nothing outside
`tests/workflow_contracts` imports them.

`lint_command_support` exposes `direct_make_commands`, the static matcher that
reports forbidden `make lint` or `make typecheck` commands at simple-command
positions in a shell script without executing it. `lint_command_heredoc` owns
the shared heredoc opener and body parsing, `lint_command_substitutions` parses
command substitutions and neutralizes quoted text, and `lint_command_parens`
holds the quote, comment, and parenthesis scanning helpers. Its contract tests
are `lint_command_support_test`, which pins the shell-construct regressions, and
`lint_command_support_properties_test`, which varies quoted text, heredoc
bodies, comments, and inert filler words; `lint_job_test.py`'s
`test_both_checks_leave_the_paid_job` applies the matcher to every `build-test`
step, and its parameterized
`test_paid_job_command_matcher_handles_shell_heredocs` table covers heredoc and
arithmetic shapes.

`source_build_support` detects `cargo install` in workflow `run` scripts. It
scans the YAML-decoded `run` values, falling back to the raw text for a bare
snippet, joins backslash continuations, skips whole-line comments, and applies
a conservative line scan rather than a shell parser: any executable line naming
`cargo` and a standalone `install` word in that order is reported unless the
normalized line equals the single entry in `SOURCE_BUILD_EXCEPTIONS`. Its
contract tests are `source_build_support_test`, which pins the workflow shapes
seen in the repository and the detector's negatives, and
`source_build_support_properties_test`, which varies spacing, environment
prefixes, toolchains, global options, shell operators, wrappers, and package
names around the same commands.

`feature_off_lane` owns the identity, the pull-request guard, and the one
direct-runner exemption `runner_placement_test` consumes for the blocking
`--no-default-features` lane in `ci.yml`; it locates the step by name rather
than by its flags. `feature_off_commands` owns the command shape: exactly the
runtime package, every target, no default features, the preparation filter
before an unfiltered suite, no widening, explicit-feature, `--no-run`, or help
flag, and the `set -euo pipefail` declaration the probes rely on.
`feature_off_probes` owns the two `cargo tree --depth 0 --format '{f}'` probes,
their exact command binding, the inversion check, and the separate positive and
rejecting assertions they feed. `feature_off_shell` owns the shared script
reading and the conservative shell assertion analysis: continuation-joined
lines, exit-status handlers, and rejection of compound operators, nested
control flow, backgrounded or piped assertions, and conditional or
function-bodied contexts. `feature_off_fixtures` holds the synthetic script and
step shared by the two test modules. `feature_off_lane_test` exercises the
repository's real workflow; `feature_off_lane_negative_test` covers the
lane-identity, command, and guard negatives, and
`feature_off_shell_negative_test` covers the probe and shell assertion
negatives, including missing, duplicated, flag-lost, widened, filtered,
detached-probe, quoted, and assertion-lost cases, so the single correct
instance cannot make a broken detector look green.

`cache_step_support` owns the anatomy of a cache step: the approved action and
its pinned ref, the predicates that recognize a restore or save step, the guard
that keeps a suite-running step out of the cache accounting, and `cache_paths`,
which normalizes a step's declared paths and raises `CacheStepPathsError` when
the declaration names nothing. Its callers are `runner_cache_test` and
`workflow_queries`, and its contract test is `cache_step_support_test`. The
module reads nothing from the repository; it imports only the
`WorkflowShapeError` family from `workflow_support` and answers questions about
a step the caller has already parsed, so the cache contracts share one reading
of what a step owns rather than three independent ones.

Three readers answer questions the CodeScene boundary contracts first raised
and any later contract may reuse; each is pure over parsed documents and has
its own contract test, driven over documents written for each form it reads.

- `strict_workflow_loader` is the YAML loader behind
  `workflow_support.parse_workflow`. It refuses a mapping that declares a key
  twice, which PyYAML otherwise resolves silently in favour of the last, so a
  workflow cannot carry one `runs-on` for GitHub and another for the contracts.
  New readers load through `parse_workflow` rather than calling
  `yaml.safe_load` themselves.
- `pull_request_reach` reads a trigger block in all three forms GitHub accepts,
  under the boolean `True` key PyYAML gives a bare `on` as well as the string,
  and computes the closure of workflows a pull request can run by following
  job-level same-repository calls. A local call is recognized by the path it
  resolves to, not by an enumerated prefix, GitHub's recommended `$/`
  self-repository spelling included, and a spelling it cannot place, such as
  `$/` with an `@ref`, is refused rather than skipped.
- `runner_label_support` reads every job's raw `runs-on` and every matrix
  `os` value, parses the two-armed fork-fallback expression into its guard and
  arms (`runner_label_expression`), and names any step guard that reads
  `matrix.os` or a label the lane can resolve to (`literal_label_guard`).
  `coverage_lane_pairs.labels_of` and `platform_of` build on it, so a lane
  whose label is an expression is compared on the platform both arms boot.
  `job_name_support` renders a matrix job's declared name per row, for the
  contract that no check name interpolates the runner.
- `lockfile_refresh_support.example_working_dir(tmp_path_factory)` gives each
  generated example of the push-ref property a fresh, empty directory under
  pytest's base directory, named with `EXAMPLE_DIR_PREFIX`. It takes the
  session-scoped `tmp_path_factory` so the property needs no
  `function_scoped_fixture` suppression, and `lockfile_refresh_support_test.py`
  holds its guarantees, and the property's `deadline=None` with no suppressed
  health check, as contracts. The module's `run_fragment` helper removes
  `BASH_ENV` from its child environment so a host Bash startup file cannot
  rewrite `PATH` and bypass the recording Git stub.
- `guard_conditions` splits an `if:` guard into its conjuncts, refuses `||`,
  grouping and negation, and evaluates the conjunctive equality subset against
  a named context. Contracts that ask whether a step runs for an event, a ref,
  or a matrix leg ask this evaluator rather than searching the guard for a
  phrase, because a substring check accepts a guard with an `||` appended.

### Workflow source-build contract

Workflows install tools from checksum-verified or signed prebuilt binaries.
`cargo-public-api` publishes no release binaries, so its pinned `--locked`
install
(`cargo install cargo-public-api --version "${CARGO_PUBLIC_API_VERSION}" --locked`
in the hosted `lint` job) is the single exception, recorded in
`SOURCE_BUILD_EXCEPTIONS` in
[`source_build_support.py`](../tests/workflow_contracts/source_build_support.py).
Any other `cargo install` line in any workflow fails
`runner_placement_test.test_workflows_never_fall_back_to_a_source_build`, and
`source_build_support_test` pins that the approved line is exempt while a
changed version, extra arguments, a different toolchain, a wrapper, or an
environment prefix cannot hide an install. Assignments to
`CARGO_PUBLIC_API_VERSION` in a `run` script (including `+=`) or a step-level
`env:` entry are rejected as well. The decision is recorded in
[ADR-0040](adrs/adr-0040-public-api-surface-gate.md).

## Mutation-testing workflow contract tests

This repository runs scheduled, informational mutation testing through a thin
caller workflow, [`.github/workflows/mutation-testing.yml`][mutation-workflow],
which delegates to the shared reusable workflow
`leynos/shared-actions/.github/workflows/mutation-cargo.yml`. The heavy lifting
— running `cargo-mutants`, sharding, and summarizing survivors — lives in
`shared-actions`; this repository carries only declarative configuration. The
run is **informational only**: it never gates a pull request. Survivors are
reported through the job summary and downloadable artefacts so they can be
triaged into tests, not enforced as a blocking check.

This repository contains only the Cargo mutation-testing caller: no `mutmut`
caller or workflow exists, and neither `docs/roadmap.md` nor `docs/execplans/`
contains an applicable mutation-testing entry.

[mutation-workflow]: ../.github/workflows/mutation-testing.yml

The workflow runs in two modes. A **daily schedule** fires a change-scoped run
that mutates only the source files touched within the detection window, so
quiet days are cheap no-ops. A **manual dispatch** (the Actions "Run workflow"
control) mutates the whole workspace, fanned out across shards; select a branch
in that control to exercise a feature branch.

The caller passes a small set of configuration inputs, each carrying intent:

- `paths` — the change-detection globs (`crates/`) that decide whether a
  scheduled run has anything to mutate, bounding the scheduled run to the
  workspace's mutable source. The root `Cargo.toml` is a virtual manifest with
  no `src/`. Cargo metadata lists both `vendor/gpui` and `vendor/gpui-macros`
  as workspace members, but `paths: "crates/"` restricts scheduled change
  detection; because no `vendor/**` exclusion is configured, a manual
  whole-workspace run may process vendored code.
- `exclude-globs` — example applications, test-fixture crates
  (`cargo-bdd`'s minimal fixture workspace, and the trybuild/macrotest fixture
  and UI-expectation crates), and test-support modules compiled into `src/`,
  whose surviving mutants are noise rather than genuine test gaps. UI-test
  expectation crates must never be mutated.
- `extra-args` — `--all-features --test-workspace=true`, so feature-gated
  tests run against mutants and each mutant is tested with the whole
  workspace's suites, matching the repository's `make test` baseline
  (`--workspace --all-targets --all-features`). `--test-workspace=true` in
  particular avoids `cargo-mutants`' per-package default, which would miss
  coverage that the macro and policy crates receive only through dependent
  crates' trybuild and integration tests.

The `uses:` reference pins the shared workflow to a full 40-character commit
SHA rather than a branch or tag, so a force-push upstream cannot silently
change what runs here. The contract test checks the reusable-workflow path and
the full 40-hex SHA shape, without asserting a specific SHA value, so
Dependabot can update the pin without a lockstep test edit.

Because the caller is configuration rather than code, a contract test pins the
shape it must uphold, failing the pull request when the caller drifts —
repointing the pin at a branch, widening the token scope, or dropping a
configuration input — rather than letting the breakage surface only in a
scheduled run. Run it locally with `make test-workflow-contracts` (which invokes
`uv run --with 'pytest>=8' --with 'pyyaml>=6' pytest
tests/workflow_contracts -q`,
covering both this contract and the CodeScene coverage-caller contract in the
same directory). The test module
`tests/workflow_contracts/mutation_testing_test.py` validates:

- the `uses:` reference targets the correct `mutation-cargo.yml` path and has
  a full 40-character lowercase-hex commit SHA;
- job permissions are exactly least-privilege (`contents: read`,
  `id-token: write`);
- the workflow-level default token scope is an empty mapping;
- `concurrency` serializes runs per ref (`mutation-testing-${{ github.ref }}`)
  without cancelling one in progress;
- the triggers keep the daily 03:35 UTC schedule and a plain
  `workflow_dispatch` with no legacy branch input; and
- the `with:` block carries exactly the expected `paths`, `exclude-globs`,
  and `extra-args` shown above.

## Config-only pull requests

A pull request that changes only configuration no CI job reads (Dependabot
configuration, CODEOWNERS, funding and CodeRabbit configuration) skips the paid
`build-test` lanes. Issue and pull request templates are Markdown that
`make markdownlint` reads, so `ci.yml` passes its own `config-only-paths` list
without them. The `changes` job runs the shared `config-only-changes` action
and publishes `config-only`; it is always `false` on a push or a manual run, so
trunk runs everything. Workflow and action files are never config-only.

Four jobs keep the required contexts reporting:

- `build-test` runs when `config-only` is not `true`. Its condition uses
  `!cancelled()`, so a failed `changes` job runs the lanes instead of skipping
  a required check.
- `build-test-config-only` runs when it is `true`, on free GitHub-hosted
  compute, and publishes the same three `build-test (...)` names. A job-level
  `if:` that skipped the matrix would report the unexpanded name and strand the
  required contexts. Its tools cell still runs `make test-workflow-contracts`.
- `published-gpui` runs the two published-GPUI checks on GitHub-hosted compute
  when `config-only` is not `true`, and `published-gpui-config-only` publishes
  the same name when it is. `published-gpui` is a required context. Adding it
  to the `main-required-checks` ruleset is a repository-settings change, as the
  naming section above explains, and not something a pull request can make.
- `config_scope_shim_test` expands both matrices and fails when the two matrix
  jobs stop publishing identical names; `published_gpui_job_test` holds the
  `published-gpui` pair and its toolchain and cache-key behaviour.

## Workflow pins and Dependabot

Dependabot owns the upgrade of GitHub Actions and reusable workflows, including
calls into `leynos/shared-actions`. Contract tests that assert a caller's exact
commit SHA create a lockstep dependency: every time Dependabot opens a bump PR,
the test fails until a human edits the pinned constant to match. That defeats
the purpose of automated dependency updates and turns a routine bump into a
manual chore.

Contract tests may still verify the *shape* of a reusable-workflow caller. They
must not verify the specific SHA value.

- Do assert the workflow references the correct reusable workflow path.
- Do assert the ref is pinned to a full 40-character commit SHA, not a
  mutable branch such as `main` or `rolling`.
- Do assert the expected `on:` triggers, least-privilege `permissions:`, and
  the inputs the caller relies on.
- Do not hard-code the current SHA value as an expected string. Match it with
  a pattern instead.
- Do not fail a test purely because Dependabot bumped the pinned SHA.

```python
import re

SHA_RE = re.compile(r"^[0-9a-f]{40}$")

def test_uses_pinned_full_sha(caller_step):
    ref = caller_step["uses"].split("@")[-1]
    assert SHA_RE.match(ref), f"expected a 40-hex commit SHA, got {ref!r}"
```

If a workflow's behaviour genuinely depends on a feature only present from a
particular commit onwards, express that as a comment or a changelog note, not
as a test assertion on the SHA string.

### Cargo update grouping

The Cargo Dependabot entry scans the workspace root and the standalone fixture
packages in `crates/cargo-bdd/tests/fixtures/minimal`,
`crates/rstest-bdd/tests/fixtures/feature_addition`,
`crates/rstest-bdd/tests/fixtures/rebuild_invalidation`,
`crates/rstest-bdd/tests/fixtures_macros`, `crates/rstest-bdd/tests/ui_macros`,
`crates/rstest-bdd/tests/ui_lints`, and `tests/fixtures/published-gpui-api`. It
runs daily, and its `minor-and-patch` group matches every dependency but only
minor and patch updates, so those arrive across every scanned directory in one
grouped pull request. A narrow `rstest-bdd` group (`rstest-bdd*`) is listed
before it, so the published crates the fixtures depend on move together even
across a 0.x minor, which Cargo counts as a major. Other major updates are
deliberately left ungrouped, following the estate Dependabot policy, so each
can be reviewed and built on its own. When a major lands, check that every
scanned directory moved with it.

Every scanned directory below the root commits its own `Cargo.lock`, so a
grouped update lands with each lockfile refreshed rather than only the root's:
the dependabot refresh workflow runs `make update-fixture-lockfiles` over the
pull request head, and `make check-fixture-lockfiles` then proves each lockfile
still resolves, and that every fixture outside `EXEMPT_FIXTURES` stays inside
the workspace graph. A grouped update that skipped a fixture's lockfile
therefore fails the gate rather than surfacing as a stale fixture on a later
unrelated run.

Each standalone fixture manifest must declare the workspace MSRV with
`rust-version = "1.88"`. Keep these declarations synchronized with
`workspace.package.rust-version` when the repository MSRV changes; otherwise,
the fixture resolvers can accept different dependency versions and split a
cross-directory update. `rstest-bdd-harness-gpui` is the deliberate exception:
it declares `rust-version = "1.100"`, the measured stable floor of GPUI 0.3.0,
and the `msrv` CI job checks that floor in its own leg.

## Spelling policy

`make spelling` enforces en-GB-oxendict spelling over the whole tree with the
shared `typos-config-builder` gate, which pins the Typos release it runs.
`make spellcheck` remains an alias for that gate, and `make markdownlint`
depends on it, so prose checks cannot bypass the repository-wide spelling
policy.

`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the
`typos-config-builder` release the gate runs (currently `v0.1.3`). Raise it
together with the regenerated `typos.toml`, never on its own.

The Markdown discovery used by `make markdownlint` excludes ignored `.vtcode`
task metadata, keeping editor task files out of project documentation
validation. The spelling gate reads tracked files, so it never sees them.

The tracked `typos.toml` is regenerated on every run from the live shared
dictionary and the repository overlay in `typos.local.toml`. Do not edit
generated entries by hand; add narrow repository terminology to the overlay and
run `make spelling` again. Because the dictionary is live, `typos.toml` must
never be drift checked in continuous integration. The builder keeps its
downloaded shared base in untracked cache files and refreshes the local copy
only when the published source is newer, so a valid cache remains usable when
the network is unavailable.

Repository exceptions must protect machine interfaces, formal upstream names,
foreign-language catalogues, or exact serialized fixtures. Use the narrowest
anchored pattern or path exclusion possible and explain why it is required. Do
not add broad word-level exceptions for prose. The gate also enforces the
shared phrase corrections that single-token spelling scans cannot express.

## Test organization: harness-owned integration tests

Tokio and GPUI harness integration tests are co-located with their respective
harness crates:

Table: Test binaries for `rstest-bdd-harness-tokio` and
`rstest-bdd-harness-gpui`

| Crate                      | Test binary                  | What it tests                                                        |
| -------------------------- | ---------------------------- | -------------------------------------------------------------------- |
| `rstest-bdd-harness-tokio` | `harness_behaviour`          | Tokio harness adapter execution semantics                            |
| `rstest-bdd-harness-tokio` | `attribute_policy_behaviour` | Tokio attribute policy output                                        |
| `rstest-bdd-harness-tokio` | `scenario_macros`            | `#[scenario]` + Tokio adapter                                        |
| `rstest-bdd-harness-tokio` | `harness_led_defaults`       | harness-led default inference and runtime error paths                |
| `rstest-bdd-harness-tokio` | `macro_compile`              | trybuild compile-pass/fail for Tokio fixtures                        |
| `rstest-bdd-harness-gpui`  | `harness_behaviour`          | GPUI harness adapter execution semantics (feature-gated)             |
| `rstest-bdd-harness-gpui`  | `attribute_policy_behaviour` | GPUI attribute policy output (feature-gated)                         |
| `rstest-bdd-harness-gpui`  | `scenario_macros`            | `#[scenario]` + GPUI adapter (feature-gated)                         |
| `rstest-bdd-harness-gpui`  | `harness_led_defaults`       | harness-led default inference and runtime error paths                |
| `rstest-bdd-harness-gpui`  | `stateful_window`            | durable GPUI handles + visual context reconstruction (feature-gated) |
| `rstest-bdd-harness-gpui`  | `scenario_name_in_logs`      | GPUI step-panic diagnostics include scenario context (feature-gated) |
| `rstest-bdd-harness-gpui`  | `macro_compile`              | trybuild compile-pass for GPUI fixtures (feature-gated)              |

Both `macro_compile` binaries, `rstest-bdd::trybuild_macros` and
`rstest-bdd-server::workspace_discovery_compile` compile a generated crate with
`trybuild`, and all four share one `<target>/tests/trybuild` directory because
`trybuild` derives it from the workspace target root rather than from the crate
under test. Each binary therefore has a `nested_fixture_preparation` test that
compiles a compile-pass fixture and stamps the shared directory under a family
name of its own: whichever binary prepares first warms the dependency graph and
the rest find their own stamp missing and add theirs after compiling only what
their generated manifest adds. The timed case in each binary gates on its own
stamp, so a cold target fails immediately naming `make prepare-nested-fixtures`
instead of spending an assertion deadline on the dependency build. See
`docs/testing-strategy.md`, "Cold fixture builds belong to preparation, not to
an assertion".

These tests were moved out of `rstest-bdd` in this release to decouple the core
crate from Tokio and GPUI dev-dependencies, making it publishable to crates.io
without carrying those dependencies.

The GPUI `harness_led_defaults` happy-path scenario is gated by
`native-gpui-tests` and uses `#[serial]`, matching the native GPUI runtime
suite. Its failing-harness error-path scenario does not require the native GPUI
runtime and runs without the feature gate.

The `Failing harness initialization propagates` scenario's panic assertion is
de-duplicated for harness integration coverage: the shared scenario assertion
macro lives under `crates/rstest-bdd-harness/tests/support/` and is included
from both `harness_led_defaults.rs` test binaries (Tokio and GPUI) to keep
runtime-error-path assertions aligned. The guard step remains local to each
test binary, so the `#[scenario]` macro can discover it from the test source.

`rstest-bdd-harness` exposes `FailingHarness` from its crate root when its
`testing` feature is enabled. This dependency-facing test API always returns a
synthetic `HarnessError::RuntimeBuildFailed`, allowing adapter crates to share
the generated scenario error-path assertions without duplicating a failing
adapter. `rstest-bdd-harness`'s own test targets (for example
`tests/harness_behaviour.rs`) reach it through a self dev-dependency in its
`Cargo.toml`:

```toml
[dev-dependencies]
rstest-bdd-harness = { path = ".", features = ["testing"] }
```

This keeps `FailingHarness` defined once, with no local duplicate in the test
binary, and works without requiring `--all-features`. Downstream crates enable
it only for tests:

```toml
[dev-dependencies]
rstest-bdd-harness = { workspace = true, features = ["testing"] }
```

The core macro trybuild tests remove `RUST_BACKTRACE` and set
`CARGO_TARGET_DIR` by running the test body in a child copy of the test binary
(`tests/trybuild_macros/scoped_child.rs`), started with `Command::env` and
`Command::env_remove`. Trybuild compares compiler diagnostics verbatim, and
CI's inherited backtrace setting otherwise adds platform-specific output. A
test never changes its own process environment: direct mutation is unsafe under
Rust 2024, violates the workspace's unsafe-code policy, and forces tests to run
serially.

### Shared nested-Cargo process support

`rstest_bdd_harness::nested_cargo` owns nested-Cargo environment filtering,
command construction, bounded execution and coverage-profile isolation. Any
workspace crate needing nested-Cargo isolation may call it. Fixture-specific
harnesses wrap their copy, stamp, manifest and assertion logic around this
helper; they must not reimplement environment, timeout or pipe-draining logic.
Use `ProfileDestination::ChildScratch` for incidental nested-build coverage so
it cannot write to the parent driver's `LLVM_PROFILE_FILE` destination.

The `nested-cargo-process-tree` feature is off by default. With it disabled, a
timed-out nested `cargo` is killed but its `rustc` descendants may keep
running, so test callers that spawn real builds should enable the feature —
`rstest-bdd`'s own dev-dependencies do — to have the whole tree terminated. It
stays opt-in so fixture crates that depend on this crate do not compile
`process-wrap` inside the timed tests it protects.

Callers that treat a child's output only as a report may opt into a per-stream
cap with `run_bounded_with_timeout_and_output_limit`. The default helpers keep
the whole stream, because callers such as the feature-rebuild harness parse
Cargo JSON to locate a test executable and cannot recover a discarded record.

#### Completion and tree termination are separate guarantees

`run_bounded_with_timeout` returns when the *leader* exits, not when its tree
empties. Three mechanisms keep those facts apart.

- Completion is the leader's own exit status, read from the child beneath the
  `process-wrap` wrapper. `process-wrap` 10 reports a Windows job-object child
  as running until every process in the job has exited, so trusting the
  wrapper's completion rule would let a descendant that outlives its parent
  turn a finished build into a timeout. Asking the leader's child also avoids a
  Unix path where the wrapper reaps the leader before its inner
  `std::process::Child` can report it.
- Tree termination runs only on the timeout path: `start_kill` signals the Unix
  process group or terminates the Windows job object, and the adapter polls the
  leader for at most `REAP_BOUND`.
- Output collection has a separate bound, `DRAIN_GRACE`.
  [Drain bound](#a-bound-must-bound-its-own-bookkeeping) describes it. The
  grace applies to each stream independently: stdout and stderr are collected
  one after the other. A descendant that keeps one pipe write end open can
  therefore delay the call by up to two grace periods (about four seconds), not
  one, and no longer.

Completion never depends on the Windows job-notification drain.
`Spawned::drain_job_notifications` exists only on Windows, and `wait_bounded`
calls it only when the `nested-cargo-process-tree` feature is enabled: its job
object is the only thing that posts notifications to a completion port. Each
poll runs the drain so a long build cannot grow that queue without bound. A
drain failure is logged as a warning and polling continues, because the drain
is bookkeeping, not the completion signal — the leader's own exit is. The
warning is emitted once per failure transition (a persistent error does not
fill the log at the poll interval) and re-armed by the next successful drain.
Keeping the two apart is what lets `try_wait` stay a pure query over the leader.

On Windows the job object is owned by the `process-wrap` wrapper: it creates
the child suspended, assigns it to the job, and resumes its threads. The
dependency floor is load-bearing. Version 9.1.1 returned a job-creation or
thread-resume error with the child still suspended and never resumed; 10.x
attempts to terminate the child on each of those failure paths instead, and
ignores an error from that termination call, so the cleanup holds when the
termination itself succeeds. Keep the floor unless a later release demonstrably
keeps that cleanup.

The native proof is
`crates/rstest-bdd-harness/tests/nested_cargo_tree_kill_windows.rs`, which has
two tests. Each helper publishes its pid and Win32 creation stamp to a fresh,
exclusively created per-test readiness directory. An observer thread opens
owned process handles for the leader and descendant while the bounded call
runs, rejects a handle whose creation stamp does not match the published one so
a reused pid is never armed for cleanup, and confirms both handles are
unsignalled before the timeout, so an early fixture exit fails instead of
vacuous success. The call and the observer run on worker threads behind an
independent outer bound, so a hung runner under test fails the test itself
rather than waiting on the test runner's watchdog.
`run_bounded_kills_the_descendants_of_a_timed_out_child` starts a leader that
spawns a descendant, confirms both handles are unsignalled before the bound
expires, times the call out, and requires both handles to signal.
`run_bounded_returns_when_a_successful_child_leaves_a_pipe_holding_descendant`
has a leader exit while its descendant keeps the inherited pipes open, and
requires `Ok`, a success status, the output written before the exit, a return
inside the drain bound, and a descendant still alive at that moment. That
second test is what would fail if completion reverted to the wrapper's job-wide
rule. The Unix tests in `nested_cargo_env.rs` remain the behavioural baseline
for the group kill and for the Unix success-with-lingering-descendant path.

### Harness test-support modules

`binary_test_support` and `macrotest_support` compile only with
`rstest-bdd-harness`'s `test-support` feature. The feature also enables the
optional `cargo_metadata` dependency those modules use, so a consumer that does
not enable it does not build `cargo_metadata` through the harness. A crate
whose tests use either module enables the feature on its dev-dependency; the
harness's own self dev-dependency does the same. Neither module is part of the
supported public surface.

### Capability-scoped filesystem access in the nested-Cargo preparation

`nested_cargo::preparation` opens and traverses prepared trees only through
`cap_std::fs::Dir` capabilities. The `preparation/authority` module is the
single place that opens one from an ambient path, and the only place the
operating system's own path resolution is used instead of one directory's; the
component resolver that implements the second role lives in its `resolver`
child module. The shared `preparation::link_target` module resolves a symbolic
link target from the capability that listed the link, for both the input hash
and fingerprint-record inspection:

- `canonical_path` resolves `.`, `..` and symbolic links component by
  component. `Dir::canonicalize` cannot answer this: it refuses an absolute
  link target and any `..` above its own root, both of which occur in fixture
  trees. The link-target resolver uses it for the target of a link that is
  rooted or absolute, whose position is its own and may lie outside the
  directory holding the link — which a capability deliberately refuses to
  follow. A relative link target is resolved from the capability that listed
  the link by `preparation::link_target`, climbing with `Dir::open_parent_dir`
  through this same boundary, so it stays bound to the listed tree if the
  directory's path is renamed or replaced; a target that cannot be bound fails
  rather than falling back to the logical path. A Windows root-relative target
  (`\data\file`) is anchored at the root of the volume containing the link,
  read from the open directory handle by `authority::volume_root` rather than
  from the process's drive or a logical path; the same re-anchoring applies
  when a link chain reaches such a target. Fingerprint record directories
  reached through relative or absolute outward links are inspected with this
  shared resolver, so they are recorded as the baseline recorded them without
  reopening a replaceable path.
- `directory_identity` answers the input walk's cycle check from the open
  directory handle — device and inode on Unix, volume serial number and file
  index through `GetFileInformationByHandle` on Windows, and a canonical path
  only on platforms with neither — so the identity belongs to the tree that was
  read. On macOS cap-primitives 4.0.3 opens directories for reading rather than
  with `O_PATH`, so a searchable but unreadable parent (`--x`) fails with
  `PermissionDenied` where the baseline succeeded; ADR 0043 records this as an
  accepted compatibility limitation, since macOS is not a CI lane here. Linux
  keeps the baseline behaviour through `O_PATH`, pinned by a test.

Every other module names its work below a capability: the stamp is read,
written and removed relative to `Preparation::directory`, the discovery walk
descends with `Dir::open_dir` from the profile it was given, and the input hash
holds one capability per directory it walks. Stamp-directory creation holds a
capability on the directory reached so far: each component is entered or
created through that handle, `..` opens the parent through it, and a symbolic
link is read and resolved from it by `preparation::link_target`. Creation
carries the traversal count across components and into each link's target, so
the whole path keeps the operating system's single `ELOOP` bound, and the
refusal reports the platform's own loop error (`authority::loop_error`, `ELOOP`
on Unix and `ERROR_CANT_RESOLVE_FILENAME` on Windows) rather than a synthetic
error; the Linux regression
`creation_preserves_the_baseline_link_traversal_limit` compares capability
creation with `std::fs::create_dir_all` at and below the bound, including the
raw operating-system code and the kind of the refusal. Refusals for dangling
links and non-directory entries keep the baseline codes too: `AlreadyExists`
for a dangling link and for a final non-directory, `NotADirectory` for a
non-directory with further components, as pinned by the Linux regressions
`create_dir_all_refuses_a_dangling_link_as_the_baseline` and
`create_dir_all_matches_baseline_refusals_for_non_directories`. The stamp read
resolves an outward link the same way from the opened stamp-directory handle; a
link whose target is a directory is resolved to its name below the open parent
rather than opened as a search-only capability, so the read opens that name as
`std::fs::read_to_string` did and reports `EISDIR` for a readable directory
(including one whose mode denies search) and `EACCES` for one whose mode denies
read. A target ending in a `.` component needs search permission on the
directory it follows, so a readable but non-searchable directory spelled
`stamp/.` is `EACCES` while `stamp` alone is `EISDIR`; the resolver records
that final `.` before component decomposition drops it and returns the opened
directory handle so the read of `.` comes from the directory that was checked,
and a rooted target ending in `.` walks from its volume root through the same
resolver. A target ending in `/` keeps the directory requirement through the
read: the named entry is marked as required to be a directory and
`stamp/file.rs` opens its name with the separator still attached, so a
replacement file is refused with `ENOTDIR` while a readable directory opens with
`EISDIR` (including one whose mode denies search) and an unreadable one with
`EACCES`. On Windows an absolute named target is canonicalized at the authority
boundary, which reports whether the path or its final link target ended in a
separator, and `named_rooted` carries that requirement into the named entry so
the read keeps it; the Windows regression
`a_directory_stamp_target_retains_its_requirement_through_the_windows_read`
verifies the stored separator survives, replaces the directory after
resolution, and compares the capability's refusal with
`std::fs::read_to_string`. The Linux regression
`a_stamp_link_to_a_directory_matches_the_baseline_refusal` parameterizes the
directory cases `readable_directory`, `readable_directory_separator`,
`unreadable_directory`, `non_searchable_directory`, `relative_dot`,
`absolute_dot`, `relative_separator`, `absolute_separator` and
`relative_unreadable_separator`, while
`an_outward_stamp_link_to_a_directory_keeps_the_baseline_diagnostic` and
`an_outward_stamp_link_ending_in_dot_keeps_the_baseline_diagnostic` pin the
refusal, `Admission::Unreadable` text and gate refusal against the baseline;
each proves the permission mode is enforced before comparing, with mode `0444`
proved by `PermissionDenied` on a missing name beneath the directory. The Unix
regression
`a_directory_stamp_target_stays_bound_to_its_directory_through_the_read`
parameterizes the `/.` and trailing-separator spellings, replaces the resolved
directory with a regular file holding a matching stamp between resolution and
the read, and checks the replacement is refused. Renaming and replacing the
logical directory after opening therefore cannot redirect creation or
substitute another tree's stamp. A directory target spelled with a final `.` is
searched through its opened handle for every caller, so a record link to a
non-searchable `locked/.` is excluded as `Path::is_dir` excluded it. The check
asks the handle for its own metadata (`.`) rather than for a listing, so a
searchable but unlistable `0111` directory stays a record directory; on Unix
every rooted target walks from its volume root through the same handle walk, so
an absolute target keeps the check. Fresh raw-link resolutions count the link
the caller already read as the first traversal (`authority::link_traversed`),
so a stamp link followed by one fewer than the platform's link limit further
links resolves and one followed by that many reports the loop. The limit is the
baseline's own: `authority::lookup_path` uses the kernel lookup bound (40 on
Linux, 32 on macOS) for `metadata`, `read_to_string` and the input walk's root
entry, and `authority::canonical_path` uses `canonicalize`'s `realpath` bound
(40 on Linux, 33 on macOS). The input walk keeps one budget across the whole
path, as `std::fs::metadata` did: `authority::lookup_path_counting` reports the
links an ancestor path followed, the walk carries that count in `Entry` and
`Walk` state, and the entry's own link and its target continue from it, so
links split between the ancestor path and the final entry are refused past the
lookup bound. The walk binds the count to the capability the resolver reached
(`resolve_parent_counting` and `resolve_dir_counting` return the handle, not a
spelling reopened by name), and the resolver's `..` step resolves from the open
handle through `authority::open_parent_dir`. Each directory component the
resolver opens is opened without following links
(`cap_fs_ext::DirExt::open_dir_nofollow`), so a link that replaces a classified
directory in the open window is discovered by the refused open and followed
through the resolver's own counter instead of being followed by the kernel for
free; both relative and absolute replacement targets are followed through that
counter. The input walk binds its classified directory entries the same way
(`input_hash/walk/entry.rs` opens through `authority::open_dir_nofollow` and
hashes a discovered link as a link), and its classified regular files through
`authority::open_nofollow` so a replacement link is reclassified and counted;
the link-target resolver's `open_child` uses the no-follow open for both
intermediate components and final directories, and stamp-directory creation
opens and reopens missing components without following links too. The requested
final directory (`resolve_dir_counting`) keeps the operating system's
`NotADirectory` on Windows, where a non-directory interior component is still
reported as absence to match `std::fs::canonicalize`. Stamp-directory creation
keeps its caller-owned count. A path that canonicalizes to a filesystem root,
such as a configuration link to `/`, is read through the root's own capability
and keeps the operating system's refusal. On a case-insensitive macOS volume
`canonical_path` returns the supplied component spelling where `realpath` would
return the stored case; ADR 0043 records this as an accepted limitation
alongside the execute-only parent limitation. New filesystem work in this
module follows the same rule rather than opening an ambient path directly. The
compiler probe in `preparation/toolchain.rs` and its `selection.rs` child, and
the working-directory check in `preparation/lifecycle/staged.rs`, ask whether a
path is a file or a directory through `authority::is_dir` and
`authority::is_file`; both are discovery of the compiler or the directory the
child will run in, not access to a prepared tree.

### In-crate test-support re-exports

Shared library test support belongs in `src/test_support.rs`, behind a
`test-support` feature and `#[cfg(any(test, feature = "test-support"))]`. The
crate owns it; in-crate unit tests and same-crate integration tests may use it.
Integration tests re-export it from `tests/support/mod.rs`; scenario glue stays
under `tests/` and composes the support rather than extending it.

`rstest-bdd` reaches its own support through a self dev-dependency so the
feature is enabled for its integration test binaries, following the
`rstest-bdd-harness` pattern above:

```toml
[dev-dependencies]
rstest-bdd = { path = ".", features = ["test-support"] }
```

`rstest-bdd-macros` is an exception because `proc-macro = true` crates cannot
export plain items, so their tests retain `#[path]` source inclusion. Keep the
GPUI `RecordingLayer` local until a second consumer needs it, then promote it
through this pattern.

### Fallible GPUI test boundaries

The `rstest-bdd-macros` scenario code generator owns the private
`adapt_fallible_gpui_boundary` helper. Its scope is limited to fallible
functions generated with the first-party GPUI test policy, for both regular
scenarios and outlines. It changes the generated signature to return `()` and
consumes the scenario result, panicking with a fixed message on `Err`. Unit
scenarios and std or Tokio boundaries must bypass the helper unchanged.

Scenario generators call `generate_test_attrs_with_boundary`, which owns
attribute-policy resolution and returns both the emitted attributes and whether
GPUI owns the outer test boundary. Keep policy resolution inside this helper so
regular and outline generation reuse one result rather than allocating path
segments twice. Callers outside scenario code generation should use the policy
interfaces instead of composing this private result.

The private `finalize_scenario_signature` helper is owned by regular and
outline scenario generation. It composes trait assertions, resolved test
attributes, GPUI boundary adaptation, and underscore-expect tokens while
leaving emission order under caller control. It clones signatures lazily, only
when adaptation requires mutation. Other code-generation paths must not reuse
it unless they share this complete boundary contract.

Compile-pass coverage belongs to the GPUI harness crate because it supplies the
`#[gpui::test]` boundary. Keep the synchronous, asynchronous, and outline
non-`Debug` error cases in the `tests/fixtures_macros` directory of
`rstest-bdd-harness-gpui`: `scenario_fallible_non_debug.rs` and
`scenario_fallible_outline_non_debug.rs`. Register them with that crate's
`macro_compile` test. Runtime coverage in `tests/scenario_macros.rs` must also
execute an `Err` result and assert the fixed boundary panic.

The boundary has a closed, branch-oriented state space: GPUI ownership,
fallible or unit return, synchronous or asynchronous execution, and regular or
outline generation, with direct, explicit-policy, and inferred-harness GPUI
selection. Maintain finite parameterized cases for each decision branch, plus
the compile and runtime fixtures above. Property testing and a full Cartesian
product are unnecessary because repeated combinations reach the same branches,
while randomized `syn` syntax adds no semantic states or useful shrinking
oracle.

### Property tests in the gpui-counter example

The gpui-counter example checks its delta arithmetic with property tests in
`examples/gpui-counter/src/prop_tests.rs`, a `#[cfg(test)]` module declared from
`examples/gpui-counter/src/lib.rs`. The crate requires the workspace
`proptest` development dependency (`proptest.workspace = true` under
`[dev-dependencies]` in `examples/gpui-counter/Cargo.toml`). The tests run with
`cargo test -p gpui-counter` and execute as part of the normal workspace test
suite; `.config/nextest.toml` has no gpui-counter override, so they run under
the default 60 s slow-timeout with no configuration needed.

The property tests verify the `i64` -> `i32` saturation invariant of
`saturate_to_i32`: values above `i32::MAX` saturate to `i32::MAX`, values below
`i32::MIN` saturate to `i32::MIN`, in-range values convert unchanged, and every
result stays inside the `i32` range. The boundary strategies start above
`i32::MAX` and end below `i32::MIN`, so the saturation regions are exercised
densely without relying on random draws landing there; the exact boundary
values are pinned by deterministic cases added in the same change.

### Bulk-migration cookbook reference suite

The user guide's "Bulk-migration cookbook" subsection is backed by a
harness-agnostic reference in the core `rstest-bdd` crate:
`tests/common/bulk_migration_steps.rs` is one shared durable-state step library
that `tests/bulk_migration_cookbook_a.rs` and `_b.rs` each include through a
`#[path]` module and bind to their own feature file under
`tests/features/bulk_migration/`. The binding files carry no step definitions;
that "zero steps in the binding" property is the reuse proof and must be
preserved. A trybuild compile-pass mirror,
`tests/fixtures_macros/scenario_bulk_migration_cookbook.rs`, compile-checks the
same shape and is registered in `run_passing_macro_tests`
(`tests/trybuild_macros.rs`). `step_macros_compile` runs this fixture under
nextest on Linux and macOS; it is skipped only under nextest on Windows, where
the Job Object capture-pipe deadlock applies (see "nextest on Windows: trybuild
deadlock" above), and must instead be validated with plain `cargo test` (or
`cargo llvm-cov test` for coverage).

Doc↔suite parity for this cookbook is guarded by prose, not a checker (the
subsection states "if a snippet drifts, the suite wins"), matching the
third-party harness cookbook convention rather than the doc↔doc parity scripts.
The GPUI durable-handle specialization of the pattern is documented in prose
and remains proven by the `stateful_window` binary above; keep the cookbook's
GPUI snippets bridged to published `gpui 0.3.0` through the
vendored-to-published mapping table, and keep edits near that table and the
`#[serial]`/nextest matrix green under `check_gpui_mapping_table.py` and
`check_serial_nextest_matrix.py`.

## First-party adapter dependency boundary

`rstest-bdd-harness` remains the owner of `HarnessAdapter`, `AttributePolicy`,
`ScenarioRunRequest`, and related base API types. The Tokio and GPUI adapter
crates re-export the subset of that API used by generated scenario code, so
downstream users of first-party adapters do not need to list
`rstest-bdd-harness` directly.

When updating macro code generation, keep this boundary intact:

- canonical Tokio harness and attribute policy paths should use the
  `rstest-bdd-harness-tokio` crate root for generated base API references;
- canonical GPUI harness and attribute policy paths should use the
  `rstest-bdd-harness-gpui` crate root for generated base API references;
- custom harnesses and custom attribute policies should continue to use the
  direct `rstest-bdd-harness` crate path and therefore require that dependency
  in the consuming crate.

## Binary lookup in integration tests

`crates/cargo-bdd/tests/cli.rs` resolves the `cargo-bdd` binary with
`env!("CARGO_BIN_EXE_cargo-bdd")`. Cargo builds a package's binary targets
before running its integration tests and exports that path, so a timed test
cannot start a late build. `examples/todo-cli/tests/cli.rs` likewise uses
`assert_cmd::cargo::cargo_bin_cmd!`, which reads the same compile-time path.

`rstest_bdd_harness::binary_test_support::locate_or_build_binary` remains
available for callers that cannot rely on `CARGO_BIN_EXE_<name>`: it first asks
`assert_cmd`, then resolves the expected debug binary path and builds it if it
is absent. The CLI fixture path does not use it.

The private `cli_child_environment` helper in `crates/cargo-bdd/tests/cli.rs`
supplies the workspace `target/` directory as the fallback for CLI fixture
builds, so repeated builds share compiled artefacts. It composes the shared
`nested_cargo::env_from_vars` environment filtering with this CLI-specific
target policy; keep the helper private to the CLI test module. An inherited
`CARGO_TARGET_DIR` takes precedence, including the coverage target directory
used by `cargo llvm-cov`.

That precedence is covered behaviourally, not just through the private
environment map. `crates/cargo-bdd/tests/nested_target/mod.rs` covers it with
three tests and two means. Two of them ask `cargo metadata` — through the same
environment map the fixture build receives — which directory that build would
use, and compare it against the expected one: the caller's directory when
`CARGO_TARGET_DIR` is inherited, the workspace `target/` when it is absent.
That is a positive witness: it answers without compiling anything, so raising
the inherited case costs no build time, and it does not depend on a build's
refusal text, which is not the same on every platform. A further test pins the
link `cargo metadata` cannot reach: it inspects the `CARGO_TARGET_DIR` the
`cargo-bdd` process would be started with, because that process is what spawns
the nested build and could replace an inherited value first. It never runs the
command it inspects, since observing such a replacement in the nested build's
output would mean building into a directory other than the shared warm workspace
`target/`, which forces a full cold rebuild of the fixture graph. The
absent-target case makes the same two observations: the directory
`cargo metadata` names, and the `CARGO_TARGET_DIR` the process would be started
with. It builds nothing, because a build into the workspace `target/` from
inside the test is a cold build under the test's time limit; the prepared CLI
tests show that `cargo bdd steps` works. All three tests drive the helper with
an explicit variable snapshot rather than the process environment, so a
`CARGO_TARGET_DIR` set by the test runner or a coverage job cannot displace the
branch under test.

### `binary_test_support` API reference

The module compiles only with the harness's `test-support` feature, which also
enables the optional `cargo_metadata` dependency it uses.

```rust
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rstest_bdd_harness::binary_test_support::{BinaryLocateError, BinaryName};

/// Returns the expected debug binary path for `binary_name` given a target
/// directory root. Pure computation: no I/O.
pub fn binary_path_in_target_dir(
    target_directory: &Path,
    binary_name: BinaryName<'_>,
) -> PathBuf;

/// Resolves the workspace target directory by running `cargo metadata`.
/// Performs I/O: spawns a `cargo metadata` subprocess.
pub fn target_directory_for_manifest(
    manifest_path: &Path,
) -> Result<PathBuf, cargo_metadata::Error>;

/// Locates `binary_name` or builds it if absent; returns a ready `Command`.
/// On failure, returns [`BinaryLocateError`] so callers can match on kind
/// (metadata, spawn, build output, or missing binary).
pub fn locate_or_build_binary(
    manifest_path: &Path,
    workspace_root: &Path,
    binary_name: BinaryName<'_>,
) -> Result<Command, BinaryLocateError>;

/// Builds `binary_name` via `cargo build --bin <name>` in `workspace_root`.
/// Returns the captured `Output`; returns `Err` only when the subprocess
/// cannot be spawned.
pub fn build_binary(
    workspace_root: &Path,
    binary_name: BinaryName<'_>,
) -> std::io::Result<Output>;
```

**Usage example** (illustrative; the CLI tests use `CARGO_BIN_EXE_cargo-bdd`):

```rust
use assert_cmd::Command;

fn locate_or_build_cargo_bdd_command() -> Result<Command> {
    let root = workspace_root();
    locate_or_build_binary(
        &root.join("Cargo.toml"),
        &root,
        BinaryName::new("cargo-bdd"),
    )
    .map(Command::from_std)
    .map_err(|e| eyre::eyre!(e))
}
```

The module is `#[doc(hidden)]` and is not part of the public crates.io API. Do
not use it outside test helpers.

## Macro implementation: fixture classification and normalization

Fixture name normalization happens during macro expansion, before generated
wrappers ask the runtime context for fixture values. This keeps scenario-side
fixture registration and step-side fixture lookup on the same key scheme, so an
implicit parameter such as `_world` registers and resolves as `world`, while
`__world` resolves as `_world`.

The helper `normalize_param_name()` owns that rule. Use it whenever macro code
derives a fixture key from a Rust parameter name without an explicit override.
Keeping the rule centralized avoids one side of macro expansion stripping a
leading underscore while another side keeps it.

Step wrapper argument classification enters through
`classify_fixture_or_step()`, the terminal classifier in the pipeline. It
strips any `#[from(...)]` attribute in place — rejecting a duplicate `#[from]`
and the `#[from = ...]` name-value form — and threads a `ClassificationContext`
(the mutable `extracted` results and remaining `placeholders` accumulators) into
`classify_by_placeholder_match()`. That helper first checks whether the
argument maps to a step placeholder. If it does not, the argument is classified
as a fixture. For implicit fixture arguments, it records the normalized fixture
name, so the generated wrapper asks for the same key that scenario fixture
registration produced.

Explicit `#[from(...)]` names are authoritative and bypass normalization. Use
that escape hatch when the intended fixture name starts with an underscore or
otherwise differs from the Rust parameter name. When the classifier must build
a new identifier for a normalized implicit fixture name, preserve the original
parameter span so diagnostics still point at the user-written parameter.

### Scenario fixture binding

Scenario signatures bind fixture arguments in two phases.
`bind_wildcard_fixtures()` first rewrites a `_` pattern to the synthetic
identifier `__rstest_bdd_fixture_{n}` when `#[from(...)]` supplies the fixture
source, and rejects a wildcard without `#[from(...)]` or a pattern that is
neither an identifier nor a wildcard. `extract_function_fixtures()` then reads
the bound signature without mutating it and derives the fixture names, prelude,
inserts, and postlude. Both `#[scenario]` and `scenarios!` call the functions
in that order; never call the extractor on an unbound signature.

`scenarios!` assembles signatures in
`crates/rstest-bdd-macros/src/macros/scenarios/test_generation/signature.rs`.
`ScenarioSignature` carries the signature, return kind, fixture setup, and
effective runtime. `build_scenario_signature` applies `bind_wildcard_fixtures`
first and then extracts fixtures from the immutable signature;
`resolve_test_ident` returns a reserved identifier when the reservation pass
supplied one, and otherwise derives and deduplicates the name. Do not reorder
those stages or extract fixtures from an unbound signature.

### Rule-owned scenario selection and naming

`crates/rstest-bdd-macros/src/parsing/feature/scenario_view.rs` is the single
flattened selection source. `iter_scenarios` yields feature-level cases first
in source order, then each rule's cases in rule and source order, pairing each
scenario with its owning rule. `scenario_at` and `scenario_count` index the
same sequence. `#[scenario]` `index` and `name` selection and `scenarios!`
iteration must go through this view; do not read `Feature::scenarios` or
`Feature::rules` directly.

`crates/rstest-bdd-macros/src/macros/scenarios/naming.rs` derives generated
identifiers. Rule-owned names are `{feature_stem}_{rule}_{scenario}`;
feature-level names keep their existing form. Because one `used_names` set
spans the whole expansion, the reservation pass runs before any rule-owned name
is assigned: every tag-eligible feature-level name across all discovered files
is reserved first, so a rule-owned name can only take a numeric suffix and
cannot rename an existing feature-level test.

### Wrapper argument model

The wrapper generator keeps extracted parameters in the ordered `Arg` enum. Its
`as_fixture()` and `as_step()` methods expose borrowed, typed views without
requiring later stages to re-match the enum. `ExtractedArgs` provides the
corresponding iterators for fixture and step arguments. An `Arg::Step` records
the placeholder name claimed during classification; wrapper preparation uses
that name to select the placeholder's capture position and type hint, while the
ordered argument list still fixes the call order. `Arg::as_step()` is therefore
no longer a `const fn`: exposing the claimed placeholder as `&str` derefs an
owned `String`, and `String::deref` is not a constant operation.

Wrapper-local bindings pair those views with generated identifiers. In
particular, `BoundFixtureArg` carries a `FixtureArg` and its binding, while
`BoundStepArg` carries a `StepArg` and its binding. The same pattern is used
for struct, data-table, and doc-string arguments. Keeping the binding metadata
next to the typed view lets code generation pass the correct argument kind to
each declaration and parser.

The production `arguments::bind_arguments` helper owns the ordered traversal
that partitions extracted arguments and their generated bindings. Its tests
also use a private generic `bind_arguments` helper for the shared binding-count
check and zip, map, and collect sequence. The public test helpers remain
type-specific: `bind_args` calls `Arg::as_step()` and builds `BoundStepArg`,
while `bind_fixture_args` calls `Arg::as_fixture()` and builds
`BoundFixtureArg`. Their separate panic messages are part of the focused test
diagnostics and should remain at those type-specific boundaries.

Two modules split the step-argument parsing out of `arguments/mod.rs`. The
`arguments::placeholder_binding` module owns `PlaceholderSite` and
`resolve_site`; `resolve_site` turns a claimed placeholder name into its
capture index and type hint by a borrowed search over the pattern-ordered
names, so declaration order never selects a capture. The
`arguments::step_arg_parses` module owns parse generation through
`StepArgSources`, `PlaceholderMetadata`, `StepArgParseInputs`,
`StepArgParseResult`, `build_step_arg_parses` and `gen_step_parses`; it reports
errors for an unresolved claimed placeholder, a missing capture, and excess
arguments. To let `step_arg_parses` reuse the single-argument emitter,
`step_parse.rs` now exposes `ArgParseContext` and `gen_single_step_parse` at
`pub(crate)` rather than `pub(super)`; keep that visibility only as wide as the
sibling-module reuse requires.

Generated wrappers must also submit typed fixture requirement metadata for
runtime missing-fixture diagnostics. Keep `Step::fixtures` as the public
name-only compatibility field, and publish `FixtureRequirement { name, ty }`
through the hidden `StepFixtureRequirements` inventory sidecar whenever macro
code knows the requested Rust type. Manual `step!` registrations without that
sidecar remain valid and report `<unknown>` as the requested fixture type.

### Generated-wrapper Tokio bridge

`rstest-bdd` owns the hidden `__rstest_bdd_tokio` re-export of its Tokio
runtime dependency. Generated async step wrappers in `rstest-bdd-macros` are
its only permitted call-sites: they use the bridge to detect an active runtime,
build a current-thread fallback runtime, and create a `LocalSet`. Downstream
step code must not reference the bridge directly or depend on a particular
Tokio crate name.

The bridge composes only from macro-generated wrappers through the resolved
`rstest_bdd` crate path; it is not a general runtime facade and must not be
re-exported by harnesses or custom adapters. Keeping Tokio as an `rstest-bdd`
runtime dependency gives generated code one stable, hygienic source-level path
regardless of how a downstream crate names, re-exports, or otherwise obtains
Tokio. Although marked `#[doc(hidden)]`, changing or removing this bridge is a
breaking change for existing async-step macro expansions.

### Generated-wrapper step-return bridge

`rstest-bdd` owns the hidden `step_return` bridge that selects whether an
unhinted non-unit step return is a concrete `Result<T, E>` or an ordinary
payload. Generated wrappers in `rstest-bdd-macros` are its only permitted
call-sites: they probe the returned value, call the sealed normalizer by path,
and pass the original value exactly once. Downstream step code must not invoke,
implement, or re-export the bridge.

The bridge's regression coverage uses existing test-only development
dependencies: `anyhow` in `rstest-bdd` exercises the real `anyhow::Result`
surface, while `insta` in `rstest-bdd` and `rstest-bdd-macros` pins the emitted
dispatch tokens. Neither dependency is part of the production dependency graph.
Run the runtime dispatch table and emission snapshot with:

```bash
cargo test -p rstest-bdd --test step_return_dispatch
cargo test -p rstest-bdd-macros --lib \
  codegen::wrapper::emit::call_expr::tests
```

Refresh the macro snapshot deliberately by prefixing the second command with
`INSTA_UPDATE=always`, then review the changed snapshot before committing it.

The bridge composes only from macro-generated wrappers through the resolved
`rstest_bdd` crate path. The inherent `Result` selector and blanket value trait
must retain their shared by-value method name; that method-resolution
precedence is what recognizes aliases without caller-trait interference. Keep
wrappers around `Result` values opaque, and keep nested `Result` and
`impl Trait` returns on the explicit-hint path. Although marked
`#[doc(hidden)]`, changing or removing this bridge is a breaking change for
existing step macro expansions.

The bridge also carries the returned-skip marker. `StepSkipProbe<'a, T>` is a
borrowing probe whose inherent method applies only to `Result<T, StepError>`;
the blanket `StepSkipPayload` implementation answers "not a skip" for every
other return shape. `StepReturnOutcome` exposes the resulting decision as
`Continue`, `Failure`, or `Skip`. Keep the probe's inherent method on that
concrete shape and keep both probe traits' methods taking `self` by value: a
by-value caller trait is resolved before an inherent method taking `&self`, so
an `&self` receiver would let caller code intercept skip classification.
Generated wrappers do not call the probe directly; they invoke the
`__rstest_bdd_skip_payload!` macro, which defines a hygienic local probe and
fallback. The probe's inherent method wins for a skip even under a caller
blanket trait; a blanket trait makes non-skip shapes ambiguous at compile time
instead of silently classifying them. `tests/skip_probe_caller_trait.rs`
exercises the skip shape through a generated wrapper under a blanket trait, and
the `step_return` module's `compile_fail` examples pin the ambiguous plain
value and unrelated error shapes.

`StepError::Skipped { message }` and `rstest_bdd::skipped(reason)` are the
author-facing form of that marker. They add no `Any`, `'static`, `Send`, or
`Error` bound to step error types. Generated wrappers map the variant to
`StepExecution::Skipped` before failure classification, so
`runner/outcome/failure.rs` never treats it as a failure. The parser-neutral
runner applies the same mapping, which is why the matrix and the generated
scenario loop agree.

### Shared scenario-token assembly

The private `ScenarioTestConfig` trait in
`crates/rstest-bdd-macros/src/codegen/scenario/runtime/mod.rs` is the shared
pipeline for regular scenarios and scenario outlines. `TestTokensConfig` owns
one processed step set; `OutlineTestTokensConfig` owns the per-Examples-row
sets. Both implementations expose the common metadata and select their own
`CodeComponents` implementation.

`assemble_test_tokens_with_context` owns the common assembly sequence: it
materializes the context iterators, creates scenario literals, wraps the user
block for its return and async semantics, and selects the harness or
non-harness assembly path. Keep behaviour shared here when it applies to both
scenario shapes.

`ComponentConfig` and `CodeComponents` carry the `skip_unless` precondition
binding and a steps declaration for the rejection branch. The binding is
evaluated once per generated test, including each outline row, before the
generated fixture prelude and any harness adapter. A rejected precondition
enters the shared skip handler and returns before the fixture prelude; the
later skip state is initialized to `None` and is not populated by the
precondition. In a harness scenario the assembler emits the binding and branch
before `HarnessAdapter::run`, so a rejected precondition never constructs the
adapter. The step loop stays guarded when a precondition exists.

`ScenarioTokenInputs` carries the resolved tag literals and the
`CasePolicyLiterals` policy into both the plain and the harness assembly, so
the two paths cannot be called with a mismatched policy. `CasePolicyLiterals`
distinguishes one shared tag set from one per surviving Examples row, and
`generate_case_policy` turns it into the per-case arrays plus the bindings that
select them by `__rstest_bdd_case_idx`. Its `allow_expr` re-expresses the
selected skip decision where the bindings are not yet in scope, which is what
lets the precondition branch record the row's own policy. Keep the tag union in
the parser: the runtime selects a precomputed set and never merges tags.

`ExampleTable::cases()` in `crates/rstest-bdd-macros/src/parsing/examples.rs`
is the single source of the dense compact case order. Case attributes, the
runtime step arrays, the per-row `CaseMetadata`, and the diagnostic example
pairs derived through `ExampleTable::cases_with_names()` and
`format_example_pairs` all iterate this compact order; `CaseMetadata` is
re-exported from `codegen::scenario::runtime`. `cases_with_names()` yields the
same sequence with each row's rendered display name, and `format_example_pairs`
renders one row's cells as `header = "value"` pairs in header order with Rust
debug escaping. Blank separator rows are omitted, and the hidden
`__rstest_bdd_case_idx` selects the surviving row whose metadata the runtime
uses.

`generate_test_tokens<P, I, Q>(config: &impl ScenarioTestConfig, …)` is the
single generic entry point, dispatched through the `ScenarioTestConfig` trait
rather than through per-shape functions. Keep outline-specific row substitution
and case-index handling in the outline path, and keep regular-step processing
in the regular path; do not widen the private trait into a public configuration
API merely to make those shapes look identical. The `reject_async_harness`
check runs once in `generate_scenario_code`, before the shape dispatch, so an
`async fn` combined with `harness` is rejected for regular scenarios and
scenario outlines alike.

#### Failure-context rendering

`codegen/scenario/runtime/generators/failure_context.rs` owns the private
`__rstest_bdd_failure_context` helper emitted inside every generated deferred
step-failure panic. The generator receives the optional rule name, the per-case
example pairs, and whether the outline case index exists; the regular and
outline loop generators pass their step-source pairs to it only inside the
failure branch. `StepSource` and `ParsedStep.source` in
`crates/rstest-bdd-macros/src/parsing/feature/mod.rs` carry the authored
keyword and the one-based source line from Gherkin; `line: None` means no
usable position was recorded, and the generator omits the `at` line rather than
inventing one. `step_to_tokens` records the same substituted executor text in
`ProcessedStepTokens::step_sources` as an `(authored keyword, executed text)`
pair, so diagnostics cannot disagree with the executed step.
`format_example_pairs` in `crates/rstest-bdd-macros/src/parsing/examples.rs`
renders a retained row's header/value pairs in header order. The helper
resolves the five `failure-context-*` Fluent ids through the resolved
`rstest_bdd` crate path and the active localization loader. Keep the `at`
location as one argument so Fluent's direction markers wrap the clickable
`path:line` pair together, and keep the helper out of the skip and
`fail_on_skipped` paths, which retain their existing `at` suffix.

When roadmap 13.2.1 moves generated scenarios to the shared runner, the runner's
`ScenarioOutcome::terminal_source()` and failed invocation index can supply
the location for the `at` line and the failing step selection, so the macro
frontend will not need to carry `step_lines` forever. The authored keyword and
the Examples values still belong to the Gherkin frontend: they are not present
in the parser-neutral runtime error, and a frontend must keep supplying them,
together with the scenario and rule names, when rendering this block.

### Row-tag child matrix

The per-row tag tests run their generated cases in child processes so the
libtest outcome, not only the token helpers, proves each case binds the
intended Examples row. `crates/rstest-bdd/tests/common/row_tag_child_matrix.rs`
owns the shared runner: it sets `RSTEST_BDD_ROW_TAG_MATRIX`, runs one filtered
child at a time through `run_bounded_with_timeout_and_output_limit` with a 32
KiB per-stream cap, and asserts the status, the full result lines, and the
selected case count. Each test binary supplies its own filters and full case
names.

`RSTEST_BDD_ROW_TAG_MATRIX` is set only in those children. Ordinary discovery
must see it unset and keep skipping steps inert, so an ambient
`RSTEST_BDD_FAIL_ON_SKIPPED=1` cannot turn the parent suite red. A test that
needs the collector or the fail-on-skipped override in-process enables the
thread-local `MatrixMarkerGuard` on its own thread instead of changing
process-wide state for other tests.

A forced-failure case fails either because the row policy forced it or because
a harness assertion panicked after the caught panic. Both read as `FAILED`, so
`RowTagHarness` writes `__RSTEST_BDD_ROW_TAG_ASSERTIONS_PASSED__: <scenario>`
to stderr only after every assertion passes, immediately before it resumes the
expected panic. Each `ChildCase` declares the scenario names it expects markers
for, and the parent requires exactly one marker per expected failure. The
marker goes to stderr because libtest writes `test <name> ...` followed by a
space and no newline; a stdout marker would split the expected result line.

### Canonical scenario codegen helpers

Three helpers are the canonical seam between the two scenario shapes. A change
that makes the shapes agree, or that alters how a step or an item is emitted,
belongs in one of these helpers rather than in a shape function.

- **Ownership.** `step_to_tokens` and `ProcessedStepTokens` live in
  `crates/rstest-bdd-macros/src/codegen/scenario/helpers/steps.rs` and are
  module-private. `ProcessedStepTokens` is the return type of `process_steps`
  and `process_steps_substituted`; its `keyword_tokens`, `values`,
  `docstrings`, and `tables` fields feed the executor, while `step_sources`
  holds one `(authored keyword, executed text)` pair per step for failure
  diagnostics. `scenario_metadata` and `emit_scenario_test` live in
  `crates/rstest-bdd-macros/src/codegen/scenario/emit.rs` and are `pub(super)`.
  All three are scoped to the scenario codegen layer; none is part of a public
  or crate-wide API.
- **Permitted call-sites.** `step_to_tokens` may be called only from
  `process_steps_with_context`, which serves both `process_steps` and
  `process_steps_substituted`. `scenario_metadata` and `emit_scenario_test` may
  be called only from `generate_scenario_code`; the shape-specific
  `assemble_regular_scenario` and `assemble_outline_scenario` functions return a
  `ScenarioItem` and must not emit the item themselves. New callers must
  delegate to these helpers rather than reimplement the literals or the
  `quote!` block.
- **Composition rules.** `step_to_tokens` takes `None` for a regular scenario,
  which uses the parsed step verbatim, and `Some(&SubstitutionContext)` for an
  outline row, which substitutes declared Examples references first. It returns
  the step's executor token set and its `(authored keyword, executed text)`
  source pair; `process_steps` and `process_steps_substituted` return the
  corresponding `ProcessedStepTokens` with `step_sources` populated. The two
  assembly paths differ only in their step processing, their case attributes,
  and whether the signature gains the hidden
  `#[case] __rstest_bdd_case_idx: usize` parameter; the item envelope and its
  attribute order are fixed by `emit_scenario_test`.

The shapes are pinned by
`crates/rstest-bdd-macros/src/codegen/scenario/tests/step_tokens.rs` (the
value, docstring, and table token shapes shared by both processors) and
`crates/rstest-bdd-macros/src/codegen/scenario/tests/assembly_snapshot.rs` (an
`insta` snapshot of the fully assembled regular and outline items).

### Outline case naming and row records

Naming policy is private to the macro crate and separate from token emission,
so a row's label and its `#[case::<label>(...)]` rendering can change
independently. These seams are internal; the crate stores them as `pub(crate)`.

- **Ownership.** `OutlineRow` in
  `crates/rstest-bdd-macros/src/parsing/examples.rs` owns one data row: its
  `cells`, its merged `tags`, and its `case_name` (an `Option<String>`, `None`
  only for an all-empty row). `new` builds it, `tags()` exposes the inherited
  tags, and `as_case()` yields `(label, cells)` for a retained row and `None`
  otherwise. A row's cells, tags, and label must stay together in one record so
  tag filtering cannot separate a row from its name.
  `ExampleTable::retain_rows_by_tags` lives beside it and keeps whole records.
- **Label allocation.** `CaseNamer` and `is_rust_keyword` live in
  `crates/rstest-bdd-macros/src/parsing/case_names.rs` and
  `crates/rstest-bdd-macros/src/utils/ident.rs`. `CaseNamer` joins the
  sanitized Examples block name and first cell, then applies the internal
  sanitization and collision rules: a leading digit gains `v_`, a Rust or
  edition-2024 keyword gains a trailing `_`, an empty result becomes `row`, and
  repeats gain `_2`, `_3`. `CaseNamer` remembers the next suffix per base label
  so duplicate-heavy tables allocate in linear time, while the global `used`
  set still catches a label such as `same_3` that another row took first. Keep
  those rules in that module only; `is_rust_keyword` stays a
  behaviour-preserving extraction from `sanitize_ident`'s catalogue.
- **Validation.** `validate_row_width` in
  `crates/rstest-bdd-macros/src/validation/examples.rs` replaces
  `flatten_and_validate_rows`; it validates one row against the header width
  and reports the same header-inclusive source row number.
- **Invariants.** Labels are allocated before tag filtering, so a surviving row
  keeps its suffix. An all-empty row consumes no label.
  `codegen/scenario/mod.rs` builds the substituted step array and
  `codegen/scenario/helpers/case_attrs.rs` emits the case attributes from the
  same `OutlineRow::as_case` iterator, so the hidden `__rstest_bdd_case_idx`
  index and the step array refer to the same row after the empty-row exclusion;
  keep both call sites on that one iterator.

### Scenario Outline reference matching

`rstest_bdd_patterns::find_outline_placeholders` in
`crates/rstest-bdd-patterns/src/outline.rs` is the single source of truth for
which `<name>` tokens a Scenario Outline substitutes. It returns byte ranges
and header indices for tokens whose interior exactly equals a declared Examples
header; every other angle-bracket sequence is literal text. Its scope is
outline content only: Rust step-definition captures use the `{name}` grammar in
the same crate and have a different contract, so do not route step-pattern
parsing through this matcher.

The macro renderer in
`crates/rstest-bdd-macros/src/codegen/scenario/helpers/steps.rs` copies the
source spans between matches and appends the matched row values once. Never
rescan rendered output: a value such as `<second>` must reach the step
verbatim. The language server's `scenario_outline` diagnostics call the same
matcher to decide which declared headers are surplus, which keeps editor
warnings and macro behaviour aligned.

## Canonical macro-argument parsing: `set_once_arg` and `combined_conflict_error`

Macro argument parsers share `set_once_arg` so duplicate arguments produce one
consistent diagnostic. Scenario selector conflicts use
`combined_conflict_error` to preserve both argument spans while presenting the
new selector before the existing selector.

- **Ownership:** `set_once_arg` lives in
  `crates/rstest-bdd-macros/src/macros/args.rs` and is the single source of
  truth for set-once argument parsing. `combined_conflict_error` is private to
  `crates/rstest-bdd-macros/src/macros/scenario/args/selector.rs`.
- **Permitted call-sites:**
  `crates/rstest-bdd-macros/src/macros/scenario/args.rs` and
  `crates/rstest-bdd-macros/src/macros/scenarios/macro_args/mod.rs` call
  `set_once_arg`; only `selector_conflict_error` in
  `crates/rstest-bdd-macros/src/macros/scenario/args/selector.rs` calls
  `combined_conflict_error`. `#[scenario]`'s `attributes` argument instead
  carries its `attributes` keyword span into `set_attribute_selection` in
  `crates/rstest-bdd-macros/src/macros/scenario/args.rs`, so a duplicate is
  reported on the repeated keyword rather than the end of the input. New
  callers must delegate rather than reimplement, and must not add wrapper
  aliases that reintroduce duplication.
- **Composition rules:** `set_once_arg` derives its span from the `ParseStream`
  cursor and emits ``"duplicate `{label}` argument"``. Call
  `combined_conflict_error` once per branch with the selector kinds swapped:
  the newly parsed selector supplies the primary diagnostic and span, and the
  previously recorded selector is combined second. It must always combine two
  spans.

Behaviour is pinned by the exact-message unit tests in
`crates/rstest-bdd-macros/src/macros/scenario/args/tests.rs` and
`crates/rstest-bdd-macros/src/macros/scenarios/macro_args/tests/mod.rs`, and by
the `scenario_name_and_index` and `scenario_index_and_name` trybuild fixtures
under `crates/rstest-bdd/tests/fixtures_macros/`, whose snapshots pin both
conflict messages and spans in both argument orders.

## Shared bounded DocString source utility: `rstest_bdd_patterns::docstring`

`gherkin` 0.16 exposes the dedented DocString text but no byte span, so both
the procedural macros and the language server derive the block's source
position from the parsed AST. The shared utility owns that decision once:

- `step_search`, `step_search_in_sequence` and `step_searches` derive each
  step's half-open search range from the pinned `gherkin` spans: the range
  starts at `step.span.end` (at the end of the step line, before its line
  ending) and ends at the first of the next step's `span.start` in the same
  sequence, the attached table's `span.start`, the owning scenario's first
  `Examples` `span.start` (via `scenario_step_limit`), the owning container's
  `span.end`, or the source length.
- `locate(source, search)` resumes at the first line start after an interior
  `search.start`, skips only blank and `#` comment lines, requires the first
  other line to open a DocString (`"""` or ```` ``` ````), and looks for the
  matching closing fence only inside `search`. It returns the fence family,
  opener and closer token ranges, raw content range, complete block, opening
  indentation, opening suffix and an optional legacy annotation range, all in
  original-source byte coordinates. The closing rule mirrors the pinned
  `gherkin` 0.16 grammar: the first occurrence of the same fence after the
  opener closes the block, even after body text (`body"""`) or on the opener
  line (`"""json"""`), provided the rest of that line is spaces or tabs, an
  optional `#` comment and a line ending or the source end; a fence inside a
  blank or comment line is body text. Because `nl_eof()` consumes spaces or
  tabs without a line ending, a closing tail of only spaces or tabs at a
  mid-source range end is also complete: the next step, table or `Examples:`
  keyword may start on the closing line, and a tag list after the separating
  space (before `Examples:`, a following scenario or a rule) does too; the
  block ends at that follower. A later fence is never recovered after an
  invalid candidate (`DocStringScanError::InvalidClosingFence`), and a range
  that ends before any matching fence, or inside its comment or directly after
  the fence, is `DocStringScanError::MissingClosingFence`, never a search into
  a later step. `content` is the raw body between the opening and closing fence
  runs — the exact slice `gherkin` passes to `textwrap::dedent`, including the
  opening suffix, the newline after the opener and the closing line's
  indentation — and `block` runs from the opening line's start to the end of
  the closing line's body, excluding its line ending (or to the range end when
  a same-line follower starts there). A same-line form such as `"""json"""` is
  content with no annotation. The scanner looks ahead for a comment only
  strictly before the supplied range end, and skips a leading space/tab run in
  one step so the scan stays linear.
- `splice_removals(source, ranges)` removes annotation ranges and returns
  `None` for an empty list, an out-of-bounds, inverted or
  non-character-boundary range, an overlap, or a removal total exceeding the
  source. Every byte outside the removed ranges is copied unchanged, including
  line endings (LF or CRLF).
- The arithmetic kernel `docstring::kernel` (`clamp_to`, `range_bounds`,
  `ranges_disjoint`, `spliced_len`) is imported by the Verus proof root
  `verus/docstring_location/main.rs` and verified there. `make lint` runs
  `scripts/check_docstring_kernel_bridge.py`, which pins the import and the
  exact `verus_spec` contracts; `make verus` verifies the root; and
  `make verus-negative` checks its negative controls N0–N3, each a seeded fault
  rejected at a named region (`verus/docstring_location/negative/`). See
  [Proof inventory](#proof-inventory) for the kernel's invariants and the
  controls. The bridge check does not run Verus, so a kernel-body change can
  invalidate the proof while the check still passes.

**Ownership:** the utility lives in `crates/rstest-bdd-patterns/src/docstring/`
and is exported from `rstest_bdd_patterns::docstring`. It has no `gherkin`,
runtime, Serde or filesystem dependency beyond the read-only AST types it
accepts.

**Permitted call-sites:** the macro feature loader
(`crates/rstest-bdd-macros/src/parsing/feature/docstring.rs`) and the language
server feature indexer
(`crates/rstest-bdd-server/src/indexing/feature/mod.rs`). Both call it with the
step-bounded range; do not add a second fence scanner.

**Composition rules:** locate against the source snapshot that was parsed and
report ranges in that snapshot's coordinates. The macro loader parses the
original source once and rewrites only when an annotation is removed, so
ordinary features parse once. The server keeps `IndexedDocstring.value` as the
`gherkin`-parsed value and reports the block span excluding the closing line's
line ending.

## Docstring media-type normalization: `rewrite_source_if_needed`

`gherkin` 0.16 keeps a media type written after the opening docstring delimiter
(`"""json`, ```` ```application/json ````) as the first content line, at column
zero, so its dedent usually removes little or nothing. The loader reads the
source through the shared bounded reader under `FEATURE_SOURCE_LIMITS` (an
inclusive raw cap of 1 MiB, with no normalized ceiling) and appends a terminal
line feed in place with `ensure_feature_terminal_lf`, keeping the authored
length for diagnostics over the original source. It calls
`parsing::feature::docstring::rewrite_source_if_needed` with the feature it has
already parsed: the shared `rstest_bdd_patterns::docstring` locator finds the
annotation range within each step's AST-derived search range, and
`docstring::splice_removals` removes only those bytes from one buffer. An
ordinary feature with no annotation keeps the first parse and allocates no
rewritten buffer; an annotated feature parses once more. The rewritten source
goes to the loader's own `Feature::parse`, and the final parse sees the same
input as a bare docstring and applies its own dedent to the original body
whitespace, so an annotated docstring is byte-identical to the same docstring
with a bare delimiter. The rewrite cannot repair invalid Gherkin: a rejection
during the leading parse is returned unchanged, before any line is rewritten.
The `strip_media_type_from_source` helper parses and rewrites in one call for
tests; it is compiled only under `cfg(test)`.

- **Ownership:** the loader-side adapter lives in
  `crates/rstest-bdd-macros/src/parsing/feature/docstring.rs`; fence
  recognition, annotation grammar, bounded location and splicing are owned by
  `crates/rstest-bdd-patterns/src/docstring/`. The adapter module is private to
  `parsing::feature`, and the test-only `strip_media_type_from_source` helper
  mirrors the rewrite for the table-driven tests.
- **Permitted call-sites:** only `parse_and_load_feature` in
  `crates/rstest-bdd-macros/src/parsing/feature/mod.rs` calls the rewrite, once
  per feature source before deciding whether to parse again. The cache entry
  `FeatureEntry` stores the parsed source snapshot and `Arc<Feature>` together,
  so a cache hit reuses both without parsing or rereading; a source that was
  rewritten stores the rewritten snapshot its spans refer to. Every consumer of
  `ParsedStep::docstring` therefore sees the parser's bare-delimiter result; do
  not re-normalize parsed docstrings in codegen or validation modules.
- **Composition rules:** normalize the source, not the parsed value. The
  parser has already emptied whitespace-only lines whose content influenced its
  dedent prefix, so a second dedent cannot recover them. Only a multiline
  opener is rewritten; a same-line docstring such as `"""json"""` is content
  and is left unchanged. When no opener is annotated, no second source buffer
  or second parse is allocated.
- **Fallibility:** `rewrite_source_if_needed` returns
  `Result<Option<String>, StripError>`: `Ok(None)` means nothing to rewrite,
  and the caller keeps its first parse. `StripError` distinguishes a parse
  error, a bounded-scan error inside a step's range, an AST/source mismatch (a
  step the AST reports as carrying a DocString whose range is out of bounds or
  holds no opener), and a refused splice; `parse_and_load_feature` reports
  every variant through `docstring_diagnostic` as a compile error naming the
  feature path. The leading parse's `gherkin::ParseError` and the second
  parse's error are both mapped by `parse_and_load_feature` to the feature-path
  diagnostic after giving the Examples validator the original authored source
  when `compile-time-validation` is enabled, so the more specific diagnostic
  still wins; without that feature the parser error is reported directly.
- **Removal condition:** delete the module and its call site once the pinned
  `gherkin` release parses media-type annotations itself. Do not extend the
  token grammar without first checking whether upstream has adopted it.

Behaviour is pinned by the parameterized cases and `proptest` properties in
`crates/rstest-bdd-macros/src/parsing/feature/docstring/tests.rs`, by the
behavioural test `crates/rstest-bdd/tests/docstring_media_type.rs`, and by the
`docstring_media_type` trybuild fixture under
`crates/rstest-bdd/tests/fixtures_macros/`. The loader diagnostics are pinned
by the compile-fail fixtures `scenario_parse_error`, `scenario_invalid_utf8` and
`scenario_malformed_examples_docstring` in the same directory.

### Feature-loader read path

`parse_and_load_feature` resolves the requested path with
`std::fs::canonicalize` when one exists, then reads the source through
`read_feature_source`. That helper opens the resolved file's parent directory
as a `cap_std::fs_utf8::Dir` capability, opens the file name through it, and
reads it with the shared bounded reader in `rstest_bdd_patterns::source` under
`FEATURE_SOURCE_LIMITS` (an inclusive raw cap of 1 MiB, no normalized ceiling).
The reader retries `Interrupted`, reads through a fixed scratch buffer limited
to the remaining raw budget, and requires an observed zero-byte read while the
source is stable before accepting the complete source; appending data after
that observation is outside the admitted revision, and completion is not an
atomic filesystem snapshot. Over the cap, malformed UTF-8, and I/O failures are
distinct `AdmissionError` values; the loader never parses a truncated prefix.

Resolution happens before the parent capability is chosen: a feature symlink
whose target lies outside the link's own directory remains readable, because
the capability is opened on the target's directory. The requested path is kept
for diagnostics regardless. Read failures are mapped through `read_diagnostic`
and parse failures through `parse_diagnostic`; both name the requested feature
path, and `parse_diagnostic` runs the Examples validation over the original
authored source (before the synthetic terminal line feed) when
`compile-time-validation` is enabled.

The loader no longer calls `Feature::parse_path`. It appends the synthetic
terminal `\n` in place when absent before the first `Feature::parse`, so the
parser never allocates a newline copy, and it keeps the authored length so
diagnostics and Examples validation observe the original text. `cache.rs` owns
the shared `Arc<Feature>` cache. `lookup_cached_feature` takes only the read
lock and never mutates the cache; `parse_and_load_feature` calls the explicit
`register_feature_aliases` command after a hit or a parse, which inserts any
missing canonical and requested keys and reports the inserted count. Both
aliases therefore share one AST allocation without a lookup writing to the
cache. `parse_and_load_feature` orchestrates `ResolvedFeaturePath::resolve`,
`validate_feature_file_exists`, `read_feature_source_for`,
`parse_feature_source`, and alias registration as named units.

## Staged `#[scenario]` expansion

`#[scenario]` expansion is staged like the `scenarios!` path's
`generate_scenario_test`: `try_scenario` in
`crates/rstest-bdd-macros/src/macros/scenario/mod.rs` is an orchestrator, and
each concern lives in a named stage in
`crates/rstest-bdd-macros/src/macros/scenario/expansion.rs`.

- **Ownership:** `try_scenario` in `mod.rs` owns the stage order.
  `expansion.rs` owns the stage implementations and the `ScenarioExpansion`
  data holder. The holder is populated by direct assignment and is not a
  builder. Selection and diagnostic rules stay in `selection.rs`,
  `diagnostics.rs`, and `return_kind.rs`; the stages call those helpers rather
  than restating them. `callable.rs` owns the callable-mode checks: the async
  signature, parameter, and test-wrapper attribute rejections in
  `validate_callable`, and the outline rejection in `reject_callable_outline`.
  `scenario_allows_skip` lives in `codegen/scenario/skip.rs`; the `#[scenario]`
  and `scenarios!` expansion boundaries, `codegen/scenario/emit.rs`, and the
  codegen tests call it for `@allow_skipped` eligibility.
- **Attribute selection:** `AttributeSelection` in
  `crates/rstest-bdd-macros/src/macros/scenario/args/attributes.rs` replaces
  the former `Option<syn::Path>` representation and has three states: `Omitted`,
  `Policy(syn::Path)` for `attributes = path`, and `Callable { span }` for
  `attributes = []`. `ScenarioArgs::attributes` uses this type, and the
  `policy_path()`, `is_callable()`, and `span()` accessors expose the policy
  path, the callable opt-in, and the diagnostic span.
  `parse_attribute_selection` consumes the `attributes` keyword span so the
  non-empty-list diagnostic and the callable state share the same
  cross-platform anchor.
- **Permitted call sites:** `try_scenario` is the only *production* caller of
  the stages. It calls them in the order return kind and runtime,
  `validate_callable` (before selection), selection, `reject_callable_outline`
  (after selection, before `validate_selected_scenario`), validation, adapter
  diagnostics, fixture setup, warning emission, codegen, and tracking. Stage
  unit tests call them directly to exercise one stage in isolation.
  `generate_scenario` and `tracking_item` are the module's code-generation
  entry points; no other module reimplements their work.
- **Composition rules:** stages return `proc_macro2::TokenStream` errors so
  unit tests can exercise them outside an active expansion. Staged *errors*
  cross back to `proc_macro::TokenStream` through `into_macro_tokens`; a stage
  must not add its own conversion. The successful `quote!` output is converted
  once with `proc_macro::TokenStream::from`. The `ScenarioConfig`,
  `generate_scenario_code`, and `feature_tracking_item` signatures are shared
  contracts. `ScenarioConfig` carries an `is_callable: bool` field so the code
  generator can suppress every generated test attribute and the GPUI return
  adaptation for callable emission while keeping the shared runner; ordinary
  emission sets it to `false`.
- **Error fidelity:** stages must keep the existing helper calls, messages, and
  spans. A stage that rewraps or respans a diagnostic breaks the exact-match
  `scenario_*.stderr` snapshots.

Behaviour is pinned by the stage unit tests in
`crates/rstest-bdd-macros/src/macros/scenario/expansion/tests.rs` and by the
trybuild fixtures under `crates/rstest-bdd/tests/fixtures_macros/`.

## Assertion vocabulary: `googletest`, `pretty_assertions`, and `insta`

This workspace's test suites use three assertion tools, each for a distinct
job. A failing assertion should say what property was being checked and what
was actually wrong, not merely that two opaque values differed.

`googletest` matchers are the default for structural assertions. Reach for
`assert_that!` (fatal), `expect_that!` (non-fatal; requires the test to be
marked `#[gtest]`), or `verify_that!` (returns `googletest::Result` and
composes with `?`). `matches_pattern!` asserts on an enum variant and its
fields at once, naming the variant and the offending field where
`assert!(matches!(...))` reports only `assertion failed`.
`err(displays_as(contains_substring(...)))` asserts that a `Result` is an `Err`
whose rendered message mentions a phrase, and prints the real diagnostic on
failure. `elements_are!` covers ordered container assertions,
`unordered_elements_are!` where order is not part of the contract, and `len`,
`is_empty`, `contains`, and `each` cover the obvious cases.

Composing with `rstest` requires the alias, not the primary attribute name:
`rstest` recognizes a following test attribute only when it is named `test`, so
write `#[googletest::test]` rather than `#[gtest]`, and put `#[rstest]` first.
Plain `#[gtest]` remains correct for tests that do not use `#[rstest]`.

`pretty_assertions::assert_eq!` is the tool for whole-value equality where a
structural diff is what the reader needs, such as comparing two argument
vectors or generated token streams. Import it per module with
`use pretty_assertions::assert_eq;`, which shadows the `std` macro for that
module only.

`insta` remains the tool for snapshot tests. `googletest` and
`pretty_assertions` are for in-body assertions; snapshots capture multivariant
output. These tools came in with the `#[harness_context]` classifier work
(roadmap 11.2.1); the fixtures there demonstrate the convention.

### The `#[harness_context]` classifier stage

The `#[harness_context]` marker (roadmap 11.2.1) requests the reserved harness
context fixture inside a step. `classify_harness_context()` runs first in the
per-parameter pipeline, before the placeholder short-circuit in `extract_args`,
for a specific reason: a parameter carrying the marker must bind the reserved
fixture key even if its name happens to match a step-pattern placeholder.
Running the classifier after the placeholder test would let the marker leak
into generated code as an unresolved attribute.

The classifier strips the marker, rejects combinations with `#[from]`,
`#[datatable]`, or `#[step_args]` (the `#[step_args]` guard lives in
`classify/step_struct.rs`), and synthesizes the fixture name from the shared
constant `rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE` with the user's parameter
span preserved. The macro crate cannot import that constant from `rstest-bdd`
because the macro crate may not depend on the runtime crate (proc-macro
dependency cycle); `rstest-bdd-policy` exists to hold such cross-cutting
definitions for both sides. The runtime crate re-exports it as
`rstest_bdd::RSTEST_BDD_HARNESS_CONTEXT_FIXTURE`.

All three spellings — the `#[harness_context]` marker, the parameter named
`rstest_bdd_harness_context`, and `#[from(rstest_bdd_harness_context)]` — must
emerge from classification as the same `Arg::Fixture` under
`HARNESS_CONTEXT_FIXTURE`, so they generate byte-identical wrapper code. Both
the classifier unit tests and the wrapper equivalence tests in
`codegen/wrapper/equivalence_tests.rs` pin that identity, and an `insta`
snapshot trips if the emitted shape drifts.

### The harness-extractor classifier stage

Roadmap 12.2.1 adds a second harness-context stage. A step parameter typed
`Harness<T>` or `HarnessMut<T>` requests the reserved harness-context fixture
with a shared or exclusive borrow, so the request is visible in the type rather
than in an attribute. `classify_argument` in `args/extract.rs` owns the
precedence contract recorded as ExecPlan decision D15:

1. Receiver check: `self` is rejected, unchanged.
2. Pattern gate: `syn::Pat::Ident` (with or without `mut` or `ref`) is admitted
   as before. `syn::Pat::Wild` (`_`) is admitted only when stage 4 claims the
   parameter; every other pattern keeps the existing unsupported-pattern error.
3. Opt-out resolution, read without stripping attributes: a bare `#[from]` or
   `#[from(name)]` whose name is not the reserved key is never an extractor and
   continues to stage 5 unchanged. A reference type carrying a reserved-key
   spelling — `#[harness_context] cx: &app::Harness<Ctx>`,
   `#[from(rstest_bdd_harness_context)] cx: &app::Harness<Ctx>`, or the
   parameter named `rstest_bdd_harness_context` — likewise opts out: stage 4
   leaves it to the classifier that owns that spelling, so the marker path
   keeps its legacy meaning and the extractor stage does not reject the
   reference. The owned lookalike boundary is recorded as D40: an owned type
   whose final path segment is `Harness` or `HarnessMut` does not defer, so the
   marker and reserved `#[from]` remain stage-4 diagnostics and the
   parameter-named spelling is an extractor request; migrate an owned foreign
   lookalike with a non-extractor-shaped alias.
4. Extractor stage: when the type, or a reference's referent, is
   extractor-shaped and stage 3 did not defer it, `classify_harness_extractor`
   owns the parameter before the `#[step_args]` classifier can consume it. It
   rejects `#[step_args]`, `#[harness_context]`, `#[datatable]`, and
   `#[from(rstest_bdd_harness_context)]`, a reference to an extractor, a
   placeholder binding, the reserved parameter names `datatable` and
   `docstring`, an explicit `'static` outer lifetime, any non-`'static`
   lifetime (named or `'_`) inside the context type, and an unsized context. On
   success it rewrites only the outer lifetime and pushes `Arg::Fixture` with
   `harness: Some(HarnessRequest)`.
5. The previous pipeline, unchanged: `#[step_args]`, then
   `#[harness_context]`, then the data-table and doc-string classifiers for
   non-placeholder names, then `classify_fixture_or_step`.
6. After the loop, `check_harness_borrows` runs over the whole argument list,
   followed by the existing missing-placeholder check.

The first stage that claims a parameter owns it, and every diagnostic is
spanned at that parameter.

`HarnessRequest` carries the `HarnessAccess` mode and the written `HarnessForm`
(`Extractor`, `Reference`, `MutReference`, or `Owned`). `ParamLabel` replaces
the bare `syn::Ident` in `Arg::Fixture::pat` so each parameter has one
diagnostic label: `Named(ident)` renders as `` `cx` ``, and
`Wildcard { position, span }` renders as `` `_` (parameter 3) ``. The extractor
stage records the context type for wrapper code generation; the marker and
fixture stages call `harness_request_for_type`, so every spelling contributes
an access mode to the conflict check.

`extractor_shape` is owned by
`codegen/wrapper/args/classify/harness_extractor/`. It recognizes a
`syn::Type::Path` with no qualified self whose final segment is exactly
`Harness` or `HarnessMut`, carrying one type argument and at most one lifetime,
and it also recognizes that shape behind a reference so the classifier can
reject it with the targeted message. Its only caller is `classify_argument` in
`extract.rs`, where one call serves both the D15 pattern gate — a wildcard is
admitted only because the shape matched — and the extractor stage. No other
classifier calls it. Keeping the recognizer in one place is what lets the alias
rule be stated once: the macro sees tokens, so an alias or renamed import is
not recognized, and a foreign type that merely has the same final segment is
rejected by the sealed `HarnessView` trait rather than silently mis-bound.

Lifetime rewriting lives in `harness_extractor/lifetimes.rs`. `user_type`
inserts `'_` when the author wrote no outer lifetime, keeps a written `'_` or
named lifetime, and rejects an explicit `'static`; `wrapper_type` always emits
`'_` because the generated wrapper cannot name the author's lifetimes.
`validate_context` rejects any non-`'static` lifetime (named or `'_`) inside
the context type and any syntactically unsized context (`str`, a slice, a trait
object, or `impl Trait`). The context is otherwise emitted verbatim, so a sized
`T: Any` context is the whole supported set.

The runtime side lives in `crates/rstest-bdd/src/context/extractors.rs`.
`Harness<'a, T>` and `HarnessMut<'a, T>` keep `?Sized` so handwritten code can
construct a view over an unsized context, while the step macros accept only
sized contexts. Generated wrappers construct the view through the sealed
`HarnessView` trait's `from_borrow`, never by calling `Harness::new`; the
trait's `#[diagnostic::on_unimplemented]` message names the `#[from(..)]`
opt-out. `Harness::new(&ctx)` and `HarnessMut::new(&mut ctx)` exist for unit
tests that call a step directly. Both types are part of the recorded
`rstest-bdd` public-API surface in `tools/public-api/rstest-bdd.api`; the
`make public-api` gate fails on drift, and a reviewed public-surface change
refreshes the recording with `make update-public-api` (ADR-0040).

`check_harness_borrows` in `codegen/wrapper/args/harness_borrow/mod.rs`
projects the classified arguments with `access_requests`, calls the pure kernel
`kernel::first_harness_conflict(&[Option<HarnessAccess>])`, and renders the
conflict at the `ParamLabel` of the reported parameter. The kernel accepts a
signature exactly when it holds at most one exclusive harness borrow and no
shared borrow alongside it; on failure it reports the earliest incompatible
parameter and the first harness request as
`BorrowConflict { request, earlier }`. The diagnostic names both parameters and
their recorded types.

The kernel file is the verified unit. `verus/harness_borrow/main.rs` imports it
with `#[path]`, and `scripts/check_verus_kernel_bridge.py` (run by `make lint`)
checks that the import names the production kernel, that the single
unconditional `first_harness_conflict` definition carries its `verus_spec`
contract attribute (a duplicate or conditionally compiled definition is
refused), and that the two `cfg(verus_keep_ghost)` type declarations agree. The
bridge check does not run Verus; use `make verus` to validate the proofs. Any
change to `HarnessAccess`, `BorrowConflict`, or the kernel contract must keep
both green.

The `ui_lints` lane carries both a positive and a negative control. The
positive fixture,
`crates/rstest-bdd/tests/ui_lints/src/bin/harness_extractor_lint_clean.rs`,
must be Clippy-clean. The permanent control,
`crates/rstest-bdd/tests/ui_lints/src/bin/harness_extractor_lint_negative_control.rs`,
is a guard-holding by-value view that must fail for
`clippy::needless_pass_by_value`. The runner in
`crates/rstest-bdd/tests/trybuild_macros/lint.rs`,
`run_lint_ui_case_expecting(bin, lint_args, expected_lint)`, runs the same
`ui_clippy_command` the positive cases use and returns an error when Clippy
succeeds or fails without naming the expected lint. That is what prevents a
green lane from being green because the lint never ran.

### Proof inventory

The proof tree has no Cargo manifest, so `make test`, `make lint`, and
`make all` never compile it, and the Verus toolchain never replaces the
workspace's stable channel. The proof and the tests partition the obligations:
Verus owns the pure decision over every sequence length, and the classifier,
code generation, and run-time contract stay covered by tables, snapshots,
compile tests, and behavioural tests.

`make verus` must report zero errors for all proof roots, and each root's
verified-function count is a revision measurement recorded in the ExecPlan's
transcripts: a silent drop means part of the proof stopped being checked. The
roots are named by `VERUS_PROOF_FILE` (`verus/harness_borrow/main.rs`),
`VERUS_DOCSTRING_PROOF_FILE` (`verus/docstring_location/main.rs`),
`VERUS_EXTRA_PROOF_FILES` (`verus/source_admission/main.rs`), and
`VERUS_REPORTING_PROOF_FILE` (`verus/reporting/main.rs`), which
`VERUS_PROOF_FILES` combines for `make verus` and `make verus-trust-audit`.
`VERUS_NEGATIVE_CONTROLS` lists every seeded control root and its named
diagnostic region, and `VERUS_TRUST_ROOTS` is `VERUS_PROOF_FILES` plus each
control root.

### Harness-borrow proof root

- `verus/harness_borrow/main.rs` is the harness-borrow proof root. It imports
  the production kernel with `#[path]` and assembles the modules; the
  verified-function count is measured here.
- `verus/harness_borrow/spec.rs` defines the counting rule, the modelled
  `RefCell` transition system, and the kernel contract. It carries the
  specification behind T1, T4, and T5, and N5 replaces part of it.
- `verus/harness_borrow/kernel_lemmas.rs` holds the count and sequence lemmas
  the kernel body uses. It supports T1, T2, T4, and T5.
- `verus/harness_borrow/model_lemmas.rs` proves fold success and failure,
  prefix closure, and request-boundary uniqueness: T1 and T2. N5's faulty
  transition makes its proof fail.
- `verus/harness_borrow/neutrality_lemmas.rs` proves T3, that ordinary
  parameters are neutral and shift the report by one.
- `verus/harness_borrow/witnesses.rs` instantiates the kernel contract on
  concrete signatures, covering the T5 examples.
- `verus/harness_borrow/negative/` holds six committed roots: five replace one
  item with a seeded fault, and N0 adds a vacuity probe. N0–N5 must each be
  rejected at its named region.
- `verus/source_admission/main.rs` is the second proof root. It imports the
  production admission kernel `crates/rstest-bdd-patterns/src/source/kernel.rs`
  by `#[path]`. `spec.rs` restates the admissible lengths, limits and reader
  transitions; `kernel_lemmas.rs` proves their consequences; `model_lemmas.rs`
  proves a count-and-EOF stream-fold theorem over read events; `witnesses.rs`
  exhibits satisfiable and falsifiable cases; and `negative/` holds four
  controls (N0 vacuity probe over the real proof tree, N1 accepts one byte over
  the inclusive raw limit in `admit_feature_len`, N2 completes a positive read
  without an observed EOF, and N3 saturating addition accepts an overflowing
  count at a maximal raw limit). `scripts/check_source_admission_bridge.py`
  pins the kernel import, the eight unconditional contract attributes, and the
  paired `cfg(verus_keep_ghost)` type declarations. The root and the bridge
  checker do not verify the production reader loop in `source/mod.rs`
  (`observe_reading`, `finish`, UTF-8 decoding, normalized post-decode checks)
  and the fold model counts bytes without modelling their contents; byte
  preservation and reader refinement are recorded as outstanding claims in the
  ExecPlan, with the whole-buffer `proptest` oracle, boundary tests, mutation
  sweeps and code inspection as compensating evidence.

The five properties are:

- T1: the modelled `RefCell` fold succeeds exactly when the counting rule
  accepts the sequence, and its final state reports the counts.
- T2: a failing prefix makes every extension fail, so the earliest failing
  index is unique; the contract's reported request is that index.
- T3: ordinary parameters are neutral; removing them preserves compatibility,
  and inserting one shifts the reported request by exactly one when the
  insertion precedes it.
- T4: the production decision accepts exactly the compatible sequences.
- T5: the reported conflict is the earliest incompatible parameter, names the
  first harness request as its witness, and the pair is itself incompatible.

The six harness-borrow negative controls must each be rejected:

- N0 is a vacuity probe that asserts `false` after using T1–T3, so a passing
  probe would mean the proof context is contradictory.
- N1 makes the count rule permissive.
- N2 compares only adjacent parameters.
- N3 stops at the first exclusive request.
- N4 reports the most recent witness rather than the first.
- N5 makes an exclusive transition succeed while readers are held.

### DocString range and splice proof root

The shared DocString utility's arithmetic kernel
(`crates/rstest-bdd-patterns/src/docstring/kernel.rs`) is the second verified
unit. `verus/docstring_location/main.rs` imports it with `#[path]`, and
`scripts/check_docstring_kernel_bridge.py` (run by `make lint`) pins the
import, the four unconditional `verus_spec` contract attributes on the kernel
functions, and the existence of the specification functions in
`verus/docstring_location/spec.rs`; it does not pin the specification bodies or
run Verus. The bridge check does not run Verus; use `make verus` to validate
the proofs. The kernel decides, without touching bytes, the bounds of a step's
DocString search range (`range_bounds`), whether deletion ranges are valid and
sorted (`ranges_disjoint`), and the output length of a splice that removes them
(`spliced_len`). Its contracts are:

- `range_bounds` returns `start <= end <= source_len`, with `start` the
  clamped step `span.end` and `end` the smallest of the container limit, the
  next step's start, the attached table's start, and `source_len`, raised to
  `start` when those lie behind it. The kernel's `clamp_to` is proved to match
  the independent `spec::clamp_nat`.
- `ranges_disjoint` returns `true` exactly when every pair satisfies
  `start <= end` and each pair starts at or after the previous pair's end
  (`spec::disjoint_spec`).
- `spliced_len` returns `Some(out)` with `out` equal to
  `source_len - removed_total_spec(pairs)`, or `None` when the removal total
  exceeds `source_len`.

`verus/docstring_location/witnesses.rs` instantiates the specification on
concrete inputs, including negative witnesses that an inverted range fails
`pair_starts_after_previous` and an overlapping pair fails
`pair_does_not_overlap`.

None of the kernel functions takes a source text: `ranges_disjoint` checks only
that pairs are ordered and not inverted, and `spliced_len` returns the source
length minus the removal total (or `None` when the total exceeds it). The
postconditions therefore do not establish that a caller's offsets lie inside a
particular source or on UTF-8 character boundaries; `splice_removals` keeps
those checks (range bounds against the source length, character boundaries,
checked slices for the copies) beside the kernel contracts. Byte copying, fence
recognition, scanner progress, and annotation grammar stay outside the proof
and are covered by the property and unit tests in
`crates/rstest-bdd-patterns/src/docstring/` and
`crates/rstest-bdd-server/src/indexing/feature/tests/`.

The DocString proof root has four negative controls in
`verus/docstring_location/negative/`, which must each be rejected:

- N0 is a vacuity probe (`n0_probe.rs`) that asserts `false` after applying a
  specification lemma from `spec.rs`. It probes the proof context for
  inconsistency over the specification, not a kernel function's contract, so it
  is not a mutation of any kernel item.
- N1 replaces the `ranges_disjoint` body with `true` (`n1_kernel.rs`), so
  the overlap check no longer rejects an invalid list; its diagnostic region is
  the `ranges_disjoint` postcondition.
- N2 makes `spliced_len` subtract zero width for every pair (`n2_kernel.rs`),
  so the length contract is wrong; its diagnostic region is the `spliced_len`
  loop invariant, not the postcondition directly.
- N3 makes `range_bounds` ignore the next-step and table starts
  (`n3_kernel.rs`), so the end bound can run past the owning step.

`make verus-negative` runs every control in `VERUS_NEGATIVE_CONTROLS` and uses
`prover-tools verus analyse-log --expect-failure` to require exactly one
failure in the named file and line region. The mapping lives in
`VERUS_NEGATIVE_CONTROLS` in the Makefile, so a control that starts passing
fails the target.

The trust audit is `make verus-trust-audit`. It runs `prover-tools audit trust`
over `VERUS_TRUST_ROOTS` (every proof root and every control root) and requires
zero trusted items. It refuses wildcard imports, so the proof imports each
`vstd` name explicitly, and the kernel declares `HarnessAccess` and
`BorrowConflict` once per configuration branch rather than using
`external_type_specification`, which the audit treats as trust. The bridge
scripts check the two branches and the docstring contracts mechanically.

The other targets are `make install-verus`, which installs the pinned Verus
release and Z3, and `make verus`, which runs every proof file in
`VERUS_PROOF_FILES`. The pins live in `tools/verus/VERSION`,
`tools/verus/SHA256SUMS`, and `tools/rust-prover-tools/REF`. CI runs the same
three proof targets in `.github/workflows/proofs.yml`; that workflow is not a
required check, because a path-filtered workflow that does not run reports no
status.

## Shared policy crate (`rstest-bdd-policy`)

The workspace owns policy type definitions in `rstest-bdd-policy`.[^1] That
crate is the single source of truth for `RuntimeMode`, `TestAttributeHint`, and
their helper behaviour inside this workspace.

`rstest-bdd` re-exports both shared policy types from the runtime API to
preserve its public contract.[^2]

```rust
pub use rstest_bdd_policy::{RuntimeMode, TestAttributeHint};
```

The re-export lives in
[`crates/rstest-bdd/src/execution/mod.rs`](../crates/rstest-bdd/src/execution/mod.rs),
so downstream users can continue to depend on
`rstest_bdd::execution::{RuntimeMode, TestAttributeHint}` without importing the
policy crate directly.

The macro layer imports both policy types directly from
`rstest_bdd_policy`;[^3] it does not define local duplicates of those enums.
Keep this boundary intact to avoid drift between macro parsing decisions and
runtime execution behaviour.

Add new shared policy types in `rstest-bdd-policy` when a type must be used by
both the runtime and macro crates. Keep type definitions local to the crate
that uses them when sharing is not needed.

Regression tests enforce this boundary:

- Runtime re-export assertions.[^4]
- Macro import assertions.[^5]

Shared first-party path constants also live in `rstest-bdd-policy` so macro
parsing, harness adapters, and documentation can agree on canonical policy
locations:

- `STD_HARNESS_PATH`
- `TOKIO_HARNESS_PATH`
- `GPUI_HARNESS_PATH`
- `DEFAULT_ATTRIBUTE_POLICY_PATH`
- `TOKIO_ATTRIBUTE_POLICY_PATH`
- `GPUI_ATTRIBUTE_POLICY_PATH`

Use `resolve_test_attribute_hint_for_policy_path()` when macro arguments name
an attribute-policy plugin path directly. Use
`resolve_test_attribute_hint_for_harness_path()` when `attributes = …` is
omitted and a first-party harness path should imply its default
`TestAttributeHint`. Both helpers deliberately require exact first-party paths;
unknown third-party paths and paths with extra components return `None`, so
external harnesses must still opt in with an explicit attribute policy.

The architectural rationale explains this decision and its consequences.[^6]

[^1]: ../crates/rstest-bdd-policy
[^2]: ../crates/rstest-bdd/src/execution/mod.rs
[^3]: ../crates/rstest-bdd-macros/src/macros/scenarios/macro_args/mod.rs
[^4]: ../crates/rstest-bdd/src/execution/tests.rs
[^5]: ../crates/rstest-bdd-macros/src/macros/scenarios/macro_args/tests/mod.rs
[^6]: adrs/adr-0004-policy-crate.md

## Internal test infrastructure

The async semantic behaviour tests use a shared support module at
`crates/rstest-bdd/tests/common/async_semantic_behaviour_support.rs`. Use the
helpers and types below when writing or extending semantic tests; do not access
`TEST_STATE` directly.

### Constants

Table: Async semantic behaviour support module constants

| Constant              | Value / purpose                                                                                                                                                    |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `FEATURE_PATH`        | Relative path (from `CARGO_MANIFEST_DIR`) to the async semantic behaviour feature file. Pass to `assert_feature_path_suffix` and as `ScenarioRef::feature_suffix`. |
| `SKIP_SCENARIO_NAME`  | Canonical name of the skip-propagation scenario. Use wherever a scenario name is required for that scenario.                                                       |
| `ERROR_SCENARIO_NAME` | Canonical name of the error-propagation scenario. Use wherever a scenario name is required for that scenario.                                                      |

### Parameter structs

Prefer struct-literal syntax at call sites so that each field is labelled.

#### `ScenarioRef<'a>`

Bundles the two string fields that identify a scenario in assertion helpers.

```rust
ScenarioRef {
    name:           ERROR_SCENARIO_NAME,
    feature_suffix: FEATURE_PATH,
}
```

Fields: `name: &'a str`, `feature_suffix: &'a str`.

#### `StepRef<'a>`

Bundles the four string fields that identify a step in failure-context
assertions.

```rust
StepRef {
    keyword:       "When",
    text:          "a step fails with an error",
    function_name: "step_that_fails",
    handler_error: "deliberate failure",
}
```

Fields: `keyword: &'a str`, `text: &'a str`, `function_name: &'a str`,
`handler_error: &'a str`.

#### `BypassedStepQuery<'a>` *(requires `diagnostics` feature)*

Bundles the four fields needed to look up a bypassed-step record in the
diagnostics registry dump.

Fields: `scenario_name: &'a str`, `scenario_line: u32`, `step_pattern: &'a str`,
`reason: &'a str`.

### Helper types

#### `SemanticValue(i32)`

Newtype wrapper for an integer fixture value. Used to verify that async step
handlers can return a value that is injected as a fixture into subsequent steps.

#### `CleanupProbe`

A zero-size marker struct whose `Drop` implementation increments the per-thread
`cleanup_drops` counter. Inject it as a fixture and call
`reset_cleanup_drops()` before the scenario under test, then assert
`cleanup_drops() == 1` after it completes (or after `catch_unwind` returns for
failure paths).

### Assertion helpers

#### `assert_feature_path_suffix(actual, expected_suffix)`

Asserts that `actual` ends with `expected_suffix` using `Path::ends_with`.
Panics with a descriptive message on mismatch.

#### `assert_handler_failure_context(message, ScenarioRef, StepRef)`

Normalizes `message` (converts backslashes to forward slashes, strips Unicode
directional marks) and asserts it matches a regex covering the step keyword,
step text, function name, handler error, feature path suffix, and scenario
name. Panics on regex compile failure or mismatch.

#### `assert_bypassed_step_recorded(BypassedStepQuery)` *(requires `diagnostics` feature)*

Dumps the diagnostics registry, parses it as JSON, and asserts that
`bypassed_steps` contains an entry matching all four fields of the query.
Panics if no matching entry is found.

### Event utilities

Table: Per-thread event log helpers for semantic behaviour tests

| Function                           | Purpose                                                                           |
| ---------------------------------- | --------------------------------------------------------------------------------- |
| `clear_events()`                   | Resets the per-thread event log. Call at the start of any test that reads events. |
| `push_event(event)`                | Appends a string to the per-thread event log. Call from within step handlers.     |
| `snapshot_events() -> Vec<String>` | Returns a clone of the current event log without clearing it.                     |

### Cleanup utilities

Table: Per-thread cleanup-probe drop counter helpers

| Function                   | Purpose                                                                          |
| -------------------------- | -------------------------------------------------------------------------------- |
| `reset_cleanup_drops()`    | Resets the per-thread drop counter to zero. Call before the scenario under test. |
| `cleanup_drops() -> usize` | Returns the number of times `CleanupProbe` has been dropped in this thread.      |

### Line-number utility

#### `scenario_line(scenario_name) -> u32`

Reads `FEATURE_PATH` relative to `CARGO_MANIFEST_DIR`, scans for a `Scenario:`
or `Scenario Outline:` heading whose name matches `scenario_name`, and returns
the 1-based line number. Panics if the scenario is not found. Use this instead
of hard-coded line numbers so that tests remain valid when the feature file is
edited.

### Thread-local state and test isolation

All mutable state (`events`, `cleanup_drops`) is held in a single
`thread_local! { RefCell<TestState> }`. State is per-thread and does not leak
between concurrently running threads. Any test that reads from or writes to
shared state must:

1. Call `clear_events()` and/or `reset_cleanup_drops()` at the start.
2. Be annotated with `#[serial]` to prevent interleaving with other
   tests on the same thread pool.

## Implementing a HarnessAdapter

### Overview

`HarnessAdapter::run` returns `HarnessResult<T>`, which is an alias for
`Result<T, HarnessError>`. Earlier versions returned `T` directly. The new
return type is a breaking change that makes harness initialization failures
explicit instead of forcing harness implementations to panic. This closes issue
`#443`.

Custom harnesses should thread harness-specific state through
`HarnessAdapter::Context`. Use `()` when no context is needed; otherwise,
choose a concrete context type, construct it inside `run`, and pass it to
`ScenarioRunRequest::run(context)`. Step functions request the harness context
with the reserved fixture key `rstest_bdd_harness_context`, for example
`#[from(rstest_bdd_harness_context)] context: &MyHarnessContext`.
`rstest_bdd_harness_tokio::TokioTestContext` shows the first-party Tokio
pattern: `TokioHarness` sets `type Context = TokioTestContext`, captures the
active runtime handle, and passes that per-scenario context to the runner.

### Blocking and awaited run modes

A `ScenarioRunRequest` carries one scenario body, and the harness chooses how
it is driven. `request.run(context)` drives it on the current thread;
`request.run_async(context)` returns a future for the harness to await on its
own executor. The runner reports the choice to the body as a `RunMode`, and the
generated body uses it to select each step's synchronous or native async handler
([ADR-0033](adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md)).

- A harness with no async runtime calls `run`. `StdHarness` and `GpuiHarness`
  do this.
- A harness that owns an async runtime awaits `run_async`. `TokioHarness` does
  this inside its `LocalSet`. The future is not `Send`, so it must be awaited
  on the thread that received the request.
- A harness must not wait for tasks the scenario detached. `TokioHarness` runs
  one `yield_now` tick after the body returns and stops there.
- A harness that drops the future from `run_async` before it completes
  abandons the scenario. The scenario is then not recorded as passed, because a
  harness-driven body reports completion as its last act. The harness has no
  scenario value to return, so it must report the failure itself.
- `run` panics if an async body suspends, because nothing would resume it. A
  handwritten body built with `ScenarioRunner::new_async` must therefore
  complete without suspending when it receives `RunMode::Blocking`. Query the
  mode with `RunMode::is_async` rather than matching on it.

In `rstest-bdd-macros`, three types under `codegen/scenario/runtime` own the
selection, and new scenario shapes must reuse them rather than branch on
`is_async` or on the presence of a harness directly:

- `StepDriver` (`driver.rs`) selects the step executor for a scenario and is
  the only place that decides between the blocking, awaited, and
  harness-selected executors. It also decides, through `PassRecording`, whether
  the report guard records a pass when it is dropped or only once the body has
  completed.
- `StepCall` (`generators/step_loop.rs`) describes the call a step loop makes.
  The regular and outline loop generators both take one, so neither can call a
  different executor from the other.
- `BlockPlacement` (`body.rs`) describes where the scenario function's block is
  placed, and keeps it in a synchronous closure inside a harness-driven body.

### Return-type contract

`Ok(value)` carries the scenario outcome produced by the runner. If the
scenario itself returns a `Result`, that scenario-level result is nested inside
the `Ok` arm:

```rust
HarnessResult<Result<(), StepError>>
```

`Err(HarnessError::RuntimeBuildFailed(_))` is reserved for harness
infrastructure failures, such as failing to construct a Tokio runtime before
the scenario can run.

### Migration guidance

Existing `HarnessAdapter` implementations should make the following changes:

- Change the `run` return type to `HarnessResult<T>`.
- Wrap previously direct return values in `Ok(...)`.
- Replace `panic!` on runtime-build failure with
  `Err(HarnessError::RuntimeBuildFailed(err))`. Prefer mapping the build error
  and using `?` where possible:

  ```rust
  let runtime = tokio::runtime::Builder::new_current_thread()
      .enable_all()
      .build()
      .map_err(HarnessError::RuntimeBuildFailed)?;
  ```

- For unit-context harnesses, switch from `request.run(())` to
  `request.run_without_context()`.

### Test-site guidance

Generated tests unwrap harness execution with:

```rust
unwrap_or_else(|err| panic!("harness failed to initialize scenario: {err}"))
```

Use the same pattern in handwritten tests instead of bare `.unwrap()`. This
keeps the concrete `HarnessError` visible in the panic message when a harness
cannot initialize its infrastructure.

### Staging: `copy_dir_tree` and missing destination parent chains

`trybuild_staging::copy_dir_tree(src, dst)` creates any missing parent
directories in the `dst` path before copying, so callers do not need to
pre-create the destination tree. For example, if `dst` is `tmp/a/b/c` and only
`tmp` exists, `copy_dir_tree` creates `tmp/a/b/c` and then copies the contents
of `src` into it.

To prevent accidental self-copies, `copy_dir_tree` resolves the canonical paths
of `src` and `dst` before copying and rejects any call where the resolved `src`
equals `dst`, `src` starts with `dst`, or `dst` starts with `src`. This check
is performed even when `dst` does not yet exist: the function walks up to the
nearest existing ancestor of `dst`, canonicalizes that ancestor, and re-appends
the missing tail components to obtain the resolved destination. This means that
paths such as `<src>/missing/../other` that traverse back into the source tree
through a not-yet-existing intermediate segment are still detected and rejected
with `io::ErrorKind::InvalidInput`.

### First-party policy path constants and resolver helpers

The `rstest-bdd-policy` crate exposes path constants and two resolver functions
that map a type-path to a `TestAttributeHint`.

#### Canonical lookup pattern

`FIRST_PARTY_ADAPTER_HINTS` in `crates/rstest-bdd-policy/src/lib.rs` is the
single source of truth for first-party adapter hints. The `rstest-bdd-policy`
crate owns that triple table and its generic resolver.

External call-sites may use only `resolve_test_attribute_hint_for_policy_path`
and `resolve_test_attribute_hint_for_harness_path`. The triple table and
generic resolver remain private to `rstest-bdd-policy`.

Add a first-party adapter in three places:

1. Add one `(harness path, policy path, hint)` row to
   `FIRST_PARTY_ADAPTER_HINTS` in `crates/rstest-bdd-policy/src/lib.rs`.
2. Add a `CrateSpec` in `crates/rstest-bdd-macros/src/codegen/mod.rs` whose
   `hint_path` is `Some(<HARNESS_PATH>)`, and include that specification in the
   list searched by `first_party_adapter_spec`.
3. Extend `AdapterRoots` in
   `crates/rstest-bdd-macros/src/codegen/policy_diagnostics/classify.rs` to
   read the new package's resolved root: widen its `answers` array and read the
   new answer in both `read` and `read_or_absent`. Without that wiring, a
   renamed or bare-imported adapter path is not recognized through the
   fallback; the classifier returns `SlotClass::Foreign` for it, so no evidence
   warning is emitted. Combining that harness with
   `runtime = "tokio-current-thread"` still emits `E002`.

`CrateSpec.hint_path` records the canonical harness path rather than the hint
itself. `first_party_adapter_attribute_hint` passes that path to
`resolve_test_attribute_hint_for_harness_path`, so canonical, imported, and
renamed adapter roots all read the same table.

Do not add a parallel hint table in a consuming crate, because that would
reintroduce the drift risk addressed by ADR-004. The removed drift-guard test
is unnecessary because both lookups agree by construction;
`resolves_attribute_policy_paths` and `resolves_harness_paths` pin the public
resolver behaviour, and the Tokio and GPUI cases of
`a_renamed_dependency_is_recognized_through_its_root` cover the renamed-root
fallback for each adapter.

#### Path constants

The following `&[&str]` constants identify the known first-party harness and
attribute-policy types:

Table: Path constants used for first-party policy and harness lookups

| Constant                        | Path segments                                          |
| ------------------------------- | ------------------------------------------------------ |
| `STD_HARNESS_PATH`              | `["rstest_bdd_harness", "StdHarness"]`                 |
| `TOKIO_HARNESS_PATH`            | `["rstest_bdd_harness_tokio", "TokioHarness"]`         |
| `GPUI_HARNESS_PATH`             | `["rstest_bdd_harness_gpui", "GpuiHarness"]`           |
| `DEFAULT_ATTRIBUTE_POLICY_PATH` | `["rstest_bdd_harness", "DefaultAttributePolicy"]`     |
| `TOKIO_ATTRIBUTE_POLICY_PATH`   | `["rstest_bdd_harness_tokio", "TokioAttributePolicy"]` |
| `GPUI_ATTRIBUTE_POLICY_PATH`    | `["rstest_bdd_harness_gpui", "GpuiAttributePolicy"]`   |

Use these constants wherever a first-party path must be compared or matched; do
not inline the string slices, as the constants are the canonical source of
truth and may be updated in future releases.

#### Resolver functions

Table: Resolver functions mapping a type path to a `TestAttributeHint`

| Function                                                                                   | Use                                                                                                                                                                                                          |
| ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `resolve_test_attribute_hint_for_policy_path(path: &[&str]) -> Option<TestAttributeHint>`  | Returns the hint for a known first-party attribute-policy type path. Returns `None` for any path that is not an exact match for a known first-party policy path. Do not use this function for harness paths. |
| `resolve_test_attribute_hint_for_harness_path(path: &[&str]) -> Option<TestAttributeHint>` | Returns the hint for a known first-party harness type path. Returns `None` for any path that is not an exact match for a known first-party harness path.                                                     |

Both functions require exact matches against first-party paths. Paths with
wrong prefixes, extra segments, or partial matches all return `None`. Use
`resolve_test_attribute_hint_for_harness_path` when the call site has a harness
type path; use `resolve_test_attribute_hint_for_policy_path` when it has an
attribute-policy type path.

#### Policy diagnostics

The accepted toolchain and ownership contract for this boundary is recorded in
[ADR-0017](adrs/adr-0017-toolchain-aware-adapter-fallback-diagnostics.md), and
the evidence rule, code set, and fix-convergence lemma are recorded in
[ADR-0029](adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md).

`codegen::policy_diagnostics` is the only emitter of harness and
attribute-policy diagnostics. It owns path classification, the finding model
and its messages, and both channels. Its `requests` submodule owns the request
shapes the constructors accept: `ScenarioRequest`, `ScenariosRequest`,
`ScenarioFacts`, and `UserAttributes`. Two further pieces have a single owner
each. `selected_hint`, re-exported from the module, is the only implementation
of ADR-0008 precedence; code generation calls it too, so a diagnostic can never
describe a precedence different from the one the generated test used. The
`classify` submodule is the only path classifier. Its entry points,
`classify_harness_path` and `classify_policy_path`, take an injected
`CrateResolver` rather than reading Cargo state directly, so tests reach the
renamed-dependency and unresolvable branches without a real manifest. Both
return `Result<SlotClass, ResolveError>`. `AdapterRoots` collects both root
answers once, the recognition predicates are pure over them, and evidence
classification performs one further fallible read (`is_direct_dependency`). An
unreadable manifest is reported rather than folded into "not recognized".

`codegen::rstest` owns the consumer-resolved path the macro emits:
`RstestResolution::read` reads the consuming crate's `rstest` dependency
through the same injected `CrateResolver`, so renamed, missing, and unreadable
answers are testable without a manifest. `SharedPolicyDiagnostics` stores the
answer beside the adapter resolutions, and `ScenarioConfig` generation reads it
back, so one read per expansion produces every generated test's attribute.
`AttributePolicy`, `TestAttribute`, and their canonical values stay untouched:
the policy layer describes what an adapter expects, and the macro substitutes
the consumer's actual root.

Keep each helper single-purpose by preserving that split. Classification turns
one supplied `syn::Path` into a `SlotClass` or a `ResolveError`; the model
decides findings from the classified inputs; the renderer turns findings into
channel-neutral warnings using the `CanonicalRoots` the boundary already
computed, so it performs no Cargo I/O; and the emitters carry them.

##### Permitted call sites

Diagnostics leave a boundary through two queries and one command, and no
generated scenario calls any of them: `errors()` returns the errors without
emitting anything, so the caller decides whether they apply, `warning_tokens()`
returns the stable marker tokens, and `emit_native_warnings()` is the
side-effecting nightly command. A boundary calls the command once, and only
after its own last fallible step has succeeded, so a rejection is never
accompanied by a warning.

The pair may be reached from exactly two places, the two expansion boundaries:

- `try_scenario` in `crates/rstest-bdd-macros/src/macros/scenario/mod.rs`,
  which delegates the resolution and emission stages to
  `crates/rstest-bdd-macros/src/macros/scenario/expansion.rs`, and
- `expand_scenarios_tokens` in
  `crates/rstest-bdd-macros/src/macros/scenarios/mod.rs`.

Direct code generation never emits. Where `codegen::scenario` needs the paths a
caller supplied, it uses `SharedPolicyDiagnostics::resolve_api`, which resolves
the harness and attribute-policy API paths, and the `rstest` root, without
producing findings.

Scenario generation beneath a boundary must never re-resolve or re-emit: on
nightly the emission is a side-effecting `.emit()` call, so a second one would
duplicate the warning rather than be collapsed.

##### Composition

`SharedPolicyDiagnostics` composes each boundary's work. The value carries the
two `HarnessApiResolution`s and the resolved `RstestResolution` that generated
code consumes and, separately, the classified inputs and decided findings that
diagnostics consume. They are separate because `scenarios!` classifies the
*explicit* `harness` argument but generates against the path the runtime alias
supplies.

Three constructors cover the permitted uses:

- `for_scenario(ScenarioRequest)` resolves a `#[scenario]` expansion.
- `for_scenarios(ScenariosRequest)` resolves a `scenarios!` expansion.
  `effective_harness` is the path the generated tests run against, which the
  deprecated `runtime` alias supplies when the user wrote no harness;
  classification deliberately uses the explicit `harness` instead, because an
  alias is not a supplied harness.
- `resolve_api(harness, attributes)` resolves API paths only, for direct code
  generation. Such a value carries no findings, which is truthful: no boundary
  diagnosed it. It stays total on an unreadable manifest, because the boundary
  reports that failure and produces no code.

Each constructor has a `_with` form that takes an injected resolver, which is
how the failure-path tests reach `ResolveError` without a broken manifest.

`scenarios!` builds the value once before iterating the discovered scenarios
and threads it through `ScenarioConfig`, so a feature directory holding many
scenarios still reports one diagnostic per supplied path rather than one per
generated test.

`SharedPolicyDiagnostics::without_attribute_inference` is the callable-emission
suppression. `#[scenario(..., attributes = [])]` emits no test attribute, so
the builder clears `needs_rstest` and removes the attribute-inference findings:
W002 (`missing_attribute_policy`), W003 (`conflicting_frameworks`), and E001
(`missing_executor`). Manifest failures and harness-path findings (W001 and the
harness-path evidence behind W002) remain: an unreadable Cargo manifest still
suppresses every channel, and a non-canonical `harness` path still changes the
API types generated against. `policy_errors()` renders the missing-`rstest`
error only when `needs_rstest` is set, so clearing that flag in callable mode
keeps a crate without a direct `rstest` dependency building. The callable
branch lives in `macros/scenario/diagnostics.rs`; a test there proves the
branch is wired and that ordinary emission keeps the inference finding.

##### Errors and warnings

`errors()` is `manifest_error()` followed by `policy_errors()`, and together
with `warning_tokens()` they implement the rule that errors suppress warnings
at a boundary. When any error fires, the boundary returns the errors and emits
nothing: rustc's handling of lints beside a `compile_error!` varies, both error
messages already carry the fix where one applies, and a nightly warning that
has already been printed cannot be withdrawn.

The error classes are decided separately. A manifest failure is never excused
by an empty result, so `scenarios!` checks `manifest_error()` before its
empty-expansion return, while `E001`, `E002`, and `E003` remain decided per
generated test (decision D46). `policy_errors()` reports a missing `rstest`
dependency before the path findings, and an unreadable `rstest` read is folded
into `manifest_error()` so its Cargo cause is preserved rather than reported as
a missing dependency. Warning emission suppresses itself whenever any error
fires, so the invariant does not rest on call order alone. A generated feature
error is handled by the expansion, which checks it before emitting.

##### Packaged-fixture staging

The published-GPUI staging step packages each crate in
`PUBLISHED_GPUI_E2E_PACKAGES` and patches the not-yet-published workspace
crates through `PUBLISHED_GPUI_E2E_PACKAGE_PATCHES`. Cargo resolves a package's
dev-dependencies while it prepares the package, even though they are stripped
from the published manifest, so `rstest-bdd-harness-tokio` is patched there for
resolution. It is also packaged, because the release-contract gate examines the
generated manifest of every package in the `lading.toml` release train even
though the fixture does not depend on it.

##### Channels

On nightly, the boundary calls `proc_macro::Diagnostic::spanned` with
`proc_macro::Level::Warning`, then calls `.emit()`. Stable toolchains receive
the same message through a generated deprecated item because procedural-macro
warnings are not available there. Each code gets its own headline marker name,
because the name is the first thing a user reads in the compiler output. The
stable diagnostic is a warning by default, while `#![deny(deprecated)]`
escalates it to an error. The two channels are mutually exclusive by
construction: on nightly the stable token builder returns nothing, and on
stable the native emitter is a no-op.

`crates/rstest-bdd-macros/build.rs` calls `rustc_version::version_meta()` and
compares its channel with `rustc_version::Channel::Nightly` before setting
`rstest_bdd_nightly`. `crates/rstest-bdd-macros/src/lib.rs` enables
`proc_macro_diagnostic` only for non-test nightly builds. The fixture runners
use `rustversion` attributes in
`crates/rstest-bdd-harness-tokio/tests/macro_compile.rs` and
`crates/rstest-bdd-harness-gpui/tests/macro_compile.rs` to register stable and
nightly `trybuild` cases separately.

`utils::warnings::emit_warning` is the single internal warning boundary for
runtime-deprecation and registry diagnostics. It uses native
`proc_macro::Diagnostic` emission on nightly toolchains and is deliberately a
no-op on stable toolchains and in tests. Keep those call sites behind this
wrapper; policy diagnostics retain their separate generated deprecated-item
path on stable toolchains. `proc-macro-error3` supports other fatal macro
errors through `abort!`, `entry_point`, and `proc_macro_error`; it does not
emit policy diagnostics. ADR-0017 records why `proc-macro-error2` is not
reintroduced: review identified it as unmaintained, and it cannot provide the
stable warning channel that the generated deprecation diagnostic supplies.

##### Adding a diagnostic finding

Adding a finding touches the same set of places every time:

1. Add the model case and its fixes to the finding model, and decide when the
   new case fires from the classified inputs.
2. Add the message to the wording module, beginning with the new stable code.
   Every suggested remedy must remove the finding it is attached to.
3. Add the stable marker, with its own headline name, so the user sees a
   distinct headline for the new code.
4. Add the case to the exhaustive enumeration in `tests/enumerator.rs` so the
   finite state space still covers the model, and to the fix-convergence lemma
   in `tests/convergence.rs` so no fix introduces a new finding.
5. Add the wording to the `insta` snapshot in `tests/wording.rs`, which pins
   every variant of the matrix.
6. Add one stable and one nightly `trybuild` representative: the stable case
   pins the generated deprecated marker and its span, the nightly case pins the
   native warning.

The wording snapshot and the `trybuild` fixtures pin different things. The
`trybuild` case proves the wiring and the span, while the snapshot pins every
combination of code, slot, framework, signature shape, and resolver that
`trybuild` cannot economically cover. A wording change anywhere in the matrix
fails the snapshot.

Refresh `.stderr` snapshots after a deliberate message change with
`TRYBUILD=overwrite`, then review the diff before staging:

```sh
TRYBUILD=overwrite cargo test -p rstest-bdd-harness-tokio --test macro_compile
TRYBUILD=overwrite cargo test -p rstest-bdd-harness-gpui --all-features --test macro_compile
TRYBUILD=overwrite cargo +nightly-2026-08-16 test -p rstest-bdd-harness-tokio --test macro_compile
TRYBUILD=overwrite cargo +nightly-2026-08-16 test -p rstest-bdd-harness-gpui --all-features --test macro_compile
git diff -- crates/rstest-bdd-harness-tokio/tests/fixtures_macros/ \
  crates/rstest-bdd-harness-gpui/tests/fixtures_macros/
```

### Third-party adapter crates

Third-party harness crates outside this workspace implement the same
`HarnessAdapter` and `AttributePolicy` contracts described here. The worked
example in the
[third-party harness adapter cookbook](users-guide.md#third-party-harness-adapter-cookbook)
shows the user-facing crate shape. Such crates should depend on
`rstest-bdd-harness` for the adapter contracts, keeping framework integration
decoupled from `rstest-bdd` and `rstest-bdd-macros`.

### Observability guidance

Every crate in this workspace emits diagnostics through `tracing`; see
[ADR 0020](adrs/adr-0020-consolidate-on-the-tracing-logging-facade.md). Do not
introduce `log::` emission sites. `rstest-bdd` depends on `log` only to detect
whether a `log` listener is installed, and enables tracing's `log` feature so a
consumer running `env_logger` still receives warnings while no `tracing`
subscriber is set.

Warnings raised from `StepContext` go through the private `context::warnings`
module, which emits under the established `rstest_bdd::context` target and
mirrors the message to stderr when the selected delivery route has no listener.
That mirror is what keeps a diagnostic visible in the common case of a test
binary with no logging configured at all, so new step-context warnings should
use it rather than calling `tracing::warn!` directly.

Harness implementations should emit a `tracing::error!` event before returning
`Err` from `HarnessAdapter::run`. Use structured fields so downstream test
runners and CI logs can filter by harness and scenario:

- `harness_type`: `std::any::type_name::<H>()` for the harness adapter type.
- `feature_path`: `request.metadata().feature_path()`.
- `scenario_name`: `request.metadata().scenario_name()`.
- `err`: the concrete `HarnessError`, formatted with `%err`.

Generated scenario delegation emits the same event and attaches scenario
context to the displayed error before panicking, so custom harnesses should use
matching field names for consistency.

### HarnessError extension

`HarnessError` is marked `#[non_exhaustive]`, so downstream code that matches
on it must include a `_` fallback arm. New variants may be added in minor
releases as more harness infrastructure failures become typed and inspectable.

## GpuiHarness panic-handling internals

The `rstest-bdd-harness-gpui` adapter wraps `gpui::run_test` in a thin
panic-aware envelope so that failing scenarios surface the originating feature
path, scenario name, and feature-file line in both the resumed panic payload
and observability sinks. The internals are intentionally private but worth
understanding when modifying the harness:

- `GpuiHarness::run_request_once` is the single entry point that drives
  `gpui::run_test`. It builds the per-scenario `TestAppContext`, constructs a
  `ContextCleanup` RAII guard, and wraps the runner closure in a
  `panic::catch_unwind(AssertUnwindSafe(..))` boundary. On the success path the
  result is stored in an output mutex; on the panic path the boxed `Any + Send`
  payload is rendered through `augmented_panic_message`, recorded via
  `record_and_write_panic_diagnostic`, leaked with `std::mem::forget` to
  neutralize any user-defined `Drop` that could double-panic, and finally
  re-raised as `Box<String>` through `panic::resume_unwind`. The caller injects
  the stderr writer (`AssertUnwindSafe<RefCell<W>>`) so I/O routing stays
  visible at the call site rather than hidden behind a no-argument default.
- `ContextCleanup` is an RAII guard that calls `finish_context` from
  its `Drop` impl. It is constructed immediately after the `TestAppContext` is
  built so the cleanup contract is honoured on both the success and the panic
  paths. `finish_context` drains the dispatcher with `run_until_parked`, calls
  `forbid_parking` on the executor, and quits the context, so parked timers or
  background work cannot leak into the next scenario.
- `augmented_panic_message` renders the boxed `Any + Send` payload via
  `rstest_bdd_harness::panic_message`, the feature-gated renderer in
  `rstest-bdd-harness` that the runtime re-exports. Its downcast ladder handles
  `&str`, `String`, and common scalars, and falls back to an opaque
  `TypeId`-bearing description; it then prepends the feature path, scenario
  name, and line drawn from `ScenarioMetadata`.
- `record_and_write_panic_diagnostic` calls `record_panic_event` to
  emit a `tracing::error!` record (with the harness, feature path, scenario
  name, scenario line, and rendered error as structured fields) and then writes
  the same message to the injected writer via `write_stderr_diagnostic_to`.
  Write errors are downgraded to `tracing::debug!` so an uncooperative stderr
  never escalates into a double panic.

Because the runtime mutates an `Rc`-backed `TestAppContext`, every test that
drives `GpuiHarness::run` from within the same process must be serialized under
`#[serial_test::serial]`. The harness exposes that constraint in its
module-level docs; both the in-module unit tests in
`crates/rstest-bdd-harness-gpui/src/gpui_harness/tests.rs` and the
feature-gated regression suite in
`crates/rstest-bdd-harness-gpui/tests/scenario_name_in_logs.rs` apply the
attribute to every `GpuiHarness::run`-driving test.

## Fallible feature-file discovery

`rstest_bdd_server::discovery::find_feature_files` is the public entry point
for collecting `.feature` paths under a workspace. It returns
`Result<Vec<PathBuf>, ServerError>` and propagates `ServerError::Io` from the
workspace and feature-directory traversal, including failures while reading
directory entries.

Callers must preserve this fallible boundary. Propagate the result with `?`
when the enclosing operation is fallible. At an error-reporting boundary, match
`ServerError::Io` when filesystem failures need distinct diagnostics, then
preserve or return the error. Do not convert an error to an empty list or
discard failed entries while retaining successful paths: that makes discovery
appear successful with an incomplete result.

Any directory-reader seam used to make metadata and iterator failures
deterministic in unit tests is private to workspace discovery; callers use
`find_feature_files` rather than that abstraction.

### Canonical feature-directory walk: `DirectoryReader`

The walk itself is the private `DirectoryReader` trait in
`crates/rstest-bdd-server/src/discovery/workspace.rs`, together with its
`StandardDirectoryReader` production implementation and the
`collect_feature_files_recursive` and `search_crate_subdirectories` helpers
that consume the trait.

- **Ownership:** `discovery::workspace` owns the trait, the standard
  implementation, and both walk helpers. The trait and the generic
  `find_feature_files_with` entry point are private; only `find_feature_files`
  is exported from the crate.
- **Permitted call-sites:** production callers use `find_feature_files`.
  In-crate test modules may construct a `DirectoryReader` and call the walk
  helpers directly, which is what the fault-injection suites do. Production
  code outside `discovery::workspace` may not do either.
- **Composition rules:** discovery probes `tests/features/` and `features/` at
  the workspace root, then each immediate subdirectory that contains a
  `Cargo.toml` for that crate's `tests/features/`. Every retained directory is
  walked recursively. A missing optional path (`io::ErrorKind::NotFound`) is
  ignored; every other metadata or iteration error propagates as
  `ServerError::Io`. Never downgrade such an error to an empty or partial list.

The handwritten walk is retained after reviewing `walkdir` and `ignore`, and
`rstest-bdd-server` deliberately takes a direct dependency on neither crate.

- `walkdir` replaces the standard filesystem calls with its own traversal and
  yields `walkdir::DirEntry` values, so adopting it removes the injectable
  `DirectoryReader` seam that the failure and property suites use to raise
  `io::Error` at named traversal sites. The discovery conventions do not require
  `walkdir`'s distinctive features — symlink-loop detection, descriptor
  limits, or resistance to directories being renamed mid-walk — so its extra
  traversal machinery buys nothing here.
- `ignore` adds `.gitignore`, glob, and hidden-file filtering.
  Gitignore-awareness is not a requirement of the discovery conventions, and
  its default hidden-file filter would silently change which directories are
  searched.
- The parallel walker in `rstest-bdd-macros`
  (`src/macros/scenarios/feature_discovery.rs`) does use `walkdir`, but for a
  different need: sorted output for reproducible generated code and explicit
  canonicalization of file symlinks. It has a different error model, no
  fault-injection tests, and is not a template for the server walker.

The behaviour is pinned by `discovery/workspace_tests.rs` (supported locations,
nested features, and the missing-workspace error),
`discovery/workspace_failure_tests.rs` (deterministic `PermissionDenied`
injection at each required operation), and
`discovery/workspace_property_tests.rs` (generated trees and entry orders,
required-error propagation, and optional `NotFound` handling). The public
integration test in `tests/workspace_discovery.rs` pins the exported result
contract.

## Canonical diagnostic publish path

All Language Server Protocol (LSP) diagnostic publishing in `rstest-bdd-server`
flows through the canonical `publish_with` helper in
`crates/rstest-bdd-server/src/handlers/diagnostics/publish.rs`. It owns the
publish boundary exactly once: the client-socket guard, the path-to-URI guard,
`PublishDiagnosticsParams` construction, the `textDocument/publishDiagnostics`
notification, and failure logging.

- **Ownership:** the diagnostics handler layer owns the helper; its
  `pub(super)` visibility from the `diagnostics` parent module lets sibling
  publishers such as `diagnostics::rust_index` reuse it while keeping it
  internal to the diagnostics tree.
- **Permitted call-sites:** `publish_feature_diagnostics`, the save-pipeline
  `publish_rust_index_result_diagnostics` helper, and
  `clear_feature_index_diagnostics`. The clear helper deliberately ignores the
  retained index and publishes an empty vector through `publish_with`; the
  `FeatureIndexError::SourceTooLarge` branch in `handlers/text_document.rs`
  calls it after dropping the stale index. New diagnostic publishers must
  delegate to `publish_with` with a compute closure rather than re-implementing
  the guards or notify call.
- **Composition rules:** the compute closure returns
  `Option<Vec<Diagnostic>>` — `None` skips publishing entirely (used when a
  feature file has no index, preserving previously published diagnostics), while
  `Some(vec![])` still publishes, so stale diagnostics are cleared.
  `prepare_publish` separates parameter construction from the notify side
  effect, so tests can pin payloads without a client socket.

The published payloads for representative feature and Rust files are pinned by
`insta` snapshots, and the publish invariants (count preserved, empty vector
still published) by a property test, both in
`handlers/diagnostics/publish/tests.rs`. The boundary itself — that
`publish_with` actually reaches (or, for a skip, never reaches)
`ClientSocket::notify` — is proven through a real client socket, which
`prepare_publish`-only tests cannot observe:

- **Missing-index skip** is a transport-backed unit test in
  `handlers/diagnostics/publish/tests.rs`: a real `async_lsp` main loop
  supplies the `ClientSocket`, `publish_feature_diagnostics` is called for a
  path with no feature index, and the captured outgoing traffic contains a
  sentinel notification but no `publishDiagnostics` — so the absent index skips
  the whole boundary rather than clearing prior client diagnostics.
- **Emission and empty-vector clearing** for both feature and Rust files are
  exercised end-to-end against a live server by the `smoke_lsp` integration
  suite: an unimplemented/unused step yields a non-empty `publishDiagnostics`,
  and resolving it re-publishes an empty array for the same URI.

## Canonical save-pipeline result application: `apply_index_result`

`rstest_bdd_server::handlers::save_pipeline::apply_index_result` is the single
skeleton for applying a completed file-index result. It matches the result,
records the indexing metric on both arms, and dispatches to the pipeline's own
success or error closure. Feature and Rust saves differ only in their state
mutation, logging, and diagnostic publication.

- **Ownership:** the helper, its `SavePipeline` context, and its
  `IndexOutcomeMapping` configuration live in `handlers/save_pipeline.rs` and
  are owned by the handler layer. None is re-exported from `handlers`.
- **Permitted call-sites:** `apply_feature_index_result` in
  `handlers/text_document.rs` and `apply_rust_index_result` in
  `handlers/text_document/rust_index_result.rs`, the latter reached through
  `apply_rust_source_index_result`. New save pipelines must delegate to the
  helper instead of repeating the match-and-record sequence.
- **Composition rules:** each caller supplies its metric operation label, its
  error-to-outcome mapping, and its success and error closures. The helper owns
  only the outcome recording; the closures own state updates, per-item
  diagnostics, logging, and the publish gate. Clearing stale diagnostics stays
  in the error closure, which is why the Rust pipeline clears and the feature
  pipeline does not.

The metric taxonomy — operation and outcome label values, the Rust
`recoverable-diagnostic` count, and the registered counter shape — is pinned by
`crates/rstest-bdd-server/src/handlers/text_document/tests/metrics.rs`. The
helper's one-outcome, one-dispatch invariant is pinned by a `proptest` in
`handlers/save_pipeline.rs`.

## Smoke LSP definition indexing sequence

The definition-location smoke test must complete workspace indexing before it
sends `textDocument/definition`. `index_and_wait` saves the feature file, then
waits for a `textDocument/publishDiagnostics` notification whose URI matches
the feature document just saved. It then saves the Rust step file and waits for
a second notification whose URI matches that Rust document. These ordered,
URI-specific acknowledgements establish that both indexing phases have
completed; the client then matches the resulting JSON-RPC response by request
identifier.

For screen readers: The smoke test initializes the language server, waits for
the feature and Rust step files to be indexed, requests a definition, and
receives the matching definition response through the JSON-RPC client.

```mermaid
sequenceDiagram
    participant Test as SmokeTest
    participant Server as LanguageServer
    participant Client as JSONRPCClient

    Test->>Server: initialize
    Test->>Server: index_and_wait(feature_file, rust_step_file)
    Server-->>Client: textDocument/publishDiagnostics(feature_file_uri)
    Server-->>Client: textDocument/publishDiagnostics(rust_file_uri)
    Test->>Server: textDocument/definition
    Server-->>Client: definition response(JSONRPC_id)
    Client-->>Test: Match response by JSONRPC_id
```

*Figure 1: Definition-location smoke-test indexing and response sequence.*

## Bypassed-step recording contract

The runtime records steps that were not executed after a scenario requested a
skip through the public `BypassedScenario` descriptor and
`record_bypassed_steps` function. `BypassedScenario::new()` captures the
feature path, scenario name, and one-based scenario line. Callers can then
attach borrowed tags with `with_tags()` and an optional skip message with
`with_reason()` before passing the descriptor and the bypassed
`(StepKeyword, &str)` items to `record_bypassed_steps`.

The descriptor deliberately groups scenario identity and reporting metadata, so
the recording function has one scenario argument and one step iterator. The
former six-argument API and the separate `record_bypassed_steps_with_tags`
entry point were removed; generated code and manual callers must use the
descriptor form. With the `diagnostics` feature disabled, the function remains
callable and drops the iterator without iterating it, keeping generated
wrappers feature-independent.

A `skip_unless` precondition skip has no executed step. The generated skip
handler treats the absent skip index as "before step 0", so it records every
scenario step as bypassed and uses the predicate's `Display` text as the
reason. A step-returned skip keeps its step index and therefore bypasses only
the steps after the step that requested it.

## cargo-bdd configuration boundary

The `cargo-bdd` application is the only crate that reads command-line,
configuration-file and environment settings. Its `src/config.rs` module owns
the OrthoConfig-derived parsing types and the validated `StepsSettings` and
`SkippedSettings` passed to command handlers. Those handlers in `src/cli.rs`
are the only holders of the settings; they forward individual booleans, such as
the JSON mode and the scenario display options, to `src/output.rs`, and
`src/registry/` receives no settings at all. `src/output.rs` and
`src/registry/` read no process sources and handle no configuration errors.

Both configuration loaders are instrumented with a `cargo_bdd.configuration`
span named for the command they serve. The span records only that command name;
configuration values, file paths and environment variable values stay out of
the trace so a subscriber cannot leak them into logs.

`src/observability.rs` owns the only subscriber the binary installs, and it
does so only when `CARGO_BDD_LOG` is set; `RUST_LOG` is deliberately ignored so
a host toolchain or wrapper cannot change this binary's output. The subscriber
renders span *close* events (`FmtSpan::CLOSE`), because the loaders record no
events of their own and the close line is what exposes the per-command timing.
Close events inherit the span's `INFO` level, so `CARGO_BDD_LOG=info` is enough
to see them. Any new instrumentation added to the binary must keep the
no-values, no-paths rule above; the child-process tests in
`crates/cargo-bdd/tests/invocation/observability.rs` enforce it for both
command labels.

Keep OrthoConfig within `crates/cargo-bdd`. Reusable library crates stay free
of the dependency and retain the workspace Rust 1.88 MSRV; only the binary
crate requires Rust 1.89. When adding a configurable option, first record its
scope, file and environment names, precedence, and domain validation in
[design §3.6a](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026)
and [ADR 0026](adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md).
Keep configuration types in the application crate and pass validated values
into existing handlers.

The dependency is OrthoConfig v0.12.0. Its typed subcommand loaders require
`RequiredConfigSchema`; the `OrthoConfig` derive supplies it, and the private
`merge_from_sources` bound names it. Do not add Clap's optional `=<BOOL>` value
form to the four boolean flags: the shipped flags use the presence-only
`SetTrue` action, the baseline-output fixture freezes their help text, and the
v0.12.0 explicit-value rule is already pinned through a test-only command with
the same argument ids. A field key overlapped by a nested environment key is a
configuration error in v0.12.0; the test
`config::tests::a_nested_environment_key_beneath_a_boolean_field_is_rejected`
pins the diagnostic.

The private `AbsoluteHomeEnv<S>` in `crates/cargo-bdd/src/config.rs` wraps the
process discovery source. It resolves a relative or drive-less rooted `HOME` or
`USERPROFILE` against the discovery working directory before OrthoConfig
v0.12's subcommand path discovery sees them, which would otherwise treat such a
value as unusable. Do not pass raw `ProcessEnv` to subcommand discovery; use
`ConfigSources::process`, which installs the adapter. The adapter tests are
`config::tests::discovery::*`, and
[design §3.6a](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026)
records the rule.

The workspace lockfile keeps `cargo-platform` at v0.3.2 because v0.3.3 raises
the MSRV of library crates that reach it through `cargo_metadata`. This holds
only for builds that resolve through this repository's lockfile: a downstream
consumer has its own, in which the caret requirement still admits v0.3.3.
Re-run the Rust 1.88 library check before updating this transitive dependency.

Configuration unit tests use OrthoConfig's `_with_sources` entry points,
`MapEnv`, and an explicit file-discovery context. The explicit-value case
supplies a test-only Clap command with the production argument ids, because the
shipped presence-only flags cannot express the value form. Binary-level checks
launch isolated child processes, so tests never mutate the test runner's
environment. The `ConfigFixture` in `crates/cargo-bdd/src/config/tests.rs` and
the `IsolatedWorkspace` fixture in `crates/cargo-bdd/tests/invocation.rs` are
private to their respective test modules; keep them local rather than promoting
them to shared test support. The baseline fixture pins the existing flat CLI's
exact output, status and streams when no configuration is present.

The binary accepts three useful spellings: `cargo bdd <subcommand>`, the
injected form `cargo-bdd bdd <subcommand>`, and the existing flat
`cargo-bdd <subcommand>` form. The flat form must continue through its original
Clap parser so help and error text stay byte-for-byte stable. The Cargo forms
use the single-variant external-subcommand wrapper; both parser paths dispatch
through the same handlers.

## cargo-bdd scenario output formatting

`crates/cargo-bdd/src/output.rs` owns the rendering of skipped-scenario and
bypassed-step listings.

- **Options:** construct `ScenarioDisplayOptions` via the named constructors —
  `compact()` (`cargo bdd skipped`), `with_reasons()`
  (`cargo bdd skipped --reasons`), or `step_listing_appendix()`
  (`cargo bdd steps`). Do not build the struct with positional booleans at
  call-sites; add a new constructor when a new mode is needed.
- **Canonical formatter:** `format_scenario_line` renders one scenario line.
  The location, tag, and reason fragments come from the shared
  `format_location`, `append_tags`, and `append_reason` helpers — also used by
  `write_bypassed_steps` — gated by the display options. There are no per-mode
  `*_scenario_*` duplicates; new fragments belong in the shared helpers, gated
  in `format_scenario_line`.
- Rendered output per mode is pinned by `insta` snapshots, and the structural
  invariants (empty tag list emits no `[tags: …]` fragment; `:line` suffix
  appears only when requested and known; the leading separator newline requires
  both that it was requested and that at least one skipped scenario is
  rendered) by property tests, both in the `output::tests` module at
  `crates/cargo-bdd/src/output/tests.rs`. `write_scenarios` filters out
  scenarios that are not `Skipped` and returns early when none remain, so
  filtering out every skipped scenario suppresses the separator along with the
  listing.

## Attribute-policy conformance check

The canonical conformance test for `AttributePolicy` implementations —
`assert_attribute_policy_conformance::<P>(expected_rendered)`, in the
`rstest_bdd_harness::policy_conformance` module — pins three invariants for any
policy `P`:

1. **Emit** — the policy emits exactly the expected number of attributes.
2. **Render** — each attribute renders to the corresponding expected string,
   in order.
3. **rstest is first** — the first attribute path is `rstest::rstest`, so
   fixture expansion precedes the runtime-specific test macro.

Harness adapter crates (`rstest-bdd-harness-tokio`, `rstest-bdd-harness-gpui`,
and any future adapter) must exercise their policy through this helper,
supplying only the crate-specific expected rendered attributes; do not
re-implement the emit/render/ordering assertions per crate. New harness crates
get the policy contract for free by calling the helper from one `#[test]`.

The GPUI adapter's library target sets `test = false`, so an in-module
`#[cfg(test)]` block there would never be compiled or run. Its conformance test
therefore lives in the `tests/attribute_policy_behaviour.rs` integration
target, exercised under `--all-features` (which enables the crate's
`native-gpui-tests` feature) — the arrangement `make test` uses.

## Canonical step-keyword table

`crates/rstest-bdd-patterns/src/keyword.rs` drives the string ↔ `StepKeyword`
correspondence from a single `keyword_table![...]` invocation — the list of
`(rendering, variant)` pairs and the true source of truth. That macro generates
the `KEYWORDS` const table consumed by `StepKeyword::from_str`
(case-insensitive, whitespace-trimming parsing) and the match inside
`StepKeyword::as_str` (rendering), so neither side carries its own literal list.

- **Adding or renaming a keyword:** edit the `keyword_table![...]` invocation
  (and the enum variant) only — not the generated `KEYWORDS` const. Do not add
  parallel literals to `as_str`, `from_str`, or call-sites.
- **Round-trip contract:** for every variant `kw`,
  `StepKeyword::from_str(kw.as_str()) == Ok(kw)`; parsing accepts any ASCII
  case permutation and surrounding whitespace. The contract is pinned by the
  property suite in `crates/rstest-bdd-patterns/tests/keyword_props.rs`.
- Entries store the canonical title-case rendering used in generated output
  and diagnostics.

### Shared Gherkin step-type resolution

`rstest_bdd_patterns::resolve_step_type(raw_keyword, parsed, last_primary)` is
the single resolver for steps whose parser type is not their effective type:

- `*` continues the last primary type recorded in `last_primary`, or `Given`
  when no primary precedes it.
- English `And` and `But` inherit the same context, falling back to `parsed`
  when they start a sequence.
- Every other keyword updates `last_primary` and is returned unchanged.

Macro Gherkin ingestion and language-server feature indexing both call it. The
macro keeps textual `And`/`But` for its look-ahead fold, which can resolve a
leading conjunction from a later primary; the server keeps the parser's
fallback for a leading conjunction. Localized conjunctions are treated as
primary keywords because the pinned parser does not expose them as conjunctions.

## Registry lookup and usage-marking invariants

`ResolvedStep` owns usage marking for a resolved `Step`: its constructor records
`mark_used` before exposing the wrapped value. The canonical metadata pair,
`lookup_step_with_metadata` (exact) and `find_step_with_metadata` (fuzzy),
returns `Result<Option<ResolvedStep>, StepLookupError>`.

- **Invariant:** every metadata lookup that returns `Ok(Some(_))` marks exactly
  the resolved step as used (feeding the unused-step diagnostics behind
  `cargo bdd`); a lookup that returns `Ok(None)` or `Err(_)` marks nothing.
- **Ownership and permitted call-sites:** only
  `lookup_step_with_metadata` and `find_step_with_metadata` construct a
  `ResolvedStep`. Every other public lookup delegates to that pair, so
  `ResolvedStep::new` is the one and only `mark_used` call site; direct
  `mark_used` calls from a lookup remain a bug. Adding a lookup variant means
  delegating, not re-marking.
- **Composition:** `resolve_exact_step` and `resolve_step` return
  `Result<Option<&'static Step>, StepLookupError>`, then the metadata pair
  wraps an `Ok(Some(_))` in `ResolvedStep`. Callers project `run`, `run_async`,
  `execution_mode`, or other fields through `Deref` or
  `ResolvedStep::as_step()`.
- The invariant is pinned across all variants by the property suite in
  `crates/rstest-bdd/tests/registry_mark_used_props.rs`. A `kani` harness was
  considered and omitted: the registry is backed by link-time `inventory`
  registration and a lazily built hash map, which a bounded harness cannot
  model cheaply, and the property suite already exercises every variant against
  hit and miss lookups.

### Ambiguity survives every projection

Every public registry lookup in `crates/rstest-bdd/src/registry/` preserves
ambiguity as `Result<Option<_>, StepLookupError>`. This includes `lookup_step`,
`find_step`, their async and execution-mode variants, and the metadata
wrappers. Callers must handle `StepLookupError` before interpreting the
optional result; converting the result to an `Option` with `.ok()` erases the
diagnostic that explains equally specific candidates.

### The scoped query is pure

Both resolvers and `StepLookupError` live in `registry/selection.rs`, which
owns matching and selection: which definitions could accept the text, and which
of those to run. Keep resolution pure there and usage-marking at the caller.
`registry/mod.rs` re-exports `StepLookupError` and the resolvers so
`async_lookup` and `diagnostics` continue to reach them as `super::` items.

Pure scoped metadata lookup, exposed by `find_step_with_metadata_in_scope`,
does not mutate usage tracking. The execution boundary resolves the step in its
`StepScope`, then calls `mark_step_used` only after successful resolution. This
keeps inspection, language-server queries, and preflight checks from making a
step appear executed, while `cargo bdd unused` still reflects steps that ran.
The two rules do not conflict: the scoped query is the pure read, and
`ResolvedStep::new` is where a read that is meant to count as usage becomes one.

## Canonical step-definition registry keying

`StepDefinitionRegistry` in `crates/rstest-bdd-server/src/indexing/registry.rs`
owns the language server's compiled step index. The registry assigns every
compiled step a monotonic `StepId(u64)` and uses that identity as the cross-map
key for the reverse index (`reverse_index`) and the per-keyword position map
(`keyword_positions`). The four maps remain: `steps_by_file`,
`steps_by_keyword`, `reverse_index`, and `keyword_positions`.

- **Ownership:** the `indexing` module owns the registry, the `StepId` type,
  and its allocation counter. `reverse_index`, `keyword_positions`, and
  `StepId` stay private to `indexing/registry.rs`; other modules receive
  compiled steps only through the registry's queries.
- **Permitted call-sites:** mutation happens only through `replace_rust_file`
  and `invalidate_file`. Reads happen only through `steps_for_keyword`,
  `steps_for_keyword_in_scope`, and `steps_for_file`. Callers must not derive
  their own keys, index compiled steps by pointer, or reach into the private
  maps.
- **Composition rules:** `StepId` is monotonic and unique for the registry's
  lifetime, and a retired identity is never reissued, on the realistic-lifetime
  assumption that a registry never performs more than `u64::MAX` cumulative
  insertions. The counter is cumulative rather than bounded by the live index,
  so this is an assumption rather than a hard guarantee: a release build would
  wrap only after that unreachable number of insertions, and debug builds trap
  the overflow. The identity keys the cross-map references that support
  per-file invalidation and `swap_remove` re-keying, so replacing a file never
  aliases a stale entry with a newer compiled step. The parallel identity
  vector inside the private keyword bucket is the only other copy; keep the
  pairs aligned by mutating them through `KeywordBucket`'s `push` and
  `swap_remove` methods rather than touching either vector directly.

The registry tests in `crates/rstest-bdd-server/src/indexing/registry/tests.rs`
pin the contract. `step_ids_are_unique_and_are_not_reused` inserts,
invalidates, and reinserts one file and asserts that the replacement identities
are strictly greater than the retired ones.
`invalidates_swapped_keyword_entries_by_their_updated_position` removes a
middle entry and then removes the displaced final entry by identity.
`invalidates_entries_for_a_single_file_incrementally` checks that only the
saved file's keyword entries are retired.

## Step-library lookup invariant

`StepScope` is a closed, scenario-owned list of `StepLibraryId` values.
`#[step_library]` submits module metadata; the registry assigns a definition to
the nearest declared module prefix and otherwise assigns it to
`rstest_bdd::global`. Exact lookup is indexed by library, keyword, and pattern;
parameterized lookup visits only the selected library buckets. Never add a
first-match or declaration-order fallback: equally specific candidates must
return `StepLookupError` with the scope and source locations intact.

## Internal APIs and tooling (ADR-0010 to ADR-0013)

ADR-0010 is accepted and implemented build-tooling work. ADR-0011 records
historical scenario-state work that did not ship. ADR-0012 is accepted and
implemented in v0.7.0, while ADR-0013 is accepted and governs the current
Whitaker lint gate. They are summarized here so the decisions are discoverable
from the developer guide; the ADRs remain the authoritative source, and the
planning rationale lives in
[`docs/execplans/adopt-v0-6-0-beta2-feedback.md`](execplans/adopt-v0-6-0-beta2-feedback.md).

### Historical scenario-state helper proposal (ADR-0011)

[ADR-0011](adrs/adr-0011-first-party-scenario-state-and-cleanup.md) proposed a
first-party replacement for the hand-rolled thread-local `RefCell` plus `Drop`
cleanup guard used by stateful GPUI scenarios under v0.6.x. The proposal did
not ship and was superseded by ADR-0012 before implementation:

- A generic `ScenarioStore<T>` core would have lived in `rstest-bdd`, exposing
  `set`/`with`/`with_mut`/`take`/`reset` and wrapping the two-sided reset
  protocol. It is named to avoid colliding with the already-shipped
  `pub trait ScenarioState` and `pub struct Slot<T>` in
  `crates/rstest-bdd/src/state.rs`; it composes with `Slot<T>` rather than
  shadowing it.
- A `GpuiScenarioStore` specialization plus a cleanup-guard fixture macro would
  have shipped from `rstest-bdd-harness-gpui`. The proposed layering was
  acyclic: the harness crate already depends on `rstest-bdd`, and the core
  would not import the harness.
- The proposal required reset before assignment and `Drop` cleanup on success,
  assertion failure, and skip, covered by unit, property-based (`proptest`), and
  `serial_test`-guarded thread-isolation tests — see the ADR's *Testing
  strategy*.

Roadmap items 10.3.1 and 10.3.2 retain this proposal as an explicitly
superseded historical record; design coverage is in `rstest-bdd-design.md`
§2.7.6.4.

### Guard-based `StepContext` borrowing and `FixtureBorrowError` (ADR-0012)

[ADR-0012](adrs/adr-0012-guard-based-stepcontext-borrowing.md) records the
accepted and implemented v0.7.0 redesign. Contributors touching the borrow
machinery should preserve these contracts:

- `StepContext::try_borrow` and `try_borrow_mut` take `&self` and return opaque
  `FixtureRef` and `FixtureRefMut` guards. Guards for distinct mutable fixtures
  can coexist (for example `&mut TestAppContext` alongside `&mut World`), while
  conflicting guards for the same key fail.
- The `try_*` APIs return `Result` with `FixtureBorrowError::NotFound`,
  `TypeMismatch`, `AlreadyBorrowed`, or `NotMutable`. The `borrow_ref` and
  `borrow_mut` methods remain `Option`-returning conveniences over those APIs.
- Step-returned overrides take precedence for guard-based access. `get::<T>`
  serves shared fixture storage only and deliberately ignores overrides.
- `FixtureRef` and `FixtureRefMut` expose stable opaque accessor and trait
  surfaces. The framework creates a fresh context and fresh framework-owned
  fixture cells per scenario, then enforces their cleanup at the scenario
  boundary on success, failure (unwinding), and skip. The `rstest` fixture
  scopes, including intentional `#[once]` sharing, remain unchanged; the v0.6
  thread-local reset protocol is historical.
- Borrow-state invariants are the highest-risk part of the surface and must be
  covered by generated-wrapper, property-based (`proptest`), and lifecycle
  tests — see the ADR's *Testing strategy*.

Tracked by roadmap items 12.1.1–12.1.3; design coverage is in
`rstest-bdd-design.md` §2.7.6.5.

### Feature-file rebuild invalidation (ADR-0010)

[ADR-0010](adrs/adr-0010-feature-file-change-detection.md) closes a
build-tooling foot-gun: `#[scenario(path = …)]` and `scenarios!` read
`.feature` files with `std::fs` at macro-expansion time, so Cargo never sees
them as inputs and a `.feature`-only edit would otherwise leave a stale binary.
The implemented mechanism emits an item-scope anonymous binding for every bound
feature file:

```rust
const _: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/", REL));
```

The deferred manifest-relative path lets rustc register the file in dep-info
without retaining either the feature contents or an absolute build path in the
artefact. `scenarios!` emits one sibling binding for every discovered file,
including a file from which a `tags =` filter generates no test. The documented
`build.rs` recipe remains responsible for detecting feature files added after
macro expansion.

`proc_macro::tracked_path` remains unstable and is not enabled behind a
`nightly` feature because the repository's all-features gates must stay stable.
The implementation and its compile-time and nested-Cargo regressions are
described in [Feature-file rebuild invalidation conventions]
(#feature-file-rebuild-invalidation-conventions-roadmap-1033). Design coverage
is in `rstest-bdd-design.md` §2.7.6.6 and migration guidance is in
`v0-6-0-migration-guide.md`.

### Whitaker Dylint suite lint gate (ADR-0013)

[ADR-0013](adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md) introduced
the first Whitaker lint; the repository now runs the full Whitaker Dylint suite
as part of `make lint`, matching the estate-wide rollout that began with
leynos/netsuke#410.

Local setup installs the `whitaker` wrapper and its pinned Dylint driver
toolchain via the installer:

```bash
cargo install --locked whitaker-installer --version 0.2.7
whitaker-installer
```

`make lint` then runs `make lint-whitaker` after Clippy, which invokes:

```bash
RUSTFLAGS="-D warnings" whitaker --lib whitaker_suite -- --workspace --all-targets --all-features --ignore-rust-version
```

`--ignore-rust-version` is required because the suite's pinned nightly
(`nightly-2026-05-28`, rustc 1.98) predates the `rust-version = "1.100"`
declared by `rstest-bdd-harness-gpui` for GPUI 0.3.0, and Cargo otherwise
refuses to check the workspace. The flag relaxes only the declared-floor check;
the `msrv` CI job still enforces the real floors, and the workspace continues
to build with the vendored GPUI shim under that nightly.

The aggregated suite is named rather than reached with `--all`. `--all` loads
every library the installed tree happens to hold, and that tree is written by a
pinned installer against a rolling release: an installer older than a lint
cannot prune that lint's standalone library, so both it and the suite register
the same lint name and rustc panics with `duplicate specification of lint`
before any of this repository's code is checked. Naming the suite fixes the
lint set to this repository's intent instead of to installer bookkeeping. See
leynos/whitaker#565 for the upstream pruning defect.

The repository's ordinary build, test, and Clippy commands use the
`nightly-2026-12-03` pin from `rust-toolchain.toml`; stable remains only in the
`msrv` job and in `cargo +<version>` calls. The nightly the Dylint driver uses
is a separate one: `whitaker-installer` manages it and scopes it to lint runs.

Cognitive complexity is not gated by Clippy. Clippy's `cognitive_complexity`
scores code after macro expansion, so it counts branching a macro generated,
and neither `Cargo.toml` nor `clippy.toml` enables it. Whitaker's experimental
`macro_aware_cognitive_complexity` gates it at `max_complexity = 9`,
CodeScene's ceiling. `dylint.toml` opts in with
`[whitaker] experimental = ["macro_aware_cognitive_complexity"]`. Fix a finding
by extracting named helpers, never by raising the threshold. A Whitaker suite
installed before the lint existed (v0.2.12 or earlier) does not register it and
silently leaves the gate inactive, so rerun `whitaker-installer` to refresh the
suite after updating a checkout.

Per-lint configuration lives in the root `dylint.toml`. Every `excluded_crates`
entry carries a rationale comment; keep that discipline when adding entries.
In-source `allow`/`expect` attributes do not suppress `no_std_fs_operations`
findings, so exclusions are the only sanctioned escape hatch for
legitimately-ambient code such as test-support crates and integration test
crates.

#### String continuation style

The suite enforces `string_continuation_style`, which rejects a string literal
continued onto the next source line with a trailing backslash. Write such a
literal as `concat!` arguments, one per source line: the call keeps the joined
value and gives each line its own literal.

`.rustfmt.toml` deliberately leaves `format_strings` unset. While it was
enabled, `cargo fmt` rewrapped any literal past the maximum width with that
same trailing backslash, including inside a `concat!` argument, so the
formatter produced what the lint rejects.

Two classes stay on one source line. An attribute argument — `#[error("...")]`,
`#[expect(reason = "...")]` or `#[should_panic(expected = "...")]` — accepts
only a literal, never a macro call. A literal that relies on implicitly
captured format arguments also stays whole, because implicit capture reads only
a literal.

#### Fixture-expansion lint allowance

`rstest` wraps a fixture body in a nested block. A single-expression body can
trip `unused_braces` under denied warnings, and the workspace formatter
collapses a multi-line workaround back into that shape. Reproduce the exact
case before relying on the lint firing: with the currently pinned `rstest`
release, an expression-bodied fixture compiles under `#![deny(unused_braces)]`.

`crates/rstest-bdd-test-macros` owns the narrow allowance that silences this in
workspace test code. Apply its
`#[rstest_bdd_test_macros::allow_fixture_expansion_lints]` attribute
immediately above `#[fixture]`. It emits the allowance only for that fixture
and pairs it with Clippy's conditional `allow_attributes` expectation.

The example crates are the exception: their source code is copied by users, and
the helper crate is unpublished, so a copy would fail with
`E0433: cannot find module or crate rstest_bdd_test_macros in this scope`.
Examples therefore write every fixture body as statements that end in the
returned value, so the generated block is never a bare expression block. No
lint attribute is needed, and the examples use none:

```rust
#[fixture]
fn counter() -> Counter {
    let counter = Counter::new();
    std::hint::black_box(&counter);
    counter
}
```

A fixture whose body is naturally one expression must not be an example
fixture. Give it statement-shaped setup, or move it to a stand-alone fixture
that spells the allowance out, as
`crates/rstest-bdd/tests/fixtures/prelude_only` does.

`scripts/check_example_imports.py` enforces both boundaries: no example
manifest may declare the helper crate, and no example source may name
`rstest_bdd_test_macros`.

The crate is a test-only development dependency: production crates and
non-fixture test helpers must not depend on it. Do not extend the attribute to
other lints or apply it to arbitrary functions; add a separately justified,
scoped mechanism if another macro expansion needs one.

When maintaining the pin:

1. Update `WHITAKER_INSTALLER_VERSION` in `.github/workflows/ci.yml`; the
   SHA-pinned shared `install-whitaker` action consumes that value. The suite
   itself is rolling and updated by rerunning `whitaker-installer`.
2. Re-run `make lint-whitaker`, then the full `make lint` gate.
3. Update ADR-0013 only if the mechanism or adopted lint set changes.

The root `clippy.toml` sets `allow-expect-in-tests = true` and
`allow-panic-in-tests = true`. These keys are narrowly scoped: recognized
built-in `#[test]` and `rstest` cases may use `.expect(...)` and `panic!(...)`
at their test boundary; they do not permit `.unwrap()` or use in shared helpers.

Outside recognized test cases, do not replace invariant checks with
`.expect(...)`, `.unwrap()`, or `unwrap_or_else(|| panic!(...))`. Use a
copyable invariant check such as
`let Some(value) = value else { panic!("expected value to be present"); };`, or
return `Result` and use `?` when an operation is fallible. Recognized built-in
`#[test]` and `rstest` cases may use `.expect(...)` or `panic!(...)` for
unexpected setup failures, aligned with ADR-0013; `.unwrap()` and
`unwrap_or_else(|| panic!(...))` remain disallowed. Their signatures need not
return `Result` simply to propagate fixture errors. Reusable fixture functions
and shared helpers should still return `Result` rather than panic. Shared
assertion shapes belong in macros so panic line numbers point at the calling
test.

The lint's own behaviour — which code it accepts and which it rejects — is
tested upstream in Whitaker's
[`no_unwrap_or_else_panic` UI fixtures][whitaker-ui-fixtures]. This repository
does not duplicate them: `make lint-whitaker` runs the suite over the real
workspace, and a missing lint-behaviour regression belongs upstream rather than
in a consumer fixture. The recipe contract in
`tests/workflow_contracts/build_standard_test.py` keeps the gate naming the
aggregated suite and linting the workspace with warnings denied.

[whitaker-ui-fixtures]: https://github.com/leynos/whitaker/tree/main/crates/no_unwrap_or_else_panic/ui

## Canonical poison-recovery lock helper

`crates/rstest-bdd-patterns/src/sync.rs` owns `lock_ignoring_poison`,
`read_ignoring_poison`, `write_ignoring_poison`, and `recover_poison`. It has
one responsibility: recover synchronization values after poisoning for call
sites whose work can safely continue after the panic boundary.

The helper was added after a repository-wide sweep found no existing
equivalent, so `rstest-bdd-patterns` remains its only owner.

- **Ownership:** `rstest-bdd-patterns` is the only permitted location for
  `PoisonError::into_inner`.
- **Permitted call-sites:** all workspace mutex and rwlock poison recovery must
  call this helper. New inline `unwrap_or_else(PoisonError::into_inner)` and
  match-based recovery are disallowed.
- **Composition rules:** call the trait methods on `Mutex` and `RwLock`
  references, and use `recover_poison` for owned `into_inner` results.

These call sites recover rather than propagate poison because they retain
process-local diagnostics, registries, caches, and test capture state after a
separate panic. Public `Result`-returning functions in the harness localization
module (`crates/rstest-bdd-harness/src/localization.rs`) intentionally propagate
`LocalizationError::Poisoned` and must not use the helper. The unit tests in
`sync.rs` pin the recovery behaviour.

## Canonical localization loader access

`with_active_loader` in `crates/rstest-bdd-harness/src/localization.rs` owns
the single override-then-global traversal for reading the active Fluent loader.
The `rstest-bdd` runtime re-exports that module as `rstest_bdd::localization`.
The helper checks the thread-local `ScopedLocalization` override first;
otherwise it takes a read lock on `LANGUAGE_LOADER` and maps lock poisoning to
`LocalizationError::Poisoned`.

- **Ownership:** the harness localization module owns the traversal and its
  poison policy. `with_active_loader` is crate-private, and
  `render_or_fallback` is a `#[doc(hidden)]` implementation interface used by
  the runtime's `Display` implementations. `install_localization_loader` keeps
  its own write-lock `Poisoned` mapping.
- **Permitted call-sites:** the localization module's own API —
  `select_localizations`, `current_languages`, `message`, and
  `message_with_args` — plus the runtime's `StepError` and `ExecutionError`
  `Display` implementations and `ScenarioFailure::render_with`. The
  `test-support`-gated `__rstest_bdd_poison_localization_loader_for_test` seam
  exists only for the runtime's process-isolated poison test.
- **Composition rules:** route every override-then-global read through
  `with_active_loader`; do not reintroduce a second traversal. Map its
  `Poisoned` error to the caller's contract: public `Result`-returning
  functions propagate it, while infallible surfaces (`Display`, `message`, and
  `message_with_args`) use `render_or_fallback` to render the deterministic
  `POISONED_LOCALIZATION_MESSAGE` rather than panicking. Unlike the
  workspace-wide `read_ignoring_poison` helper, this path deliberately reports
  poisoning instead of recovering from it.

The normal paths are pinned by `crates/rstest-bdd/tests/localization.rs` and the
`StepError`/`ExecutionError` Display suites. The poison mapping, the literal
fallback text, and the override-wins behaviour are pinned by the child-process
test in `crates/rstest-bdd/tests/localization_poison.rs`.

## Step-return overrides and `InsertOutcome` (ADR-0015)

[ADR-0015](adrs/adr-0015-insert-outcome-for-step-return-overrides.md) records
why `StepContext::insert_value` returns `InsertOutcome` rather than
`Option<Box<dyn Any>>`. When a step function returns a value, the runner offers
it as an override for the fixture of the same type; `insert_value` reports what
became of it:

- `Inserted(previous)` — a fixture uniquely matched the value's type and the
  override was recorded. `previous` carries the displaced override, or `None`
  when it displaced nothing.
- `NoMatch` — no fixture has the value's type, so the value was dropped.
- `AmbiguousIgnored` — several fixtures match, so the value was dropped rather
  than bound to an arbitrary one.

The old `Option` return collapsed the last two into the same `None` as a
successful insert that displaced nothing, which is why a silently discarded
step return was invisible at the call site.

Three points matter when touching this code:

- `insert_value` is a pure command for the ambiguity decision: it reports
  `AmbiguousIgnored` without emitting an ambiguity diagnostic, so the ambiguity
  path is testable from the outcome alone. `insert_step_return` wraps it and
  owns the localized ambiguity warning. The generated scenario runner and the
  parser-neutral runner call the wrapper.
- `InsertOutcome` is `#[must_use]`. The generated scenario runner is the one
  place where dropping the outcome is correct, and it says so explicitly with
  `let _ = ctx.insert_step_return(…)` rather than relying on an implicit
  discard. Suppressing the warning anywhere else should be justified in review.
- Prefer the accessors over matching where the distinction does not matter.
  `into_previous()` consumes the outcome and yields the displaced override —
  the old `Option` result exactly — and `is_inserted()` answers the boolean
  question without consuming it.

The dropped cases remain dropped: the ADR changed what a caller can observe,
not the runtime policy for unmatched or ambiguous types. Caller-facing upgrade
steps are in the [v0.6.0 migration guide](v0-6-0-migration-guide.md).

## Language-server handler conventions

### Indexed Examples data-row spans

`IndexedExamplesTable::data_row_spans(&self, source)` returns one span per data
row in source order, from the row's first pipe through its last unescaped pipe.
It scans the Examples block span, skips blank and comment lines between rows,
and ignores escaped pipes. The pinned parser truncates extra cells to the
header width, so the span is derived from the source row rather than the parsed
cell count. Identical values on different rows keep distinct spans.

### Canonical extension predicate: `has_extension`

`rstest_bdd_server::handlers::util::has_extension(path, ext)` is the single
canonical predicate for testing a path's file extension in handler code. It
compares the path's final extension against `ext` (supplied without a leading
dot) using ASCII case-insensitive equality, and returns `false` for paths with
no extension.

- **Ownership:** the helper lives in `handlers/util/mod.rs` and is owned by the
  language-server handler layer.
- **Permitted call-sites:** any LSP handler that needs to distinguish `.rs`
  from `.feature` paths (definition, implementation, text-document save, and
  future handlers). Code outside the server crate should not depend on it.
- **Composition rules:** call it directly with a literal extension
  (`has_extension(&path, "rs")`); do not wrap it in per-handler `is_*_file`
  aliases, because such wrappers reintroduce the duplication this helper
  removed. If a handler needs a new file kind, pass the new literal at the
  call-site.

Invariants (ASCII-case insensitivity, rejection of differing extensions, and
behaviour for missing, repeated, and trailing dots) are pinned by the property
suite in `crates/rstest-bdd-server/tests/has_extension_props.rs`.

### Cached feature line indexing

`FeatureFileIndex` keeps its normalized source and a `line-index` `LineIndex`
private, exposing them through `source()` and `line_index()`. The crate-internal
`FeatureFileIndex::new` constructor derives the line index from the source, so
the two cannot drift. Navigation and diagnostic handlers pass
`feature_index.line_index()` to `span_to_lsp_range`, and pass the index itself
to `position_to_byte_offset(&FeatureFileIndex, Position)`, rather than
rescanning the source; that function reads the owner's source and index
together.

- **Dependency:** `line-index` 0.1.2, the rust-analyzer line index. It asserts
  that the indexed text is shorter than `u32::MAX` bytes.
- **Size boundary and admission:** the shared source-admission module in
  `crates/rstest-bdd-patterns/src/source/` owns the single checked admission
  rule and bounded reader used by the macro loader, workspace reads, supplied
  save text, and Rust indexing. Feature limits are an inclusive raw cap of 1 MiB
  (`MAX_FEATURE_RAW_BYTES`) and, in the language server, the exclusive
  normalized ceiling `MAX_LINE_INDEX_SOURCE_LEN` (`u32::MAX`); Rust indexing
  uses an independent inclusive raw cap of 2 MiB (`MAX_RUST_RAW_BYTES`) with no
  newline policy. The pure arithmetic and completion functions in
  `source/kernel.rs` carry Verus contracts; the reader loop, byte retention and
  UTF-8 decoding in `source/mod.rs` are not proved, and the proof boundary and
  compensating evidence are recorded in the ExecPlan. Entry points check
  in-memory text before copying or reserving; stream reads require an observed
  zero-byte read while the source is stable and reject raw excess before UTF-8
  validation, with the normalized ceiling checked after decode. For feature
  indexing, excess maps to `FeatureIndexError::SourceTooLarge { len, max }`
  (`len` is the observed raw or normalized length, except that a disk stream
  exceeding its raw cap reports the first rejected length, the cap plus one;
  `max` is the inclusive raw cap or exclusive ceiling), malformed UTF-8 to
  `FeatureIndexError::Read(InvalidData)`, and other read failures keep their
  `ErrorKind`. Rust indexing reports excess and malformed UTF-8 through
  `RustStepIndexError::Read(InvalidData)` with typed `RustSourceAdmissionError`
  payloads and keeps other I/O error kinds, as documented on `index_rust_file`
  and `index_rust_source` in `indexing/rust/entry.rs`. Owned save text moves
  into the index and a missing terminal LF is appended in place; the parser,
  span scanners, and `FeatureFileIndex` constructor borrow or move the same
  buffer, and `FeatureFileIndex::new` builds the line index once from it. On
  `SourceTooLarge` the save pipeline calls `ServerState::remove_feature_index`
  and `clear_feature_index_diagnostics` from `handlers/text_document.rs`,
  dropping the stale index and its diagnostics so navigation cannot resolve
  stale steps; a `Read` failure only logs, so the previously indexed revision
  stays available until a later save succeeds or is rejected as too large.
- **Fallbacks:** the source-taking adapters (`gherkin_span_to_lsp_range`,
  `lsp_position_to_byte_offset`) build a temporary index for conforming
  sources, and use a linear scan for larger sources. Both paths count UTF-16
  code-unit columns, snap a column inside a surrogate pair forward, and clamp
  past a line's content end or the end of the text.
- **Terminators:** a trailing `\n` or `\r\n` is excluded from a line's content
  end when clamping a column.

### Navigation handler template: `run_navigation_handler`

`rstest_bdd_server::handlers::navigation::run_navigation_handler` is the single
template for LSP navigation requests. It owns the URI-to-path guard, the
`has_extension` check, the cursor-lookup guard, the empty-result guard, and
response wrapping. The definition and implementation handlers supply the domain
seams as closures.

- **Ownership:** the template, its `NavigationRequest` (client inputs, server
  state, accepted extension, and guard reporter), and the `NavigationGuard`
  decision enum live in `handlers/navigation.rs` and are owned by the
  language-server handler layer. The module stays private to `handlers`; none
  of these items is re-exported.
- **Permitted call-sites:** `handle_definition` and `handle_implementation`. A
  new navigation handler must reuse the template rather than copy the guard
  sequence.
- **Composition rules:** the caller supplies the accepted extension, a
  `report_guard` function, a lookup closure that turns a path and cursor
  position into a domain item, a collect closure that returns matching
  locations, and a wrap closure that selects the response variant. The lookup
  and collect closures keep the domain matching logic, the implementation-side
  feature-index fetch, the cursor-miss logging, and the debug fields (`pattern`,
  `step_text`, and `count`); the template must not absorb them. `report_guard`
  is written in the handler's own module, so guard events keep the original
  `handlers::definition` and `handlers::implementation` tracing targets instead
  of taking the template's module; the template never logs a guard itself.
  Keeping the lookup miss in the caller is what lets an unindexed feature file
  report only its missing index instead of an additional cursor miss.

The contract is pinned by the behavioural suites in
`crates/rstest-bdd-server/tests/definition_navigation.rs` and
`crates/rstest-bdd-server/tests/implementation_navigation.rs`, which cover
empty, single-match, multi-match, keyword-filtered, parameterized, `And`/`But`
resolution, and unindexed-file cases. The guard tracing targets, the non-file
and wrong-kind guard messages, and the unindexed-file log sequence are pinned
by the `navigation_logging.rs` suite in `crates/rstest-bdd-server/tests/`. The
template's guard and dispatch invariant is pinned by a `proptest` in
`handlers/navigation.rs`.

## Feature-file rebuild invalidation conventions (roadmap 10.3.3)

Four internal conventions from the 10.3.3 rebuild-invalidation work, so the
next person does not rediscover them.

### The cargo-spawning fixture-crate pattern

Tests that shell out to `cargo` against a copy of a fixture crate follow the
pattern in `crates/rstest-bdd/tests/feature_rebuild_invalidation/`:

- The checked-in fixture (for example
  `tests/fixtures/rebuild_invalidation/`) is a non-workspace crate with a
  trailing `[workspace]` stanza, a committed `Cargo.lock`, and only the
  dependencies its own sources reach. It does not need to mirror
  `tests/fixtures/minimal/` clause for clause: what matters is that every
  package it resolves is one the workspace also resolves, which the alignment
  pass below enforces. A requirement no fixture source imports still enters the
  resolved graph, so an unused dependency can fork a shared crate just as a
  wrong version can.
- Refresh the two feature-rebuild fixture lockfiles together with
  `make update-feature-rebuild-fixtures-lock`, or refresh them with the rest of
  the fixture set through `make update-fixture-lockfiles`. The dedicated target
  seeds both locks from `tests/fixtures/minimal/Cargo.lock` before Cargo
  resolves the fixture-specific root and `rstest 0.26.1` closure required by
  `#[scenario]`; the shared target seeds from the root `Cargo.lock` instead.
  Either way the fixtures resolve inside the workspace graph — the minimal
  fixture is itself a discovered fixture, so its lockfile is held to the same
  alignment requirement — and nested `--offline` runs reuse the dependency
  resolution already populated by CI.
- Keep every fixture's resolved graph inside the workspace's. A nested
  `cargo test` resolves through the fixture's own lockfile, so a crate the
  fixture pins to a version or source the workspace did not pick is a compiled
  unit the workspace build cannot lend it and the nested run builds a second
  time. Because the nested lanes serialize behind the `cargo-spawning` test
  group, that duplication is paid on the critical path of every cold CI lane.
  `make check-fixture-lockfiles` therefore runs
  `scripts/fixture_lockfile_alignment.py` after the `--locked` validation: it
  reads the root `Cargo.lock` and each fixture's, compares them as sets of
  `(name, version, source)`, and fails naming every package that only the
  fixture resolves. The fixture's own crate is excluded — it is the one
  legitimate addition — and two fixtures are exempt by path in
  `EXEMPT_FIXTURES`, each for a structural reason: `ui_lints` builds through
  its own `CARGO_TARGET_DIR` so its artefacts are isolated anyway, and
  `published-gpui-api` exists to resolve `gpui` from crates.io instead of the
  workspace's vendored path. The regression pin is
  `test_the_repository_itself_is_aligned`, which fails with the duplicated
  packages when a bump re-forks a fixture.
- The tooling splits along the same lines as the concern it models.
  `scripts/fixture_lockfile_packages.py` is the reading layer: it parses a
  lockfile or a `[package]` table and answers with `(name, version, source)`
  identities, and it is the only module that imports `tomllib` for this purpose.
  `scripts/fixture_lockfile_alignment.py` owns the comparison policy and
  re-exports the reading, so a caller needs one import.
  `scripts/fixture_lockfile_cargo.py` owns the Cargo invocations, and
  `scripts/check_fixture_lockfiles.py` is the gate that wires discovery,
  refresh and reporting together. Keep the split: the reading is shared by the
  comparison and by its own tests, and folding it back into either consumer
  pushed that consumer past the 400-line module budget.
- Within that split, the alignment comparison is a query and the Cargo work is
  a command. `alignment_divergences` returns each diverging fixture as a
  `(manifest, packages)` pair and writes nothing; `alignment_failure` renders
  one pair and `check_alignment` owns the stream output, so a caller that wants
  the structure never has to capture a stream to get it. On the command side,
  `fixture_lockfile_cargo.seed_and_resolve` performs the write — copying the
  root lock beside the fixture, then resolving through its injected resolver —
  which is why it lives with the other Cargo invocations rather than in the
  alignment module. Tests that only read use the query; the seeding is tested
  at its own filesystem boundary with a temporary fixture and a stub resolver.
- `check_alignment` is a composition and `check_alignment_or_failure` is the
  boundary that wraps it. The comparison propagates `LockfileUnreadableError`,
  because a lockfile it cannot read is not a divergence it can describe and
  inventing an empty graph for one would let the gate pass over the very
  fixture it exists to check. A command boundary must therefore catch it rather
  than let it escape: the wrapper prints the gate's own `error:` report and
  returns 1, which is what both entry points call, so a missing or malformed
  root lockfile reaches the user as the documented exit code instead of an
  unhandled traceback.
- Validate the whole standalone-fixture set with
  `make check-fixture-lockfiles`. The gate runs
  `scripts/check_fixture_lockfiles.py`, which discovers every workspace opt-out
  manifest that uses local `path` dependencies and commits a `Cargo.lock`, then
  proves each lockfile still resolves with `cargo metadata --locked` and that
  the resolved graph of every fixture outside `EXEMPT_FIXTURES` stays inside
  the workspace's (see the alignment pass above). The target depends on
  `check-published-gpui-e2e-lock` because the staged published-GPUI end-to-end
  fixture patches crates.io names onto `target/` artefacts and is invisible to
  the script's discovery. CI runs the same target after the workspace build,
  and the Dependabot refresh workflow regenerates the set with
  `make update-fixture-lockfiles`, which mirrors the same two halves through its
  `update-published-gpui-e2e-lock` prerequisite, so the check and the refresh
  path always agree on which fixtures are authoritative. A stale lockfile
  therefore fails before the behavioural nested-Cargo tests can mask the drift.
- A refresh seeds each fixture's lockfile from the root `Cargo.lock` before
  re-resolving it, which is what keeps the result aligned: seeding pins every
  shared crate to the workspace's choice, leaving Cargo only the fixture's own
  additions. `published-gpui-api` is listed in `SEED_EXCLUDED_FIXTURES` and is
  re-resolved from its own lockfile instead. Seeding is categorically wrong for
  it — its crates.io-only packages exist to prove the published `gpui` resolves
  without the workspace's vendored path, and a seed replaced them with the
  workspace's resolution, so the fixture silently stopped testing what it was
  written to test. Its `make update-published-gpui-api-lock` target owns that
  lockfile. Seed exclusion is deliberately a separate set from
  `EXEMPT_FIXTURES`: `ui_lints` is excluded from the alignment comparison but
  is still seeded, because aligning it costs nothing even though its isolated
  `CARGO_TARGET_DIR` means it cannot borrow the workspace's units.
- Manifest paths in this tooling are rendered with forward slashes on every
  platform. `scripts/check_fixture_lockfiles.py --list` and the stale, refresh
  and prefetch failure reports all render a repository manifest through
  `PurePath.as_posix()`, so a fixture reads as `crates/rstest-bdd/...` on
  Windows as well as on Linux. The reports are read by people and asserted by
  tests against paths written the repository's way, and the native separator
  made the same fixture spell itself two ways; three Python tests failed on the
  Windows lanes and nowhere else before this was settled. `as_posix` is applied
  where a path becomes text and nowhere else: the filesystem is still addressed
  through `Path`, so this is a display contract, not a path-handling one.
- Tests that need a temporary fixture write its manifest through the
  `write_manifest` factory fixture in `scripts/tests/conftest.py`, which takes
  the temporary root and package name and answers with the manifest path. The
  manifest shape is a contract with discovery — its own `[workspace]` opt-out
  stanza and a local `path` dependency — so it is written from one definition
  rather than repeated per test. Everything that differs between scenarios
  stays local: each test still writes its own lockfile data and asserts its own
  outcome.
- The Dependabot lockfile refresh runs in
  `.github/workflows/refresh-derived-fixture-lockfiles.yml`, which triggers
  only on `pull_request_target` events from Dependabot (`dependabot[bot]`) that
  touch the configured Cargo manifest paths (the workspace root, `crates/**`,
  and the two published-GPUI fixtures). The job runs only for pull requests
  Dependabot opened from branches in this repository. The job checks out the
  pull request head SHA, refreshes every standalone fixture lockfile with
  `make update-fixture-lockfiles`, commits only `**/Cargo.lock` paths, and —
  when nothing changed — validates the no-op refresh with
  `make check-fixture-lockfiles`. The workflow's push step is a shell-safety
  invariant: `github.event.pull_request.head.ref` is untrusted input, so the
  step assigns it only through the step-level `HEAD_REF` environment variable,
  and the push command must remain `git push origin "HEAD:$HEAD_REF"`. Do not
  interpolate `github.event.pull_request.head.ref` directly into a `run:`
  block: a ref name may carry shell metacharacters, and inline substitution
  would hand the shell executable script instead of quoted data. The property
  and shape contracts in
  `tests/workflow_contracts/derived_fixture_lockfiles_test.py` — run through
  `make test-workflow-contracts` — enforce this contract, including a
  Hypothesis test that executes the push step against generated hostile ref
  names.
- Every test route pre-fetches standalone fixture dependencies with
  `make prefetch-fixture-deps`, which runs
  `scripts/check_fixture_lockfiles.py --fetch`: that mode runs
  `cargo fetch --locked --manifest-path <fixture>/Cargo.toml` for every
  discovered fixture, filling `~/.cargo/registry` from the committed lockfile
  without building anything. Discovery is shared with the gate, so the prefetch
  covers exactly the fixtures the gate validates.
- Every `--fetch` run closes with exactly one machine-readable metrics record,
  whether every fixture downloaded, some failed or Cargo could not be started
  at all: a single line prefixed `fixture-prefetch-metrics:` whose JSON payload
  carries `schema_version` (currently `1`), `total`, `succeeded`, `failed`,
  `elapsed_ms`, `outcome` (`success` or `failure`) and `cache_outcome`. An
  unstartable Cargo fails each fixture rather than aborting the prefetch run,
  while the check and refresh modes still fail fast. The record holds counts, a
  duration and the outcome only — never a manifest path, crate name, command
  line, environment value, URL or Cargo output — so a job log can be aggregated
  without exposing anything about the machine that produced it. The line rides
  the stream matching the outcome: standard output beside the success summary,
  standard error beside the failure reports, so a reader capturing one stream
  never mistakes a failed prefetch for a clean one. The elapsed time covers the
  whole operation, every fixture included, not the first fetch. `cache_outcome`
  is `unknown`, and must stay that way until Cargo offers machine-readable
  evidence: `cargo fetch` reports a download only as a human-readable progress
  line and prints nothing when the crate is already cached, so the absence of a
  download line proves nothing and the record never infers a cache hit from
  silence.
- It is needed because the nested-cargo harnesses
  (`crates/rstest-bdd/tests/feature_rebuild_invalidation.rs` and its
  `harness/addition.rs` module) build their fixtures with `--locked --offline`,
  and no route runs an outer online workspace build that would warm that cache.
  `make test` depends on the target; the mutation lane passes it as the
  reusable workflow's `setup-commands`, which runs in each mutants job before
  cargo-mutants starts; and Nextest runs the *same* fetches as setup scripts
  before any test binary starts. The two roles are different and both are
  needed: the prefetch is the only step that may reach the network, and the
  setup scripts only validate what it left, because they run with
  `--locked --offline` and cannot fetch a missing package themselves. A direct
  `cargo nextest run` against a cold cache therefore fails in its setup
  scripts; run `make prefetch-fixture-deps` first, or go through `make test`,
  which does. A direct run also requires `uv` and Python 3.14 on the host,
  because every setup command launches the validator through
  `uv run --no-project --offline --python 3.14` (`.config/nextest.toml`,
  [ADR-0034](adrs/adr-0034-invocation-scoped-fixture-cache-validation.md)).
  Without it the baseline fails, because nothing has downloaded the crates the
  fixture lockfiles pin (`proc-macro-error-attr3` was the crate that surfaced
  it).
- One `make test` validates this cache once, not once per Nextest invocation.
  The suite starts four Nextest runs (two preparation passes and the two
  matching test passes), and Nextest applies the default profile's setup
  scripts to each. Before the first run, `make test` executes the locked,
  offline fetch for every covered manifest once and writes an invocation-scoped
  receipt (`scripts/validate_fixture_cache.py`,
  [ADR-0034](adrs/adr-0034-invocation-scoped-fixture-cache-validation.md)). The
  receipt records the resolved Cargo home, a random per-invocation token, a
  digest over every workspace and local path-dependency manifest, a digest of
  the repository's, its ancestors', and the Cargo home's configuration files,
  and the SHA-256 of every covered manifest and lockfile. Each setup command
  reuses it only while those inputs and its own entry still match; the owner
  compares each manifest's pre- and post-fetch evidence and a
  size/modification/change fingerprint of every manifest, lockfile, and config
  file with the values it intends to publish, rechecks both at the end, and
  writes nothing unless the whole set matches. The Makefile also exports the
  token, generates it per invocation, and starts a watcher that removes the
  receipt when make exits, so a failed run leaves nothing reusable; the watcher
  must acknowledge readiness before the owner reports success, and a watcher
  that cannot start or exits first removes the receipt and fails the run. A
  direct `cargo nextest run`, the coverage lanes, and the mutation lane have no
  receipt, so their setup commands run the same locked, offline fetch as
  before. A missing, unreadable, or mismatched receipt revalidates offline
  rather than skipping. The owner, setup mode, effect boundary, and reporting
  are separate modules: `validate_fixture_cache.py` (owner and command line),
  `fixture_cache_setup.py` (Nextest setup mode), `fixture_cache_effects.py`
  (receipt persistence and watcher launch), and `fixture_cache_reporting.py`
  (rendering only), joined by the injected context in
  `fixture_cache_context.py`. The evidence lives in `fixture_cache_receipt.py`,
  its configuration and fingerprint inputs in `fixture_cache_inputs.py`, the
  strict JSON boundary and atomic write in `fixture_cache_receipt_io.py`, the
  cleanup watcher in `receipt_cleanup.py`, and the shared readiness marker in
  `fixture_cache_ready.py`. The publication effects enter through the context's
  `PublicationEffects`, and the launcher, clock, and sleep are parameters.
  Every build or test Cargo command the suite runs after the prefetch passes
  `--offline` explicitly, because `.cargo/config.toml`'s `[env]` default does
  not apply to the outer Cargo. The validation emits a
  `fixture-cache-validation-metrics:` record whose `elapsed_ms` covers only
  that validation, not nested compilation, compile admission, or the test runs.
- Keep the two mechanisms apart: `make check-fixture-lockfiles` proves a
  lockfile still resolves against a full, online registry view and never passes
  `--offline` (a lockfile that only resolves from a partial cache would hide
  the drift it exists to catch), while the rebuild-invalidation experiment
  keeps its own `--offline` runs because it verifies reproducible nested-Cargo
  behaviour. The prefetch only makes those offline runs resolvable; it never
  stands in for the gate.
- Every nested `cargo` invocation uses a controlled child environment:
  `.env_clear()` plus a captured snapshot of the parent, with `CARGO_MAKEFLAGS`,
  `CARGO_PKG_*`, and `CARGO_LLVM_COV*` stripped, and `CARGO_TARGET_DIR`
  inherited or defaulted to the workspace `target/`. The caller names the
  coverage destination: `ProfileDestination::ChildScratch` redirects an
  inherited `LLVM_PROFILE_FILE` under the scratch so nested coverage never
  merges into the parent's gated profile, while `ProfileDestination::Caller`
  keeps the inherited pattern for the process under test. Only the latter
  measures anything — `cargo llvm-cov` merges just the `.profraw` files named
  by the pattern it exported, so a redirected process reports as untested code
  rather than as a missing profile.
- The child runs under the harness's own wall-clock bound via
  `env!("CARGO")`, and its stdout/stderr pipes are drained by reader threads
  while the run polls for exit — a voluminous `--message-format=json` build
  would otherwise deadlock on the pipe buffer.
- The binary is registered in the `cargo-spawning` nextest group
  (`max-threads = 1`); when adding another such test, update the worst-case
  arithmetic comment in `.config/nextest.toml`.

### Test-spawned Cargo must run offline (ADR-0030)

Every Cargo process a test starts is a potential registry client, and it holds
the host's package-cache lock while it resolves. The contract has three layers
and a proof; [ADR-0030](adrs/adr-0030-offline-nested-cargo-test-contract.md)
carries the rationale, and this section is the working checklist.

**Adding a Cargo spawn.** Build the command in a pure function that returns it
without running it, next to the code that calls it. Give it `--offline` and
`--locked` when it compiles anything, and set
`.env("CARGO_NET_OFFLINE", "true")` on the child. Add a unit test that reads
`get_args()` and `get_envs()` and asserts both, so the intent is reviewable
without a Cargo run. If the command is handed to another function that may
append arguments, run it inline instead: a handoff makes the spawn
unreviewable, and Concordat's `nested-cargo-offline-tests` rule reports it as
`indeterminate` rather than offline.

**Adding a fixture manifest.** A test that builds a fixture must have its
packages present before the run starts. Add the manifest to the project's
prefetch route and, in this repository, to the `[[profile.default.scripts]]`
setup list in `.config/nextest.toml`;
`tests/workflow_contracts/offline_test_contract_test.py` fails until the
literal list matches the manifests the tests actually spawn.

**On a setup-script failure.** Nextest reports `error: setup script failed`
before any test runs. That is the intended signal for a cold cache: run
`make prefetch-fixture-deps` online once, then re-run the suite. Do not drop
`--offline` from the setup script to make it pass, and do not treat the failure
as a flaky test.

**Fetching something new.** `.cargo/config.toml` sets
`CARGO_NET_OFFLINE = "true"` under `[env]` *without* `force`, so one command
can opt out: `CARGO_NET_OFFLINE=false cargo add <crate>`. Keep `force` off.
Ordinary `cargo build` is unaffected either way, because Cargo ignores `[env]`
when resolving its own build.

**What the proof profile is for.** `cargo nextest run --profile offline-proof`
runs every test on Linux inside `unshare --net`, so a green run demonstrates
the suite needs no network at all. It inherits the default profile's setup
scripts, timeouts and test groups; `cargo nextest show-config test-groups`
confirms the group limits survive. Locally it needs unprivileged user
namespaces: if `unshare --net --map-current-user true` fails, the host's
AppArmor policy is restricting them, and the CI lanes relax
`kernel.apparmor_restrict_unprivileged_userns` before the suite starts.

### Macro-emitted token streams carry no absolute path literal

The `#[scenario]` and `scenarios!` expansions must not embed an absolute
`CARGO_MANIFEST_DIR` path as a literal. The tracking binding (an anonymous
`include_bytes!` const, one per bound file, emitted at item scope) constructs
its path with `concat!(env!("CARGO_MANIFEST_DIR"), "/", <relative literal>)`,
and the embedded `__RSTEST_BDD_FEATURE_PATH` constant is manifest-relative
(absolute only when the file lies outside the manifest directory). The property
is pinned by the token-shape tests in
`crates/rstest-bdd-macros/src/codegen/tracking/` and the metadata-literal test
in `codegen/scenario/runtime/tests/` — keep those in mind before touching the
path plumbing in `macros/scenario/paths.rs` or
`macros/scenarios/test_generation/`.

### `googletest` and `pretty_assertions` house style

The repository's first adoption of `googletest` (ExecPlan Decision D1). Use
`assert_that!` / `expect_that!` and matchers (`eq`, `is_true`,
`contains_substring`, …) where an assertion expresses a *property* rather than
raw equality, and `pretty_assertions` for the structural-equality diffs. Inside
`#[scenario]`-generated bodies there is no `#[gtest]` test context, so step
functions must use the panic-mode `assert_that!`; `expect_that!` and its
deferred multi-failure reporting require the `#[gtest]` attribute, which plain
(non-scenario) tests attach as `#[rstest]` then `#[gtest]` — both attribute
orders work, and a `-> Result<()>` body's assertion results are panics, not
errors to propagate.

### Tested living documentation

`docs/users-guide.md` (and any future user-facing document) can carry fenced
examples that the test suite executes. Each executed example is introduced by
an HTML-comment marker that must immediately precede the fence, ignoring blank
lines:

```text
<!-- tested-example: scenarios-build-script -->
```

The extractor lives in `crates/rstest-bdd/tests/documentation_examples/` and
enforces the rules regionally — the regions under enforcement are a small
explicit list of `(document, section-heading)` pairs: the guide's "Feature file
rebuild invalidation", "Importing `rstest-bdd`", "Doc strings", and "Debugging
data table errors" sections. Inside an enforced region every fence must be
marked; duplicate or empty identifiers and language-less or unterminated fences
are hard errors. The `scenarios-build-script` example is the recipe currently
executed: the suite writes it into a fixture crate's `build.rs`, adds the
`build` key, and proves a newly added `.feature` file is compiled and run by
the next `cargo test`. To add a new executable example, add the marker + fence
in an enforced region and consume it with `documented_example("id")` from a
test.

### Rust indexing results and recoverable diagnostics

`index_rust_source` and `index_rust_file` return
`Result<RustStepIndexResult, RustStepIndexError>`. A successful
`RustStepIndexResult` owns both the `RustStepFileIndex` and the per-function
`RustStepIndexDiagnostic` values. A whole-file read failure or `syn` parse
failure is fatal; the handler logs it and retains the previous file index.

Invalid step attributes on one function are recoverable. The collector keeps
valid neighbouring definitions and reports `MultipleStepAttributes` or
`InvalidStepAttributeArguments` for the affected function. The save handler
stores the valid index, publishes those diagnostics, and republishes feature
diagnostics so a partially valid Rust file remains useful for navigation.

## Named textual-field binding

The macro crate keeps named `StepArgs` captures and named `DataTableRow` fields
on one internal metadata boundary in `named_fields.rs`. `NamedFieldSpec`
records the Rust field identifier, source name, target type, shared
`ScalarConversion`, and a source-specific `MissingValuePolicy`. Its
`scalar_parser_expression` helper emits the common trim, `parse_with`,
`String`, truthy, and `FromStr` conversion path.

The step-capture and data-table adapters remain responsible for their own
lookup and missing-value rules. Step captures require a closed, complete set of
placeholder names; data tables retain optional, default, and truthy policies
and row/column context. The shared layer is macro-internal and consumes
borrowed source expressions, so it does not impose an owned map or a runtime
parser registry on either path. New named textual sources should reuse the
field specification and scalar conversion boundary while supplying their own
source context and missing-value policy.

### Scoped language-server lookup

Rust indexing returns the public step index plus internal scenario-binding
metadata. `scenario_bindings.rs` records each `#[scenario]` or `scenarios!`
feature target and its closed library list, resolving `crate::`, `self::`, and
`super::` library paths from the enclosing module. The binding parser also
reads the `attributes` argument syntactically: a policy path is accepted for
both binding kinds, `attributes = []` (callable emission) is accepted for
`#[scenario]` only, and `scenarios!` rejects list forms. A non-empty list and a
duplicate `attributes` argument produce a malformed-binding diagnostic and no
binding. Malformed bindings or bindings without a feature target are ignored
with structured warnings that identify the operation, source location, failure
category, and fallback state. `ScenarioScopeRegistry` resolves valid targets
against the Rust source path, normalizes order-equivalent library lists, and
returns `ScenarioScopeConflict` when distinct closed scopes target one feature.
Handlers then use no candidates rather than merging scopes. Feature handlers
obtain candidates through `ServerState::steps_for_feature_keyword`, and
Rust-to-feature checks use `ServerState::feature_selects_library`. This keeps
language-server completion, navigation, and diagnostics aligned with runtime
vocabulary: omitted libraries select only `rstest_bdd::global`, while an
explicit list does not add global definitions or precedence by list order.

Scope resolution is a pure query, so `ScenarioScopeConflict` is data and no
read path logs it: `textDocument/definition`, `textDocument/implementation`,
and every diagnostic computation must be able to answer without an external
side-effect. `ScopeAlerts` in `server/scope_alerts.rs` is the single
publication boundary. Both index mutations — the feature-index result and the
Rust scenario-binding replacement — call `ServerState::report_scope_conflict`
(or `report_indexed_scope_conflicts` for the indexed feature set), which warns
only on the first observation of a `(feature file, conflicting scope set)`
pair. A feature that stops conflicting forgets its pair, so resolving and then
reintroducing the same disagreement is reported again instead of being
suppressed by stale state. New read paths must follow the same rule: return the
conflict or a default, and leave announcement to indexing.

### Workspace-root capability and feature-source boundary

`WorkspaceRoot` is the server-side capability for disk-backed feature reads. It
validates that a requested path is beneath the retained root, rejects
parent-directory traversal and non-UTF-8 relative paths, and reads through the
capability-scoped directory. Opening the capability is blocking. The
`initialize_async` lifecycle handler backgrounds discovery and root opening in
`spawn_blocking`, emits `WorkspaceReadyEvent` when preparation completes, and
lets the router install the prepared capability. Discovery and root-opening
failures are logged and remain non-fatal, so initialization still returns its
normal result. Did-save notifications received while the workspace capability
is being prepared are replayed in arrival order on the router task after
`WorkspaceReadyEvent` installs the capability. The pending queue coalesces
newer saves for the same URI and is bounded to 128 distinct notifications and 4
MiB of combined URI and source text. A save that would exceed either limit is
dropped and recorded as a deferred-save outcome; the queue therefore cannot
retain unbounded editor input while preparation is blocked.

`ServerState::index_feature_file` delegates the disk boundary to
`WorkspaceRoot::index_feature_file`, the single server-side disk adapter shared
by immediate saves and deferred replay. It validates the workspace-relative
path, opens the file through the retained directory capability, reads it with
the shared bounded reader, and passes the owned buffer to
`index_feature_source_owned`. The feature indexer therefore parses source text
and does not perform filesystem access. A save notification that includes
source text moves that `String` directly to the owned indexer, avoiding a
second read and a race with the editor's on-disk write; the borrowed public
`index_feature_source` admits before copying and allocates one buffer with room
for the optional terminal line feed. Both owned paths append the synthetic line
feed in place after admission and move the buffer into `FeatureFileIndex::new`
without a post-parse clone.

Navigation reads must use the retained index rather than the filesystem.
`FeatureFileIndex::source()` returns the same normalized text the indexer
parsed, and `FeatureFileIndex::line_index()` returns the cached line index
built from that text. Navigation and diagnostic span conversions use the cached
accessors, and position conversion takes the index itself so the source and
index cannot be supplied inconsistently. A re-read would step outside the
`WorkspaceRoot` boundary and could observe text newer than the indexed steps,
shifting the reported ranges away from the spans they describe.

### Workspace lifecycle composition root: `WorkspaceLifecycle`

`crates/rstest-bdd-server/src/server/lifecycle.rs` owns `WorkspaceLifecycle`,
the in-flight workspace-lifecycle state for one server instance. It groups the
client workspace folders, the monotonic initialization identifier, the
preparation-pending flag, the owned background `WorkspaceTask`, and the bounded
`DeferredDocumentSaves` queue. `ServerState` remains the composition root: it
owns the discovered `WorkspaceInfo`, the `WorkspaceRoot` capability, and one
`workspace_lifecycle` field, which it exposes through `workspace_lifecycle` and
`workspace_lifecycle_mut`. A repository-wide sweep found no other lifecycle
abstraction, so this sub-struct is the single owner.

- **Ownership boundary.** `WorkspaceLifecycle` lives in the server crate's
  `server` module. It is not part of the library's supported API: the module is
  `#[doc(hidden)]`, and `server.rs` imports the type privately rather than
  re-exporting it. It is reachable outside the library only because the binary
  target is a separate crate; that target may use exactly the task-handle
  methods it needs to wire the router.
- **Permitted call-sites.** The composition root and its four production
  callers own the lifecycle: `handlers/lifecycle/mod.rs` finishes preparation,
  clears the task, and reads the deferred count; `handlers/deferred_replay.rs`
  checks initialization currency and replaces or clears the task;
  `handlers/text_document.rs` reads the preparation flag, defers a save, and
  reads the deferred count; and `main.rs::configure_router` replaces and takes
  the task. Tests reach the same accessors. Everything else must go through
  `ServerState`.
- **Composition rules.** `ServerState::begin_workspace_initialization` remains
  the single orchestration transaction: it clears `workspace_info` and
  `workspace_root` on the composition root, then delegates folders, identifier,
  task, pending flag, and deferred saves to `WorkspaceLifecycle::begin`.
  `begin` and `set_folders` are `pub(super)`, so only the composition root in
  `server.rs` can start a transaction; visibility, not documentation alone,
  prevents a handler from bypassing the clearing of `workspace_info` and
  `workspace_root` across a retry. Those two fields stay on `ServerState` and
  are not lifecycle fields. Read the lifecycle through `workspace_lifecycle()`
  and mutate it through `workspace_lifecycle_mut()`; do not add per-operation
  forwarding wrappers on `ServerState`.

The behaviour is pinned by the retry, deferred-save, and delivery-failure tests
under `crates/rstest-bdd-server/src/handlers/lifecycle/tests/`, by the
stale-replay test in `handlers/deferred_replay.rs`, by the task-cancellation
and forced document-limit rejection tests in `server/lifecycle/tests.rs`, and
by the `proptest` transition invariants in
`server/lifecycle/tests/properties.rs` (stale-finish rejection, clearing on
`begin`, bounded queue admission through `WorkspaceLifecycle`, and identifier
wrap-around). The `pub(super)` boundary is pinned by the
`lifecycle_begin_private` and `lifecycle_set_folders_private` trybuild
compile-fail fixtures under
`crates/rstest-bdd-server/tests/fixtures_workspace_discovery/`. Each holds one
error: the build standard's parallel frontend does not fix the order in which
rustc reports errors from separate function bodies, so a snapshot holding
several would compare unequal on some runs.

### Bounded indexing metrics

The on-save handlers record the counter `rstest_bdd_server_indexing_total` with
exactly two labels: `operation` and `outcome`. Both label values come from fixed
`&'static str` match arms; paths, error messages, and other unbounded input
must not become metric labels.

`operation` is `feature` or `rust`. A successful save records `success`; a Rust
result also records one `recoverable-diagnostic` outcome per diagnostic.
Feature failures use `workspace-root-unavailable`, `workspace-boundary-failure`,
`non-utf8-path`, `read-failure`, `parse-failure`, `docstring-span-failure`, or
`source-too-large` (mapped from `FeatureIndexError::SourceTooLarge`). Rust
failures use `read-failure` or `parse-failure`. Keep new outcomes in the
corresponding exhaustive mapping and preserve the two-label shape.
Recorder-backed tests in `handlers/text_document.rs` pin the metric name,
labels, and representative outcomes.

Workspace preparation and deferred-save lifecycle events use
`rstest_bdd_server_workspace_preparation_total`, with fixed `operation` and
`outcome` labels. `rstest_bdd_server_deferred_document_saves` reports the
current bounded queue depth, and
`rstest_bdd_server_workspace_preparation_duration_seconds` records preparation
time. Do not add paths, package names, source text, diagnostic text, or other
unbounded values to any metric label.

## The parser-neutral runner (`rstest_bdd::runner`)

`crates/rstest-bdd/src/runner/` executes a scenario that a caller has already
parsed, so a frontend other than Gherkin can reuse the step registry, skip
policy, and outcome types. The module and its invariants are ADR-0018's
subject; this section records the conventions a change to it must follow.

### The engine split, and the rule it exists to enforce

`run_scenario` and `run_scenario_async` are thin adapters in `runner/mod.rs`.
Each splits the scope into its skip-policy input and its context, then
delegates to `engine::drive_sync::drive` or `engine::drive_async::drive`.
Everything a run *decides* lives in `engine/policy.rs` — the classifier that
reads a step result into a terminal verdict, and the assembler that builds the
outcome from the recorded invocations.

**The drivers contain no decision.** A driver walks the plan, invokes the
step-execution path, and stops at the first terminal event; a policy question
that appears in a driver — "should this skip count as a failure?", "which
failure outranks which?" — belongs in `policy.rs`, where it is reachable from
both runners and from a unit test that needs no registry.
`engine/policy_tests/` compiles `policy` and the drivers into the same binary,
which is what keeps the lookup-only rule honest: `policy` may be tested without
a registry, so a policy decision that has been left in a driver shows up as an
untestable one rather than as a subtly different async path.
`scripts/check_rs_file_lengths.py` is the forcing function for splitting a
module that outgrows its file; the
`docs/complexity-antipatterns-and-refactoring-strategies.md` thresholds are the
forcing function for moving a decision out.

The two driver loops are deliberately **not** shared (D23). A merged loop would
need an `Either`-shaped abstraction over "await or do not await" whose branch
would be exactly the thing under test, and the equality they must satisfy
(INV-5) is asserted by comparing whole outcomes, not by construction. Treat the
duplication as a checked property rather than as an accident to tidy away.

### Source identity, and the runtime-error tripwire

Runner outcomes carry frontend-supplied source identity; runtime errors never
do. Every `ScenarioOutcome` carries a crate-private `ScenarioIdentity` built
once from the plan, and `ScenarioFailure` is opaque: a step failure stores the
failing invocation's `SourceLocation`, a forced skip stores the whole
`ScenarioSkip`, and both expose `step_source()`. `scenario_path()` and
`scenario_line()` are on both types. `Display` renders a step failure's step
path when present and the scenario path otherwise; an ambiguous-step failure is
the exception, rendering the registry's stored message with no plan path. A
forced skip or an empty plan renders no path, so read the document from
`scenario_path()`. Neither `Display` reads the plan's path out of an
`ExecutionError`, and no accessor derives one by parsing an error string.
Branch on `failure.site()` when the kind of failure matters.

`crates/rstest-bdd/src/execution/error/shape_tests.rs` destructures every
released runtime-error shape without `..`. If it fails to compile, a variant or
field was added to `ExecutionError`, `StepError`, `MissingFixturesDetails`, or
`StepExecutionRequest`; do not widen the tripwire. Carry the new information on
the runner's outcome instead, or record why the released shape must change. Its
downstream twin is `tests/ui_macros/runtime_error_shapes_compile.rs`, a
trybuild pass case that destructures the same shapes field by field; it fails
if a released field stops being nameable.
`tests/ui_macros/runtime_error_shape_missing_field.rs` is the matching
compile-fail case, pinning E0027 when a field is omitted. Both run in
`step_macros_compile`; to exercise that driver after a change to this layer, run
`cargo test -p rstest-bdd --test trybuild_macros step_macros_compile`.
`runner/tests/surface.rs` polices the other direction: no frontend word may
appear in the runner's non-comment text.

The focused commands for a change to this layer are:

```plaintext
cargo nextest run -p rstest-bdd -E 'binary(runner_sources)'
cargo nextest run -p rstest-bdd -E 'binary(runner_sequence_props)' --no-capture
cargo nextest run -p rstest-bdd -E 'test(/runner::/)'
```

`runner_sources` holds the executed-run tables and the source-identity
behavioural scenarios; `runner_sequence_props` holds the SRC-1..SRC-6, SRC-9,
and SRC-10 properties and their corruption controls; the `runner::` filter
covers the fold, rendering, and contract unit tests. SRC-7 is policed by the
tripwire and `runner/tests/surface.rs`, and SRC-8 by the executed-run table and
the fold-source unit tests. The source properties pin their case budget and
seed, so their classification floors are exact rather than statistical; the
sequence suite's `named_witnesses` floors are measured, not deterministic.

### Why runner tests are integration tests (D21)

Any test that calls `run_scenario` or `run_scenario_async` must live in
`crates/rstest-bdd/tests/`, however little it needs. The first registry lookup
builds `STEP_MAP`, whose duplicate-step `assert!` fires on the pattern
`registry/introspection.rs` registers twice on purpose — so the unit-test
binary cannot reach the registry *at all*, and a runner test there can only end
as an unresolvable failure. This is not a preference:
`runner_instrumentation.rs` was first written as a unit module on the narrower
reading that a non-resolving test would escape the rule, and all six tests
panicked.

### `#[serial]` and child processes in runner tests

Skip policy is read from process-global environment state, which normally forces
`#[serial]` plus a changed environment on any test that touches it. D10 is
what mostly removes the need: policy is resolved **once per run**, at scope
construction, and recorded on the outcome, so a test can assert the *relation*
between the inputs and outputs rather than the absolute value that a concurrent
test might be mutating. The resolution event carries both inputs and both
outputs for exactly this reason.

The remaining constraint is narrower than it looks, and it is what the
instrumentation tests actually do: a test that does not run in a child process
with its own environment must not assert an absolute policy value, because
`config` reads `fail_on_skipped` once per scope while the doctests in the same
crate also read it, and `#[serial]` gives no protection across binaries. Assert
the relations the resolution event records instead:

```plaintext
allow_skipped  == plan_allows_skipping || !fail_on_skipped
forced_failure == !allow_skipped && fail_on_skipped
```

Both hold under either value of `fail_on_skipped`, and both are falsifiable,
which is what lets the test pass without controlling the ambient setting. Note
the first is *not* `allow_skipped == !fail_on_skipped` in general: a plan that
sets `allow_skipped(true)` keeps that permission whatever the ambient policy
says. The two agree only for a plan that does not allow skipping, which is the
case in `runner_instrumentation.rs` and why that test can use the short form.

### The cancellation-harness pattern

Cancelling a run is only observable if the test owns the polls, so
`crates/rstest-bdd/tests/runner_cancel.rs` does not `block_on` the future and
then look at the result. It polls a `Pin<&mut Fut>` by hand with
`std::task::Waker::noop`, using no executor at all: construct the future, poll
it until a parked gate step reports it has been entered, drop the future, and
then assert the consequences — that the gate's own drop probe fired exactly
once, and that the scope's cleanup guard still ran. A `block_on` would drive
the future to completion, which is the case that is *not* under test, and an
`assert!` on a status would be satisfied by a run that never cancelled at all.

Three details are load-bearing rather than incidental, and a new harness that
omits any of them will pass while testing nothing:

1. **A progress witness.** "No outcome was observed" is true of any future
   dropped before `Ready`, in every implementation, correct or broken. Record a
   counter inside the gate's own `poll` and assert it non-zero *before* the
   drop assertions, or a test that never reached the gate passes for the same
   reason a correct one does.
2. **A bounded poll loop, not a single poll.** `Waker::noop`'s `RawWaker`
   ignores `wake`, so a future re-polled only on a wake hangs forever. Loop
   until the gate reports entry, with an iteration cap that means "the gate is
   genuinely unreachable" when it trips.
3. **A drop probe that cannot be satisfied by accident.** The probe must be
   owned by the gate future itself rather than by the closure that builds it —
   otherwise it is dropped when that closure is, and the post-drop assertion
   holds whether or not the gate was ever reached. Assert the count is **zero**
   before the drop as well as one after.

Keep the counters thread-local. `cargo test` gives each test a thread and
nextest gives each its own process, so a pair of `static` counters is shared
under the first and private under the second: the same file would be correct
under one runner and racy under the other. `#[serial]` would also work and is
weaker — with no executor to move work, every poll happens on the asserting
thread, so `thread_local!` needs no coordination at all.

Adopt the pattern whenever the property is about what did **not** happen:
assert the observable residue of the cancellation, and keep a normal-completion
control beside it so a harness that cancelled everything is caught too.

### Which runner gates run in which configuration

`make test` runs the workspace under `--all-features` and then a
`--no-default-features -p rstest-bdd` leg. The second leg is not redundant with
the Windows job in `.github/workflows/ci.yml`, which passes
`with-default-features: false` *and* names `rstest-bdd/diagnostics` plus
`strict-compile-time-validation` in its `features` list: that lane measures a
different graph, with `diagnostics` still on. `ci.yml` never invokes
`make test`, but since issue #957 the required Linux `build-test` job runs the
same package and flags directly with `cargo test`, preparation filter first, so
a pull request that breaks the feature-off build cannot merge. The runner's
`--no-default-features` obligation (INV-2) is that the bypassed step sequence
is complete without the default features, so the leg runs the `runner` filter
in that configuration rather than only compiling it.

For a focused run during development:

```bash
cargo nextest run -p rstest-bdd --no-default-features -E 'test(/runner::/)'
```

### Reporting a runner outcome

`reporting::conversion::record_from` is the only production projection from a
`ScenarioPlan` and its `ScenarioOutcome` to a `ScenarioRecord`. It lives in
`crates/rstest-bdd/src/reporting/conversion.rs` and must keep the dependency
one-way: reporting depends on the runner, never the reverse, and
`runner/tests/surface.rs` polices that the runner names no reporting or
frontend type.

The plan is authoritative for the scenario's name, source path, optional line,
tags, step-library scope, and its own `allow_skipped` permission. The outcome
is authoritative for status, the forced-failure consequence, the failure kind,
and the terminal coordinates. The conversion first checks the identity fields
both models carry — path, line, and the scenario name, tags, scope and skip
permission carried in the outcome's private bound-plan snapshot — and that any
failure record names the same identity, then checks that the outcome's step
count and every recorded step's index, keyword, text, source, docstring and
data table match the planned invocation at that position, for every status
rather than only a failure. It reduces the status, skip-policy flags, failure
site and plan permission to the heap-free `Copy` shapes in
`reporting::conversion::decision` and asks `decide` for the record status;
`record_from` then builds the record from the runner's payloads and the plan's
labels. The extraction and validation checks live in
`reporting/conversion/validate.rs`.

`decide` records `plan.allow_skipped()`, not the outcome's effective permission
(which the `pub(crate)` `runner::SkipPolicy` folds in from `fail_on_skipped`),
and rejects a forced skip that is permitted, a forced skip or forced-skip
failure under a permissive plan, a skip the plan permits but the outcome
denies, a zero-step pass, a step failure whose index is outside the plan, and
any payload its status contradicts. `ConversionError` names each rejection so a
caller can act on it rather than receiving a partial record.

The generated-test publication seam is split by responsibility under
`crates/rstest-bdd/src/context/`: `step_bridge.rs` owns `MacroStepBridge` and
`macro_plan` (recording each step through `absorb` then `step_outcome`, so the
runner's decision is single-sourced, and assembling with `assemble`),
`outcome_publisher.rs` owns the publication seam (`publish_outcome`,
`publish_completion`, `publish_skip`, `finish_precondition`), and
`outcome_presentation.rs` owns the panic wording (`panic_conversion_failure`,
`panic_empty_plan`, `panic_forced_skip`) shared by the precondition bridge, the
completion boundary and the generated skip handler. All are re-exported hidden
through `context/__macro_support.rs`. Generated code builds a plan once with
`macro_plan`, resolves `fail_on_skipped` once at run start
(`scenario_fail_on_skipped` delegates to the `pub(crate)`
`runner::scope::resolve_fail_on_skipped`, the one place that reads
`config::fail_on_skipped`, which `ScenarioScope::new` also calls), hands that
value to `MacroStepBridge::new`, and publishes once through `publish_outcome`
(or `publish_skip`, which also renders the forced-skip panic). The
`skip_unless` precondition path resolves the same run-start `fail_on_skipped`
value (`scenario_fail_on_skipped`), hands it to `finish_precondition` as an
explicit argument (so no command path calls `ScenarioScope::new` or reads
`config::fail_on_skipped`), records every planned step as bypassed through
`__macro_support::record_precondition_bypassed`
(`context/precondition_bypassed.rs`), and assembles through the runner's
explicit-policy `precondition_skip_outcome` (which builds a
`runner::SkipPolicy` from that value) rather than a `ScenarioScope`.
`finish_precondition` therefore reads no process-global configuration and is
unit-tested in `src/context/tests/precondition_policy.rs` with the global held
at the opposite value. The publication view is the process-global collector
`reporting::record`: a generated test expansion has no per-run sink to thread
through, the JSON and JUnit reporters and the diagnostics registry dump read a
non-clearing snapshot of the process-wide set through `reporting::snapshot`,
and tests isolate by draining the collector with `reporting::drain` under a
serial guard rather than by injecting a sink (the deliberate publication
boundary recorded here). A precondition rejection never enters a driver, so the
`scenario` span the drivers open is not current for it;
`drive::precondition_skip` therefore emits its terminal warning itself with the
plan's `name`, `source` and `line` fields and whether a rejection message was
supplied, never the message text. `tests/runner_instrumentation.rs` and its
`precondition_warning` child capture the warning and assert those fields. The
generated skip handler and failure handler publish once and mark the guard
recorded before panicking; the drop guard records a pass only when the body
completed and `std::thread::panicking()` is false. For a non-harness awaited
scenario the generated body passes the user block's outcome straight into
`__rstest_bdd_scenario_guard.complete(..)`, so a future dropped at a suspension
point in a step or in the user body never reaches `complete` and its guard
publishes nothing. Passing the block directly keeps a diverging user block from
making the completion call unreachable code. The drop guard's completion
boundary calls `publish_completion` rather than `publish_outcome`: it converts
and publishes the assembled outcome once, then folds it through
`into_harness_result`. An empty plan assembles as an `EmptyPlan` failure, so a
generated scenario with no steps publishes exactly one failed record and then
panics with the empty-plan diagnostic naming the feature and scenario, under
both the blocking and awaited drivers; `tests/empty_scenario_failure.rs` covers
both. `tests/generated_failure_publication.rs` drives generated scenarios whose
steps fail (a panic and a fallible `Err`) or skip, and asserts the drained
record's failure kind, scenario identity, terminal source line and single
publication, so the `macro_plan` step-row line and the `MacroStepBridge`
terminal handling are checked through the generated path; the direct unit tests
for `macro_plan` and `MacroStepBridge` live in
`src/context/tests/outcome_publisher.rs`, including a regression test that a
`fail_on_skipped` override changed after the bridge is constructed does not
alter the outcome's skip policy.

Each reporter owns serialization only. `reporting::junit::counts` is the single
count mapping for the suite header and its tests; the JSON and registry dump
writers copy the failure kind label from
`reporting::status::failure_kind_label`, including `empty_plan` for
`FailureKind::EmptyPlan`. `cargo-bdd`'s registry reader accepts both old dumps
(no `line` key) and new ones (`line` nullable, `failed` status, optional
terminal coordinates). The conversion's extraction and validation layer lives in
`reporting/conversion/validate.rs`; it compares the outcome's private
bound-plan snapshot (scenario name, tags, step-library scope, and the plan's own
`allow_skipped` permission) and each step's docstring and data table with the
plan before reducing the pair to the decision kernel's `Copy` inputs. An empty
plan rejected by a `skip_unless` precondition publishes a `Failed` record and
panics with the empty-plan diagnostic, not the `fail_on_skipped` skip message.

### Verification harness inventory

Three bounded-model-checking harnesses live behind `cfg(kani)` in
`crates/rstest-bdd/src/reporting/conversion/kani.rs`, so ordinary builds,
Clippy, and `make test` never compile them. They drive the production count
table `junit::counts`, the conversion's `ConversionError::EmptyPlan` guard, and
the heap-free decision kernel `reporting::conversion::decision::decide` over
finite symbolic inputs. None builds a heap-backed `Vec` whose drop path CBMC
must unwind; the empty-pass harness leaks its single `ScenarioRecord` result so
CBMC does not model the `Vec<String>` tag drop glue of a variant it cannot
resolve. Under Kani 0.67.0 and CBMC 6.8.0 the count harness verifies in about 2
s, the empty-pass harness in about 10 s, and the full decision-table harness in
about 80 s to 3 min on a loaded shared host: comparing symbolic refusal details
directly makes CBMC lower `memcmp` over a symbolic length, so the harness maps
refusals to a `Copy` code whose details it compares through a constant-bound
byte loop against a concrete literal. For the same reason the executed plan's
`allow_skipped` permission is stored on `ScenarioIdentity` beside its shared
`Arc<PlanLabels>` rather than inside it: an extra field inside the `Arc`
payload made CBMC unwind `memcmp` past 3,000 iterations in the empty-pass
harness instead of finishing in seconds, while placing the flag outside the
`Arc` restores the bounded proof.

| Harness                          | Module                         | Bounds                                                                                                                                                | Required covers | Proves                                                                                                                                                                                                                                                                                                 | Does not prove                                                                           |
| -------------------------------- | ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- | --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------- |
| `junit_counts_are_total`         | `reporting/conversion/kani.rs` | symbolic status shape (passed, skipped, failed) and, for a skip, symbolic `allow_skipped` and `forced_failure`                                        | none            | `counts` is total over every record status, contributes exactly one test, counts a JUnit skip iff the record skipped, and counts a JUnit failure iff the record failed or is a forced-failure skip                                                                                                     | Whether a status is reachable from the runner                                            |
| `an_empty_pass_is_not_converted` | `reporting/conversion/kani.rs` | one concrete empty plan and a hand-built zero-step `Passed` outcome                                                                                   | none            | A zero-step passing outcome is refused as `ConversionError::EmptyPlan`, never a pass; the `ScenarioRecord` result is leaked, not dropped                                                                                                                                                               | Other `ConversionError` variants (covered by the kernel harness and unit/property tests) |
| `conversion_decision_is_total`   | `reporting/conversion/kani.rs` | symbolic plan permission, effective skip permission, forced flag, failure kind (all six variants), failure site, step count and failure index `0..=3` | none            | The production decision kernel matches an independently written decision table exactly over every shape: the exact `Decision` including the `allow_skipped` and `forced_failure` output flags and the preserved failure kind, or the exact typed error variant and detail for every inconsistent shape | The extraction of the kernel's inputs in `record_from` (`validate.rs`, tracked by #1180) |

#### Measured-intractable policy matrix

The full policy matrix over assembled runner outcomes (symbolic `plan_allows`,
`fail_on_skipped`, terminal class, and step-error variant, calling
`record_from` on a `ScenarioPlan` built by `ScenarioPlanBuilder`) was written
and measured intractable under Kani with CBMC 6.11.0. `record_from` collects
`plan.tags()` into a `Vec<String>`, and CBMC models a `String`/`Vec` drop or
clone over a symbolic-length heap as an unbounded loop: every run unwound
`slice::to_vec`/`drop_glue` past 300 iterations, held gigabytes of resident
memory, and was killed by its wall-time cap before reaching the property.
Forgetting the plan and avoiding the `StepInvocation` clone reduced but did not
remove the unwind, so the obstacle is CBMC's heap model rather than a specific
line of harness code. The pinned Kani 0.67.0 ships CBMC 6.8.0, which shows the
same unbounded `drop_in_place::<[String]>` unwind when the empty-pass harness
drops the `Result<ScenarioRecord, ConversionError>` it cannot resolve; leaking
that single result removes the drop glue from the proof.

The decision was therefore split in two: `reporting::conversion::decision` is
the heap-free kernel that Kani explores over every symbolic policy combination,
and `record_from` is the extractor that validates identities in
`reporting/conversion/validate.rs`, reduces payloads to `Copy` shapes, calls
the kernel, and builds the record. The extraction layer remains unproved by
Kani; #1180 tracks closing that gap (for example with a refined abstraction or
a bounded model of the payloads).

Compensating evidence for the unproved extraction layer: the `proptest`
decision-table oracle in
`crates/rstest-bdd/tests/reporting_conversion_props.rs` drives the production
runner and conversion over generated plans, traces, policy pairs, inconsistent
step identities, and missing coordinates, and checks records, JSON and parsed
JUnit against an independent oracle; the unit tests in
`crates/rstest-bdd/src/reporting/conversion/tests/` pin every `ConversionError`
variant; the Verus proof below covers the sequence-total law for the
status/count table.

Each harness is mutation-validated: changing the forced-skip count in
`junit::counts` to `(1, 1, 0)` fails `junit_counts_are_total`, returning
`Ok(Decision::Passed)` from `decide_passed` when `step_count == 0` fails
`an_empty_pass_is_not_converted`, and making `decide_failed` yield a pass for
one failure shape fails `conversion_decision_is_total`.

The Kani release is pinned in `tools/kani/VERSION` and checked by
`prover-tools kani check-version --repo-root .` (which `make kani` and
`make kani-full` run first). `make kani` runs `junit_counts_are_total`,
`an_empty_pass_is_not_converted` and `conversion_decision_is_total`. These
targets are not part of `make test`, `make lint`, or `make all`; CI runs them in
`.github/workflows/proofs.yml`, whose path filters include
`crates/rstest-bdd/src/reporting/conversion.rs` as well as `conversion/**`.

### Verus reporting proof inventory

The reporting status and count tables have an unbounded sequence law in
`verus/reporting/` (root `verus/reporting/main.rs`, verified by `make verus`
alongside the harness-borrow proof). The model has a finite status set — pass,
ordinary skip, forced skip, failure — and `spec.rs` defines `counts_of` over it.
`totals.rs` defines the recursive sequence totals over `counts_of`, and
`lemmas.rs` proves `counts_total`, `failure_is_not_pass`,
`forced_skip_counts_in_all_three`, `total_tests_equals_length`,
`total_skipped_at_most_length`, `total_failures_at_most_length`, and
`no_failures_without_a_failure` over arbitrary finite sequences. `witnesses.rs`
instantiates the theorem on concrete suites and pins the exact totals: the
empty suite is `(0, 0, 0)` and a pass, forced skip and failure suite is three
tests, one skip and two failures. The full tree reports 17 verified functions
and 0 errors under the pinned release's bundled Z3.

The totals are mathematical `nat` values, while the Rust writer accumulates
`usize` values. The connection is recorded in `spec.rs`: each record
contributes at most one to each total, so a total is bounded by the realizable
slice length (at most `usize::MAX`) and cannot overflow `usize`; the property
test checks the actual writer for generated suites of 0 to 5 records rather
than every finite suite. The correspondence between the modelled table and the
Rust implementation rests on the case-table tests in
`crates/rstest-bdd/tests/reporting_reporter.rs` and the Kani count harness
above; Verus does not verify the production fold or the Rust writer.

Seeded negative controls are listed in `VERUS_NEGATIVE_CONTROLS`: `main_n6`
reuses the real proof tree and probes vacuity after applying
`total_tests_equals_length`, and `main_n7` compiles the real `totals.rs` and
`lemmas.rs` against a faulty `counts_of` table that counts a forced skip with
no skip, so the real `forced_skip_counts_in_all_three` postcondition fails at
its own line rather than at a copied assertion. `make verus-trust-audit` covers
the new root and its controls.
