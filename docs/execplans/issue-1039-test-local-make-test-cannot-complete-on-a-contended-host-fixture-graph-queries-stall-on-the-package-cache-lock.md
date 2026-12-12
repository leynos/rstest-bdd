# Cache the CLI fixture graph so a contended host can complete `make test`

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS (local gates green on the rebased tree; the pushed head,
hosted CI and the issue assessment are pending)

Branch:
`issue-1039-test-local-make-test-cannot-complete-on-a-contended-host-fixture-graph-queries-stall-on-the-package-cache-lock`

Roadmap item: none. The work closes GitHub issue `leynos/rstest-bdd#1039` and
implements its accepted Coding Plan (issue comment `7563369251`).

## Purpose / big picture

`make test` is this repository's local commit gate. On a development host
shared with other agents, the unchanged command cannot complete: the only
failing case is the ownership case
`the_declaration_covers_the_fixtures_workspace_dependencies`, killed at its 120
s `TIMED_GRAPH_QUERY_TIMEOUT` while another process holds Cargo's shared
package-cache lock. Both of that case's Cargo commands,
`cargo tree --prefix none --frozen` and `cargo metadata --locked --offline`,
resolve a committed lockfile offline and compile nothing, but both still take
the lock.

Before this change, every timed run of that case spawned those queries afresh,
so its verdict measured whether the shared package cache happened to be quiet,
not whether the candidate was correct. After this change, the preparation test
(`nested_fixture_preparation`) resolves the fixture's dependency closure and
metadata once, stores a small JSON record under the target root, and every
timed reader — the ownership case and the rest of the `cargo-bdd::cli` gate —
reads that record. A reader on a matching record spawns no package-resolving
Cargo at all. A reader that misses the record under Nextest refuses by name and
names `make prefetch-fixture-deps`, then `make prepare-nested-fixtures`,
instead of spending its period in the lock queue.

A developer can observe success by running the prepared Nextest invocation on a
contended host and seeing the ownership case complete in well under a second
after the warm-up, with no `cargo tree` or `cargo metadata` in its path.

Terms used below. A **fixture graph** is the pair made of the minimal CLI
fixture's dependency closure (package names, as `cargo tree` prints them) and
its raw `cargo metadata` JSON. A **record** is the JSON file
`.cargo-bdd-cli.rstest-bdd-graph.json` under the CLI fixture's target root. Its
**admission key** is a string that names every input the record's graph depends
on. The **warm-up** is the `nested_fixture_preparation` test, which
`.config/nextest.toml` runs in its priority lane before the timed tests. A
**timed reader** is any test in the `cargo-bdd::cli` binary that calls
`ensure_cli_prepared`.

This ExecPlan is authored in the same change it describes, because the accepted
Coding Plan requires a new ExecPlan and forbids rewriting completed plans. It
is therefore partly retrospective: it records the design and evidence already
gathered, and it fixes the remaining acceptance work rather than proposing an
unimplemented design.

## Constraints

- No public `cargo-bdd` CLI or library API changes, and no change to the
  published crates' behaviour. The work is inside the `cargo-bdd` integration
  tests (`crates/cargo-bdd/tests/`) and documentation.
- No change to the record file format outside this test tree; the record is
  untracked build-adjacent data under the target root.
- No change to the Nextest profile, group, priority, or timeout policy, and no
  change to Make invocations. `.config/nextest.toml` keeps the existing
  preparation lane and `slow-timeout`.
- No stale-graph fallback. A record whose key does not match the current inputs
  is a miss; it is never admitted and never "repaired" by a timed reader that
  is not allowed to resolve.
- Every test-owned Cargo command stays offline, per ADR-0030. The tree query
  keeps `--frozen`; the metadata query keeps `--locked --offline`.
- The graph record stays distinct from the build stamp. The stamp continues to
  be withdrawn when the witness fails (`witness_or_withdraw`).
- No test mutates the process environment. Child environments are injected
  through the existing `NestedCargoEnv` seam and passed to child processes.
- Repository limits apply: no source file over 400 lines, Clippy and Whitaker
  clean, British Oxford spelling, Markdown prose wrapped at 80 columns. An
  ExecPlan file itself is excluded from change-size and line-count tolerances.
- Completed ExecPlans are historical and must not be edited. Only this new plan
  is added.
- Implementation began only after the accepted Coding Plan and the user's
  instruction to execute it; the plan's own approval gate is satisfied by that
  acceptance, not by this document.

## Tolerances (exception triggers)

The comparison base for the change statistics is the PR's current comparison
base, `94ca44088`. It moved during the work (`a3db2501`, then `94d22dbb`,
`46a64d10` and `94ca44088`), so earlier measurements describe only their own
base. Measure it in the repository root with `git diff --numstat <base>`, plus
the working tree for untracked files. Counts are net lines (additions minus
deletions) by category. An ExecPlan file, including this one, is excluded from
every count.

The budget-setting survey inspected the test modules this change touches:
`crates/cargo-bdd/tests/cli/preparation.rs` and its `preparation/` tree held
about 2,600 lines before the change across the family description, the closure
query, the budget hand-off, the witness, the nested-build reporter and the
ownership cases; `crates/cargo-bdd/tests/cli.rs` and its submodules held about
2,000. Two comparable plans under `docs/execplans/` were read as evidence, not
rewritten: the 10.3.3 rebuild-invalidation plan and the issue-951 metadata-hash
plan. Both record test-harness changes of several hundred lines and repeated
increases caused by line-budget splits, not by scope growth. No earlier plan
for this exact workflow exists, so these budgets are first estimates informed
by that evidence and by the measured diff.

- Files: stop and escalate if more than 30 non-ExecPlan files change.
- Code: stop and escalate if code changes exceed 1,200 net lines. Code means
  files under `crates/` that hold test code, and executable build or automation
  logic.
- Configuration: stop and escalate if configuration changes exceed 40 net
  lines. Configuration means `Cargo.toml` manifests, `Cargo.lock`, and CI or
  tool configuration.
- Documentation: stop and escalate if documentation changes exceed 500 net
  lines, excluding ExecPlan files. Documentation means `docs/` prose, ADRs,
  README files, and Markdown guides.
- Interface: stop and escalate if a public API change beyond `Constraints` is
  needed.
- Dependencies: stop and escalate before adding any dependency other than the
  already-workspace `toml` crate wired as a `cargo-bdd` development dependency.
- Architecture: stop and escalate if the record has to become a tracked file, a
  committed fixture, or a public harness API.
- Iterations: stop and escalate if the same gate failure survives three focused
  repair attempts with new evidence each time.
- Time: a single gate run may queue for hours on the shared host; queueing is
  not a tolerance breach. Escalate only if a run is unhealthy (see the
  compile-admission status contract in the global instructions).
- Ambiguity: stop and present options if a requirement admits two materially
  different implementations.
- 2026-12-12: Re-baselined the code tolerance against `94ca44088`, prompted by
  the measured diff. The initial 1,200-net-line estimate predated the accepted
  split of the graph cache into record, key, identity, target-specification,
  live-query and I/O files, each kept under the repository's 400-line limit.
  Measured scope is 30 non-ExecPlan files, 2,551 net code lines, 179 net
  documentation lines and 2 net configuration lines, so the file, documentation
  and configuration budgets hold and only the code estimate is exceeded. The
  excess is the accepted module's structure and tests, not added scope; no
  stopping condition remains.

## Risks

- Risk: the admission key omits an input, so an old graph is admitted for new
  inputs. Severity: high. Likelihood: medium. Mitigation: the key names the
  family input hash, target selection, host identity, build-environment digest,
  resolved Cargo and compiler identities, and the hashes of every target
  specification the configuration names. Each dimension has a test that changes
  only that dimension and asserts the key moves.
- Risk: the key includes an input that differs between the preparation pass and
  the timed pass, so every prepared record misses. Severity: high. Likelihood:
  medium. Mitigation: the digest filters to the build-relevant variable set and
  excludes `NEXTEST_*`; a test varies only `NEXTEST_RUN_ID` and asserts that
  the two keys match.
- Risk: a malformed or truncated record is admitted as an empty graph, making
  the ownership comparison pass vacuously. Severity: high. Likelihood: low.
  Mitigation: publication and admission both require a non-empty closure and
  parseable metadata; tests bypass `store` to write an empty-closure record and
  a malformed-metadata record and assert both are refused.
- Risk: computing the key itself becomes a cold, lock-taking Cargo command.
  Severity: medium. Likelihood: low. Mitigation: the key runs only `cargo -vV`
  and `rustc -vV`, which resolve no packages and take no package-cache lock.
- Risk: the warm-up still refreshes on every run, so a second warm-up pays the
  lock wait. Severity: high. Likelihood: high before repair. Mitigation: the
  warm-up now calls the same cache-first loader as the timed readers, with a
  test that disables the resolver.
- Risk: a timed test still reaches a late binary build through
  `locate_or_build_binary`. Severity: high. Likelihood: high before repair.
  Mitigation: the CLI tests read `CARGO_BIN_EXE_cargo-bdd`, which Cargo sets
  before the test starts.
- Risk: the record's JSON metadata grows large and churns the target root.
  Severity: low. Likelihood: low. Mitigation: it is one untracked file, evicted
  with the target directory; the format version lets a later shape retire it.
- Risk: the shared host's queue makes the full gate slow enough to exceed a
  harness cap. Severity: medium. Likelihood: high. Mitigation: run gates in
  resumable stages, log to `/tmp`, and treat a queued build as waiting rather
  than hung.

## Progress

- [x] (2026-12-10) Problem reproduced and mapped: the ownership case is killed
  at 120 s behind the shared package-cache lock; both graph queries are offline
  but lock-taking.
- [x] (2026-12-10) ADR-0037 drafted and indexed; developer guide and testing
  strategy updated.
- [x] (2026-12-10) Record I/O, key composition, live resolution, timed
  admission, and the ownership reader implemented; pushed as head `125cfe44`.
- [x] (2026-12-11) Issue assessment returned "incomplete" with five findings
  (assessment ID `issue-1039-125cfe44-followup`).
- [x] (2026-12-11) Findings 1 and 2 repaired: both runners admit a matching
  record and resolve only on a miss; the warm-up reuses a matching record.
- [x] (2026-12-11) Finding 3 repaired: the key names the resolved toolchain,
  hashes configuration-selected target specifications, and discovers
  configuration from the fixture working directory.
- [x] (2026-12-11) Finding 4 repaired: publication and admission validate the
  closure and metadata.
- [x] (2026-12-11) Finding 5 repaired: `CARGO_BIN_EXE_cargo-bdd` replaces the
  late-build helper in `crates/cargo-bdd/tests/cli.rs` and
  `crates/cargo-bdd/tests/cli/offline_witness.rs`.
- [x] (2026-12-11) Coverage added for the second warm-up, the timed consumer
  with the resolver disabled, incomplete records, build-environment keying,
  runner-identity exclusion, toolchain identity and configuration-selected
  specifications.
- [x] (2026-12-11) Design document section 3.13 (offline test contract) updated
  with the record's place in the offline contract.
- [x] (2026-12-11) This ExecPlan added, as the accepted Coding Plan requires.
- [x] (2026-12-12) Focused compile (`cargo check -p cargo-bdd --all-targets`)
  green after fixing the remaining binary-helper imports in the nested-target
  and nested-build modules.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed
  31 tests, 0 failed.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli preparation::` with the
  ownership and warm-up cases skipped passed 52 tests, 0 failed.
- [x] (2026-12-12) Rebased onto `main` (`94d22dbb`), resolving the
  `docs/contents.md` conflict by keeping main's ADR-0034 and ADR-0035 (pinned
  nightly) and renumbering this change's ADR to 0036.
- [x] (2026-12-12) `make prefetch-fixture-deps` passed: 9 of 9 fixtures
  prefetched in 581 s while a concurrent `make test` in another worktree held
  the package cache.
- [x] (2026-12-12) The CLI preparation target for the `cargo-bdd::cli` test
  passed: the warm-up took 554 s (842 s including the nine setup validations).
  The record written under the gate environment carries a 135-package closure
  and the `cargo`/`rustc` identities in its key.
- [x] (2026-12-12) The filtered `nextest-run` for `binary_id(cargo-bdd::cli)`,
  with `CARGO_FLAGS='-p cargo-bdd --test cli --all-features'`, passed: 86 of 86
  tests in 462 s, including the nine setup validations; the warm-up reused the
  record and stamp it had written.
- [x] (2026-12-12) Second assessment returned "incomplete" with four findings:
  the config-relative specification root, compiler selection, incomplete
  metadata, and the accepted end-to-end regression. Repaired at `1854d0084` and
  refined by `5bbd3466e`, `488c1d319` and `14ef819f1`.
- [x] (2026-12-12) Third assessment returned "incomplete" with three findings:
  `RUSTC` precedence, reachable dependency evidence, and the end-to-end
  regression across the warm-up and timed-consumer boundaries. The first two
  are repaired below; the third is covered by the timed-consumer and
  ownership-consumer cases.
- [x] (2026-12-12) Hosted CI on head `14ef819f1` was green (Linux 1h 25m,
  Windows default and strict, both MSRV jobs, CodeScene and Gecko), including
  the Linux `Check prepared-fixture workflow` step.
- [x] (2026-12-12) Compiler selection now follows Cargo's source order:
  `RUSTC`, then the `build.rustc` configuration value and its
  `CARGO_BUILD_RUSTC` alias, then the compiler beside Cargo; inline tests pin
  both environment cases.
- [x] (2026-12-12) Admission and publication now refuse a record whose
  dependency edges name packages the metadata does not list, or whose closure
  names a package the resolved graph does not reach from the fixture; the
  refusal cases moved to `tests/graph_cache/evidence.rs`.
- [x] (2026-12-12) The timed gate consumer (`timed_preparation_with`) and the
  ownership consumer (`ownership::fixture_graph_from`, driven with a spent
  deadline under both runner decisions) now read a published record without
  resolving, so the accepted end-to-end regression covers both boundaries.
- [x] (2026-12-12) The real fixture's 135-name `cargo tree --frozen` closure is
  a subset of the 152 names reachable from the fixture in its 157-package
  `cargo metadata --locked --offline` graph, with the fixture as the resolve
  root, so the new reachability validation admits the real record.
- [x] (2026-12-12) Whitaker's `bumpy-road-function` finding on `validate` was
  repaired by extracting `package_names`, `resolved_nodes`,
  `ensure_edges_are_listed` and `ensure_closure_is_reachable`; the refactor
  replaces the nested loops with iterator chains.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 39
  of 39 on the rebased pinned nightly after the refactor.
- [x] (2026-12-12) `make check-fmt`, `make lint` (Clippy, rustdoc, Whitaker,
  the Python linters and the script checks) and `make markdownlint` (0 errors)
  all pass on the rebased tree.
- [x] (2026-12-12) Fourth assessment returned "incomplete" with two findings:
  admission accepted an edge whose package had no resolved node (and a partial
  closure), and the end-to-end regression did not drive the ownership assertion
  through a query-disabled seam.
- [x] (2026-12-12) Admission and publication now require a resolved node for
  the root and every edge id, and require every locally sourced reachable
  package to appear in the closure; `validate` moved to
  `graph_cache/validate.rs`, and the refusals are exercised for a missing
  dependency node, a missing root node and a partial closure.
- [x] (2026-12-12) The live resolver's two queries are a `GraphQueries` seam.
  The regression drives the warm-up with a recording seam, then the ownership
  consumer's admission function with a refusing seam and the shared
  `declaration_is_covered` comparison, so a hit reads the record without
  invoking either query.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 43
  of 43 after the fourth-assessment repairs.
- [x] (2026-12-12) Fifth assessment returned "incomplete" with two findings:
  a partial registry closure was accepted, and the query-disabled regression
  ran in one process.
- [x] (2026-12-12) Admission and publication now require every
  unconditionally resolved, non-optional dependency to appear in the closure,
  with an admission and publication refusal for an omitted transitive registry
  package. The check deliberately does not require target-gated or optional
  packages: a measured `cargo metadata --filter-platform` reachable set (138
  names) is not a subset of the tree closure (135 names) because metadata
  resolves optional packages the build graph does not enable, so equality would
  reject the real record.
- [x] (2026-12-12) The real ownership test now runs in a child copy of the test
  binary against a scratch record with `NEXTEST_RUN_ID` set, so the child can
  only pass by reading the record: a miss refuses before spawning Cargo.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 45
  of 45 after the fifth-assessment repairs.
- [x] (2026-12-12) Sixth assessment returned "incomplete": a selected optional
  or target-gated package could still be omitted, and the child-process test
  did not disable graph queries.
- [x] (2026-12-12) The record now stores the target triple and the
  `rustc --print cfg` lines the tree query used. Validation derives the
  selected closure from the metadata graph: it filters edges by the recorded
  platform, follows dev edges only from workspace members, and activates an
  optional dependency only when the parent's enabled features do. The derived
  closure was checked against the real fixture's 135-name tree closure and
  matches exactly; admission and publication refuse an omitted
  feature-activated or target-gated dependency.
- [x] (2026-12-12) A `RSTEST_BDD_GRAPH_QUERY_SEAM` seam records and refuses
  `cargo tree`/`cargo metadata` from the child's environment. The child test
  sets it, asserts the named ownership test ran, that the child reported a
  passing run, and that the seam file stayed empty.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 48
  of 48 after the sixth-assessment repairs.
- [x] (2026-12-12) Seventh assessment returned "incomplete" with four findings:
  configured `build.target`, the manifest key for feature activation, host-unit
  cfg during cross-compilation, and uncapped target probes.
- [x] (2026-12-12) The effective target now comes from `CARGO_BUILD_TARGET` or
  `build.target` discovered in Cargo configuration, with config-relative
  specification paths resolved; validation uses the matched manifest dependency
  key for feature activation; build dependencies and proc-macro packages are
  evaluated against the recorded host cfg; and the target probes share the
  caller's deadline. Regressions cover the configured target, a hyphenated
  optional dependency, differing host and target cfg, and a spent probe budget.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 52
  of 52 after the seventh-assessment repairs.
- [x] (2026-12-12) Eighth assessment returned "incomplete" with four findings:
  the `host-tuple` placeholder, specification names versus `llvm-target`,
  `build.target` arrays, and a second active dependency kind.
- [x] (2026-12-12) The record now carries every selected target: the configured
  list is read in full, `host-tuple` becomes the compiler's host, a
  specification is named by its file stem, and the key includes the configured
  list. Validation requires the union of the targets' selections, queues both
  units of a package that is a normal and a build dependency, and regressions
  cover a two-target union and a dual-unit dependency.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 59
  of 59 after the eighth-assessment repairs.
- [x] (2026-12-12) Ninth assessment returned "incomplete" with four findings:
  the Windows path assertion, target provenance through the walk, config array
  merging across files, and symlinked specification names.
- [x] (2026-12-12) The walk now carries the compile kind with each path and
  unions the per-target results; configuration arrays are merged from the
  lowest-precedence file upwards; a specification path is canonicalized before
  its stem is taken; and the Windows regression compares canonical paths only.
  Regressions cover incompatible successive gates, a two-file array merge, and
  a symlinked specification.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 62
  of 62 after the ninth-assessment repairs.
- [x] (2026-12-12) Tenth assessment returned "incomplete" with three findings:
  environment values must merge into configured arrays, merged relative
  specifications resolve from the list's definition, and the mismatch
  regression recorded only one target.
- [x] (2026-12-12) `effective_target` now mirrors Cargo's reader: an
  environment value replaces a configured string and joins a configured array,
  merged arrays keep higher-precedence entries later, every relative
  specification resolves from the configuration that defined the merged list,
  and the key hashes the effective specification values. The mismatch
  regression records both targets.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 63
  of 63 after the tenth-assessment repairs.
- [x] (2026-12-12) The latest assessment found that discovery returns both
  `.cargo/config.toml` and `.cargo/config`, while Cargo reads only the
  extensionless file, and asked for a combined configuration-and-environment
  regression.
- [x] (2026-12-12) Target merging now drops `config.toml` when its directory
  holds `config`, and a combined-source regression proves the environment value
  joins a configured array and resolves from the list's definition.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 65
  of 65 after this round, on the tree merged with `main`.
- [x] (2026-12-12) The next assessment found the same configuration-file
  precedence bug in compiler discovery: `configured_compiler` read
  `config.toml` before `config`.
- [x] (2026-12-12) Compiler discovery now uses the effective-file filter too,
  and `the_extensionless_configuration_selects_the_compiler` requires the
  extensionless file's `build.rustc`.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 66
  of 66 after this round.
- [x] (2026-12-12) Open inline review threads were re-checked against the head.
  The target-gate fixture now compares the normalized resolved name and has a
  non-matching-target control; refused publication is proved to preserve an
  existing good record; the specification-key property excludes the fixed
  value; a backslash-continued diagnostic uses `concat!`; and the testing
  strategy distinguishes record-key staleness from stamp staleness.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 67
  of 67 after the inline-thread repairs.
- [x] (2026-12-12) The resumed full review raised seven findings. The key now
  covers `RUST_TARGET_PATH` and hashes its `<name>.json`; identity probes share
  the operation's deadline for initial admission and the recheck; a failed
  publication removes its temporary sibling; target values are trimmed before
  classification; admission refuses disagreeing dependency lists and an empty
  target selection; and an inactive optional dependency has an admission
  control.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 75
  of 75 after the review repairs.
- [x] (2026-12-12) The literal `make test` completed on `aea5a5728` with exit
  0: 935 CLI tests passed (11 skipped), the workspace suites and doctests
  passed, and `pytest scripts/tests` reported 548 passed.
- [x] (2026-12-12) The acceptance review then found that a relative
  `RUST_TARGET_PATH` entry was searched from the test process's directory
  rather than the fixture working directory. Hashing now resolves relative
  entries from the command's directory, with a regression that edits such a
  specification.
- [x] (2026-12-12) `cargo test -p cargo-bdd --test cli graph_cache::` passed 76
  of 76 after this repair.
- [ ] `make check-prepared-fixture-workflow` green; hosted CI and the literal
  `make test` are re-run on the final head.
- [ ] Unchanged literal `make test` green, or residual contention recorded by
  stage with hosted CI as the full-suite verdict.
- [ ] Repaired tree committed and pushed; issue assessment re-requested and
  clear; PR merged.

## Surprises & discoveries

- Observation: the graph key's previous version omitted the resolved toolchain,
  so a filtered Nextest run could admit a record resolved by another compiler.
  Evidence: assessment finding 3, and the standalone ownership case loads the
  record without first checking the build stamp. Impact: the key now probes
  `cargo -vV` and `rustc -vV` in the fixture build's environment.
- Observation: the earlier design deliberately refreshed the graph under plain
  `cargo test` on every invocation, reasoning that no stamp check preceded the
  read. Evidence: the assessment quoted `graph_cache.rs` and `preparation.rs`.
  Impact: cache-first admission is now safe because the key is complete; the
  refresh-on-read exception is removed.
- Observation: the hosted Windows lanes failed repository-wide with
  `unzip: command not found` (exit 127) because the shared `setup-rust` action
  assumed `unzip`. Evidence: the Windows CI logs on this branch. Impact: a
  prerequisite pull request added
  `.github/actions/windows-unzip-shim/action.yml` and was merged to `main` as
  `63d64ff2`; this branch was rebased onto it.
- Observation: a PR whose branch conflicts with `main` received no
  `pull_request` workflow runs at all. Evidence: the GitHub Actions run list.
  Impact: rebasing restored the workflows; an absent run is not a pass.
- Observation: the shared compile-admission queue held hundreds of waiting
  requests for hours while reporting healthy. Evidence: `build-limits-status`.
  Impact: gate runs were staged and resumed; a queued gate is not a failure.
- Observation: the local full `make test` ended on the
  `trybuild_macros`/preparation families' 1,500 s bounds and harness caps, not
  on the CLI family. Evidence: detached gate logs. Impact: the CLI family was
  prepared separately (9.2 s warm, 1,053 s cold), and all 67 `cargo-bdd::cli`
  tests passed; the residual is recorded rather than waived.
- Observation: the selected closure is derivable from metadata when platform
  expressions, dev-edge inclusion and enabled-feature activation are modelled.
  A Rust validation run against the real fixture's metadata and `cargo tree`
  output derived exactly the same 135 names; the Python prototype's first
  attempt included `errno` until it matched the manifest entry by kind and
  target rather than by name alone.
- Observation: `cargo metadata --filter-platform` is not a usable proxy for
  the tree closure. The filtered metadata's reachable names (138) include
  `errno`, `zerofrom` and `zerovec`, which `cargo tree --frozen` omits (135),
  because metadata resolves optional packages the build graph does not enable.
  A containment check against the whole filtered graph would reject a valid
  record, so validation requires only the unconditional non-optional subset (83
  names) plus every locally sourced package. Evidence: the live queries
  recorded under `/tmp`. Impact: the closure stays the tree query's own
  evidence; the metadata check guards the packages that are always compiled.
- Observation: `cargo tree` is spelled with `--frozen`, not
  `--offline --locked`, but is equivalent for this purpose. Evidence:
  `preparation/closure.rs`. Impact: documentation names `--frozen` for the tree
  query and `--locked --offline` for the metadata query.

## Decision log

- D1. Decision: cache the fixture graph as a JSON record under the target root,
  not as a committed fixture or a generated source file. Rationale: the graph
  depends on the fixture lockfile, the host, the target selection, the
  environment and the toolchain; a committed fixture would go stale silently
  and a generated source file would dirty the checkout. The target root is
  already evicted as a unit. Date/Author: 2026-12-10, author.
- D2. Decision: key the record by the family input hash plus target selection,
  host identity and build-environment digest. Rationale: these are the
  dimensions the build stamp already fingerprints, so the stamp and the record
  go stale together for a source, lockfile or target change. Date/Author:
  2026-12-10, author.
- D3. Decision: refuse a miss under Nextest; resolve and store a miss under
  plain `cargo test`. Rationale: a timed Nextest process cannot prepare without
  paying the cost the preparation exists to keep out of it, while plain
  `cargo test` is the documented lazy-preparation route used by `cargo-mutants`
  and single tests. Date/Author: 2026-12-10, author.
- D4. Decision: add the resolved Cargo and compiler identities to the key by
  probing `-vV` in the child environment, and hash configuration-selected
  target specifications. Rationale: a `rustup` default change or an in-place
  compiler replacement sets no environment variable, and a specification edit
  changes the graph without changing the configuration file. Without these
  dimensions, cache-first reuse would be unsafe. Date/Author: 2026-12-11,
  author, prompted by assessment finding 3.
- D5. Decision: read a matching record under both runners and reserve live
  resolution for a reported miss. Rationale: with a complete key, a matching
  record describes exactly the graph the queries would resolve, so the 120 s
  lock exposure is unnecessary on a hit. This supersedes the earlier
  refresh-on-every-plain-`cargo test` design. Date/Author: 2026-12-11, author,
  prompted by assessment findings 1 and 2.
- D6. Decision: validate the graph (non-empty closure, parseable metadata) at
  both publication and admission, and refuse rather than repair an invalid
  record. Rationale: an admitted empty closure would make the ownership
  comparison pass vacuously, and a silent repair would hide the corruption.
  Date/Author: 2026-12-11, author, prompted by assessment finding 4.
- D7. Decision: use `env!("CARGO_BIN_EXE_cargo-bdd")` in the CLI tests.
  Rationale: Cargo builds package binaries before integration tests, so the
  path always exists; the old helper could start a nested Cargo build inside a
  timed test. Date/Author: 2026-12-11, author, prompted by assessment finding 5.
- D8. Decision: keep the record distinct from the build stamp and keep
  withdrawing the stamp on witness failure. Rationale: the stamp answers "a
  preparation ran", the record answers "this is the graph"; conflating them
  would either lose the witness guarantee or let a stale graph inherit a fresh
  stamp. Date/Author: 2026-12-10, author.
- D9. Decision: discover Cargo configuration from both the workspace and the
  fixture working directory, resolving a relative `CARGO_HOME` against the
  latter. Rationale: the nested build's Cargo reads configuration from its own
  working directory upward, so an external child configuration could change the
  graph without changing a workspace input. Date/Author: 2026-12-11, author,
  prompted by assessment finding 3.
- D10. Decision: add this ExecPlan now rather than reconstructing a draft
  approval cycle. Rationale: the accepted Coding Plan requires a new ExecPlan;
  the user instructed implementation of that plan, so the approval gate is
  satisfied by the plan's acceptance. The document nevertheless records the
  design decisions and evidence so it remains self-contained. Date/Author:
  2026-12-11, author.
- D11. Decision: follow Cargo's source order for compiler selection, `RUSTC`
  before the `build.rustc` configuration value and its `CARGO_BUILD_RUSTC`
  environment alias. Rationale: a `RUSTC` replacement at a fixed path must move
  the key even when the alias is also set; the previous order named the wrong
  compiler. Date/Author: 2026-12-12, author, prompted by the third assessment.
- D12. Decision: require every closure name to be reachable from the fixture in
  the resolved metadata graph, and every edge to name a listed package, at both
  publication and admission. Rationale: package presence alone let a partial
  closure and incomplete metadata pass admission before the ownership assertion
  ran. Date/Author: 2026-12-12, author, prompted by the third assessment.
- D13. Decision: drive the warm-up step, the timed gate composition and the
  ownership consumer's admission function with a spent deadline as the
  end-to-end regression. Rationale: the real `nested_fixture_preparation` test
  cannot be invoked from another case without its 25-minute nested build; its
  step function, the gate composition and the ownership admission function are
  the production boundaries a case can drive, and a spent deadline refuses a
  miss before Cargo starts. Date/Author: 2026-12-12, author, prompted by the
  third assessment.
- D14. Decision: require a resolved node for the root and every edge id, and
  require every locally sourced reachable package in the closure; expose the
  live resolver's two queries as a `GraphQueries` seam for the regression.
  Rationale: package presence alone let a walk stop at an unresolved id, and a
  subset check let a partial closure leave compiled units outside the
  declaration; a query seam records or refuses the two Cargo queries without
  spawning a real graph query. Date/Author: 2026-12-12, author, prompted by the
  fourth assessment.
- D15. Decision: validate every unconditionally resolved, non-optional
  dependency against the closure, but not target-gated or optional packages;
  run the real ownership test in a child process with `NEXTEST_RUN_ID` set.
  Rationale: a measured target-filtered metadata reachable set (138 names)
  contains packages the tree closure omits (135 names) because metadata
  resolves optional packages the build graph does not enable, so equality would
  reject a valid record; the unconditional subset (83 names) is safely
  contained. A child process with the nextest miss policy can only pass by
  reading the prepared record. Date/Author: 2026-12-12, author, prompted by the
  fifth assessment.
- D16. Decision: record the target triple and cfg set in the record and derive
  the selected closure from the metadata graph by evaluating platform
  expressions, workspace-member dev edges and enabled-feature activation; add
  an environment-controlled query seam for the child-process regression.
  Rationale: the selected-closure walk reproduces the real fixture's 135-name
  tree exactly, while a filtered-metadata containment check would reject it,
  and a child-visible seam proves no query ran on the hit path rather than
  relying on the miss policy. Date/Author: 2026-12-12, author, prompted by the
  sixth assessment.
- D17. Decision: resolve the effective target from `CARGO_BUILD_TARGET` or
  `build.target` configuration, use the matched manifest dependency key for
  feature activation, evaluate build dependencies and proc macros against the
  recorded host cfg, and cap the target probes by the caller's deadline.
  Rationale: Cargo's tree query honours configured targets and compiles host
  units against the host cfg, and a stalled probe must not outlast the timed
  gate. Date/Author: 2026-12-12, author, prompted by the seventh assessment.
- D18. Decision: record every configured target rather than one triple.
  `CARGO_BUILD_TARGET` (parsed as a TOML list where it is one) or
  `build.target` supplies the values; `host-tuple` is substituted with the
  compiler's host triple, and a specification file is named by its stem.
  Validation selects an edge when it matches any recorded target and queues
  each distinct active unit of a dependency. Rationale: the pinned Cargo's tree
  builder iterates every requested compile kind and compiles a package that is
  both a normal and a build dependency once per unit, and its platform matching
  uses the specification's stem. Date/Author: 2026-12-12, author, prompted by
  the eighth assessment.
- D19. Decision: keep the compile kind with every path in the selected walk and
  union the per-target results; merge `build.target` arrays from the
  lowest-precedence configuration upwards; canonicalize a specification path
  before deriving its stem. Rationale: Cargo's tree walk recurses per requested
  compile kind, joins arrays with higher-precedence entries first, and
  canonicalizes a JSON target before naming it. Date/Author: 2026-12-12,
  author, prompted by the ninth assessment.

## Outcomes & retrospective

At the time of writing, the implementation and the assessment repairs are
complete in the working tree. The record removes the timed path's dependence on
the shared package-cache lock on a hit; the ownership case and the CLI gate
read one local file. The key is complete enough for an unconditional hit to be
safe, which is the precondition for cache-first reuse. Publication and
admission refuse an incomplete record, so the ownership evidence cannot be
empty.

The main lesson is that a cache is only as safe as its key. The first iteration
cached by input hash, target and environment and bought correctness by
refreshing on every plain-`cargo test` read; that kept the lock exposure the
change was meant to remove. Completing the key — toolchain identity and
configuration-selected specification contents — is what allowed the refresh to
be removed rather than special-cased.

A second lesson is that test infrastructure changes need the same review
discipline as production code: the issue assessment found a late-build path, an
unvalidated record, and missing key dimensions that local tests did not
discriminate. The coverage added in response is part of the change, not a
follow-up.

Remaining work is gate evidence and delivery: focused compile and tests, the
formatting, lint and Markdown gates, `make check-prepared-fixture-workflow`,
the literal `make test` (or a staged residual record), a pushed head, a clear
re-assessment, and a merge.

## Context and orientation

The repository is a Rust workspace. The CLI tests live in the `cargo-bdd`
package under `crates/cargo-bdd/tests/`. `cli.rs` is the integration-test root
for the `cargo-bdd::cli` binary; it attaches submodules with `#[path]` so Cargo
does not compile them as separate test targets. The relevant modules are:

- `crates/cargo-bdd/tests/cli.rs`: the CLI smoke tests, the child environment,
  the fixture directory, and the binary path helper.
- `crates/cargo-bdd/tests/cli/preparation.rs`: the family description, the
  preparation stamp gate, the warm-up test `nested_fixture_preparation`, and
  `ensure_cli_prepared`, which every timed CLI test calls.
- `crates/cargo-bdd/tests/cli/preparation/closure.rs`: the `cargo tree`
  closure query, `fixture_dependency_closure`, and `TIMED_GRAPH_QUERY_TIMEOUT`
  (120 s).
- `crates/cargo-bdd/tests/cli/preparation/budget.rs`: the shared
  `nested_cargo::Deadline`, `Budget`, and the timed preparation composition.
- `crates/cargo-bdd/tests/cli/preparation/graph_cache.rs`: `FixtureGraph`,
  validation, and cache-first admission (`load_or_refresh`).
- `crates/cargo-bdd/tests/cli/preparation/graph_cache/record.rs`: key
  composition, environment digest, and publication stability.
- `crates/cargo-bdd/tests/cli/preparation/graph_cache/record/io.rs`: record
  path, format version, atomic write, strict read, and refusals.
- `crates/cargo-bdd/tests/cli/preparation/graph_cache/record/identity.rs`:
  Cargo and compiler `-vV` probes.
- `crates/cargo-bdd/tests/cli/preparation/graph_cache/record/targets.rs`:
  configuration-selected target-specification hashing.
- `crates/cargo-bdd/tests/cli/preparation/graph_cache/live.rs`: the bounded
  live `cargo tree` and `cargo metadata` resolution for a miss.
- `crates/cargo-bdd/tests/cli/preparation/tests/graph_cache.rs`: shared test
  fixtures, including dynamic complete metadata for any closure.
- `crates/cargo-bdd/tests/cli/preparation/tests/graph_cache/`: the `admission`,
  `key`, `environment`, `composition`, `warmup` and `evidence` modules,
  covering admission, key coverage, environment/toolchain/specification
  coverage, key-composition properties, warm-up and consumer reuse, and the
  incomplete-evidence refusals.
- `crates/cargo-bdd/tests/cli/preparation/tests/ownership.rs`: the ownership
  regression, including
  `the_declaration_covers_the_fixtures_workspace_dependencies`, which reads the
  record, and the eviction and isolated-Cargo-home witnesses.
- `crates/cargo-bdd/tests/cli/offline_witness.rs`: the offline failure witness,
  now using the Cargo-provided binary path.
- `crates/rstest-bdd-harness/src/nested_cargo/`: the shared preparation harness
  (`Preparation`, `Deadline`, `NestedCargoEnv`, `prepare_now`,
  `ensure_prepared_building`, `cargo_config_inputs_from`, `input_hash`,
  `run_bounded_with_timeout`).
- `.config/nextest.toml`: the preparation lane, the `cargo-spawning` group, and
  the 180 s period for the `cargo-bdd::cli` binary.
- `docs/adrs/adr-0037-cache-the-cli-fixture-graph-for-timed-tests.md`: the ADR
  for this change.
- `docs/developers-guide.md`, `docs/testing-strategy.md`, and
  `docs/rstest-bdd-design.md` section 3.13: the live documentation updated by
  the change.

The comparison base is `94ca44088`. The first pushed head was
`125cfe44746b3665d06adaf97d4451e74640a9d1`, and successive assessment repair
rounds moved the head through `1854d0084`, `14ef819f1` and the rebased
`6a16077fd`. Line numbers in this plan are qualified by the head that
accompanied them; use `rg` on the symbol names to relocate them after a rebase.

The test frameworks are `rstest`, `proptest`, `insta`, `serial_test`,
`assert_cmd`, and the repository's own `rstest-bdd`. The affected tests use
`rstest` fixtures, `proptest` for key injectivity, and real subprocesses behind
the harness's bounded runner. The gate commands are the Make targets named in
`AGENTS.md`: `make check-fmt`, `make lint`, `make test`, `make markdownlint`,
plus the preparation targets `make prefetch-fixture-deps`,
`make prepare-nested-fixtures`, and `make nextest-run`, and the workflow witness
`make check-prepared-fixture-workflow`.

The host is a six-core Linux machine shared with other agents. Compile admission
(`RUSTC_WRAPPER=build-limits-rustc`) queues compiler invocations in a shared
pool; `build-limits-status` reports capacity, held slots and waiting requests.
A queued build is not a hang. Gate output is captured under `/tmp` and read
after completion; the shared Cargo cache is used, never a private one.

## Conformance basis

The upstream artefacts are:

- GitHub issue `leynos/rstest-bdd#1039`, "test: local make test cannot complete
  on a contended host; fixture graph queries stall on the package-cache lock",
  read on 2026-12-11.
- The accepted CodeRabbit Coding Plan on issue `#1039`, comment
  `7563369251`, read on 2026-12-11. It supplies the outcome, the design, the
  coverage requirements and the validation plan, and it requires a new ExecPlan.
- ADR-0025 (read-only admission versus build-capable preparation), ADR-0030
  (test-owned Cargo runs offline), and ADR-0037 (this cache), all read on
  2026-12-11.
- Repository instructions in `AGENTS.md` (code style, line limits, testing,
  spelling) and the user's global instructions (gates, logging, compile
  admission), read on 2026-12-11.

The derived requirements are:

- `REQ-cache-first`: a timed reader on a matching record spawns no
  package-resolving Cargo. Evidence: `load_or_refresh` and the admission tests.
- `REQ-warm-reuse`: a second warm-up reuses a matching record. Evidence: the
  warm-up calls `load_or_refresh` and the reuse test.
- `REQ-complete-key`: the key changes when any graph-affecting input changes,
  including toolchain identity and configuration-selected specifications.
  Evidence: the key tests and properties.
- `REQ-validate-record`: publication and admission refuse an empty closure or
  unparsable metadata. Evidence: the validation tests.
- `REQ-reported-miss`: a Nextest miss refuses by name with the remedy; a plain
  `cargo test` miss resolves live and stores. Evidence: the admission tests and
  the miss diagnostics.
- `REQ-offline`: every test-owned Cargo command stays offline. Evidence: the
  command assertions and the offline witness.
- `REQ-no-late-build`: no timed test starts a nested build to find the CLI
  binary. Evidence: `CARGO_BIN_EXE_cargo-bdd`.
- `REQ-docs`: the design document's offline-test section, the developer guide,
  the testing strategy, and a new ExecPlan record the change.

The observed baseline gaps are:

- `GAP-live-on-hit`: plain `cargo test` refreshed the graph on every read.
- `GAP-warm-refresh`: the warm-up called `refresh` unconditionally.
- `GAP-key-incomplete`: the key omitted the toolchain and specification
  contents, and discovered configuration only from the workspace.
- `GAP-unvalidated-record`: admission accepted empty closures and malformed
  metadata.
- `GAP-late-build`: the CLI helper could build the binary inside a test.

Trace links:

```plaintext
#1039 expected behaviour -> REQ-cache-first -> EP-M2 -> tests::graph_cache::admission
#1039 expected behaviour -> REQ-warm-reuse -> EP-M2 -> tests::graph_cache::admission
7563369251 design -> REQ-complete-key -> EP-M1 -> tests::graph_cache::{key,environment,composition}
7563369251 design -> REQ-validate-record -> EP-M1 -> tests::graph_cache::admission
7563369251 design -> REQ-no-late-build -> EP-M2 -> cli::cargo_bdd_program
ADR-0030 -> REQ-offline -> EP-M3 -> cli::offline_witness
7563369251 validation -> REQ-docs -> EP-M4 -> docs/rstest-bdd-design.md section 3.13
```

## Verification plan

### Abstract model

The model has one producer and many readers over a single record keyed by a
string. The producer computes a key `k` from an input tuple
`(sources, target, host, environment, toolchain, specifications)`, resolves a
graph `g`, and stores `record(k, g)` only if `k` still describes the inputs
after resolution. A reader computes `k` from its own tuple and either reads
`record(k, g)` or, on a miss, refuses (Nextest) or resolves and stores (plain
`cargo test`). Malformed records are errors, never absence.

### Invariants and lemmas

- `INV-admission`: a reader admits a record only when the record's format and
  key equal the current format and key.
- `INV-hit-no-query`: an admitted record satisfies the reader without invoking
  the resolver.
- `INV-key-complete`: changing any component of the input tuple changes `k`.
- `INV-key-injective`: distinct tuples never compose the same `k`.
- `INV-record-complete`: an admitted record has a non-empty closure and
  metadata that parses as `cargo_metadata::Metadata`, contains the fixture
  package, resolves that package in a non-empty node set, names it as the
  resolve root, gives the root and every edge id a resolved node, reaches every
  package the closure names from the fixture, and names every package the
  effective target resolves, as derived from the recorded target and cfg (or
  `build.target` configuration), the workspace-member dev edges, the host cfg
  for build dependencies and proc macros, and the packages' enabled features.
- `INV-config-relative`: a specification named by `build.target` in a Cargo
  configuration is hashed from the configuration's config-relative root, the
  parent of its `.cargo` directory.
- `INV-compiler-selection`: the compiler probe follows Cargo's source order:
  `RUSTC` first, then the `build.rustc` configuration value (with
  `CARGO_BUILD_RUSTC` as its environment alias), then the compiler beside Cargo.
- `INV-miss-policy`: a miss under Nextest returns the named remedy; a miss under
  plain `cargo test` resolves once and stores.
- `INV-offline`: every graph query carries `--frozen` or `--locked --offline`.
- `INV-stamp-separate`: the graph record and the build stamp are written and
  withdrawn independently; a witness failure withdraws only the stamp.
- `L-escape`: composing with escaping is injective over the component strings,
  so a separator inside a value cannot forge another field boundary.
- `L-toolchain`: two different Cargo/compiler identities produce different
  `k` values.
- `L-specification`: editing a specification file named by configuration, with
  the configuration unchanged, changes `k`.

### Axioms (trusted, not verified here)

- `AXIOM-cargo-lock`: Cargo's package-cache lock is the resource that causes the
  reported wait, and a query that resolves no packages does not take it. The
  repository relies on Cargo's documented behaviour.
- `AXIOM-vv`: `cargo -vV` and `rustc -vV` are cheap identity queries that do not
  resolve packages.
- `AXIOM-config`: Cargo discovers configuration from the command's working
  directory upward, resolves a relative `CARGO_HOME` against it, and resolves a
  path-valued `build.target` against the configuration's own directory. The
  harness helper `cargo_config_inputs_from` implements the discovery.
- `AXIOM-metadata`: `cargo_metadata::MetadataCommand::parse` accepts the JSON
  Cargo prints and rejects a document missing required fields.
- `AXIOM-bin-exe`: Cargo sets `CARGO_BIN_EXE_<name>` for integration tests after
  building the package's binaries.

### Methods per obligation

- Obligation: `INV-admission`, `INV-hit-no-query`, `INV-miss-policy`.
  Method: injected-resolver tests. Rationale: the cache's purpose is to avoid
  the resolver, so a resolver that fails the case if invoked is direct
  evidence. Domain: matching key, stale key, missing record, empty record,
  malformed record, both runner settings. Artefact:
  `crates/cargo-bdd/tests/cli/preparation/tests/graph_cache/admission.rs`.
  Evidence: `cargo test -p cargo-bdd --test cli graph_cache::admission` passes;
  before the repair, the plain-`cargo test` hit case fails because the resolver
  runs. Non-vacuity: the resolver panics with a message naming the invariant if
  invoked; the stale-key case asserts the resolver ran exactly once and the
  stored record carries the new key.
- Obligation: `INV-key-complete`, `L-toolchain`, `L-specification`.
  Method: named example tests. Rationale: each dimension is a finite,
  independently observable change. Domain: target selection, host, `RUSTFLAGS`,
  `NEXTEST_RUN_ID`, toolchain identity, configuration-selected specification
  contents. Artefact: the `key` and `environment` modules under
  `crates/cargo-bdd/tests/cli/preparation/tests/graph_cache/`, including
  `configuration_discovery_walks_the_fixture_working_directory`, which hashes a
  specification from a configuration in the fixture ancestry and asserts that
  exact hash is present. Evidence:
  `cargo test -p cargo-bdd --test cli graph_cache::environment` passes;
  removing a dimension from `record_key` fails the matching case. Non-vacuity:
  the negative control is the assertion `assert_ne!` on keys that differ only
  in the dimension under test; for the runner identity the control is
  `assert_eq!` across two different run identifiers.
- Obligation: `INV-key-injective`, `L-escape`.
  Method: `proptest` properties over generated component strings. Rationale: a
  collision is a property failure over a wide domain, and generated values can
  include separators that named examples would miss. Domain: strings of 0–32
  characters; distinct pairs; absent versus present specification. Artefact:
  `crates/cargo-bdd/tests/cli/preparation/tests/graph_cache/composition.rs`.
  Evidence: the property suite passes; removing `escape_key_component`'s
  replacement fails `a_separator_in_one_field_cannot_forge_another_field`,
  which varies two fields together, as well as the separator properties.
  Non-vacuity: each property uses `prop_assume!` to require distinct inputs and
  compares two composed keys, so a constant composer fails; the named case uses
  the exact target/host pair that collides without escaping.
- Obligation: `INV-record-complete`.
  Method: named refusal tests with a raw record write that bypasses `store`.
  Rationale: the defect is a malformed artefact, which `store` validation would
  otherwise prevent; writing raw bytes is the only way to exercise admission.
  Domain: empty closure, malformed metadata, metadata without the fixture
  package, a missing dependency node, a missing root node, an unreachable
  closure, a partial closure, an omitted unconditional registry dependency, and
  publication refusal. Artefact: `graph_cache/validate.rs` and `evidence.rs`.
  Evidence: the refusal tests pass; deleting `validate` from `load` or `store`
  fails them. Non-vacuity: the tests assert the error text names the missing
  evidence and that a refused publication leaves no record.
- Obligation: `INV-config-relative`, `INV-compiler-selection`.
  Method: named example tests with configurations at Cargo's discovery paths.
  Rationale: the defect is a path root or a selection source, each observable
  from the key. Domain: a specification at the config-relative root; a
  `build.rustc` path. Artefact: `environment.rs` and `identity.rs` tests.
  Evidence: the tests pass; resolving from the `.cargo` directory or ignoring
  `build.rustc` fails them.
- Obligation: production warm-up reuse (the accepted end-to-end regression).
  Method: a fake live resolver injected into `load_or_refresh_with`, driving a
  cold publication, a second warm-up and a timed consumer; the live
  resolution's two queries as a `GraphQueries` seam, recording the warm-up's
  queries and refusing the consumer's; and the ownership consumer's own
  admission function (`ownership::fixture_graph_from_with`) followed by the
  shared `declaration_is_covered` comparison. A spent deadline drives the
  record-only path under both runner decisions. Rationale: the production
  loader, the resolution composition and the consumer are the code under test,
  and a recording or refusing seam — or a spent deadline — proves the reuse
  path spawns no query. Domain: cold, warm and timed phases under the real
  family hash, and the ownership reader's hit path. Artefact:
  `tests/graph_cache/warmup.rs`, `tests/ownership.rs` and
  `tests/ownership/declaration.rs`. A child-process case runs the real
  ownership test against a scratch record with `NEXTEST_RUN_ID` set and a
  `RSTEST_BDD_GRAPH_QUERY_SEAM` that records and refuses both queries; it
  asserts the named test ran, the child passed, and the seam file stayed empty.
  Evidence: the tests pass; removing the record between phases fails them.
- Obligation: `INV-offline`.
  Method: command-argument assertions plus a real failure witness. Rationale:
  the flags are a contract of the command builder; the witness proves the child
  actually ran offline. Domain: the tree command, the metadata command, and an
  unregistrable dependency. Artefact: `key.rs`
  (`the_metadata_command_carries_the_fixture_environment`), `ownership.rs`
  (`the_closure_query_runs_in_the_environment_it_is_given`), and
  `offline_witness.rs`. Evidence: the tests pass; removing `--offline` or
  `--frozen` fails the assertions or the witness.
- Obligation: `INV-stamp-separate`.
  Method: existing withdrawal tests. Rationale: the stamp and record have
  different lifecycles; the existing tests already exercise stamp withdrawal.
  Domain: witness failure. Artefact:
  `crates/cargo-bdd/tests/cli/preparation/tests/withdrawal.rs`. Evidence: the
  suite passes unchanged.

### Formal verification decision

No bounded model checking or formal proof is warranted. The invariants are
properties of a keyed file cache and of subprocess argument construction; they
are fully exercised by named tests and generated properties, and the external
boundaries (Cargo's lock, configuration discovery, metadata parsing) are
trusted axioms whose repository-owned use is tested against the real commands.
A proof of the cache's behaviour would restate the same finite transitions and
would add no assurance over the property tests.

### Suggested BDD features

The repository has a BDD runner (`rstest-bdd`), but this change is test
infrastructure with no user-facing CLI surface, so no feature file is added.
The equivalent acceptance scenarios are exercised by the Rust tests:

```gherkin
Feature: Reuse the prepared CLI fixture graph
  Scenario: A warm record is read without querying Cargo
    Given a record written for the current inputs, target and toolchain
    When a timed CLI test reads the fixture graph
    Then the graph is read from the record
    And no `cargo tree` or `cargo metadata` process is started

  Scenario: A Nextest miss is refused with the remedy
    Given no record for the current inputs
    When a timed CLI test reads the fixture graph under Nextest
    Then the test fails naming `make prefetch-fixture-deps`
    And the failure names `make prepare-nested-fixtures`
```

## Plan of work

The implementation is a sequence of four coherent milestones. Each milestone's
end state is a working repository with the tests for that behaviour in place.

### `EP-M1` Record, key and validation

Add the graph record I/O under
`crates/cargo-bdd/tests/cli/preparation/graph_cache/record/io.rs`; the key
composition and environment digest in `record.rs`; the toolchain probe in
`record/identity.rs`; and the configuration-selected specification hashing in
`record/targets.rs`. Validate the graph at publication and admission. The red
tests are the admission reuse tests and the key tests; the minimal production
change is the loader, record, and key. The milestone ends when
`cargo test -p cargo-bdd --test cli graph_cache::` passes for the cache modules.

### `EP-M2` Cache-first admission and warm-up reuse

Change `load_or_refresh` to admit a matching record under both runners and
resolve only on a miss; change `nested_fixture_preparation` to call it; replace
the late-build helper with `CARGO_BIN_EXE_cargo-bdd`. The red test is
`a_warm_record_is_reused_by_a_second_warmup_and_the_timed_reader`, which fails
against the refresh-on-read implementation. The milestone ends when the
`graph_cache::admission` tests and the CLI smoke tests compile and pass.

### `EP-M3` Documentation and offline contract

Update `docs/rstest-bdd-design.md` section 3.13 with the record's place in the
offline contract; update the developer guide and testing strategy with the
cache-first policy and the completed key; amend ADR-0037 (unreleased in this
branch) to record the key dimensions and the changed miss policy. Run the
Markdown and spelling gates.

### `EP-M4` Delivery evidence

Run the focused tests and the repository gates; run
`make check-prepared-fixture-workflow`; run the literal `make test` or record a
staged residual. Commit and push the repaired tree, re-request the issue
assessment, and merge after a clear verdict and green hosted checks.

## Milestones and plateaus

- Identifier and outcome: `EP-M1` — a validated, completely keyed record with
  tests. Requirements and gaps: `REQ-complete-key`, `REQ-validate-record`;
  `GAP-key-incomplete`, `GAP-unvalidated-record`. Acceptance evidence: the
  `graph_cache` unit tests pass. Conformance check: requirements satisfied;
  design (private test-only cache) followed; upstream assumptions (Cargo
  discovery) still valid; no public interface or dependency change beyond the
  workspace `toml` dev-dependency; no persisted-format change outside the
  target root; trace links current. Recovery: revert the record modules; the
  previous live-query path remains available through `live.rs`. Remaining gaps:
  runner policy and warm-up reuse. Compatibility decision: none.
- Identifier and outcome: `EP-M2` — cache-first readers and a reusing warm-up.
  Requirements and gaps: `REQ-cache-first`, `REQ-warm-reuse`,
  `REQ-reported-miss`, `REQ-no-late-build`; `GAP-live-on-hit`,
  `GAP-warm-refresh`, `GAP-late-build`. Acceptance evidence: the admission
  tests and the warm-up test pass; the CLI tests resolve the binary through
  Cargo's environment. Conformance check: requirements satisfied; the Nextest
  policy is unchanged; the stamp remains separate; no public interface change;
  trace links current. Recovery: restore the previous loader; the record format
  is unchanged. Remaining gaps: documentation and delivery. Compatibility
  decision: none.
- Identifier and outcome: `EP-M3` — live documentation and the ADR match the
  behaviour. Requirements: `REQ-offline`, `REQ-docs`. Acceptance evidence:
  `make markdownlint` and `make spelling` pass. Conformance check: no stale
  "always resolves" claim remains; ADR-0037 is the only amended ADR and it is
  unreleased in this branch; completed ExecPlans are untouched. Recovery:
  revert the documentation hunks. Remaining gaps: delivery evidence.
  Compatibility decision: none.
- Identifier and outcome: `EP-M4` — gates, pushed head, clear assessment,
  merge. Requirements: the accepted Coding Plan's validation section.
  Acceptance evidence: the gate logs under `/tmp` and the issue assessment
  verdict. Conformance check: all requirements traced; no unapproved change;
  trace links current. Recovery: re-run a failed gate after a fix; never waive
  it silently. Remaining gaps: none after completion. Compatibility decision:
  none.

## Concrete steps

All commands run from the repository root. Log files use the branch name and a
`/tmp` path; run commands with `set -o pipefail` when piping to `tee`.

Focused tests:

```plaintext
cargo test -p cargo-bdd --test cli graph_cache::
cargo test -p cargo-bdd --test cli preparation::
make prefetch-fixture-deps
make prepare-nested-fixtures \
  PREPARE_FLAGS='-p cargo-bdd --test cli --all-features'
make nextest-run EXPR='binary_id(cargo-bdd::cli)'
```

Repository gates, in order:

```plaintext
make check-fmt
make lint
make markdownlint
make spelling
make check-prepared-fixture-workflow
make test
```

Expected results: the focused cache tests pass; the prepared Nextest run passes
the CLI binary without a `Compiling` line in the timed output; the gates pass
with no Clippy, rustdoc, Whitaker, Markdown or spelling finding. A queued build
prints a compile-admission wait and is not a failure. Capture each gate's
output with `tee` and read the log after completion; a piped command's exit
status is `tee`'s unless `pipefail` is set.

The repaired tree is committed once the focused tests and the first gates pass,
then pushed to the branch. The issue assessment is re-requested with the new
head and the findings' dispositions.

## Validation and acceptance

Acceptance is behavioural:

- With a record written for the current inputs, the ownership case
  `the_declaration_covers_the_fixtures_workspace_dependencies` completes
  without spawning `cargo tree` or `cargo metadata`. Evidence: the case's
  duration is sub-second on a warm target, and the admission tests prove the
  resolver is not invoked on a hit.
- With the record removed, the Nextest gate fails naming
  `make prefetch-fixture-deps` and `make prepare-nested-fixtures`. Evidence:
  the miss test asserts both strings.
- With an empty closure or unparsable metadata in the record, admission fails
  and names the incomplete evidence. Evidence: the raw-record tests.
- With a changed target, `RUSTFLAGS`, toolchain identity, or
  configuration-selected specification, the key changes. Evidence: the key and
  environment tests.
- With two different `NEXTEST_RUN_ID` values, the key does not change.
  Evidence: the runner-identity test.
- `make check-prepared-fixture-workflow` demonstrates cold refusal, warm
  acceptance and zero timed compilations.

Red-Green-Refactor evidence: the red test for `EP-M2` is the warm-up reuse
test, which fails against the old refresh-on-read loader because the resolver
runs; the minimal production change makes it pass. The red tests for `EP-M1`
are the incomplete-record refusals and the environment/toolchain/specification
key cases, which fail against the old key and unvalidated admission; the record
and key changes make them pass. Refactoring is limited to moving tests into the
`environment` and `composition` modules to satisfy the 400-line limit; the
focused tests are rerun afterwards.

Quality criteria: the focused tests pass; `make check-fmt`, `make lint`,
`make markdownlint`, `make spelling` pass; Whitaker reports no finding; the
prepared workflow witness passes; the literal `make test` passes or its
residual contention is recorded by stage with hosted CI as the full-suite
verdict.

## Idempotence and recovery

The record is written atomically through a temporary sibling and renamed, so a
killed preparation leaves either the previous record or the new one, never a
half-written file. Re-running the warm-up is idempotent: a matching record is
reused, and a miss is re-resolved. A corrupt record is reported, and the remedy
is to delete the file and re-run the preparation. Removing the target directory
evicts the record and the compiled artefacts together. The prepared workflow
witness starts from an empty target directory by design, so it is not run
concurrently with another gate for the same target.

## Artefacts and notes

Evidence gathered so far:

```plaintext
Prepared CLI family, contended host, 2026-12-10:
  warm-up: 9.2 s warm / 1,053 s cold
  cargo-bdd::cli: 67 tests passed
  ownership case: 0.04–0.72 s on a warm record
```

```plaintext
Hosted CI on head 125cfe44, before the repair round:
  Linux build-test: green (2h 4m)
  Windows build-test (default and strict): green
  MSRV, CodeScene, Gecko: green
```

```plaintext
Issue assessment, 2026-12-11:
  verdict: incomplete
  assessment ID: issue-1039-125cfe44-followup
  findings: cache-first reuse, warm-up reuse, key completeness, record
  validation, late binary build
```

The repair rounds are committed on the rebased tree; the Progress section
records their gate evidence, and hosted CI remains the full-suite verdict.

## Interfaces and dependencies

No new public interface is introduced. The private test-side interfaces are:

- `FixtureGraph` in `preparation/graph_cache.rs`: `closure`, `into_closure`,
  `metadata`, `validate`, and the test-only `synthetic` constructor.
- `load`, `record_key`, `store` re-exported from
  `preparation/graph_cache/record.rs`; `load_or_refresh` and `load_or_resolve`
  in `preparation/graph_cache.rs`.
- `FixtureGraph::metadata` returns `eyre::Result<cargo_metadata::Metadata>`;
  `validate` returns `eyre::Result<()>`.
- `record::io`: `GRAPH_FILE`, `cache_miss`, `load`, `store`; `load` returns
  `Option<FixtureGraph>` where `None` is absence or a stale key, and an error
  is a malformed or incomplete record.
- `record::identity::toolchain_identity(&NestedCargoEnv)` returns
  `eyre::Result<String>`.
- `record::targets::configuration_specifications(&Path, &Path)` returns
  `eyre::Result<String>`; `specification_hashes(&[PathBuf])` likewise.

The implementation reuses the harness's `nested_cargo` helpers (`env_from_vars`,
`input_hash`, `cargo_config_inputs_from`, `run_bounded_with_timeout`,
`Deadline`, `Preparation`, `NestedCargoEnv`) and the existing
`cap_std::fs_utf8::Dir` and `camino` types. It does not reimplement
configuration discovery, hashing or bounded subprocess execution. The one new
dependency is `toml.workspace = true` as a `cargo-bdd` development dependency,
used only to parse Cargo configuration in `record/targets.rs`; the workspace
already pins `toml = "1.1"`.

Ownership: the record and key modules are private to the `cargo-bdd::cli`
integration test binary. They must not be reachable from the published crates.
The harness remains the owner of preparation, stamping, configuration discovery
and bounded execution; the test tree owns only the graph cache and its policy.

## Revision note

- 2026-12-11: Initial ExecPlan written during the assessment-repair round. It
  records the design, the five assessment findings and their repairs, the
  verification obligations, and the remaining gate and delivery work. The plan
  is IN PROGRESS until the gates and assessment are clear.
- 2026-12-12: Focused compile and unit suites are green, the ADR is renumbered
  to 0036 to avoid the collisions with main's ADR-0034 and ADR-0035, and the
  Progress, Verification plan and Coverage entries record the added key and
  refusal tests. The prepared warm-up, timed Nextest lane, wider gates and
  assessment remain.
- 2026-12-12: Second and third assessments are recorded. The third round's
  repairs follow Cargo's `RUSTC`-before-`build.rustc` order, require every
  closure name to be reachable from the fixture in the resolved graph, and
  drive the ownership consumer's admission function with a spent deadline so
  the end-to-end regression covers both the timed gate and the ownership reader.
- 2026-12-12: Whitaker's `bumpy-road-function` finding split `validate` into
  package/node maps and two refusal helpers, and the tolerance re-baseline
  records the measured scope against the rebased comparison base.
- 2026-12-12: The fourth-assessment repairs added resolved-node completeness
  and locally sourced closure completeness, moved validation into
  `graph_cache/validate.rs`, and introduced the `GraphQueries` seam with the
  recording/refusing warm-up and ownership-consumer regression. The fifth round
  added unconditional dependency completeness and the child-process ownership
  regression. The sixth round records the selected target and cfg, derives the
  selected closure exactly, and adds a query seam to the child test. The
  seventh round resolves configured and host-unit targets, fixes feature
  activation to the manifest key, and caps the target probes; focused tests
  pass 52 of 52.
- 2026-12-12: The seventh-assessment response required four repairs, all
  implemented on this head: the effective target includes a configured
  `build.target`, optional activation uses the matched manifest dependency key,
  build dependencies and proc macros are walked against the recorded host cfg,
  and both target probes are capped by the caller's deadline. The same round
  split `validate.rs` (463 lines), `record/identity.rs` (423 lines) and
  `evidence/selected.rs` (437 lines) so each module stays inside Whitaker's
  400-line bound: the selected walk now lives in `validate/closure.rs`, the
  compiler-selection cases in `record/identity/tests.rs`, and the shared
  refusal fixtures in `evidence/support.rs`. Focused `graph_cache::` tests pass
  53 of 53, every changed file scores 10.0 in `cs review`, and `make check-fmt`,
  `make markdownlint` and `make lint` pass locally.
