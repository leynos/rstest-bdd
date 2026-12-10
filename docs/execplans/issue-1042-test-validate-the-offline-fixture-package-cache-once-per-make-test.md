# Validate the offline fixture package cache once per `make test`

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1042-test-validate-the-offline-fixture-package-cache-once-per-make-test`

Issue: [issue 1042](https://github.com/leynos/rstest-bdd/issues/1042).

## Purpose / big picture

`make test` warms the Cargo package cache with `prefetch-fixture-deps`, then
runs four Nextest invocations: two preparation passes (one per feature
selection) and the two matching test passes. Every Nextest invocation inherits
the nine `--locked --offline` setup scripts in `.config/nextest.toml`, so a
single `make test` executes those fetches 36 times. The commands do no
compilation or network work, but each still takes Cargo's shared package-cache
lock. At revision `359aa95f` the first nine took 872.682 s (14m33s) on a
contended development host; on a quiet host all nine complete in 1.794 s.

After this change, a single `make test` invocation performs the locked, offline
validation of the nine manifests once. It writes an invocation-scoped receipt
that names the Cargo home and the SHA-256 digest of every manifest and
lockfile. The four Nextest children hand that receipt to their setup commands,
which reuse it only while every recorded input still matches. A standalone
`cargo nextest run` has no receipt, so its setup commands keep running the
locked offline fetch exactly as they do today; a missing or stale receipt
revalidates rather than skipping. No Cargo invocation made at test time may
reach the network, and no receipt may turn a missing dependency into a pass.

Observable success:

1. `make test` still runs both feature selections, both preparation passes, and
   every existing assertion, and validates the nine manifests once.
2. A command trace of the four Nextest setup passes shows the nine fetches only
   in the owning validation, not in each child.
3. `cargo nextest run` without the Make hand-off still fails before any test
   when the cache is cold, and still passes when the prefetch has warmed it.
4. A changed manifest, lockfile, or Cargo home invalidates the receipt and
   causes offline revalidation, never an online fetch and never a silent skip.

## Constraints

- Keep `make test` as the entry point; do not add an opt-in flag.
- Keep every test-time Cargo invocation locked and offline
  (`cargo fetch --locked --offline`).
- The hand-off is invocation-scoped. It is not a persistent cache-warm marker,
  and it must not be an unqualified skip: a missing, unreadable, or mismatched
  receipt performs the full offline check again.
- The receipt matches, at minimum, the resolved Cargo home, every covered
  manifest, and every covered lockfile. Any difference invalidates it.
- Preserve standalone Nextest's cold-cache guard: a direct
  `cargo nextest run` still runs the setup scripts with no receipt.
- Do not change the four Nextest feature selections, the preparation filter,
  the serialized `cargo-spawning` lanes, or any timeout.
- Keep issue 1039's live graph-query work and issue 1020's compile-admission
  work out of this change.
- No source file may exceed 400 lines. Documentation follows
  `docs/documentation-style-guide.md` and en-GB-oxendict spelling.

## Tolerances (exception triggers)

Comparison base is `7901a6c8` (the branch point on `main`). ExecPlan files are
excluded from every size budget.

- Files: more than 12 non-ExecPlan files changed - stop and escalate.
- Code (Python scripts and tests, Makefile recipe logic, Nextest configuration
  as code-bearing configuration): more than 900 net lines - stop and escalate.
- Documentation (guides, ADR, comments outside the ExecPlan): more than 250 net
  lines - stop and escalate.
- If a loaded validation cannot be measured without running the full multi-hour
  `make test`, record the validation-only measurement and say so; do not
  fabricate a whole-run figure.

## Risks

- **A setup script cannot find the receipt environment variable.** Nextest
  setup scripts inherit the process environment, and the Makefile exports the
  variable to every recipe child. If it is absent the wrapper revalidates, so
  the fallback is correct but loses the saving. The command-trace contract
  verifies both the exported variable and the child reuse.
- **The wrapper adds an interpreter dependency to setup scripts.** The scripts
  are Python 3.14 and are launched through `uv run --no-project --offline`, so
  a host without `uv` or Python 3.14 fails the setup with a named error rather
  than fetching or skipping. The Makefile already requires both for
  `prefetch-fixture-deps`.
- **The receipt could become a persistent marker.** The path is derived from
  the make invocation's shell PID, exported to recursive make, and removed at
  the end of the recipe. Input hashing makes even a stale file safe, and the
  cleanup keeps it invocation-scoped.
- **Hash-only evidence cannot detect a cache purge between validation and the
  child run.** No filesystem receipt can observe arbitrary deletion without
  re-reading the whole cache; the child still checks every input it was given,
  and a missing package fails the test's own offline Cargo call with no network
  reachable.
- **A fixture added without a setup entry**. The existing parity contract
  already fails when the literal setup list and discovery disagree; the helper
  derives its manifest set from the same discovery so the owner cannot validate
  a different set.
- **Measurement on this host is dominated by other agents.** Validation timing
  is recorded separately from nested compilation and admission; the record says
  which was measured.

## Progress

- [x] (2026-12-10) Branch renamed, Lody session titled, issue comment posted.
- [x] (2026-12-10) Surveyed the Makefile, Nextest policy, fixture discovery,
      prefetch metrics, and the offline test contract.
- [x] (2026-12-10) M1: receipt evidence and command modes implemented, with
      red-first unit tests. Split into `fixture_cache_receipt.py` and
      `validate_fixture_cache.py` to stay inside the 400-line budget.
- [x] (2026-12-10) M2 (code): Makefile derives and exports one receipt path,
      validates once, and removes the receipt; all nine Nextest setup commands
      now call the helper. Offline contract updated; command-trace and
      Makefile contract tests pass.
- [x] (2026-12-10) M2 refinements: the receipt path is attached to the `test`
      target as an exported variable (a global export made standalone
      preparation runs report a missing receipt); the recipe contract reader
      now skips target-specific assignments; a failed receipt write fails the
      owner.
- [x] (2026-12-10) M3 (documents): ADR-0032, ADR-0030 amendment, developer
      guide, design document, repository layout, and contents index written.
      Markdown lint and spelling pass.
- [x] (2026-12-10) `make check-fmt` and `make test-workflow-contracts` pass
      (the latter with `FORCE_COLOR` unset; the colour variable makes Pylint
      emit ANSI codes the gate reads as text).
- [x] (2026-12-10) M2 optimization: a setup command checks only its own
      manifest's entry, and discovery prunes `.uv-cache`/`.uv-tools`. The
      full workflow contract gate still passes (457).
- [x] (2026-12-10) Rebased onto `origin/main` at `6b532bdc`; the overlap was
      limited to `docs/contents.md` and `docs/developers-guide.md`, and the
      rebase was clean. `make check-fmt` then caught a Ruff 0.16.4/0.17.1
      formatting disagreement in the contract change; the gate's pinned
      version now owns the formatting.
- [x] (2026-12-10) M3 (measurement): the first loaded run validated the nine
      manifests in `1896395` ms (31m36s); its online prefetch took `809238` ms
      (13m29s). The detached rerun's prefetch took `2713572` ms (45m14s) with
      545 compile requests queued, which shows how much the host's admission
      queue, not the fetch work, dominates. The detached run's validation took
      `1817675` ms (30m18s). Both figures include package-cache lock waits and
      Cargo-startup admission; they exclude the nested fixture compilation and
      the timed test runs. No fourfold saving is claimed from the one measured
      batch.
- [x] (2026-12-10) The detached `make test`'s first Nextest preparation pass
      ran all nine setup scripts in 0.306 s to 1.993 s each (six seconds in
      total) with zero `not reused` lines: the real Nextest process inherited
      the Makefile's receipt and did not repeat the fetches.
- [ ] The first preparation test then failed at
      `crates/cargo-bdd/tests/cli/preparation.rs:318`: `cargo bdd steps`
      exceeded its compiled 1500 s wall-clock bound behind about 600 queued
      compile requests before it. This is the host contention that issues 1039
      and 1020 cover, not a fault in the receipt (all nine setup scripts had
      already passed in six seconds). A retry is pending a shallower queue; a
      watcher waits for fewer than 80 waiting compile requests.
- [ ] M4: `make lint`, `make test`, CodeRabbit review, draft PR, babysit to
      merge. The first `make test` run reached the preparation Nextest build
      and produced the validation measurement, but the harness's two-hour
      background limit would have cut the preparation phase. It was stopped
      and restarted detached, with output at
      `/tmp/test-issue-1042-detached.out`, so the gate can finish; the
      repeated prefetch and validation cost is accepted rather than gambling
      on a timeout mid-preparation.

## Surprises & discoveries

- The repository's Python targets are written in Python 3.14 grammar (PEP 758
  exception lists), so a bare `python3` cannot import the shared discovery
  modules on this host; the setup command must launch the pinned interpreter.
- `uv run --no-project --offline --python 3.14 python` starts in about 90 ms
  with the interpreter already installed, which is small beside a contended
  package-cache wait but is not free across 36 setup-script invocations.
- `.config/nextest.toml` defines nine setup scripts: the workspace root plus
  eight discovered fixtures. Discovery returns nine fixtures, including the
  `published-gpui-0-2-2` fixture that no test spawns; the parity contract
  deliberately excludes it.
- The repository's Pylint budget (400 lines per module) forced the new code
  into two modules and three test modules; the first draft was 648 and 541
  lines respectively.
- The command trace showed that the owner validates in discovery order (root
  first, fixtures sorted) while the setup scripts execute in configuration
  order. Both cover the same set; the standalone assertion compares the two
  lists as multisets rather than by position.
- A target-specific variable assignment shares the `target:` prefix with the
  rule, so two Makefile readers needed to skip it: the shared recipe helper in
  `scripts/tests`, and `build_standard_test.py`'s regex. Without that, the
  build-standard contract reported the `test` recipe as missing the linker flag.
- `make test-workflow-contracts` fails under `FORCE_COLOR=1` because the
  Pylint gate reads ANSI escape sequences as part of the diagnostic text. The
  gate must run with the variable unset; this is environmental, not a change
  failure.
- The `uv run --no-project --offline` setup command starts in about 90 ms per
  invocation on this host, so a receipt hit costs roughly 3.2 s across the 36
  setup commands; a quiet host's nine fetches cost 1.8 s, so the saving is only
  material under contention.
- A whole-repository discovery pass cost 628 ms because it walked the
  gitignored `.uv-cache` and `.uv-tools` trees. Excluding both drops it to 48
  ms, which matters because the owner scans once per `make test` and the
  lockfile gate scans on its own runs.

## Decision log

- **D1: a receipt checked by the setup commands, not a skipped script list.**
  Nextest reads a static configuration, so the only condition available at run
  time is a command's own behaviour. Each setup command becomes a call to one
  helper that either reuses a matching receipt or runs the same locked offline
  fetch it runs today. A generated config or a bare skip flag would lose the
  input matching the acceptance requires.
- **D2: the Makefile owns the receipt path, the helper owns its contents.**
  Make derives one path per invocation (`$(shell echo $$$$)`) and attaches it
  to the `test` target as a target-specific exported variable, which recursive
  make and the Nextest children inherit. A global export was rejected: it would
  make standalone `make prepare-nested-fixtures` and `make nextest-run` runs
  report a missing receipt for an invocation that never wrote one. The helper
  decides what evidence is sufficient and writes it atomically; the `test`
  recipe removes the receipt after the suite. This keeps lifetime and
  sequencing in Make and cache identity in testable Python.
- **D3: evidence is a SHA-256 over each manifest and lockfile plus the
  resolved Cargo home.** These are the inputs that decide whether a cache
  warmed earlier still answers the same `--locked` resolution. The receipt
  records repository-relative POSIX paths so it is stable across platforms. A
  setup command checks only the entry for its own manifest: it is responsible
  for that manifest, and each other manifest has its own command. A full-set
  check in every command would repeat repository discovery 36 times and turned
  a 10 ms check into a 760 ms one on this host.
- **D4: the owner covers exactly the manifests the setup scripts cover.** A
  new `discover_prefetched_manifests` in `fixture_lockfile_discovery.py`
  returns the workspace root plus every spawned fixture; the offline contract
  test and the helper both use it, so the literal Nextest list has one parity
  owner.
- **D5: fallback revalidates with the offline fetch, with a diagnostic.**
  A missing or mismatched receipt runs the same locked offline check and only
  after printing why the evidence was not reusable. Revalidating is stronger
  than failing (which would break standalone runs) and cannot silently skip.
- **D6: setup scripts launch the pinned interpreter through uv.**
  `uv run --no-project --offline --python 3.14` reaches the Python 3.14 the
  repository's scripts already require without touching the project
  environment, and `--offline` refuses to download an interpreter.

## Outcomes & retrospective

Not yet complete.

## Conformance basis

- Issue 1042, and the timing evidence recorded at revision `359aa95f`.
- [ADR-0030](../adrs/adr-0030-offline-nested-cargo-test-contract.md): the
  prefetch is the only online step, setup scripts validate offline.
- [ADR-0033](../adrs/adr-0033-invocation-scoped-fixture-cache-validation.md)
  (new): the invocation-scoped receipt and its matching rules.
- `docs/developers-guide.md`, "Test-spawned Cargo must run offline".
- `docs/documentation-style-guide.md` and `AGENTS.md`.

## Verification plan

Invariants and obligations:

1. **One owner per invocation.** A `make test` recipe validates exactly once
   before any Nextest invocation, and exports one receipt path to all four
   children. Verified by a Makefile recipe contract and by a command trace that
   runs the owner once and the nine configured setup commands four times with
   the same receipt, observing zero fetches in the children.
2. **Standalone guard.** With no receipt variable, every configured setup
   command launches `cargo fetch --locked --offline --manifest-path <m>`, once
   per manifest. Verified by executing the configured command against a
   recording Cargo stand-in, which also proves the argv carries `--offline`.
3. **Input-sensitive evidence.** The owner records the Cargo home and every
   manifest and lockfile digest, and writes nothing unless all of them
   validated. A setup command reuses the receipt only when the Cargo home and
   its own manifest and lockfile still match. Verified with synthetic evidence
   (temporary manifests and lockfiles) for each differing input and with a
   tampered receipt through the process boundary; each case must revalidate
   offline, not skip and not fetch online.
4. **Failure is visible.** A failing offline fetch makes the setup command
   exit non-zero with the manifest and Cargo output, so Nextest aborts before
   tests. Verified against a Cargo stand-in that fails for a chosen manifest.
5. **Atomic receipt.** A failed validation writes no receipt, so children
   cannot reuse a partial result. Verified in-process with an injected clock
   and runner.
6. **Set parity.** The helper's manifest set equals the literal setup-script
   manifests. Verified by the updated offline contract test.
7. **No network at test time.** Every argv the helper launches is asserted to
   carry `--offline`; the `offline-proof` lane keeps its namespace wrapper.

Axioms: Cargo's `--locked --offline` fails when a locked package is absent from
the cache (documented Cargo behaviour); Nextest executes setup commands
serially before any test binary, inherits the process environment, and aborts
on a non-zero setup exit; `uv run --no-project --offline` does not reach the
network. These are treated as documented external contracts, not re-proved.

Non-vacuity: the trace tests execute the real configured command text and a
real helper process, not a restatement of the Makefile; the negative cases use
a Cargo stand-in that records argv, so a helper that skipped validation would
produce an empty record and fail the assertion. The tamper cases start from a
receipt that was accepted unchanged, so each test would fail if the matching
logic ignored that field.

Evidence collected so far:

- `scripts/tests/test_fixture_cache_receipt.py`,
  `test_validate_fixture_cache.py`, and the Makefile contract module: 32 passed.
- `tests/workflow_contracts/fixture_cache_handoff_test.py` and the updated
  offline contract: 16 passed.
- Full workflow contract gate: 457 passed.
- `make check-fmt`, `make markdownlint`, and `make spelling`: pass.

Milestones:

- **M1** (helper): failing unit tests first, then
  `scripts/validate_fixture_cache.py` with receipt evidence, validation, and
  setup modes.
- **M2** (wiring): Makefile target line and exported receipt; nine Nextest
  setup commands; updated offline contract; new command-trace and Makefile
  contract tests.
- **M3** (records): ADR-0033, ADR-0030 amendment, developer guide, repository
  layout, and the loaded validation measurement.
- **M4** (delivery): `make check-fmt`, `make lint`, `make test`, workflow
  contracts, CodeRabbit, draft PR, babysit to merge.
