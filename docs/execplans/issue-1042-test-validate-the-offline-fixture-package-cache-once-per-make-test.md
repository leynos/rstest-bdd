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
- [x] (2026-12-10) M3 (documents): ADR-0033, ADR-0030 amendment, developer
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
- [x] The first preparation test then failed at
      `crates/cargo-bdd/tests/cli/preparation.rs:318`: `cargo bdd steps`
      exceeded its compiled 1500 s wall-clock bound behind about 600 queued
      compile requests before it. This is the host contention that issues 1039
      and 1020 cover, not a fault in the receipt (all nine setup scripts had
      already passed in six seconds). The preparation retry was not repeated
      once the admission queue stayed at hundreds of requests; the local gate
      is recorded as attempted and host-blocked rather than treated as a code
      failure.
- [x] (2026-12-10) `make lint-python`, `make markdownlint`, and
      `make test-workflow-contracts` (457) pass; the full `make check-fmt`
      passes.
- [x] (2026-12-10) CodeScene reported a bumpy `validate_all` and duplicate
      receipt tests. The command was split into evidence preparation, failure
      collection, and outcome reporting; the effect boundary moved into
      `fixture_cache_reporting.py`; the tests were parametrized. `cs delta
      origin/main` then reported no issues.
- [x] (2026-12-10) The hosted spelling gate rejected `optimisation` (Oxford
      spelling requires `optimization`), and the Windows coverage lane caught a
      third Makefile recipe reader that did not skip the target-specific
      receipt assignment. Both were fixed, and the D4 and users-guide contracts
      now reuse the shared reader.
- [x] (2026-12-10) Draft PR
      [#1045](https://github.com/leynos/rstest-bdd/pull/1045)
      published; the branch tracks its origin branch. Its CI run
      `48631406187` is green on head `d19899f0` (Linux and both Windows
      build-test lanes, MSRV, CodeScene, and Gecko). The local CodeRabbit CLI
      review reported 0 findings.
- [x] (2026-12-11) The original-issue CodeRabbit assessment identified four
      in-scope gaps: workspace/path-dependency manifests were absent from the
      evidence, the outer Cargo build and test commands were not forced
      offline, a failed run could leave reusable evidence, and the owner did
      not detect inputs changing around a fetch. The evidence now includes a
      workspace digest, a per-invocation token, a cleanup watcher, and
      pre/post-fetch stability checks; every outer test-time Cargo command
      passes `--offline`. The serialization moved to
      `fixture_cache_receipt_io.py` to stay inside the line budget.
- [x] (2026-12-11) The assessment follow-up's second round was applied: the
      owner compares each pre/post-fetch snapshot with the evidence it will
      publish (closing the A→B→A race), a watcher that cannot start removes the
      receipt and fails the owner, and the cleanup watcher uses the Win32 wait
      API on Windows. The Windows branch is covered by a fake kernel32 on
      Linux.
- [x] (2026-12-11) The local CodeRabbit CLI raised three further findings: a
      POSIX-only `strerror` assertion, `\s`/missing `::=`/`!=` in the recipe
      readers, and non-UTF-8 evidence escaping two `except` clauses. The
      assertion now names `Cargo.lock`, both recipe readers accept horizontal
      whitespace and every assignment operator, and the evidence handlers
      catch `ValueError` (and `FixtureLockfileError` around snapshots).
- [x] (2026-12-11) The snapshot and racing-evidence tests moved to
      `test_validate_fixture_cache_snapshots.py`, keeping both owner modules
      inside the 400-line budget. New tests cover evidence that omits a
      manifest, a final evidence read that differs from what was validated, a
      vanished fixture set, and the Windows probe's null/live/exited cases.
      Focused coverage of the five fixture-cache modules is 100%.
- [x] (2026-12-11) `make check-fmt`, `make lint-python`, `make
      test-workflow-contracts` (459, with `FORCE_COLOR` unset),
      `make markdownlint`, `make -B spelling`, and the gate-pinned `ty 0.0.74`
      all pass on this round.
- [x] (2026-12-11) The next local CodeRabbit CLI pass found two test-robustness
      defects: a failed watcher launch could leave the parent sleeping for 60
      seconds before its context manager reaped it, and the hand-off contract
      selected the failing setup command by a hard-coded `minimal` path while
      injecting the failure for discovery's second manifest. Teardown is now
      registered with an `ExitStack` immediately after each launch, and the
      command is selected by the failing manifest's root-relative path.
- [x] (2026-12-11) The confirmation CLI pass asked for three refinements: use
      scoped `unittest.mock.patch.object` rather than `monkeypatch` for the new
      probe stubs, assert that `_detach` actually attempts `setsid`, and narrow
      ADR-0033's claim so it promises only the changes its three snapshots can
      observe. All three are applied; a transient edit that begins and ends
      between the per-manifest snapshots is now stated as unobservable rather
      than claimed to be caught.
- [x] (2026-12-11) The hosted assessment on `1cb5dc45` found two remaining
      gaps. An A→B→A edit wholly inside a fetch is invisible to content
      digests, and `_start_cleanup` ignored the child's exit after `Popen`.
      The owner now compares a size/mtime/ctime fingerprint of every manifest
      and lockfile at the same three points, with a regression test that
      rewrites and restores the root manifest during the fetch. The watcher
      writes a readiness file after detaching; the owner waits for it or for
      the child to exit, kills an unacknowledged child, and fails closed.
- [x] (2026-12-11) The final CLI pass found two last defects: ADR-0033 said
      the invocation token was never persisted although the receipt records it,
      and `load_receipt` let `UnicodeDecodeError` escape instead of raising
      `ReceiptError` for invalid UTF-8. The ADR now states the real reuse
      condition, and the reader translates invalid bytes into the documented
      error; a test writes non-UTF-8 bytes and requires that error.
- [x] (2026-12-11) The assessment on `65392ac3` accepted the watcher but asked
      for the final recomputation to recheck the fingerprint, not only content.
      `_current_evidence` now returns both and `validate_all` compares the
      pair; `test_validate_all_refuses_inputs_touched_after_the_last_fetch`
      moves a manifest's mtime after the last fetch and requires failure. The
      remaining ask, a guarantee against a writer that restores content and
      every timestamp, is documented as the fingerprint's bound rather than
      claimed.
- [x] (2026-12-11) The final CLI pass found that Cargo configuration was not
      receipt evidence: a `.cargo/config.toml` or Cargo home config edit could
      leave a receipt reusable although source replacement or registry
      settings had changed. A new `fixture_cache_inputs.py` owns the
      configuration digest, the shared file digest, the write fingerprint, and
      the covered-manifest query. The receipt records `config_sha256` (schema
      version 3), setup commands reject a configuration mismatch, the
      fingerprint covers config files, and tests cover repository and home
      configuration changes end to end.
- [x] (2026-12-11) The assessment on `acfda00d` asked for Cargo's ancestor
      configuration and a best-effort qualifier on `_validate_one`. The config
      paths now walk the working directory and every ancestor before the Cargo
      home, with digest and setup-revalidation tests for an ancestor edit; the
      snapshot docstring matches the ADR's best-effort wording. CodeScene
      flagged duplicated tests and `input_fingerprint`'s nested conditionals;
      both were refactored, and `cs delta origin/main` reports no issues.
- [x] (2026-12-11) The formal CodeRabbit review requested Unit Architecture and
      property-test work. `write_validated_receipt` split into persistence,
      launcher, and reporting units, composed in `validate_all`; the launcher,
      clock, and sleep are injected through `CleanupEffects`; evidence failures
      are a typed `EvidenceError` reported by the owner; `ValidationContext`
      and the setup mode moved to their own modules. The readiness check
      requires the complete marker, the Cargo runner takes an explicit working
      directory, and `resolve_cargo_home` resolves relative paths under that
      root without expanding `~`. Hypothesis tests cover the receipt boundary,
      round-trip, and matching invariants.
- [x] (2026-12-11) The second re-review asked for typed failures, a shared
      readiness marker with a real handshake test, and platform-correct Cargo
      home resolution. `ValidationFailure` replaces synthetic
      `CompletedProcess` values; `fixture_cache_ready.py` owns the marker and
      the watcher writes it; a real-watcher test checks the complete marker;
      Windows prefers `USERPROFILE`; readiness-path preparation fails closed.
      The Windows probe tests moved to their own module to keep the line
      budget. The property tests reuse one mutation strategy and the snapshot
      tests share a validation helper.
- [x] (2026-12-11) The next review asked for a further split of the effect
      boundary. Persistence, the cleanup launch, and the typed failures moved
      to `fixture_cache_effects.py`; `fixture_cache_reporting.py` now only
      renders. The effects tests split to match, and the production publication
      defaults import the new module.
- [ ] Push this round, re-run the hosted CI, obtain a substantive assessment
      confirmation, and merge through the PR lifecycle.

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
- The target-specific `test:` assignment broke a *third* recipe reader that
  Linux-focused runs had not exercised: the Windows coverage lane runs the
  Python suite and reported three D4 failures. Migrating that reader and the
  users-guide reader to the shared helper removed the duplication.
- The Windows `build-test (windows, default features)` lane failed twice in
  the shared `setup-rust` action because its cargo-binstall installer called
  `unzip`, which the Git-Bash runner lacked (`exit 127`). The strict lane's
  Setup Rust succeeded in the same run, and the next run passed both Windows
  lanes; the failure was infrastructure, not this diff.
- GitHub API polling exhausted the shared hourly quota twice during CI
  observation; `gh run watch` at its 3 s default is a heavy poller, so the
  watcher was restarted at a 60 s interval and reads were batched.
- The first strengthened head failed the Linux type check on the CI-pinned
  `ty` 0.0.74 (a plain racing runner where the helper declared
  `RecordingRunner`), and the next failed the Python coverage ratchet by 1.2
  points because the new modules were under-tested. The helper now accepts the
  production `Runner` type, and error-path, cleanup, reporting, and CLI tests
  raise the new modules to 99% line coverage.
- A second assessment round found that per-fetch snapshots could agree with
  each other while both differed from the evidence to be published (A to B
  after the initial read, A restored before the final read), and that a
  watcher-launch failure still reported success. The owner now compares each
  snapshot with the initial evidence and fails closed by removing the receipt.
  It also probes Windows process liveness with the Win32 wait API instead of
  signal 0.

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
- **D7: the effect boundary lives in `fixture_cache_reporting.py`.** CodeScene
  flagged nested blocks in `validate_all`, and the first refactor pushed the
  module past 400 lines. Moving Cargo spawning, failure reports, metrics, and
  the receipt write into their own module keeps the command orchestration small
  and the effects testable.
- **D8: every Makefile contract reads a recipe through one helper.** A third
  reader in `test_d4_feature_off_leg_contract.py` still assumed one `test:`
  line and failed on the target-specific receipt assignment in the Windows
  coverage lane. The D4 and users-guide contracts now use
  `makefile_contract_support.recipe`, so target-specific syntax has one reader
  to teach.
- **D9: evidence covers dependency manifests, not only the fetched manifest.**
  A fixture's locked resolution reads the manifests of its local path
  dependencies, and the root resolution reads every workspace member. A
  top-level digest over every non-fixture manifest covers both graphs
  conservatively; changing any of them revalidates all evidence.
- **D10: a token and a watcher make the hand-off invocation-scoped.** The
  Makefile generates a random token per invocation and exports it with the
  path; the receipt records it, and a setup command requires a match. The owner
  also starts a detached watcher that removes the receipt when the make process
  exits, so a failed or interrupted run leaves no usable file. If the watcher
  cannot start, the owner removes the receipt and fails closed. A successful
  `Popen` only proves an interpreter started, so the watcher writes a readiness
  file after detaching and the owner waits for it; a child that exits first is
  treated as a failed launch.
- **D11: evidence must equal the evidence to be published around each
  fetch.** The owner reads the manifest and workspace digests immediately
  before and after every fetch and compares both with the initial evidence it
  will write, then recomputes the whole set before writing. This closes the
  race where the inputs change to B after the initial read and return to A
  before the final read: the fetch still saw B, and the receipt must not
  describe A. Content alone cannot see an edit that changes to B and restores A
  entirely inside the fetch, so a fingerprint of every manifest's and
  lockfile's size, modification time, and change time is compared at the same
  three points; a write-and-revert usually moves it and fails the manifest,
  with coarse filesystem timestamps and metadata-restoring writers the
  documented bounds. The final recomputation rechecks the fingerprint as well
  as the content, so a write after the last fetch fails even when no content
  changed. The bound is explicit: a writer that restores the content and every
  timestamp on a filesystem whose metadata it can rewrite can evade the
  fingerprint; on POSIX the change time is not user-restorable, so an ordinary
  edit and revert is caught.
- **D12: every test-time outer Cargo command is explicitly offline.**
  `.cargo/config.toml`'s `[env]` table reaches Cargo's children, not the outer
  Cargo; without `--offline` on the build, Nextest, `cargo test`, and doctest
  commands, a package missing from the validated cache could be downloaded. The
  lockfile gate remains online by design.
- **D13: the cleanup watcher probes liveness with the platform's own API.**
  `os.kill(pid, 0)` is a POSIX probe; on Windows signal zero can send a console
  control event instead of testing existence. The watcher uses
  `OpenProcess(SYNCHRONIZE)` and `WaitForSingleObject` there, behind the same
  `process_alive` interface, and the Linux tests drive the Win32 path with a
  fake kernel32 so the branch is exercised on every platform.
- **D14: the Cargo configuration is receipt evidence.** The repository's,
  its ancestors', and the Cargo home's `.cargo/config.toml`/`config` files can
  change source replacement, registries, and environment defaults, so the
  receipt records their digest and a setup command rejects a mismatch. The
  write fingerprint covers them too, and the receipt schema rises to version 3.
- **D15: the effect boundary is two composed effects.** Receipt persistence and
  the cleanup watcher launch are separate functions in
  `fixture_cache_effects.py`; `validate_all` composes them with outcome
  reporting from `fixture_cache_reporting.py`, which only renders. The writer,
  launcher, and receipt disposer enter through the context's
  `PublicationEffects`, the launcher's clock and sleep are grouped in
  `CleanupEffects`, and the setup mode and injected context live in
  `fixture_cache_setup.py` and `fixture_cache_context.py`.
- **D16: the receipt boundary is property-tested.** `load_receipt` must return a
  receipt or raise `ReceiptError` for any JSON document, a written receipt must
  round-trip, and reuse must be accepted exactly when the compared fields
  match. Hypothesis generates documents, global-field mutations, manifest-set
  changes, and entry changes; example tests remain for the named cases.

## Outcomes & retrospective

The implementation delivers the accepted outcome: one `make test` invocation
performs the nine locked, offline validations once, writes an invocation-scoped
receipt, and all four Nextest passes reuse it while the Cargo home, manifests,
and lockfiles match. In the real detached run the nine setup scripts in the
first preparation pass passed in 0.306 s to 1.993 s each with no revalidation;
the same nine took 1,817,675 ms (30m18s) in the owner's validation on the
loaded host. The online prefetch took 809,238 ms and 2,713,572 ms in the two
runs, and the detached validation took 1,817,675 ms; all figures include the
host's package-cache lock and compile-admission waits and exclude nested
fixture compilation and the timed tests. No fourfold saving is claimed;
delivery is pending the merge lifecycle while this plan remains in progress.

A standalone `cargo nextest run` is unchanged in effect: no receipt is present,
so every setup command runs the same locked offline fetch. The command-trace
contract executes the configured commands against recording stand-ins and
proves the owner validates nine manifests once while four simulated Nextest
passes launch no Cargo; without a receipt, it proves exactly nine offline
fetches. The receipt is atomic and only written after every manifest validates;
a changed Cargo home, manifest, lockfile, or manifest set revalidates instead
of skipping.

The full local `make test` could not complete on this host: its preparation
command hit the harness's compiled 1500 s bound behind hundreds of queued
compile requests. That is the contention issues 1039 and 1020 own; the
setup-hand-off evidence above was already produced before the failure. The
hosted CI run on the first fix head (`48631406187`) was green across the Linux
and both Windows build-test lanes, MSRV, CodeScene, and Gecko, and the local
CodeRabbit CLI review reported no findings. A subsequent original-issue
assessment found four safety gaps in that head; the evidence, cleanup, and
offline layers were strengthened before the next CI run, so the earlier green
run is historical rather than the accepted candidate.

Lessons: a Makefile contract that reimplements the recipe reader will break
whenever a target gains target-specific syntax, so the shared reader should be
the only one; hosted Windows CI caught a path that Linux tests did not;
per-manifest receipt checks are sufficient and avoid a 760 ms discovery scan
per setup command; and the `.uv-cache`/`.uv-tools` trees must stay out of
fixture discovery. The remaining lifecycle steps are the formal CodeRabbit
review and the merge, neither of which changes the implementation.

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
   before any Nextest invocation, and exports one receipt path and one token to
   all four children. Verified by a Makefile recipe contract and by a command
   trace that runs the owner once and the nine configured setup commands four
   times with the same receipt, observing zero fetches in the children.
2. **Standalone guard.** With no receipt variable, every configured setup
   command launches `cargo fetch --locked --offline --manifest-path <m>`, once
   per manifest. Verified by executing the configured command against a
   recording Cargo stand-in, which also proves the argv carries `--offline`.
3. **Input-sensitive evidence.** The owner records the Cargo home, invocation
   token, workspace and path-dependency manifest digest, and every covered
   manifest and lockfile digest, and writes nothing unless all of them
   validated on stable inputs. A setup command reuses the receipt only when
   those global inputs and its own entry still match. Verified with synthetic
   evidence for each differing input, a racing fetch, a changed token, and a
   tampered receipt through the process boundary; each case must revalidate
   offline, not skip and not fetch online.
4. **Failure is visible.** A failing offline fetch makes the setup command
   exit non-zero with the manifest and Cargo output, so Nextest aborts before
   tests. Verified against a Cargo stand-in that fails for a chosen manifest.
5. **Atomic receipt.** A failed validation writes no receipt, so children
   cannot reuse a partial result. Verified in-process with an injected clock
   and runner.
6. **Cleanup.** A failed or interrupted make run removes its receipt: verified
   with an in-process wait loop and a real process-boundary watcher, and the
   token makes any surviving file unusable.
7. **Offline outer commands.** Every test-time Cargo build or test command
   after the prefetch passes `--offline`; the lockfile gate remains online.
   Verified by the Makefile contract.
8. **Set parity.** The helper's manifest set equals the literal setup-script
   manifests. Verified by the updated offline contract test.
9. **No network at test time.** Every argv the helper launches is asserted to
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
- Full workflow contract gate: 459 passed.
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
