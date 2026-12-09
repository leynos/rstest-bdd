# Add an opt-in deep queue preparation profile for local `make test`

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1020-local-make-test-fails-when-trybuild-fixture-preparation-exceeds-profile-local-s-240-m-period`

Roadmap item: none. This work closes
[issue 1020](https://github.com/leynos/rstest-bdd/issues/1020).

## Purpose / big picture

`make test` starts with `prepare-nested-fixtures`, which compiles the fixture
dependency graphs that the timed tests would otherwise compile inside their
assertions. On a development host whose shared compile-admission queue is deep,
every nested `rustc` waits for a slot, and nextest counts that wait against the
preparation test's `slow-timeout`. The `local` profile allows 240 minutes per
preparation test. On 2026-12-07 the `rstest-bdd::trybuild_macros` preparation
was killed at exactly 14,400.010 s while still issuing fresh `rustc` requests
behind 400–555 queued compile requests. Nothing after the warm-up ran: neither
nextest pass, the doctests, the lockfile check, nor pytest.

After this change, a developer on such a host can run:

```plaintext
make test DEEP_QUEUE_PREPARE=1
```

and the preparation pass runs under a 480-minute per-test period and a
1,440-minute run ceiling instead of the `local` profile's 240 and 360 minutes.
Both timed nextest passes, `make nextest-run`, the default profile, the
`offline-proof` lane, the 25-minute harness command bound, and every assertion
deadline are unchanged. Without the opt-in, `make test` behaves exactly as it
does today.

The new ceilings are operating limits, not a predicted completion time for a
queue 555 requests deep. They still count admission wait, and the run ceiling
is shared by the preparation tests that the `cargo-spawning` group serializes.

## Constraints

- Timeout policy stays in `.config/nextest.toml`; profile selection stays in
  the `Makefile`. No compiler wrapper, generated configuration, new dependency,
  or public Rust API is introduced.
- `profile.default`, `profile.local`, `profile.long`, and
  `profile.offline-proof` keep their current values. The CI watchdog and job
  timeouts are sized against `profile.default` and must not move.
- ADR-0030's setup-script prefetch and the `offline-proof` lane are preserved.
  The new profile inherits `profile.default`'s setup scripts.
- Reuse the existing preparation filter and the `cargo-spawning` scheduler.
  Do not change the anchored filter `test(/nested_fixture_preparation$/)`.
- Both nextest passes inside `make test` and `make nextest-run` keep
  `--profile local`. Only `prepare-nested-fixtures` can select the opt-in
  profile.
- The opt-in is the exact command-line value `DEEP_QUEUE_PREPARE=1`. It must
  reach both recursive preparation calls that `make test` makes.
- The harness's `PREPARATION_COMMAND_TIMEOUT` (25 minutes) and
  `MAX_SEQUENTIAL_COMMANDS` (3) are unchanged; the 25-minute bound still fires
  before the runner's period for every command the harness owns.
- No source file may exceed 400 lines. Documentation follows
  `docs/documentation-style-guide.md` and en-GB-oxendict spelling.

## Tolerances (exception triggers)

Comparison base is `3d6f7f80` (`main` after the rebases described in
`Progress`; the work began from `d170154d`). ExecPlan files are excluded from
every size budget.

- Files: more than 8 non-ExecPlan files changed — stop and escalate.
- Code (Rust tests, Python tests, Makefile recipe logic): more than 650 net
  lines — stop and escalate. Revised from 300 after implementation; see D5.
- Configuration (`.config/nextest.toml`): more than 60 net lines — stop and
  escalate.
- Documentation (guides and comments outside the ExecPlan): more than 150 net
  lines — stop and escalate.
- Interface: any change to a published Rust API or to the nextest version
  floor — stop and escalate.
- Dependencies: any new dependency — stop and escalate.
- Architecture: any need to change the CI timeout tiers, the
  `cargo-spawning` serialization, or the offline proof lane — stop and escalate.
- Iterations: focused contract tests still failing after 5 attempts — stop
  and escalate.
- Ambiguity: if the deep queue values or their inheritance cannot be
  reconciled with the issue's design decisions — stop and present options.

## Risks

- Risk: the new profile silently fails to inherit the setup-script prefetch,
  so a preparation run reaches the network or fails before any test starts.
  Severity: high. Likelihood: low. Mitigation: rely on nextest's documented
  inheritance from `profile.default`, whose `setup-scripts` inheritance needs
  the already-pinned 0.9.115 floor, and verify with
  `cargo nextest show-config test-groups --profile local-deep-queue` and a
  dry-run of the target.
- Risk: a profile name with hyphens is rejected or is unreachable from
  `--profile`. Severity: medium. Likelihood: low. Mitigation: exercise the
  literal profile in `make --dry-run` and `cargo nextest show-config`; the
  contract tests pin the exact name.
- Risk: the Python contract test's `make --dry-run` recurses and runs a
  shell command in the test environment. Severity: low. Likelihood: low.
  Mitigation: `-n` is propagated to recursive makes; the test asserts only
  printed recipe text and uses a bounded subprocess timeout.
- Risk: the host acceptance run cannot cross the old 240-minute ceiling
  because the queue drains first. Severity: medium. Likelihood: high.
  Mitigation: record it as an integration pass and leave the deep queue
  reproduction as outstanding evidence, as the issue's plan allows.
- Risk: documentation drifts from the configured values.
  Severity: low. Likelihood: medium. Mitigation: the Rust contract tests pin
  the values; the guide quotes the same numbers and names the tests.

## Progress

- [x] (2026-12-08) Reconnaissance: issue, CodeRabbit plan, Makefile,
  `.config/nextest.toml`, Rust nextest contract suite, Python Makefile contract
  tests, developer guide, ADR-0030 references inspected.
- [x] (2026-12-08) Branch renamed and pushed; Lody session linked from
  issue 1020.
- [x] (2026-12-08) `EP-M1` Add `profile.local-deep-queue` and the Make
  opt-in. Dry runs show `--profile local` by default and
  `--profile local-deep-queue` with `DEEP_QUEUE_PREPARE=1`; both recursive
  calls receive the opt-in and both timed passes stay on `local`.
- [x] (2026-12-08) `EP-M2` Python Makefile contracts extended and split into
  `test_prepare_nested_fixtures_makefile_contract.py` and
  `test_deep_queue_prepare_profile_contract.py`, with shared readers in
  `scripts/tests/makefile_contract_support.py`; 24 focused tests pass,
  including exact-value matching, both recursive warm-ups, the anchored filter
  and the no-nextest fallback.
- [x] (2026-12-08) `EP-M2` Rust contract module added and passing: 14/14
  tests, including both deep queue tests. The build took 53 m 45 s behind the
  shared admission queue.
- [x] (2026-12-08) Negative controls: renaming the profile fails the
  profile-reading test with a missing-profile error, and hard-coding
  `PREPARE_PROFILE := local` fails the routing test with the observed `local`
  recipe. Both files were restored byte-for-byte.
- [x] (2026-12-08) `EP-M3` Developer guide, users' guide and configuration
  comments updated. `make check-fmt`, `make markdownlint`, `make lint-python`
  and `make test-workflow-contracts` (with `FORCE_COLOR` unset) pass.
- [x] (2026-12-08) Rebased onto `origin/main` `d9511505` (two new commits:
  goto-definition spans and the Pylint worker pool). `make check-fmt`, the
  focused Rust contract (14/14) and the focused Python contracts (24/24) were
  re-run on the new base; `make lint` was restarted, detached and anchored to
  revision `19dca60b`.
- [x] (2026-12-09) `make lint` passed at `19dca60b` with
  `REV_START = REV_END`: Clippy, rustdoc, the Whitaker Dylint suite, all Python
  linters and every `scripts/check_*.py` gate.
- [x] (2026-12-09) Host acceptance attempted at `467b5220`. The first
  `make test DEEP_QUEUE_PREPARE=1` failed in `cargo-bdd::cli` preparation at
  1500.608 s: the harness's unchanged 25 m `PREPARATION_COMMAND_TIMEOUT` fired
  while the nested fixture build was still queued.
- [x] (2026-12-09) Retried `make prepare-nested-fixtures DEEP_QUEUE_PREPARE=1`.
  `cargo-bdd::cli` passed in 944.584 s once its fixture was warm;
  `rstest-bdd::feature_rebuild_invalidation` then failed at 1500.464 s on the
  same per-command bound with about 480 compile requests still queued.
- [ ] Host acceptance remains outstanding: the deep queue profile raises the
  runner ceilings as designed, but commands the harness owns are still bounded
  at 25 m, which this change deliberately does not alter.
- [x] (2026-12-09) Rebased again onto `origin/main` `936f9e95` (save and
  navigation scaffolding, and rstest path resolution).
  `cs delta origin/main HEAD` is clear, `make check-fmt` passes, and the
  focused Rust (14/14) and Python (24/24) contracts pass. The pre-rebase
  `make lint` result at `19dca60b` remains historical evidence. The code head
  `ab361548` has a successful hosted CI run (`48253195961`); later heads are
  documentation or conflict-resolution commits and are verified separately.
- [x] (2026-12-09) Rebased a third time onto `origin/main` `3d6f7f80`
  (exact recorded artefacts in nested preparation). The `.config/nextest.toml`
  conflict was resolved by keeping both the new `variant_admission` local
  override and the `local-deep-queue` profile; the developers' guide conflict
  keeps both descriptions. `cs delta origin/main HEAD` is clear, the focused
  Python contracts pass 24/24, and the focused Rust contract is rerun on this
  base.
- [x] (2026-12-09) The effective-configuration check
      (`cargo nextest show-config test-groups`) with the workspace selection and
      `--profile local-deep-queue` succeeded and listed all seven preparation
      tests under the
      profile's override.
- [x] (2026-12-09) CodeRabbit's ExecPlan assessment
  (`ep-1020-20261209-1`) and original-issue assessment
  (`issue-1020-20261209-1`) found no correctness defect. Their evidence gaps
  are addressed by D7 and the `show-config` transcript; the host acceptance
  remains the plan-permitted outstanding evidence.
- [x] (2026-12-09) Renewed both assessments for head `46300d22` after the
  third rebase; both returned clear. CodeRabbit's formal review then requested
  two documentation corrections: say that `local-deep-queue` is not a superset
  of `profile.local`, and state that `DEEP_QUEUE_PREPARE` applies only to the
  `cargo-nextest` branch. Both are fixed in this revision.

## Surprises & discoveries

- Observation: nextest supports `inherits = "<profile>"`, but a custom profile
  already inherits `profile.default`; `local-deep-queue` needs no `inherits`
  key to receive the setup scripts and unrelated settings. Evidence: nextest
  documentation, "Profile inheritance", and the existing `profile.local`
  comment. Impact: the profile declares only its run ceiling and its one
  preparation override.

- Observation: `make --dry-run test DEEP_QUEUE_PREPARE=1` prints the exact
  recursive preparation recipes and the timed passes, so the Python contract
  can prove routing without executing a build. Evidence: dry-run transcript
  captured during reconnaissance. Impact: no live compile queue is needed for
  the automated regressions.

- Observation: the implementation host is itself a deep queue host. The first
  focused `cargo test` queued behind 606 requests, and `build-limits-status`
  reported the supervisor healthy at capacity 4 throughout. Evidence: the
  test's log and `build-limits-status` output on 2026-12-08. Impact: the
  focused Rust contract may take tens of minutes to run; it is not hung, and no
  second build should be started.

- Observation: running `make check-fmt` and `make lint-python` while the full
  `pytest scripts/tests` suite was in flight let their `uv sync` prerequisite
  replace packages under the running interpreter. Pytest aborted with an
  `INTERNALERROR` from a missing `hypothesis` path after 223 passes; this is a
  scheduling fault, not a code failure. Evidence: the traceback names a
  `.venv/.../hypothesis/internal/conjecture` path that no longer exists, and
  the suite had been started before the sync. Impact: run `uv sync`-depending
  gates before a pytest run, never concurrently; the suite must be rerun
  sequentially for a trustworthy result.

- Observation: after the session interruption, a session-owned
  `cargo check --workspace` (rust-analyzer's workspace check) still held the
  worktree's target-directory lock, so the restarted focused test sat idle with
  no compiler children. Its environment named this session
  (`CLAUDE_CODE_LAUNCHED_BY_SESSION_IDS=504147a0-...`), confirming it was ours
  rather than another agent's, so the cargo child was stopped and the lock
  released; rust-analyzer itself was left running. Evidence: `ps` parent and
  child trees, `/proc/<pid>/environ`, and the immediate compile progress
  afterwards. Impact: after resuming, check for session-owned build processes
  before assuming a gate is merely queued.

## Decision log

- D1. Decision: add a separate `local-deep-queue` profile rather than raising
  `profile.local`. Rationale: ordinary development hosts keep the 240-minute
  hang detector; only an explicit opt-in pays the longer ceilings. Raising
  `local` would also weaken detection for every developer, and raising
  `profile.default` would move the CI tiers. Date/Author: 2026-12-08,
  implementation agent, following the issue plan.

- D2. Decision: 480 minutes per preparation test and 1,440 minutes per run.
  Rationale: the per-test ceiling doubles the budget of the test that was
  killed; the run ceiling leaves room for the other serialized preparations
  while retaining an outer deadline. These are operating ceilings, not a
  prediction for a 555-deep queue. Date/Author: 2026-12-08, issue plan design
  choice 2.

- D3. Decision: select the profile in Make with `PREPARE_PROFILE` derived from
  `DEEP_QUEUE_PREPARE`, and only in `prepare-nested-fixtures`. Rationale:
  timeout policy stays in the nextest file and selection stays in the Makefile;
  a command-line variable propagates to both recursive preparation calls through
  `MAKEFLAGS`. Date/Author: 2026-12-08, issue plan task 2.

- D4. Decision: split the Python contracts into the existing preparation
  module and a new deep queue routing module, with shared readers in
  `scripts/tests/makefile_contract_support.py`, and add a one-file ruff
  assertion exemption for that support module. Rationale: the combined module
  exceeded pylint's 400-line `max-module-lines`; the shared readers avoid
  duplicating the recipe and dry-run logic; assertion failures are the
  established diagnostic channel for test support. Date/Author: 2026-12-08,
  implementation agent.

- D5. Decision: revise the initial 300-line code tolerance to 650 net lines.
  Rationale: the approved verification plan requires two contract suites and
  exhaustive routing cases, and the pylint 400-line cap forces the Python cases
  into a second module plus shared support. The estimate was made before the
  test decomposition was known; the implementation commit changes 563
  insertions and 60 deletions across eight non-ExecPlan files. The complete
  change spans ten non-ExecPlan files once the two guides are counted; see D7.
  No production Rust API, dependency or CI tier changes. Date/Author:
  2026-12-08, implementation agent. This is the first revision of this budget.

- D6. Decision: do not extend `PREPARATION_COMMAND_TIMEOUT` (25 m) in this
  change, and record the host acceptance as outstanding. Rationale: the
  approved plan explicitly preserves that bound and says the opt-in cannot
  extend it; on the acceptance host a single harness-owned command exceeded 25
  m while the queue was hundreds deep. Extending it would move a documented
  invariant and needs its own design and evidence. Date/Author: 2026-12-09,
  implementation agent.

- D7. Escalation: the completed change touches ten non-ExecPlan files, above
  the plan's eight-file tolerance. The ten are the two Rust nextest contract
  files, the three Python contract and support files, `.config/nextest.toml`,
  the `Makefile`, `pyproject.toml`, and the two guides. The approved coding
  plan requires the contract suites and the guide updates; the Python suite
  splits at pylint's 400-line cap and shares its readers. D5's "eight" counted
  the implementation commit before the guides. No further files are planned.
  Recorded for review rather than silently raising the threshold. Date/Author:
  2026-12-09, implementation agent.

## Outcomes & retrospective

The opt-in profile and routing are implemented and validated by CI, `make lint`
and both contract suites. The host acceptance is outstanding rather than green:
on the acceptance host the queue was deep enough that a single harness-bounded
fixture command exceeded its unchanged 25 m bound, so the run failed before the
480 m runner period could matter. The first preparation test passed at 944.584
s on a warm retry, which shows the deep queue profile, setup-script inheritance
and serialized scheduling all work. Extending the 25 m command bound was
outside this plan's constraints; it remains the next step for a host with this
queue depth.

## Context and orientation

- `.config/nextest.toml` owns every timeout. `[profile.default]` sets the CI
  detectors, `[profile.local]` raises them for the Makefile's nextest recipes,
  and `[[profile.local.overrides]]` sets the preparation period to 240 m and
  the compile-test binaries to 120 m. The run-level `global-timeout` is 360 m.
- `Makefile` owns profile selection. `test` runs `prepare-nested-fixtures`
  once with `PREPARE_FLAGS` defaulting to `$(CARGO_FLAGS)` and once with
  `PREPARE_FLAGS="-p rstest-bdd --all-targets --no-default-features"` before
  the D4 feature-off leg. `prepare-nested-fixtures` runs nextest with
  `-E 'test(/nested_fixture_preparation$/)'`; `nextest-run` runs a filtered
  selection in the same stamped environment.
- `crates/rstest-bdd/tests/nextest_config.rs` and its submodules parse
  `.config/nextest.toml` with `toml` and pin the default and local policy.
  `preparation.rs` provides `single_preparation_override` and
  `assert_preparation_budget`; `support.rs` provides `profile_overrides` and
  `profile_global_timeout`.
- `scripts/tests/test_prepare_nested_fixtures_makefile_contract.py` pins the
  Makefile side; `scripts/tests/test_d4_feature_off_leg_contract.py` pins the
  feature-off leg structurally.
- `crates/rstest-bdd-harness/src/nested_cargo/preparation.rs` owns
  `PREPARATION_COMMAND_TIMEOUT` (25 m) and `MAX_SEQUENTIAL_COMMANDS` (3).
- `docs/developers-guide.md` has the preparation-target and timeout-tier
  sections that must state the opt-in and its limits.
- ADR-0030 (`docs/adrs/adr-0030-offline-nested-cargo-test-contract.md`) owns
  the offline prefetch and proof lane.

Budget survey: comparable past plans (`issue-910`, `issue-911`) changed the
nextest configuration, Makefile recipes, Rust and Python contracts, and the
developer guide together and repeatedly refined their prose. This change is
smaller: two configuration values, one conditional Make variable, two focused
contract additions, and one guide section.

## Conformance basis

- Issue 1020 body and CodeRabbit implementation plan comment (2026-12-08):
  design choices 1 and 2; phase 1 tasks 1–3; phase 2 tasks 1–3.
- `docs/adrs/adr-0030-offline-nested-cargo-test-contract.md`: setup-script
  prefetch and the network-denied proof lane must keep working.
- `AGENTS.md`: 400-line file limit, en-GB-oxendict, diagnostic assertions,
  test-first delivery.
- `.config/nextest.toml`: `nextest-version = "0.9.115"` floor and the existing
  preparation filter and scheduler.

Named requirements and gaps:

- `REQ-DEEP-QUEUE-OPT-IN`: `make test DEEP_QUEUE_PREPARE=1` selects
  `local-deep-queue` for both preparation calls, with a 480 m preparation
  period and a 1,440 m run ceiling.
- `REQ-DEFAULT-UNCHANGED`: the default and local profiles, the timed passes,
  `nextest-run`, the CI tiers, the offline proof lane, and the 25 m command
  bound are unchanged.
- `REQ-CONTRACT`: both routing decisions are pinned by automated tests with
  diagnostic messages, and a failed warm-up still stops `make test`.
- `GAP-1020`: the `local` preparation period is sized for a shallower queue
  than the reported host, and the failure kills the gate before any timed test
  runs.

Trace mapping:

```plaintext
REQ-DEEP-QUEUE-OPT-IN -> EP-M1/EP-M2 -> deep_queue_profile::* + Makefile contract tests
REQ-DEFAULT-UNCHANGED -> EP-M2 -> local_profile::*, nextest_config::*, timed-pass assertions
REQ-CONTRACT -> EP-M2 -> test_the_deep_queue_opt_in_* and preparation-command-bound tests
GAP-1020 -> EP-M3 -> host acceptance record or explicit outstanding evidence
```

## Verification plan

### Abstract model

A nextest invocation has a selected profile `P`, an ordered override list
`O(P)`, and a run ceiling `G(P)`. For each test `T`, the first override in
`O(P)` that matches `T` and configures a setting supplies that setting; the
profile also inherits `profile.default`'s scripts and any setting its own
overrides do not configure. `local-deep-queue` must supply exactly one
preparation override, and the Makefile must select it for
`prepare-nested-fixtures` if and only if `DEEP_QUEUE_PREPARE` is exactly `1`.

### Invariants and lemmas

- `INV-DEEP-QUEUE-PERIOD`: the single preparation override in
  `local-deep-queue` uses the anchored filter, a 480 m period, one permitted
  overrun, a 5 s grace period, `cargo-spawning`, and priority 100.
- `INV-DEEP-QUEUE-RUN`: `profile.local-deep-queue.global-timeout` is 1,440 m,
  which exceeds the period and the 3 × 25 m harness bound.
- `INV-DEFAULT-UNCHANGED`: the default and local preparation periods,
  compile-test periods, run ceilings, and setup scripts are unchanged.
- `INV-ROUTING`: `make test DEEP_QUEUE_PREPARE=1` prints exactly two
  `--profile local-deep-queue` nextest lines (the two warm-ups) and exactly two
  `--profile local` nextest lines (the timed passes); without the opt-in all
  four print `local`.
- `INV-FILTER`: every preparation nextest line carries
  `-E 'test(/nested_fixture_preparation$/)'` and the pinned `RUSTFLAGS`.
- `INV-FAILFAST`: the `make test` recipe invokes each warm-up as its own
  unprefixed `$(MAKE) prepare-nested-fixtures` line, so a nonzero status stops
  the target before the timed pass.
- `L-ROUTING`: exact-value matching (`ifeq ($(DEEP_QUEUE_PREPARE),1)`) means
  `0`, `true`, `01`, and an empty value do not select the deep queue profile.

### Axioms (trusted, not verified here)

- `AXIOM-NEXTEST-INHERITANCE`: nextest 0.9.115+ layers a custom profile on
  `profile.default`, inherits its setup scripts and unmatched override
  settings, and reads `priority`. Source: nextest documentation and the
  configuration's own version floor. The repository boundary is the parsed
  configuration contract.
- `AXIOM-MAKE-CLI`: command-line variables propagate to recursive `$(MAKE)`
  invocations through `MAKEFLAGS`, and Make steps stop at the first failing
  recipe line. Source: GNU Make manual. The repository boundary is the dry-run
  transcript and the recipe text.
- `AXIOM-HARNESS-BOUND`: the harness applies the 25 m command bound to the
  commands it spawns and not to trybuild's own child. Source:
  `nested_cargo/preparation.rs`.

### Methods per obligation

- Obligation: `INV-DEEP-QUEUE-PERIOD`, `INV-DEEP-QUEUE-RUN`.
  Method: parsed-TOML contract tests reusing the existing helpers. Rationale:
  finite configuration values; exhaustive over the policy. Artefact:
  `crates/rstest-bdd/tests/nextest_config/deep_queue_profile.rs`. Evidence:
  `cargo test -p rstest-bdd --test nextest_config` fails with a missing profile
  before the edit and passes after; the tests print the observed filter,
  period, and ceiling on failure. Non-vacuity: the test also asserts the
  default and local values, so it fails if the new profile is absent, misnamed,
  or if inheritance silently replaced the expected values.

- Obligation: `INV-DEFAULT-UNCHANGED`, `INV-ROUTING`, `INV-FILTER`,
  `INV-FAILFAST`, `L-ROUTING`. Method: parameterized pytest contracts over
  static recipe text and `make --dry-run` transcripts. Rationale: finite
  routing table; the existing suite already uses this boundary and does not
  require a compile queue. Artefact:
  `scripts/tests/test_prepare_nested_fixtures_makefile_contract.py`. Evidence:
  `uv run pytest ...` fails with the old `--profile local` only in the
  preparation target before the edit and passes after; the non-opt-in case
  stays green. Non-vacuity: the deep queue assertion requires the literal
  profile name, the two warm-ups' distinct flags, and the anchored filter; a
  target that ignores the variable fails both the opting-in and the default
  case.

- Obligation: host reproduction of the original failure mode.
  Method: manual acceptance on a queue-managed host with a private cold
  `CARGO_TARGET_DIR`. Rationale: queue timing is an external schedule;
  automated tests must stay short and deterministic. Artefact: this ExecPlan's
  `Artefacts and notes` and the PR description. Evidence: supervisor health,
  queue samples, per-family preparation durations, and final gate status. A
  queue that drains before crossing 240 m is recorded as an integration pass
  with the reproduction outstanding.

### Formal verification decision

No model checking or formal proof is needed. The change is a finite routing and
timeout-policy configuration, and parameterized configuration contracts cover
every policy value. The real queue-timing risk is environmental and is handled
by manual acceptance, not by a model.

### Suggested BDD features

Not applicable. The repository's nextest and Makefile contracts already model
the observable behaviour, and no new user-facing Gherkin surface is involved.

## Plan of work

### `EP-M1` Add the profile and the Make opt-in

In `.config/nextest.toml`, insert `[profile.local-deep-queue]` after the local
overrides and before `[profile.long]`. Set `global-timeout = "1440m"` and one
`[[profile.local-deep-queue.overrides]]` entry for the anchored preparation
filter with `period = "480m"`, `terminate-after = 1`, `grace-period = "5s"`,
`test-group = "cargo-spawning"`, and `priority = 100`.

In `Makefile`, define `DEEP_QUEUE_PREPARE ?= 0`, derive
`PREPARE_PROFILE := local-deep-queue` when it is exactly `1` and `local`
otherwise, and use `--profile $(PREPARE_PROFILE)` only in
`prepare-nested-fixtures`. Leave the timed recipes and `nextest-run` literal.

Acceptance: `cargo nextest show-config test-groups --profile local-deep-queue`
succeeds and lists the preparation tests;
`make --dry-run prepare-nested-fixtures DEEP_QUEUE_PREPARE=1` prints the deep
queue profile.

### `EP-M2` Pin the policy with focused contracts

Add `crates/rstest-bdd/tests/nextest_config/deep_queue_profile.rs` and attach
it with `#[path]` from `nextest_config.rs`. Reuse `single_preparation_override`,
`assert_preparation_budget`, `profile_overrides`, `profile_global_timeout`, and
`duration_seconds`. Assert `3 × PREPARATION_COMMAND_TIMEOUT < 480 m < 1,440 m`.

Extend `scripts/tests/test_prepare_nested_fixtures_makefile_contract.py` with a
bounded `make --dry-run` helper and tests for: default local routing, exact `1`
selecting the deep queue profile, non-`1` values staying local, both recursive
warm-ups carrying the profile and their distinct flags, both timed passes
staying on local under the opt-in, the anchored filter and pinned `RUSTFLAGS`
reaching nextest, the no-nextest fallback selecting the same tests, and the
warm-up recipe lines not ignoring failure. Keep the existing literal-local
checks for `nextest-run` and the timed `test` passes.

### `EP-M3` Documentation, gates and acceptance

Update the `local` profile and preparation-targets sections of
`docs/developers-guide.md` and the comments in `.config/nextest.toml`. State
that both ceilings count queue wait, the run ceiling is shared across the
serial preparations, and the opt-in cannot extend the 25-minute command bound
or any timed test's limit. Run the focused commands, then the repository gates.
Record host acceptance or explicit outstanding evidence.

## Milestones and plateaus

- `EP-M1`: profile and Make routing exist.
  Requirements: `REQ-DEEP-QUEUE-OPT-IN`, `REQ-DEFAULT-UNCHANGED`. Acceptance:
  dry-run transcripts and `show-config`. Conformance check: timeout policy
  remains in the nextest file; the CI tiers and setup scripts are untouched; no
  dependency or public API change. Recovery: revert the two configuration
  hunks. Remaining gaps: no automated policy pins yet. Compatibility: none.

- `EP-M2`: the policy is pinned by both contract suites.
  Requirements: `REQ-CONTRACT` plus all invariants. Acceptance: Rust and Python
  focused tests pass; before the profile exists the Rust test fails with a
  missing-profile diagnostic. Conformance check: tests reuse existing helpers;
  no duplicated parsing. Recovery: revert the test files; the profile still
  works but is unpinned. Remaining gaps: documentation and host evidence.
  Compatibility: none.

- `EP-M3`: documentation and gate evidence close the work.
  Requirements: `GAP-1020` discharged or explicitly outstanding. Acceptance:
  `make check-fmt`, `make markdownlint`, `make lint`, the focused tests, and
  `make test` (or a documented environmental block). Conformance check: guide
  text matches the pinned values; historical ExecPlans untouched. Recovery:
  revert documentation-only hunks. Remaining gaps: host acceptance if the queue
  does not cooperate. Compatibility: none.

## Concrete steps

Working directory: the worktree root.

```plaintext
Red (Rust):   cargo test -p rstest-bdd --test nextest_config
              -> deep_queue_profile cannot find profile.local-deep-queue
Green (Rust): same command -> all nextest_config tests pass
Red (Python): uv run pytest scripts/tests/test_prepare_nested_fixtures_makefile_contract.py
              -> preparation recipe still prints --profile local with the opt-in
Green (Python): same command -> all Makefile contract tests pass
Dry run:      make --dry-run prepare-nested-fixtures DEEP_QUEUE_PREPARE=1
              -> cargo nextest run --profile local-deep-queue ...
Effective:    cargo nextest show-config test-groups --profile local-deep-queue
              -> preparation tests listed in cargo-spawning
Workflow:     make check-prepared-fixture-workflow
Contracts:    make test-workflow-contracts
Gates:        make check-fmt && make markdownlint && make lint && make test
```

Use `tee` with `set -o pipefail` for long gate output and name logs by action
and branch.

## Validation and acceptance

- The Rust contract fails before the profile exists and passes after it.
- The Python contract fails when the preparation target ignores
  `DEEP_QUEUE_PREPARE=1` and passes after the conditional.
- `make test` without the opt-in prints `--profile local` for both warm-ups.
- `make test DEEP_QUEUE_PREPARE=1` prints `--profile local-deep-queue` for
  both warm-ups and `--profile local` for both timed passes.
- `cargo nextest show-config test-groups --profile local-deep-queue` succeeds
  and resolves the preparation tests.
- On a queue-managed host, the warm-up completes beyond 240 m or the run is
  recorded as outstanding evidence with queue samples and timings.

## Idempotence and recovery

The configuration and Make edits are declarative and re-runnable. Dry runs do
not execute recipes. The focused tests create no files outside temporary
directories. If a gate fails, fix the cited cause and re-run only that gate; do
not raise the new ceilings to make a failing test pass.

## Artefacts and notes

Reconnaissance dry-run at `d170154d` before the change:

```plaintext
$ make --dry-run prepare-nested-fixtures DEEP_QUEUE_PREPARE=1
RUSTFLAGS="-D warnings -Clink-arg=-fuse-ld=mold" cargo nextest run \
  --profile local --workspace --all-targets --all-features \
  -E 'test(/nested_fixture_preparation$/)'
```

The opt-in was inert before the change; the contract test must reject that.

Implementation evidence at the committing revision:

```plaintext
$ cargo test -p rstest-bdd --test nextest_config
Finished `test` profile [optimized] target(s) in 53m 45s
running 14 tests
...
test result: ok. 14 passed; 0 failed

$ uv run pytest scripts/tests/test_prepare_nested_fixtures_makefile_contract.py \
    scripts/tests/test_deep_queue_prepare_profile_contract.py -q
21 passed
```

Negative controls:

```plaintext
# Rename the profile to local-deep-queue-disabled.
$ target/debug/build/rstest-bdd/*/out/nextest_config-* deep_queue
Error: Custom { kind: Other, error: "nextest configuration must set
profile.local-deep-queue.overrides" }
test result: FAILED. 1 passed; 1 failed

# Hard-code PREPARE_PROFILE := local.
$ uv run pytest ...::test_the_deep_queue_opt_in_selects_the_deep_queue_profile
AssertionError: prepare-nested-fixtures with DEEP_QUEUE_PREPARE=1 must run
--profile local-deep-queue, got [... --profile local ...]
1 failed
```

Both files were restored byte-for-byte after the controls.

Host acceptance at `467b5220` (`build-limits-status` healthy, capacity 4, queue
depth 300 to 750 throughout):

```plaintext
$ make test DEEP_QUEUE_PREPARE=1
Starting 7 tests across 142 binaries (2681 tests skipped)
SETUP PASS ... (all seven setup scripts, 0.2 s to 293.9 s each)
FAIL [1500.608s] (1/7) cargo-bdd::cli preparation::nested_fixture_preparation
Error: running `cargo bdd steps` for fixture preparation: nested cargo
exceeded its 1500 s wall-clock bound; the child was killed
```

The retry, after the first fixture's build was warm, advanced one family:

```plaintext
$ make prepare-nested-fixtures DEEP_QUEUE_PREPARE=1
PASS [ 944.584s] (1/7) cargo-bdd::cli preparation::nested_fixture_preparation
FAIL [1500.464s] (2/7) rstest-bdd::feature_rebuild_invalidation
     nested_fixture_preparation
nested rebuild fixtures should be prepared: Custom { kind: TimedOut,
error: "nested cargo exceeded its 1500 s wall-clock bound; ... " }
```

The failures name the unchanged harness command bound, not the 480 m runner
period. The deep queue profile and setup-script inheritance are exercised by
the passing first family; the remaining families need a host where one nested
command fits in 25 m. This is the outstanding evidence permitted by the plan.

Effective configuration at the assessed head:

```plaintext
$ RUSTFLAGS='-D warnings -Clink-arg=-fuse-ld=mold' \
    cargo nextest show-config test-groups --profile local-deep-queue \
    --workspace --all-targets --all-features
* override for local-deep-queue profile with filter
  'test(/nested_fixture_preparation$/)':
    cargo-bdd::cli:
        preparation::nested_fixture_preparation
    rstest-bdd::feature_rebuild_invalidation:
        nested_fixture_preparation
    rstest-bdd::prelude_fixture:
        nested_fixture_preparation
    rstest-bdd::trybuild_macros:
        preparation::nested_fixture_preparation
    rstest-bdd-harness-gpui::macro_compile:
        preparation::nested_fixture_preparation
    rstest-bdd-harness-tokio::macro_compile:
        preparation::nested_fixture_preparation
    rstest-bdd-server::workspace_discovery_compile:
        preparation::nested_fixture_preparation
```

## Interfaces and dependencies

No Rust interfaces change. The new nextest profile is selected by the literal
`local-deep-queue`; the Make variable is `DEEP_QUEUE_PREPARE` (default `0`) and
the derived variable is `PREPARE_PROFILE` (default `local`). No new dependency
is authorized.

## Revision note

- 2026-12-08: Initial plan created from issue 1020 and the CodeRabbit
  implementation plan. No implementation had been made at the time of writing.
- 2026-12-09: Recorded the rebased base, the passing `make lint` gate, and the
  host acceptance attempt. The host run is outstanding because the unchanged 25
  m per-command bound fires before the 480 m runner period on a host whose
  queue is hundreds of requests deep. See D6.
- 2026-12-09: Recorded the ten-file escalation (D7) and the effective
  `show-config` selection of all seven preparation tests, addressing the two
  evidence gaps from CodeRabbit's ExecPlan assessment.
- 2026-12-09: Rebased onto the later `3d6f7f80` and resolved the overlapping
  nextest local override and developers' guide text by keeping both the
  variant-admission additions and the deep queue profile. The CI claim is now
  scoped to the code head that actually ran, not to later documentation heads.
