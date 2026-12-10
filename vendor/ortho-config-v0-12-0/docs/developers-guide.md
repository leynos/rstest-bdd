# Developers guide

This guide documents how contributors work with tests in this repository. It
focuses on behavioural tests because they span multiple crates and have the
highest maintenance cost when patterns drift.

## Current testing strategy

The workspace runs one unified test workflow via Make targets:

- `make check-fmt`
- `make lint`
- `make test`

These are required quality gates for code changes. Behavioural coverage runs
inside the standard Rust test harness, not a bespoke test runner.

`make test` runs `cargo fetch --locked` before the test commands so that nested
builds a test starts find the package cache warm. That step requires a current
`Cargo.lock`: a stale lock fails the gate before any test runs, which is the
intended signal to regenerate it rather than let the tests resolve dependencies
themselves.

`make lint` also runs `interrogate` over every tracked and non-ignored untracked
`*.py` and `*.pyi` file. Git path discovery includes hidden directories and
does not restrict the scan to package and test directories, so Python sources
used by GitHub workflows and actions, scripts, tests, tools, and benchmarks are
covered as well.

The inventory is discovered inside the recipe and passed NUL-separated through
`xargs -0`, not through a `$(shell …)` variable. A `$(shell …)` expansion
splits its output on whitespace and cannot quote what it finds, so a file named
`local helper.py` would reach `interrogate` as two arguments; `xargs -0` execs
the command directly and keeps every path whole.

Coverage is judged by two checks, because `--fail-under 100` alone is not
enough. `interrogate` rounds the percentage to the precision of the threshold
before comparing it, so a run missing one docstring in 2000 reports `100.0%`
and passes. The recipe therefore also reads the `Miss` column of the verbose
summary, which is an exact count, and fails on any non-zero total. Because
`xargs` may split a large inventory into batches, every batch's `TOTAL` row is
summed rather than just the last one: the missing item need not fall in the
final batch.

Discovery writes to a temporary file instead of straight into a pipe. A
pipeline reports the status of its last command, so a failing `git ls-files`
would otherwise let an empty batch pass the gate; the recipe runs under
`set -e` and aborts on that failure. A genuinely empty inventory still passes
and does not invoke `interrogate` at all, which keeps it distinct from a run
that produced no summary.

The shared workspace Clippy policy denies `missing_docs_in_private_items`.
Document private modules with `//!` and private items with `///`, including
build support, examples, and shared fixtures. Explain internal contracts such
as ownership, precedence, error handling, and generated-code assumptions.
`make lint` applies the policy across workspace targets and features; keep new
members opted into the workspace lint table. An unavoidable generated-code
exception must use an item-scoped `#[expect(..., reason = "...")]` that names
the concrete limitation.

## Kani and Verus verification tools

The repository pins Kani in `tools/kani/VERSION` and Verus in
`tools/verus/VERSION`, with the Verus archive digest in
`tools/verus/SHA256SUMS`. The shared `rust-prover-tools` package runs through
`uv tool run --python 3.14`; the Python 3.13 baseline for repository scripts
does not change. Kani installs into the active `CARGO_HOME`. Verus installs
under the ignored `.verus/` directory.

A Verus release only accepts the Z3 build it shipped with, so
`make install-verus` installs the release bundle and the Make boundary points
`VERUS_Z3_PATH` at `<repository>/.verus/<version>/verus/z3`. The shared
package's standalone `z3 install` command pins a solver for other repositories;
do not use it here, because Verus aborts when the solver version differs from
its release. `VERUS_Z3_PATH` remains overridable for local experiments.

A Verus release also embeds the exact Rust toolchain it was built with and
refuses to run under any other. `make install-verus` therefore reads the
toolchain name from the installed release's `version.json` and installs it with
`rustup`, so a runner that only has the repository's own pin still works. The
name is not duplicated in this repository, and `VERUS_TOOLCHAIN_FILE` overrides
the manifest path for tests.

This lane is validated on Linux x86_64 only. The default Kani installer
supports that platform, and the Verus installer defaults to the Linux archive,
so do not expect these commands to produce a working setup elsewhere.

Install and check the pinned tools with `make install-kani`, `make kani-check`,
and `make install-verus`. Proof execution is opt-in: `make kani` runs the
registered smoke harnesses, `make kani-full` runs every registered production
harness, and `make verus VERUS_FLAGS='--proof-file path/to/proof.rs'` runs the
explicit Verus input. `KANI`, `KANI_FLAGS`, `KANI_INSTALL_FLAGS`,
`VERUS_FLAGS`, and `VERUS_INSTALL_FLAGS` are available for local overrides.

An empty production inventory fails with a `FORMAL-EMPTY` diagnostic instead of
reporting a successful proof run. The ordinary `make all`, `make test`, and
`make lint` targets do not install or run either prover.

The tool's own behaviour (accepting true claims, rejecting false ones, exit
status preservation) is tested in rust-prover-tools, and the shared
`install-prover-tools` action in shared-actions installs and checks the pinned
releases, so this repository keeps no real-tool integration fixtures or CI lane.
`make install-verus` may download the Rust toolchain the Verus release
requires, so that step needs network access and changes the local rustup
installation.

Proof execution never installs anything either. `make verus` passes both
`--no-install-missing` and `--no-ensure-toolchain` to the shared package, so a
run with a missing Verus binary or a missing Rust toolchain fails instead of
downloading one. The two options are independent: passing only the first still
lets the runner invoke `rustup`, so keep both. `make install-verus` remains the
single installing step.

### The production-proofs workflow

`.github/workflows/prover-tools.yml` runs the registered proofs in CI. Its
`production-proofs` job (`production-proofs (linux-x86_64)`) checks out the
repository, sets up Rust with `mold`, sets up `uv`, installs the pinned Verus
release with `make install-verus`, and then runs the registered production
proofs, teeing the verifier's transcript so the job log and the uploaded
`prover-tools-evidence` artefact both carry it. The transcript is the only
record of what the verifier reported, so it is retained rather than summarized.

The workflow triggers on pull requests that touch its own file, the `Makefile`,
`tools/verus/VERSION`, `tools/verus/SHA256SUMS`, `verus/**`,
`ortho_config/src/docs/profile_redaction/**`, `ortho_config/src/docs/ir/**`,
the workflow-contract fixtures and helpers, and
`scripts/requirements-test.txt`; on a weekly schedule, which catches an
upstream release or runner-image change no pull request would exercise; and on
manual dispatch. A pull-request run is cancelled when a newer push supersedes
it, whereas a dispatch or scheduled run always completes.

`tests/workflow_contracts/prover_tools_workflow_test.py` holds that structure
in place, and `tests/workflow_contracts/prover_tools_fakes.py` supplies the
fake tool the contract tests drive. Change the workflow and its contract test
together.

### Production proof inventory

Production harnesses and proofs are registered by extending
`KANI_SMOKE_HARNESSES`, `KANI_ALL_HARNESSES`, or `VERUS_PROOF_FILES` in the
Makefile. Each entry must name, in the pull request that adds it:

- the owning feature and crate;
- the production source file under verification;
- the harness or proof file and the exact symbol it reasons about;
- the symbolic inputs and their bounds, including the Kani unwind depth;
- every assumption, precondition, or modelled abstraction;
- the expected check count and the negative control that must be rejected.

One production entry is registered:

- `VERUS_PROOF_FILES` names `verus/profile_redaction.rs`, which carries the
  profile-field disclosure obligations owned by
  `ortho_config::docs::profile_redaction`. The entry point includes
  `profile_redaction_model` (types, projection, value lemmas),
  `profile_redaction_integrity` (V2: the projection empties exactly the
  protected slots, preserves public descriptors and command topology, and is
  idempotent), and `profile_redaction_noninterference` (V1: two documents that
  agree on public metadata project to equal results however their protected
  slots differ). Inputs are symbolic over a flat parent-before-child encoding
  of the command tree, with unbounded length and depth and an `is_tree_like`
  invariant requiring one root and strictly earlier parents; any topological
  order satisfies it, and production's preorder linearization is one instance.
  `make verus` reports the check count; the M2 gate recorded
  `27 verified, 0 errors`.
- Adding a module means attaching its proof to the registered entry point,
  because the verifier only reaches the files that entry point includes.
- Negative controls: retaining a protected default, retaining a nested enum
  member, or skipping a child each fails a corresponding obligation.
- What those controls do and do not establish: they show the integrity
  obligations reject a faulty projection, not that V1's premises are inhabited.
  `low_equiv_ordinary_equality` proves an implication and so cannot evidence
  its own satisfiability; two identical ordinary one-root documents witness
  that, since no field is protected and every slot agrees. A protected pair
  whose public descriptors agree while their protected defaults differ witnesses
  `low_equiv`'s other, suppressed branch instead — the case the lemma says
  nothing about.
- Modelled abstraction, and the residual boundary: the model carries no
  `String`, `Vec`, or serde attribute, and slots the policy preserves verbatim
  are collapsed into one model slot. Verus rejects structural recursion through
  a `Seq` of nodes, so the recursive production traversal is covered only by
  the differential property tests in `ortho_config/src/docs/profile_redaction/`
  and by the golden and contract suites in `cargo-orthohelp/tests/`, not by the
  proof. That evidence is bounded: the corpus reaches depth four, 32 command
  nodes and 64 fields, and it carries populated `windows`, `behaviour`,
  `renderer`, and `output` records rather than absent ones, so a traversal that
  dropped a record is visible both to the model comparison and to the slot
  assertions. The integrity assertions compare each original node with its
  projected counterpart; the separate `projection_matches_independent_model`
  property is the one that compares the projection with the oracle's output,
  and the integrity assertions take their command-example expectation from the
  oracle's `model_has_protected` decision. Evidence of that kind reduces, but
  cannot eliminate, the risk of a defect shared by production and the oracle.
  The proof covers the projection's semantics over the model; it does not
  certify the running binary.

## Clap default inference

The `cli_default_as_absent` default path is split between parse-time metadata
and generated loader code. `ortho_config_macros/src/derive/parse/clap_attrs.rs`
retains the raw `default_value`, the leaf type and field shape, and parser
hints such as `value_parser`, `value_enum`, delimiters, and enum case handling.
Keep this metadata in the parse intermediate representation (IR); do not
reconstruct it from generated tokens later in the pipeline. The parser-faithful
approach is recorded in the [design decision log](design.md#9-decision-log).

The parse layer accepts scalar, `Option<T>`, and `Vec<T>` fields. It rejects
nested wrappers and map fields when their clap string default cannot be
replayed faithfully. Unsupported shapes should receive a focused compile-time
diagnostic that points to an explicit `#[ortho_config(default = ...)]`
alternative. Parser settings that change tokenization or accepted spelling must
either be retained in the IR and applied to the synthetic argument, or cause
the shape to be rejected during parsing.

`ortho_config_macros/src/derive/build/defaults.rs` owns the replay boundary.
`DefaultStructInit` keeps fallible default resolutions separate from the
infallible defaults struct fields: generated code builds a one-argument clap
command, parses the captured default, and then supplies the resolved value to
the defaults layer. A conversion failure is appended to the existing error
accumulator as `OrthoError::DefaultValueConversion`; it must not be handled by
`unwrap`, `expect`, or a panic in generated code. Explicit
`#[ortho_config(default = ...)]` remains higher precedence than inferred clap
metadata.

The generated CLI layer is sparse.
`ortho_config_macros/src/derive/load_impl/cli.rs` copies only fields whose
`ArgMatches::value_source` reports an explicit origin, so a parser default is
absent from the layer while an explicit value equal to the default remains.
This rule applies to every field, which is why the loader no longer carries
per-attribute pruning lists for `cli_default_as_absent` or boolean defaults.
The declarative path accepts only `CommandLine`; the profile-enabled path also
accepts `EnvVariable` so an environment-filled argument keeps outranking the
profile layer. The sparse CLI layer and the defaults layer both feed the
configuration deserializer, so both name a field by its deserialization key;
the serialized key is reserved for `CliValueExtractor`, which serializes the
configuration struct.

A layer may spell a renamed field under one of its `#[serde(alias = "...")]`
spellings while another uses the canonical key. The generated
`DeclarativeMerge::merge_layer` supersedes the accumulated spellings before
overlaying: when the incoming layer supplies a spelling other than the one the
accumulator holds, every other accepted spelling already accumulated is
removed, so the highest layer determines the spelling the merged document
carries and the user's spelling is never rewritten. A layer reusing the
accumulated spelling removes nothing, so its value overlays the lower layer's.
The call is generated from `AliasSupersession` values collected in
`ortho_config_macros/src/derive/build/merge_plan.rs` and runs before collection
strategies. The strategies in
`ortho_config_macros/src/derive/generate/declarative/collection_tokens.rs` read
and write each collection field's deserialization key, recorded in
`CollectionStrategies::spellings`, so a renamed collection still appends or
replaces. Collection extraction is the exception to ambiguous-input handling:
an append vector or replacement map that receives several accepted spellings
consumes them all and keeps the canonical value, or the first declared alias
when the canonical key is absent, so it never reaches Serde as a duplicate. An
ordinary field supplying the canonical key beside an alias, or several aliases,
is still left for Serde's duplicate-field rejection. Supersession covers the
root struct's fields only; a nested or flattened child keeps its own key model.

When changing this path, update parse-IR tests, generated-loader integration
tests, and compile-fail coverage for unsupported shapes. Include cases where a
file or environment value overrides the inferred default, while an explicit CLI
value still wins. Run the standard quality gates before requesting a CodeRabbit
review.

### Feature gates in generated code

Derive output is compiled in the caller's crate. A `#[cfg(feature = "...")]`
attribute emitted by the derive therefore tests the *caller's* features, which
an application rarely declares, rather than `ortho_config`'s. Before 0.10.0 the
`cli_default_as_absent` `CliValueExtractor` implementation was guarded this
way, and its `not(feature = "serde_json")` arm emitted a `compile_error!` in
every application without its own `serde_json` feature.

The derive now emits that implementation with no feature test. This is sound
only because `ortho_config` does not build without its `serde_json` feature:
although the feature is declared optional, the discovery, file-loading,
profile, and merge modules use `serde_json` unconditionally. A gate whose
disabled arm can never be compiled would be untestable dead code.

Do not emit `cfg` attributes for `ortho_config` features from the derive. If
generated code must depend on a feature that `ortho_config` can genuinely be
built without, select the code inside `ortho_config` instead, for example with
a hidden `#[macro_export]` macro defined once per feature state, and add a
compile-fail fixture that builds `ortho_config` without the feature. The same
applies to `cli_default_as_absent` if `serde_json` is ever made genuinely
optional. The decision is recorded in the
[design decision log](design.md#9-decision-log).

Two tests cover the current boundary:

- the generator unit test in
  `ortho_config_macros/src/derive/generate/ortho_impl.rs` requires the
  implementation and rejects any `cfg` or `compile_error!` in the expansion; and
- the documented `cli_default_as_absent` examples, such as
  `migration-cli-default-after`, compile and run in the generated documentation
  workspace. That crate declares no features and takes `ortho_config`'s default
  features, which `workspace_tests.rs` pins, so it stands for a downstream
  application.

### Scoped use of `googletest` and `pretty_assertions`

The `googletest` and `pretty_assertions` dev dependencies (decision D9 of
[execplan 9-1-1](execplans/9-1-1-profile-metadata.md)) are scoped to the
profile test modules and the profile-layer tests only. New tests elsewhere
should keep using the existing `assert_eq!`/`ensure!` conventions; do not
migrate existing tests to these crates. When a new assertion needs richer
matcher output, prefer `googletest::assert_that!` with matchers for shape
inspection and `pretty_assertions::assert_eq!` for scalar equality, and keep
the use local to the module that needs it.

### Nextest test-group serialization

`.config/nextest.toml` places twelve documentation and cache users in the
single-threaded `orthohelp_cache` group: `rstest_bdd`, `powershell_windows`,
`nested_subcommand_end_to_end`, `documented_command`,
`documentation_examples_rust_tests`, `agent_context_contract`,
`policy_report_contract`, `golden_tests`, `identifier_artefact_e2e`,
`cli_dispatch`, `agent_context_renderer_end_to_end` and
`agent_context_output_end_to_end`. These binaries can clear the shared BDD
cache or build documented examples against Cargo's shared target. A named
process-local `Mutex` serializes scenarios within one test process, including
direct `cargo test`. It cannot coordinate independent test processes, so
filesystem leases also protect cache ownership across them.

`agent_context_output_end_to_end` runs the shipped `cargo-orthohelp` binary
through `cargo_orthohelp_exe`, the same loader the renderer end-to-end target
uses, so its nested build writes into the shared Cargo target and sits on the
raised allowance as well as in this group.

The membership is not a hand-maintained list, and
`tests/workflow_contracts/child_cargo_tier_test.py` is what keeps it from
becoming one. That contract reads which test binaries drive a child `cargo` out
of the Rust sources, compares that set with the entries that grant a raised
allowance in either direction, and requires every binary a test-group filter
serializes to be a member of the set, among the binaries it audits. That
universe is `ortho_config` and `cargo-orthohelp`; a group selecting only
binaries outside it belongs to a different contract, so nothing here is claimed
about those. `cli_dispatch` and `agent_context_renderer_end_to_end` were absent
from the list here and from every raised allowance in the configuration: both
spawned a child `cargo` on the 600 s base tier, and no other assertion could
see the omission, because every other reading begins from the same list that
omitted them.

Membership of the raised allowances and membership of the group are separate
questions, and the contract keeps them apart: it requires every *group* member
it audits to be a class member, because the raised allowance is written for the
class and a serialized non-member would fall through to the base tier, while
the class itself may be raised without being serialized. A binary can drive a
child `cargo` without touching the shared caches the group protects, so the
class can be the wider of the two. It is not wider today: the two sets
coincide, and the contract does not require that they keep doing so.

`cli_dispatch` is a member of both. Its `.config/nextest.toml` entry places it
in `orthohelp_cache` and gives it the class's raised allowance, so neither
follows from the other. Its child cargo was measured at 0.04 s on a warm tree,
which is why the allowance is sized for the nested build the class can reach
rather than for the cheapest path this binary takes.
`documentation_budget_test.py` separately pins a named subset to an
`orthohelp_cache` filter, so narrowing this group past those names fails that
assertion rather than this one.

The `powershell_windows` cases invoke `cargo-orthohelp --format ps` for the
same package and ephemeral bridge directory (`target/orthohelp/<hash>/`). On
Windows, `cargo build` holds a read lock on `Cargo.toml`; a concurrent
truncate-and-rewrite from another invocation violates that lock. Keep the whole
group serialized unless the shared-state access has been eliminated.

The `boundary` binary has a group of its own, `boundary_packaging`. Before the
preparation step existed, its packaged contracts materialized the release once
per *process*, and nextest runs each test in its own process, so six of them ran
`cargo package` and unpacked `target/localization-boundary/packaging-target`
side by side, and one process could replace a root another was reading. No
timed contract packages now (see "The boundary suite is prepared before it is
timed" below), so that hazard is gone; the group stays because the consumer
builds share one target directory.

`cargo test` and `make boundary` start one process for the binary but run its
tests as threads, so the group cannot help there. The fixture's
`run_with_deadline` therefore holds a process-wide mutex across each nested
Cargo invocation. It is acquired before the child is spawned, so time a sibling
spends holding the shared target directory's build lock is never charged to the
deadline of the call that is counting. The wait for the mutex is itself bounded
by the contract's shared allowance, and the child's bound is computed only
after the wait ends, so a sibling that held the mutex for a long time shortens
the child's bound instead of being ignored. A call whose allowance is spent
while it waits fails with a diagnostic naming the wait, rather than blocking
until the sibling finishes. Without it, the consumer contracts and the four
negative controls queue on the one target directory they share, and a healthy
child waiting for its turn reads as a hang.

The same override carries the per-test allowance, 960 s (120 s x 8). A
per-invocation deadline cannot bound a contract that makes several calls: the
packaged consumer contract builds and resolves each of the three shapes, so six
calls at a 440 s cap apiece could spend 2,640 s of a 960 s allowance, and
nextest would stop the test before any later call reported its own deadline.
Every contract therefore shares one 900 s `SCENARIO_ALLOWANCE`
(`fixture_cargo/budget.rs`), passed explicitly from the test to every fixture
it creates. Each call is bounded by the smaller of its own cap and what the
allowance has left; a call that starts with nothing left fails naming itself
and the allowance, and a call clamped by the allowance says so in its deadline
error. The 60 s outside the budget cover rendering fixture roots, reading
manifests, and reporting.

A consumer contract resolves and then builds, each call bounded at 440 s by
`CARGO_DEADLINE`. A bound that did not fit could never fire: nextest would stop
the test first, and the error naming the invocation that hung would never be
printed. `boundary_packaging_test.py` reads the group, the manifest, the
override's allowance, the cap, the shared allowance and the consumer shape
count, so neither half can drift from the other. It checks that the shared
allowance expires inside the nextest allowance, that the cap fits inside the
shared allowance, and that the complete call sequence is longer than the shared
allowance, which is what makes the shared budget load-bearing rather than a
restatement of the cap.

The earlier bounds were 240 s for packaging and 300 s for a nested call, sized
against the 600 s base allowance. They were reached on a shared host while the
children queued behind 340 compile-admission requests, and the timeout error
discarded the child's output, including the lines that named the queue, so the
failure could not be attributed. `run_with_deadline` now retains a bounded tail
of each stream and includes it in the deadline error. Because the tail begins
after the queue lines on a long run, it also counts the
`waiting for a compile slot` lines over the whole stream, however much of it
the tail kept, and the error leads with a `Cause:` line: either the number of
queue lines and the deepest queue the child reported, or that none were seen
and the child was not waiting for a slot. The reader can tell a queue wait from
the child's own work or a hang without a second run.

#### The boundary suite is prepared before it is timed

`cargo package --verify` unpacks the archive and compiles the packaged closure
on every run, so a warm target directory does not shorten it, and on a shared
host the compile-admission queue alone outlasted the allowance (the pair took
33 minutes on 2026-11-24, against a 440 s cap and a 960 s test) while every
assertion held. The timed contracts therefore no longer package.

`make boundary-prepare` runs the two verified `cargo package` invocations
(patches intact, no `--no-verify`), then builds every consumer shape's tests
against both sources with `cargo test --no-run --all-targets --all-features`,
so the shared consumer target holds the dependency closure. It runs under
`Budget::preparation`, which lifts the per-call caps: preparation is not a
nextest test body, so there is no allowance to fit under, and a three-hour hang
guard stands in so a wedged child is still reported with its output. It removes
any earlier record first, digests every source before packaging starts, and
writes `target/localization-boundary/packaging-target/prepared.json` last,
after both invocations and every consumer build have succeeded, so a run that
stops at any point leaves nothing that vouches for roots being replaced.
Because the source digests are taken before packaging, a source edited while
`cargo package` runs is recorded as it was before and the first check refuses
it as stale. The record is written to a temporary name of the writing process's
own and renamed, so two runs in one checkout do not write the same file.

The record names each invocation that verified, and binds that to a SHA-256
digest per file of: every file Cargo packages for each patched member (hidden
files included, since Cargo packages a tracked one; `target`, `.git` and
`.profraw`/`.profdata` coverage output excluded, the last because an
instrumented test binary writes it into its member directory after the record
exists), the workspace manifest and lockfile, `rust-toolchain.toml` and
`.cargo/config.toml`; the identity of the Cargo and compiler (`cargo -V`,
`rustc -vV`); and the packaging recipe. It also carries the digest of each
`.crate` archive and of every file of each unpacked root, because the consumer
builds compile the unpacked roots, not the archives. A timed contract
recomputes the digests and refuses on any difference, naming the recipe, the
toolchain, or the changed, added and removed paths (eight named, the rest
counted by directory and extension), so the roots it reads are the ones that
passed verification, for these sources, under this toolchain. Editing any file
under `ortho_l10n`, `ortho_config`, `ortho_config_macros` or `test_helpers`, or
the root `README.md` that `ortho_config` packages, therefore makes the record
stale, as it changes what `cargo package` would produce. The exceptions are
`target`, `.git` and `.profraw`/`.profdata` coverage output, which are not
packaged or are written by instrumented test binaries after the record exists.
Preparation also compares the archives and unpacked roots with how verification
left them, immediately before it publishes, and refuses to write a record if
anything changed in between; `make test` and `make boundary` re-prepare
automatically.

The contracts still assert on the real packaged roots and on consumers built
and tested in fresh foreign workspaces: only the compile of the dependency
closure moved ahead of the clock. A missing or stale record is a refusal that
names `make boundary-prepare`, not a deadline. `make test` and `make boundary`
depend on the target; nextest's `boundary-prepare` setup script runs it with
`WARMUP_ENV=` so the coverage run's own `RUSTFLAGS` apply. A direct
`cargo test -p ortho_l10n --test boundary` without it fails the six packaged
contracts that way, which is intended. Nothing reads the network: the
invocations run offline against the shared package cache, and the record check
spawns only the two version probes.

A deadline kill terminates the child's whole process tree, not only the Cargo
process. On Unix the child leads its own process group and the group is killed;
on Windows it runs in its own Job Object, whose termination covers every
descendant. Leaving descendants alive would keep the package-cache lock, the
compile-admission slot, and the output pipes in use after the test has already
reported a timeout. Reader collection is bounded in both outcomes as well: when
a descendant outlives a parent that exited normally it still holds the
inherited pipe, so a reader gets a two-second grace and is then detached with
its retained tail reported instead of being joined without a bound. Regressions
drive real descendants from the test binary itself. Each test spawns its probe
as an owned process tree, waits for the probe's own readiness marker, and only
then applies the deadline, so a saturated host's start-up delay is never
charged to the runner; each also asserts that a surviving descendant still held
its lock when the runner returned, rather than racing a fixed sleep. One
descendant holds a lock across a timeout, so the lock becoming acquirable
proves the kill reached it; one holds the pipe after its parent exits, so the
bounded collection path is exercised rather than assumed; and a Unix-only one
places its descendant in a new process group so the group kill cannot reach it,
proving that a deadline is still reported while a survivor holds the pipe, and
that the runner neither waits for that survivor nor hides it.

On Windows only, one further override gives each of four binaries every nextest
slot (`threads-required = "num-test-threads"`), so each runs alone:
`ortho_config::crate_path_trybuild`, `ortho_config::declarative_merge_trybuild`,
`ortho_config::compile_fail` and `cargo-orthohelp::compile_time`. Each drives
a cold child `cargo` build through trybuild in the first coverage pass. Run
side by side on Windows, those builds exhausted the 600 s per-test allowance:
every Windows failure in runs 36127709137, 36127710357, 36127710423,
36127710779 and 36127709460 was `compile_time`'s `must_use_compile_tests` at
600 s. That entry keeps its 600 s ceiling, and Linux keeps its parallel
execution. `windows_trybuild_isolation_test.py` holds the exact binary set, the
platform, the reservation, that entry's allowance, and the absence of any other
slot reservation.

Exclusivity and the raised allowance are two fixes for one failure, and the
file carries both. nextest resolves each override field from the **first**
matching entry that sets it, so the Windows entry above, being first, decides
the four binaries it names; the wider entry below is second and supplies the
rest of the class. The four therefore keep both 600 s *and* run alone, while
`boolean_cli_trybuild`, `env_source_trybuild`, `generated_lint_trybuild`,
`localization_trybuild`, `localized_parse_trybuild` and `subcommand_trybuild`
take the 960 s entry, and Linux takes 960 s for all ten. Merging the two would
have to choose between running alone and the larger allowance; leaving both
keeps each measured remedy at the binaries it was measured on.
`trybuild_tier_test.py` reads the widening and
`windows_trybuild_isolation_test.py` the reservation, so neither remedy can be
removed by editing the other's entry.

The reservation costs Windows wall time. On run 36195916343 the job took 53.5
min, against a 38 min median over the preceding pull-request runs, and
`must_use_compile_tests` took 158.7 s. A single-threaded test group for the
same four binaries was measured as an alternative on run 36264533224. It saved
no wall time (52.9 min), and `must_use_compile_tests`, still competing with the
rest of the suite, took 523.5 s of its 600 s allowance, so the reservation was
kept.

#### The nested builds are warmed before any timed test starts

The trybuild binaries and the binaries that drive a nested `cargo` build used
to pay for a cold dependency build inside their own timed bodies, so a cold
runner failed a sound assertion on its timeout. The Makefile now runs the
binaries it lists once, through
`cargo test --locked $WARMUP_FEATURES --no-fail-fast` (`--all-features` by
default; `WARMUP_FEATURES` overrides it, as a coverage leg does below and as a
caller or the environment can), before the timed run. The lists cover the
trybuild, documentation-workspace and BDD binaries, and `golden_tests` for the
cargo-orthohelp bridge. Every bridge binary (`golden_tests`, `cli_dispatch`,
`documented_command` and the agent-context ones) builds its generated crate in
the one shared `target/orthohelp` directory, so running `golden_tests` fills
the dependency compile for all of them (measured: 49 s cold, 5 s warm; the
others add 1 to 16 s on a warm directory). `ortho_l10n --test boundary` has a
step of its own, described below. Two targets share two lists, and two entry
points call them:

- `make test` depends on `test-warmup`, which runs `NESTED_WARM_TESTS`: the
  binaries whose cold nested build is the most expensive and whose warm run is
  short (`boolean_cli_trybuild`, `compile_fail`, `evidence_trybuild`, the two
  `compile_time` binaries, and the cargo-orthohelp `golden_tests`). By default
  a contributor's gate warms them under the gate's own compiler flags; a
  `WARMUP_ENV` inherited from the environment or given on the command line
  changes the warm-up's flags without changing the workspace run's, so do not
  set it for `make test`.
- The `nested-cargo-builds` setup script in `.config/nextest.toml` runs
  `make test-warmup-full WARMUP_ENV=`, which adds `NESTED_WARM_TESTS_HEAVY`,
  before nextest starts any test whose binary the `[[profile.default.scripts]]`
  filter names. The script is selected by that filter, so it runs only when
  such a binary is in the run. `WARMUP_ENV=` clears the gate flags because the
  coverage run supplies its own instrumented flags, and a warm-up built under
  other flags warms nothing. The Makefile lifts its
  `unexport CARGO_ENCODED_RUSTFLAGS` for that call (`cargo-llvm-cov` passes its
  flags that way when they cannot be space-encoded), so the warm-up inherits
  them whole. The exception is defined by the call's shape: `WARMUP_ENV` given
  empty on the command line and no goal but the warm-up targets (`test-warmup`,
  `test-warmup-full` and `boundary-prepare`). Any other goal, or a non-empty
  `WARMUP_ENV` (an inherited encoded value would override its assignment),
  still drops the variable. `WARMUP_FEATURES` carries the feature selection the
  same way: it defaults to `--all-features`, and each coverage step in
  `.github/workflows/ci.yml` sets it to that leg's `--features`, because
  trybuild derives its scratch build's features from the test binary. Do not
  clear `WARMUP_ENV` for `make test`: the warm-up would then build under other
  flags from the gate it warms. The heavy list holds the binaries whose test
  bodies are long on a warm host (the generated documentation workspaces and
  the cargo-orthohelp scenarios) or whose cold build is a few seconds; nextest
  needs them because it terminates a test at its own allowance, and `make test`
  does not pay to run them twice.

A failing test in the warm-up fails the run with that test's own output, before
any timed test starts; `--no-fail-fast` makes the warm-up run every binary
first so the failure list is complete. The nextest script's allowance is 900 s
(three warning periods of 300 s). It counts against the default profile's 2,300
s `global-timeout`, which covers setup and tests together and sits inside the
3,300 s cargo watchdog; the cold builds moved into the script rather than being
added to the run, so the budget is not raised. The filter must name every
binary that includes a shared nested-build module, so a new trybuild,
documentation-workspace or BDD binary that builds a nested crate belongs in a
Makefile list and in the filter. A new cargo-orthohelp bridge binary needs no
list entry of its own, since `golden_tests` warms the shared bridge target, but
it belongs in both the `orthohelp_cache` override filter and the
`nested-cargo-builds` script filter, so that a nextest run selecting only that
binary still triggers the warm-up. Two limits of the feature selection: a local
`cargo nextest run` with default features warms with `--all-features` unless
`WARMUP_FEATURES` is set to match it, and make reads the variable from the
environment, so a stray value there changes `make test`'s warm-up without
changing its workspace run. Unset it.

`ortho_l10n --test boundary` is in neither list. Its timed body was the nested
compile, so no cap smaller than its own allowance could warm it (#755); it has
its own preparation step, described under "The boundary suite is prepared
before it is timed".

The warm-up runs the trybuild harnesses rather than only building them, because
trybuild builds its scratch project when it runs and offers no build-only mode.

`make test` also passes `--no-fail-fast` to its workspace run, so once the
warm-up has succeeded a single environmental failure inside one trybuild
scratch build (#643) cannot hide the binaries after it. A failure inside the
warm-up itself still stops `make test` before the workspace run starts, with
that failing binary's own output.

#### Packaging must resolve the way a clean runner resolves

The packaged contracts are the only place in this repository that exercises a
stranger's dependency graph, and the failure they are most likely to hide is
resolution that only works on a developer's machine. Two rules keep them honest.

**Patch every internal edge the invocation resolves, not just the ones it
packages.** `cargo package` builds every dependency table, dev-dependencies
included, so a path member that is only a dev-dependency still has to be
patched, or its rewritten version requirement is looked up in an index that may
never have seen it. Patches are keyed by *package* name, which is not always
the directory name: `ortho_config_test_helpers` lives in `test_helpers`.

**Do not remove `--verify` to get past a packaging failure.** It is the step
that unpacks each `.crate` into the `package/<name>-<version>/` root every
consumer and manifest contract reads. `--no-verify` writes the archives and
unpacks nothing, so the failure moves from packaging to path resolution. The
remedy for a verify-time failure is to remove the cause - a dev-dependency
cycle is the one that has actually bitten here, because verifying the macros
tarball pulled the patched library back in through its normal edge and
duplicated the package under verification.

A packaging failure on a *clean* registry is not reproducible by re-running the
command locally: the developer's `CARGO_HOME` already holds the index entries
the runner lacks. Reproduce it with an isolated `CARGO_HOME` that has the
internal crates' entries removed, and check the output for
`patch … was not used in the crate graph` - that warning means the patch under
test was never consulted, and the probe proved nothing.

## Subcommand dispatch changes

Cargo's external-subcommand contract is an entry-point concern, not a
configuration-loading concern. When the way a `cargo-*` binary accepts or
forwards the injected subcommand token is changed, update all of the following
in the same change:

- `docs/design.md` §4.17 and
  [ADR-0004](adrs/adr-0004-cargo-external-subcommand-entry-point.md).
- `docs/roadmap.md` if the work remains tracked there.
- Any user-facing guide or README that shows `cargo <name>` or
  `cargo-<name> <name>` invocation.
- Regression coverage for both `cargo <name> [OPTIONS]` and
  `cargo-<name> <name> [OPTIONS]` once the repository adds or revises those
  tests.

## Derive expansion ownership

`ortho_config_macros/src/components.rs` owns the intermediate expansion bundle
and loader-token assembly shared by generated implementation paths. Proc-macro
entry points and CLI field extraction metadata remain in `lib.rs`. Output
generators consume the assembled bundle rather than independently rebuilding
discovery settings or CLI key mappings.

Derive-side file-discovery token assembly belongs to
`ortho_config_macros/src/derive/load_impl/discovery.rs`. Legacy and configured
builder setup, including lookup-only source wiring, stay behind the parent
module's `build_file_discovery` entry point. The generated block returns
ordered layers and a separate discovery-failure signal. Policy resolution
remains in `derive/policy_impl.rs`, and environment merging remains in
`build_env_section`.

Field documentation resolution and duplicate-source checks remain in
`derive/generate/docs/fields/mod.rs`. Its private `emission` module accepts
resolved components and emits the public IR initializer without discovering
fields or applying policy. Only the parent field builder uses this boundary;
other generators continue through `build_fields_metadata`.

MAML parameter prose belongs to
`cargo-orthohelp/src/powershell/maml/paragraphs.rs`. Only the MAML renderer
consumes its ordered paragraphs; XML structure and escaping remain in
`render.rs`. Other output formats retain their own formatting contracts.

### Serde rename and field-key reproduction

`Directional<T>` in `ortho_config_macros/src/derive/parse/serde_attrs.rs` holds
one Serde attribute value per direction: `serialize` and `deserialize`. A bare
`key = "..."` sets both directions; the directional form
`key(serialize = "...")` or `key(deserialize = "...")` sets one side and leaves
the other at Serde's default. One traversal, `parse_directional`, serves both
`rename_all`, as `SerdeRenameRules = Directional<SerdeRenameAll>`, and
`rename`, as `SerdeFieldRename = Directional<String>`.

`serde_deserialized_field_key` computes the key Serde accepts when
deserializing: an explicit `rename(deserialize = ...)` wins, otherwise the
container `rename_all` rule is applied to the unrawed identifier, which is what
Serde itself does. `serde_serialized_field_key` is the mirror for
serialization. Generated CLI extraction uses the serialized-side helpers,
because it looks keys up in the serialized configuration object.

This path applies no `heck` case conversion. `heck` remains a dependency for
other modules, such as `subcommand_docs.rs`, but the schema reproduces Serde's
own struct-field rules in `SerdeRenameAll::apply`: `lowercase` and `snake_case`
leave a struct field untouched, `SCREAMING_SNAKE_CASE`/`UPPERCASE` uppercase it,
`PascalCase` capitalizes the first letter of each underscore-separated word
without lowering the rest, `camelCase` adds `lower_first`, `kebab-case`
replaces underscores with hyphens, and `SCREAMING-KEBAB-CASE` uppercases before
replacing them. A general case converter disagrees on mixed-case identifiers
such as `api_URL`, which would make the schema name a key Serde never reads.

A rule the derive cannot reproduce is rejected rather than approximated:
`SerdeRenameAll::parse` returns a compile error naming the supported set for
any other `rename_all` value, and `serde_deserialized_field_key` errors on an
unnamed field. [ADR-0024](adrs/adr-0024-enumerate-missing-required-values.md)
records the decision to reproduce Serde's reading rather than guess at it.

### Required-value schema ownership

`ortho_config_macros/src/derive/generate/required_schema/mod.rs` owns the
emitted `RequiredConfigSchema` implementation for both the `OrthoConfig` derive
and the standalone `RequiredConfigSchema` derive. The generator records only
what the derive already knows: deserialization keys, aliases, the requiredness
the attribute grammar decides, and CLI hints for leaves the generated parser
can actually populate. It never reads a configuration value, the environment,
or the process arguments at macro time.

Mark the parent field of a nested child type with `#[ortho_config(nested)]`,
and add `skip_cli` when that field's type has no clap value parser for the
generated argument. The CLI builder emits an argument for every field it does
not skip, and clap needs a value parser for the argument's type, which an
object type normally does not provide, so the build fails without `skip_cli` in
that case. The generated schema strips one `Option` and any `Box` wrappers
before composing the child, so an optional parent deactivates its subtree while
a required parent still activates its required descendants.

`requiredness::activation` decides one field's activation, and the choice
depends on which loader reads the type. A declared or inferred default is
recorded as `Activation::DefaultBacked`, not as `Optional`, because only the
loader of the declaring type materializes it. `SchemaChildren::compose` turns
every composed `DefaultBacked` node into `Required`, one level per compose
call, so a parent reports a key that no active layer supplies. A schema-only
child is unaffected: it has no loader, so the generator already reports its
declared defaults as required.

The selected-subcommand loaders are the other reading that never runs the
declaring type's generated defaults struct, but they do not share one layer
list. The plain loaders build their figment from file, environment, and the
serialized CLI value only. The matches-aware loaders add one further layer
ahead of the file and environment layers: `injected_matches_figment` in
`ortho_config/src/subcommand/sources.rs` starts from
`Serialized::defaults(T::default())`, so the type's `Default` is merged as
ordinary data before anything is read, and the user-supplied CLI values are
overlaid last. That seed is not the generated defaults struct, but it is a real
layer in the document.

`ensure_no_missing_required_values_scoped` therefore applies the same demotion
to the root's fields on both readings, so a declared default is not treated as
a supply merely because it is declared. Presence, not the demotion, decides the
report: a key that any layer put in the merged document is supplied and is
never reported, and only a key the document omits is enumerated with its real
routes. On the plain path that means a key is reported unless file,
environment, or the caller's CLI value carried it. On the matches-aware path it
is also reported only when `T::default()`'s serialization omitted it, which is
why a default the serializer skips, and a default clap materializes, are
reported differently from one the seed carries.

`ortho_config/src/required_values/` owns the runtime side: `schema.rs` defines
the model, `collect.rs` is the pure collector, and `mod.rs` exposes
`ensure_no_missing_required_values` plus the program-label helper. The
collector walks the merged JSON value, not the deserialized configuration, so
it can report every requirement in schema declaration order before Serde stops
at the first missing field. Display lives in
`ortho_config/src/error/missing/display.rs` and must not discover requirements
or consult process state.

New supply routes belong in `SupplyRoute` only when a generated loader accepts
them for the requirement in question. A route advertised for a key the parser
cannot populate would send an agent down a path that never succeeds.

Route construction takes a `collect::RouteScope`, because the namespace a
loader reads is not always the type's own prefix and file root. An ordinary
load derives its scope from the type's `RouteHints`. A selected subcommand reads
`PREFIX_CMDS_<NAME>_*` variables and the `[cmds.<name>]` file section instead,
so `sources::finish_with_required_values` builds a subcommand scope before
collecting. `subcommand_env_prefix` in `ortho_config/src/subcommand/mod.rs` is
the single source of that environment prefix, shared by the provider and the
diagnostic, so the advertised spelling and the read spelling cannot drift. The
raw `DeserializeOwned` subcommand helpers keep the plain Figment finish and
collect nothing, because they never know which type's schema to compose.

### The manual requirement-schema contract

`RequiredConfigSchema` in `ortho_config/src/required_values/schema.rs` is the
public, handwritten half of the schema: an implementation of
`collect_required_schema(&mut RequiredSchemaStack)` returns `Vec<SchemaField>`
in declaration order. `ortho_config/src/required_values/mod.rs` re-exports the
trait and its model types.

`RequiredSchemaStack` is the cycle guard. An implementation must call `enter`
before composing a child type and `leave` afterwards, and the collector returns
`RequiredSchemaError::CyclicSchema` when a type reappears in its own
composition chain.

`SchemaField::optional_subtree` demotes the node and every descendant to
`Activation::Optional`. A flattened `Option<Child>` is all-or-nothing to Serde:
if any part fails to deserialize, the whole child resolves to `None`, so
demoting only the immediate fields would still report a missing leaf inside a
nested object.

`CliFlagHint` is `{ key, flag, takes_value }` and exists only for a key the
generated parser can spell. `RouteHints` is `{ prefix, cli_flags }`, collected
once per configuration type. `RequiredConfigSchema::required_route_hints()`
defaults to empty, which suppresses only the command-line route: the collector
always adds the configuration-file route, and it adds an unprefixed environment
route whenever the path is expressible, because `prefix` is then `None` rather
than absent.

`RequiredConfigSchema::declares_nested_object()` defaults to `true`, and a
`#[serde(transparent)]` container answers `false`, so a parent reports it as an
opaque leaf under its own key rather than inventing children no loader reads.
[ADR-0024](adrs/adr-0024-enumerate-missing-required-values.md) records the
schema decision.

### Environment route truthfulness

`required_values::env_route::environment_variable` in
`ortho_config/src/required_values/env_route.rs` renders the variable the
configured provider reads, or returns `None`. The provider trims a variable's
name, strips the prefix, uppercases the remainder, splits the joined name on
every `__`, and lowercases each part.

A segment is expressible only when it is non-empty, carries no surrounding
whitespace, contains neither `.` nor `__`, and has no ASCII uppercase letter
and no `=` or NUL byte (`is_expressible`). `=` separates name from value in
every process environment and NUL terminates the C string the platform call
receives, so advertising either spelling would name a variable no loader can
observe.

The whole joined path must round-trip, not just each segment:
`provider_reads_the_same_path` joins the segments with `__`, replaces every
`__` with `.`, splits on `.`, and requires the result to equal the original
segments. An underscore at a segment edge merges with the separator:
`database_` and `host` join to `database___host`, which the provider reads as
`database` plus `_host`, so such a path gets no environment route at all rather
than a variable that populates a different key.

The completed name is checked too (`name_can_be_observed`): the provider trims
before matching the prefix and after removing it, so a leading or trailing
space means the name is never observed.

A route is offered only when replaying the provider's transforms reproduces the
key path exactly; otherwise the suggestion would populate a different key or
name something no process can hold. The check is a pure function of a
`ConfigPath` and a prefix and holds no provider or I/O state. Keep the check
aligned with the provider's transforms whenever either changes.
[ADR-0024](adrs/adr-0024-enumerate-missing-required-values.md) records the
route-vocabulary decision, and
[ADR-0025](adrs/adr-0025-enumerate-missing-values-for-selected-subcommands.md)
records the selected-subcommand scope.

### Program-label flow

A report names the program the user invoked, and the label reaches the error
without the loader reading process state. `program_label_from_args` in
`ortho_config/src/required_values/mod.rs` derives it from the first argument:
the file name of `argv[0]` when it has one, the bare name otherwise, and `None`
for an empty or unrepresentable argument. Generated loads call it with the
argument list they were given —
`ortho_config_macros/src/derive/load_impl/cli.rs` for the CLI-bearing path and
`ortho_config_macros/src/derive/load_impl_profiles.rs` for the profile-aware
one — and attach the result with `LayerComposition::with_program_label` in
`ortho_config/src/declarative/composer.rs`.

The composition owns the label, not the layers: no file, environment, or
command-line layer can set it. The generated entry point in
`ortho_config_macros/src/derive/load_impl_entry.rs` reads it back with
`LayerComposition::program_label` and passes it to
`merge_from_layers_with_program`, which is emitted by
`ortho_config_macros/src/derive/generate/declarative/mod.rs` and stores the
label in the merge state. The finish step in that directory's `merge_tokens.rs`
is the code that reads it when it builds `MissingRequiredValues`; a caller that
merges layers directly supplies no label, so the report falls back to the
configuration type name.

### The subcommand load pipeline

`recorded_load` in `ortho_config/src/subcommand/sources.rs` runs one sequence
for every source-aware subcommand load: announce the start, build the figment,
finish it, announce the outcome. Keeping the order in one place means the
recorded duration covers file discovery and environment scanning, because the
start event precedes the build.

`load_extracted` is the raw wrapper:
`recorded_load(build, |fig| fig.extract().into_ortho_merge())`. The raw entry
points carry no `RequiredConfigSchema`, so they can only deserialize; the
schema-aware `_for` entry points call `recorded_load` with
`finish_with_required_values` instead.

The exported wrappers share one pipeline and differ on two axes: the finishing
step, and which figment builder they pass in. `injected_figment` merges file
and environment defaults with the sanitized CLI value, while
`injected_matches_figment` begins from `Serialized::defaults(T::default())` and
then overlays only the CLI values clap marked explicit.

The raw helpers' `DeserializeOwned` boundary is deliberate: a caller may name a
type with no schema metadata. The comment on `load_extracted` records the
policy beside its schema-aware counterpart.

### CLI field classification

`FieldAttrs.cli` in `ortho_config_macros/src/derive/parse/mod.rs` is a
`CliFieldMode`, and the derive reads CLI handling from it alone. The variants
are `Option` for an ordinary flag that clap may render, `Skipped` for a field
excluded from parsing but still merged from other layers, and
`SubcommandSelector` for a clap subcommand picker that is never a configuration
value. `CliFieldMode::is_option`, `is_skipped`, and `is_subcommand` are the
only classified answers, so a new generator cannot reintroduce the two booleans
the enum replaced. The parser's attribute documentation still accepts the
`skip_cli` and `is_subcommand` spellings, which it maps to the corresponding
variants.

`FieldAttrs.cli_long` and `FieldAttrs.cli_short` carry `Spelling<T>` from the
same module rather than an optional literal. Its variants are `Derive` (the key
was absent, so the derive computes the spelling), `Explicit(T)` (the author
declared it), and `Disabled` (the author wrote `false`). A field whose two
spellings are both `Disabled` normalizes to `CliFieldMode::Skipped` while the
field attributes are parsed, which gives the configuration-only shape one
representation; `FieldAttrs::disables_both_spellings` is the predicate for that
state, and the disabled values stay on the field so a later check can still
recognize it. `reject_spellingless_config_path` in
`ortho_config_macros/src/derive/parse/input.rs` owns the root `config_path`
rejection, because only the `OrthoConfig` derive generates discovery that reads
the parsed argument. The field parser is shared with `RequiredConfigSchema`,
which emits no parser, loader, or discovery and therefore accepts the shape.

## CLI long-flag validation ownership

`LongFlagCandidate` in
`ortho_config_macros/src/derive/build/cli/cli_flags/validation.rs` owns one
borrowed field identifier and its raw `cli_long` spelling during validation.
Only `validate_cli_long` constructs it; other derive-builder code uses the
`cli` module facade. The context is limited to one spelling check and is not a
reusable representation of a validated flag.

The raw spelling carries no validity promise. Validation checks empty input,
then a leading dash or underscore, then the ASCII alphanumeric-or-dash grammar,
and finally clap's reserved `help` and `version` names. This order preserves
the most specific syntax diagnostic and its source-field span. Duplicate-name
checks remain in field resolution, where declaration-order reservations are
available. Keep this context limited to syntax and reserved-name validation;
short flags and duplicate tracking compose at their existing owners.

A disabled spelling skips all three concerns: it is not validated, it is not
inserted into the duplicate set, and it reserves no name or letter for a later
field, because the parser carries no option for it. `resolve_short_flag` in
`ortho_config_macros/src/derive/build/cli/cli_flags/validation.rs` returns
`Option<char>` for that reason, and `resolve_long_flag` returns
`Option<String>`.

## Schema ownership

Documentation IR, agent context, and policy reports have separate owners. See
[ADR-0003](adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md)
for the accepted decision.

Add localized human-documentation fields to `ortho_config::docs` only when they
are required by generated documentation, localization, roff, PowerShell help,
or other human-facing reference material. Those fields are versioned by
`ORTHO_DOCS_IR_VERSION` and exposed through `OrthoConfigDocs`.
`OrthoConfigSubcommandDocs` is part of the same human-documentation IR contract
and uses the same versioning boundary for recursive subcommand metadata.

`cargo-orthohelp::schema` re-exports the `ortho_config::docs` types rather than
mirroring them, so the standalone generator and the derive macro share one type
identity: a field added, removed, or changed in `ortho_config::docs` is already
in scope for `cargo-orthohelp` as `cargo_orthohelp::schema::DocMetadata` and
its siblings, with nothing to keep aligned and no second copy to compare.
`ORTHO_DOCS_IR_VERSION` is bumped once, in the owning crate. Add fields with
`#[serde(default)]` so documents written before the field existed still read
correctly, as ADR-0003 requires; ADR-0026 records the re-export boundary and
the redaction projection it enables.

Add compact agent invocation fields to `ortho_config::agent_context` when
downstream applications need a reusable machine-readable command contract. Use
`ORTHO_AGENT_CONTEXT_SCHEMA_VERSION` for compatibility. Do not add Fluent
message identifiers, localized long prose, or renderer-specific output
structures to the agent-context schema.

Use `AGENT_CONTEXT_KIND_SUFFIX` and `agent_context_kind` as the single source
for the agent-context `kind` discriminator. Do not hand-format
`"<tool>.agent_context"` at call-sites. `kind` identifies the payload family;
compatibility detection stays on `ORTHO_AGENT_CONTEXT_SCHEMA_VERSION`.

Skill manifest descriptors are part of this agent-context contract: keep
`SkillManifest`, `SkillCommandRef`, and `AgentContext.skill_manifests` in
`ortho_config::agent_context`, and keep downstream manifest prose
application-owned.

Profile support (roadmap 9.1.1) adds two agent-context fields with an
omitted-when-absent rule: `ProfilesDeclaration.selection` and
`ProfilesDeclaration.list_command` are `Option` fields that serialize only when
present, so the unsupported `{ "supported": false }` case stays byte-identical
to the pre-profile schema. New optional fields must follow that rule and
provide a `ProfilesDeclaration::unsupported()`/`supported()` constructor, so
downstream construction of the declaration itself survives later field
additions. Retyping `AgentContext.profiles` is nonetheless a break for callers
that build `AgentContext` with a struct literal: they must either update the
literal's `profiles` value or construct it with one of those two constructors.
The constructors keep future *field* additions non-breaking, not this field's
retype. The derive emits the matching IR `DocMetadata.profiles` only for
opted-in structs; the `cargo-orthohelp` bridge maps it into the declaration.
Adding `DocMetadata.profiles` is a second break of the same kind, and every
external literal it reaches is a literal of the one shared type:
`cargo_orthohelp::schema::DocMetadata` is a re-export of
`ortho_config::docs::DocMetadata`, not a second copy. The field is
`#[serde(default)]`, so the wire contract stays additive and older JSON still
deserializes, but a defaulted field is still required in a struct literal:
every external literal, including the linked Weaver and Netsuke consumers, must
name `profiles: None`. The runtime "which profile is active" concern is
`SelectedProfile` and `ProfileLoadOutcome`, deliberately separate from the
static agent-context contract.

Roadmap 9.1.2 extends the same declaration with redaction records and a
names-only profile catalogue. Those fields are private and set through
validating builders, described under [Agent context](#agent-context) in
*Profile field disclosure* below.

### Renderer metadata ownership

Renderer metadata (ADR-0016) is declared through the sibling `renderer(...)`
attribute and is owned in three places that must move together:

- `ortho_config::docs::ir::renderer` holds the human-documentation IR types,
  and the standalone generator decodes the same types through
  `cargo_orthohelp::schema`, which re-exports them as
  [ADR-0003](adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md)
  requires; and
- `ortho_config::agent_context::renderer` and
  `cargo_orthohelp::agent_context::renderer` hold the wire contract, linked by
  `agent_context::walk`, which maps one IR into the other.

The macro side is a matching pair, `derive/parse/renderer_attrs.rs` for the
nested group and `derive/parse/renderer_values.rs` for the token vocabularies,
emitted by `derive/generate/docs/renderer.rs`. Keep the accepted-token lists in
`renderer_values.rs` as the source for authoring; the IR and wire enums must
accept exactly those spellings. Do not extend `behaviour_attrs`: the two
surfaces parse independent nested groups, so a change to one cannot loosen the
other's validation.

Decoding differs by side, deliberately. IR decoding is strict, because it reads
a document this workspace just produced, so an unknown token is a bug worth
surfacing. Agent-context decoding is tolerant, because a consumer may meet a
document written by a newer generator, so unrecognized tokens normalize to
`unknown` rather than failing. Adding a token therefore means updating the
strict lists *and* the tolerant fallbacks; changing one without the other
either rejects valid input or silently accepts a typo.

Support defaults are per renderer and are applied by `RendererContract`, not by
`SupportDeclaration::default()`, whose `false` is right elsewhere but wrong for
human output. Human defaults to supported and machine to unsupported, which is
what an undeclared command reported before the field existed. Change that pair
together: changing either alone changes what every unannotated command claims.

Localization copies the renderer block verbatim. Renderer data is presentation
policy containing no translatable text, so `ir::localize_doc` clones it rather
than resolving it. Dropping it there is a silent failure — the agent-context
path would still report the declaration while every published per-locale
artefact lost it — which is why the behavioural suite asserts both artefact
families and compares them across locales.

Fixture discipline: `tests/fixtures/orthohelp_fixture` carries one command that
declares both renderers (`NestedGreetCommand`) and one that declares none
(`NestedVersionCommand`). Keep both. A fixture whose commands all declare the
same block cannot distinguish "declared" from "defaulted", and the scenarios
assert opposite support claims across the pair for exactly that reason.

Test entry points:

- `cargo test -p cargo-orthohelp --test rstest_bdd -- orthohelp_agent_context`
  for the behavioural scenarios, including the locale-stability pair;
- `cargo test -p cargo-orthohelp --test agent_context_renderer_end_to_end` for
  subprocess runs of the shipped binary with closed stdin and a bounded
  deadline;
- `cargo test -p ortho_config --test docs_ir_renderer` and
  `cargo test -p cargo-orthohelp --lib renderer` for the IR and bridge units;
  and
- `cargo test -p cargo-orthohelp --test golden_tests` for the agent-context
  snapshots.

### Structured output metadata ownership

Structured-output metadata
([ADR-0023](adrs/adr-0023-explicit-structured-output-declarations.md)) is
declared through the sibling `output(...)` attribute and is owned in the same
three places as the renderer block, which it sits beside in every document:

- `ortho_config::docs::ir::output` holds the human-documentation IR types, and
  `cargo_orthohelp::schema` re-exports those types to the standalone generator;
  and
- `ortho_config::agent_context::output` holds the wire contract, with
  `cargo_orthohelp::agent_context::output::map_output` as the only place the
  strict IR enum meets the tolerant wire enum.

The macro side is `derive/parse/output_attrs.rs`, emitted by
`derive/generate/docs/output.rs`. It borrows the shared `parse_bool` and
`parse_token` helpers from `renderer_values.rs` rather than restating them, but
owns its own accepted-token table and its own strict group: an unknown key, a
mis-typed literal, a blank class meaning, a malformed class name, and a
repeated leaf are all hard errors with spans. Two groups may contribute
distinct leaves, so `output(supports_json = true)` followed by
`output(stdout = "data")` is accepted while a repeated `stdout` is rejected.

Unlike the renderer block, no capability claim is defaulted anywhere.
`supports_json`, `stdout`, and `stderr_diagnostics` are `Option` at every
layer, so an author's refusal (`Some(false)`) stays distinct from silence, and
`map_output` maps an absent block to `None` instead of inventing
`supports_json: false`. Decoding does have defaults, and every one of them
expresses absence rather than a claim: a missing scalar member decodes to
`None`, and a missing `exit_classes` member decodes to an empty vector, which
documents no class instead of asserting that the command cannot fail. Both
layers also skip those defaulted values when serializing, so a decoded leaf
compares equal to one the author never wrote. Only the wire enum carries a
tolerant fallback: an unrecognized future stdout token reads as `unknown`,
which establishes no data-returning status. IR decoding stays strict. A present
block with every member absent is representable as `{}` and makes the same
claim as no block at all, so do not add production code that treats it as a
defaulted record.

The policy rule lives in `cargo-orthohelp/src/policy/rules/output.rs` and is
exposed only as the library call
`cargo_orthohelp::policy::rules::output::check_output(context, mode)`. It is
not reachable from `--check-agent-native`, because that path is bridge-free by
Decision D11 and therefore has no compiled agent context to inspect. The
finding's message is the entire operator experience — agent context carries no
source spans, so `location` is always absent — which makes the message wording
part of the contract: `false` and undeclared JSON support are explained
differently, and both lead with adding `output(supports_json = true)` once the
command implements `--json`. Correct a declared `stdout` purpose only when the
original declaration was inaccurate; a data command that gains JSON keeps
`data`.

Test entry points:

- `cargo test -p cargo-orthohelp --lib output` for the rule table, equal-path
  ties, and the off/warn/deny report snapshots;
- `cargo test -p cargo-orthohelp --test rstest_bdd -- orthohelp_policy` for the
  scenarios, including the policy-only run that must leave no bridge artefact;
- `cargo test -p cargo-orthohelp --test cli_dispatch` for the documented process
  statuses, help, and version; and
- `cargo test -p cargo-orthohelp --test agent_context_output_end_to_end` for
  subprocess runs of the shipped binary.

`ortho_l10n::try_normalize_segment` is the single source of truth for strict
runtime and derive-time Fluent identifier segments. Reuse it, or the
complete-identifier helpers re-exported beside it, from command localization,
derive output, and future lookup-id generation instead of duplicating ASCII
normalization rules. Keep the tolerant catalogue load path in
`ortho_l10n/src/fluent_identifiers.rs` separate: it exists only to
pre-normalize hand-authored resource ids such as dotted catalogue keys before
Fluent parses them, and must not be used to validate generated command ids.
That module owns `normalize_identifier`, `normalize_resource_ids`, and the
load-time identifier predicates; `ortho_l10n/src/fluent.rs` re-exports the two
lookup entry points so the established `crate::fluent` paths keep working. The
split is a module-size decision, not a behavioural one: bundle construction,
builder configuration, and the crate-internal isolation override earn their own
file, and the identifier rewriting is cohesive enough to stand beside them
without exceeding the module limit.

`#[derive(OrthoConfig)]` emits `OrthoConfigLocalization` for the deriving
configuration. Its `LOCALIZATION_BASE` is the dotted catalogue root from
`#[ortho_config(localization_base = "…")]` (or the normalized application-name
default), while the command-level constants and `ARG_IDS` use the normalized,
hyphen-joined Fluent ids. Each `ArgLocalizationIds` entry records the Clap
argument name and its `help`, `long_help`, and `value_name` ids. Argument ids
are validated for normalized collisions during expansion; flattened,
subcommand, and `skip_cli` fields are excluded from `ARG_IDS`. Set
`ORTHO_CONFIG_EMIT_IDENTIFIERS=1` for an opt-in standalone inventory; the
derive writes it through per-expansion fragments and merges them
deterministically. Mounted command-tree identifiers remain owned by the
path-aware documentation IR.

The rendered layout depends on the inventory size. Up to 1 MiB the whole
inventory is written to `${OUT_DIR}/ortho-config/cli-identifiers.json`. Above
that cap — measured on the serialized document, and never splitting a batch
below one entry, so a single oversized entry stays in one part — the output
becomes `cli-identifiers.index.json` plus the numbered
`cli-identifiers.<n>.json` parts it lists. Read the index rather than assuming
the single-file path when the cap may be exceeded. A render prunes every file
of the *other* layout before publishing, so a build that switches
representations never leaves a stale file where a reader would find it.

`OUT_DIR` is package-scoped, so every writer holds an exclusive
`cli-identifiers.lock` across the complete fragment-write, merge, prune, and
publication sequence; the unit tests in `artefact/artefact_lock_tests.rs` spawn
two real processes to prove the exclusion and the release, rather than relying
on an in-process mutex.

That lock serializes *writers among themselves*. It is cooperative, so it does
not exclude a process that never takes it: a reader — a build script listing
the directory, or any other tool — can observe an intermediate state between
the prune and the writes that follow it, and can read the fragments before a
render. Atomic per-file writes keep each file whole, but the directory as a
whole is not replaced atomically and the layout may change between renders. A
reader that must be consistent has to take the same lock or retry.

### Diagnosing a post-release lock hold

`is_free` answers a boolean, so a test that finds the lock held after releasing
it can report only that. Issue #606 recorded such failures, and a bare boolean
cannot say whether a descriptor leaked in this process or an unrelated process
holds the same inode — cases that call for opposite fixes. The test-only
`artefact_lock_diagnostics` module turns a hold into a report naming the lock
file, the `device`/`inode` it was observed on, every matching `/proc/locks`
record, the process and parent of each recorded owner, their relation to the
reporting process, and the descriptors each recorded owner still holds on the
file. A child that inherited the open file description is not scanned, so the
report names the recorded owner and says it has no descriptor of its own
instead of naming the child. It then re-probes once after
`SHORT_WAIT_THRESHOLD`, which separates a lock released a moment late from one
with a live owner. The caller's own expectation stays the first line;
diagnostic faults are folded into the report text and never replace the primary
failure.

The evidence starts at `probe_lock`, which takes one non-blocking observation
and answers a `LockProbe` rather than a boolean. `LockProbe::Free` means the
probe acquired the lock, so nothing held it; `LockProbe::Held` means something
did, and carries the lock file's `Metadata`, read through the contending handle
so the report can name the `device`/`inode` it failed on. The metadata is paid
for only on the held path, because a free probe has already answered the
question. The probe is read-only by construction — it opens the existing file
without create or truncate and drops its own acquisition before returning — so
an observation cannot create the lock file, clear it, or keep the lock it took.
`is_free` is the boolean view of the same observation, kept for callers that
only assert the lock's state; the diagnostics call `probe_lock` instead,
because a hold they cannot describe is the defect this module exists to fix.

Two assertions exist and the split between them is deliberate.
`ensure_released` demands the lock be free at the instant it is probed, and is
what the ignored fork diagnostic uses. `ensure_settles_free` retries within a
two-second `SETTLE_BUDGET` and is what the gating suites use. The reason is a
`flock` property rather than a code defect: the lock belongs to the open file
description, which a child inherits across `fork` and loses only at `exec`. Any
peer test that spawns a process can therefore make a correctly released lock
read as held for the length of that `fork`. With a forking peer present the
strict form failed 11 of 12 runs, while the same cycles isolated from any peer
spawn passed 12 of 12; the settling form then passed five consecutive full
binary runs. A strict assertion in a gated suite would therefore be a check on
the scheduler, not on the lock.

One consequence is untestable from inside a single process and is recorded
rather than pretended away. `probe_lock` releases the lock it took on the free
path, but dropping the probe's handle releases it too, so removing the explicit
`file.unlock()?` changes no observable behaviour in-process and no gating test
detects it. The strict assertion in `probes_survive_a_concurrent_fork` is the
only place the distinction could show, and it is ignored. The explicit unlock
stays because it states the intent — a probe must not depend on a drop order it
does not control — but its removal is a mutation the suite would not catch,
which is the honest limit.

That property applies to the tests of the diagnostics themselves. The tests
that exercise the settling loop hold the lock from a helper *process*, through
`lock_support::spawn_helper` with the `hold-until-asked` mode, and release it
by request. An in-process guard would put the lock in the test binary's own
descriptor table, where every peer suite's `fork` reaches it and keeps it alive
under this process's name until the child's `exec`; a test written that way
fails intermittently for the very reason it exists to diagnose. Holding in a
helper's own table keeps both the hold and the release independent of any peer.
Separating the holder from this process's table does not, by itself, order the
release against the probes. `ensure_settles_free_observed` reports each probe
to a callback before acting on it, and the held-to-free test releases from the
first `Held` it sees rather than from a thread that sleeps. Releasing on a
timer left a race — a releaser scheduled first could finish before the first
probe, so a correct settle returned early and failed an elapsed-time check that
never established the order it claimed. Releasing from the observed probe makes
the sequence held, released, free, and the recorded sequence is also the
negative control: a settle that accepted its first `Held` shows `[false]` and
fails.

The number of held probes is deliberately not fixed. `probe_lock` drops its own
acquisition before returning, so the callback is not a lock-holding window; it
establishes only that this probe observed the state it reports. The helper
polls for the release every `POLL_INTERVAL` while the settle re-probes every
`SETTLE_INTERVAL`, so a correct settle often sees two held probes before the
holder answers. The test therefore asserts the shape — one or more `Held`
followed by a `Free` — rather than a probe count, because a count would fail
whenever the helper was merely slow.

`artefact_lock_evidence.rs` holds the pure half — the glibc `dev_t` split, the
`/proc/locks` parser, and the vocabulary they speak — tested on every platform,
because a mis-split device or a skipped line both read as "nothing holds this
lock". `/proc/locks` is a racing snapshot filtered to the reader's pid
namespace, and `FLOCK` records name the acquiring process even when a child
inherited the description, so the report states what it observed rather than
implying a certainty the kernel does not offer. `artefact_lock_process.rs`
holds the other impure half: reading `/proc/<pid>/stat` to name a recorded
owner and say whether it is this process or a child of it. It is kept apart
from the diagnostics so each file stays within the length cap, and because
describing a process is a different concern from deciding what a hold means.

`artefact_lock_holder.rs` is the third half: the descriptor scan itself. It is
split out for the same length reason, and for one of its own. A failed read and
an empty read lead to opposite conclusions — "this process holds nothing" says
something about absence, while "this process could not be read" says nothing —
so the scan returns a `DescriptorScan` that keeps `Complete` and `Incomplete`
apart instead of collapsing a failure into an empty list.

Only a completed scan may say anything about the descriptors it did not find,
and even then it does not conclude inheritance on its own. The descriptor scan
and the `/proc/locks` record are separate observations taken at different
moments, so a complete scan that finds no descriptor on the file is equally
explained by the recorded acquirer having released the lock in between. The
report names both possibilities rather than asserting the one that accuses a
process; `reports_the_process_and_descriptor_that_still_hold_the_lock` and the
`only_a_complete_scan_may_report_inheritance` table pin that wording, with a
`Complete`, a `Complete`-and-holding, and an `Incomplete` case.

An incomplete scan still carries every descriptor it matched. Those were really
observed, so they are evidence, and discarding them is how the report became
intermittently useless: `/proc/<pid>/fd` holds every descriptor in the process,
so another thread closing an unrelated descriptor between enumeration and the
metadata read fails an entry that has nothing to do with the lock. That is
ordinary during parallel test execution. A scan that emptied its match list on
such a failure would report the lock unexplained while the guard was still
open, and would fail the test that requires a descriptor line — for a reason
unrelated to the lock. A partial scan therefore reports its matches *and* says
the scan is incomplete, and makes no claim about absence.

A fault does not end the scan either. Keeping only the matches enumerated
*before* the fault is the same failure one step later, because the listing is
sorted: an unrelated descriptor closed by another thread takes the lowest free
number, so it sorts *before* the lock's and a scan that returned at the first
fault would never reach the lock at all. Every entry is read, every fault is
collected into one reason naming each entry it could not read, and every match
is kept. The sorting also means a failure leaves the same match list rather
than whichever entries `read_dir` happened to yield first.

`a_fault_does_not_hide_a_match` pins both orders as two cases of one test —
`match_before_fault` and `fault_before_match` — and
`every_unreadable_entry_is_named` pins that both faults reach the report. All
three drive `inspect_descriptors` through `FakeProcFs` rather than the
filesystem, so the loop under test is the real one and the fault is *stated*
rather than arranged; an earlier version built the `Incomplete` result by hand
and passed against a mutant that discarded matches, which is the vacuity the
seam exists to prevent.

An entry whose identity cannot be read is treated as a failed scan for the same
reason. The scan's tests live in `artefact_lock_holder_tests.rs`: the cap
counts every line a module declares, so the scan and the cases that pin it no
longer fit in one file.

Registering that third module pushed `artefact/mod.rs` past the 400-line cap,
which the `module_max_lines` lint reports as a formatting failure on an
untouched file. The prune moved out to `artefact_prune.rs` in response: it owns
the one question "which files does this render keep", and it already carried
the only test-injection point in the prune, so the failure a regression test
provokes has a single place to be defined and cannot drift from the code that
reads it. `artefact` re-imports the three names its `publish` caller and
`prune_tests` reach for, so neither had to learn the new file name.

The evidence vocabulary is built from newtypes — `ProcessId`, `Inode`,
`Descriptor`, `DeviceNumber`, and `LockFileIdentity` — rather than bare
integers. Every one of these is the same width as at least one other, and the
functions above pass several side by side, so a transposed pair of `u32`s would
compile, run, and quietly report the wrong holder. A `LockRecord` likewise
stores its `DeviceNumber` whole instead of a split `major`/`minor` pair, which
keeps the matching logic in `LockFileIdentity::holds` rather than spread across
call sites that each have to recombine the halves correctly. See
[ADR-0020](adrs/adr-0020-lock-evidence-newtypes.md) for why these are
handwritten tuple structs rather than `newt-hype` or `the-newtype` wrappers.

The scan reads ambient procfs through `std::fs` rather than a capability
handle. That departs from the `AGENTS.md` preference for `cap_std`, and is
confined to test support: the artefacts live below an ambient `OUT_DIR` chosen
by Cargo, there is no capability root to thread through, and the lock API
itself requires a `std::fs::File`. `ortho_config_macros` is listed under
`no_std_fs_operations` in `dylint.toml` for the same reason.

### The diagnostics' two boundaries

Every kernel read the report makes goes through `ProcFs`, in
`artefact_lock_procfs.rs`, and every wait and deadline goes through `Clock`, in
`artefact_lock_clock.rs`. Both are `pub(super)` and both exist only for these
test-only diagnostics; `RealProcFs` and `RealClock` are the sole production
implementations and are constructed in exactly one place, `Boundaries::real`.
Before the seams existed, the report's most consequential branches could only
be reached by arranging filesystem topology — a descriptor table that fails
part way through, a `/proc/<pid>/stat` that cannot be read, a settle deadline
that expires — so the failure paths that matter most were the ones no test
exercised. Treating them as boundaries is what makes "the scan failed" and "the
scan found nothing" separately assertable without a real held lock, a real
fork, or a real `/proc` entry.

`ProcFs` has one method per observation — the lock table, a descriptor listing,
one descriptor's identity, one process's stat line — rather than a single "read
a path". A single read method would be simpler to implement and would make the
report's branches indistinguishable from each other in a fake: failing "the
lock table" and failing "a descriptor" would look the same. The methods answer
in their *callers'* vocabulary, not the kernel's: `descriptor_entries` returns
the numbers it parsed and the names it could not, because "there is no
descriptor here" and "I could not tell what this was" are different answers,
and a failure carries whatever was read before it so an unrelated descriptor
closing mid-scan cannot discard a holder the scan had already matched.

A listing that stops part-way is returned the same way: with the entries it
already yielded, the reason it stopped, and the open iterator it was read
through. Two failures follow from getting that wrong. Discarding the yielded
entries loses a descriptor the scan had genuinely read, which is the original
defect one step earlier; and dropping the iterator before the identities are
read closes a descriptor the listing itself named. When the scan is of this
process, `/proc/self/fd` lists the iterator's own descriptor, so the second
failure makes every self-scan report an incomplete scan with no application
descriptor having changed. `inspect_descriptors` therefore holds the iterator
until every identity has been read, and
`the_listing_hands_back_the_registry_it_was_read_through` asserts that against
a real directory rather than a fake, which has no descriptor to leak. It lists
a directory unique to the test and counts the descriptors open on *that*
directory, because the count over `/proc/self/fd` as a whole is process-wide: a
test thread that opens or closes any descriptor moves it. That is not
hypothetical — an earlier version of this test counted the whole table and
failed about one run in five under the full suite, with and without the code it
was testing. The directory-scoped count has no such peers, and the test still
fails when `read_listing` returns `registry: None` or drops the iterator before
returning. `a_self_scan_keeps_the_descriptor_this_process_holds` is the
churn-tolerant half: it requires the scan to name the descriptor it is holding,
whatever unrelated fault a peer thread causes, rather than requiring the scan
to report no fault at all.

The retention rule is decided by `collect_until_fault`, not by
`inspect_descriptors`, and it is tested there. A fake hands over a listing that
is already complete or already partial, so no test driving `FakeProcFs` can
distinguish a reader that keeps the entries before a fault from one that
discards them — a mutant that cleared them survived
`an_enumeration_fault_keeps_the_entries_it_yielded`, which is why the loop was
made a generic function of its own. `a_fault_keeps_every_entry_read_before_it`
drives it with two names and a synthetic error, and fails if the entries are
cleared; `a_listing_that_finishes_reports_no_fault` is its counterpart, so a
reader that reported a fault unconditionally cannot pass both.

The same test also drives the *report* from a partial listing, because the scan
keeping its matches is not the same claim as the report keeping them. The scan
returns `Err((matched, reason))`; `append_owner_lines` is what turns that into
an `Incomplete` scan, and a version of it that discarded `matched` while
building the `Incomplete` passed every test that asserted on the scan's `Err`
or handed `append_owner` an `Incomplete` it had built itself. The test now
asserts the descriptor and the fault on the rendered report, and a mutant that
drops the matches there fails it.

`Clock` is two methods — `now` and `sleep` — and nothing else. `Boundaries`
groups the pair because every entry point that takes one takes the other: a
report that timed its own re-probe on a different clock than the settle used
would describe a hold it cannot account for. The fake clock advances only when
the code under test sleeps, so
`a_hold_that_outlives_the_budget_fails_with_the_report` reaches the deadline in
as many iterations as the settle has probes instead of waiting `SETTLE_BUDGET`
out. That test was checked against a mutant that moved the sleep before the
deadline check; it failed with "200 waits for 200 probes", which is what makes
it evidence rather than decoration. `FakeClock`'s zero-step case is deliberate:
the settle can then never reach its deadline by itself, so the deadline has to
be what ends the loop.

Re-use policy: neither trait is a general-purpose filesystem or time
abstraction, neither is public, and neither leaves this module tree. A new
observation the report needs is a new `ProcFs` method plus its `RealProcFs`
implementation; a new wait is a `Clock` call through the `Boundaries` already
in hand, not a fresh `std::thread::sleep`. Nothing outside `artefact_lock_*`
may depend on either, and `Boundaries::real` is the only place a production
implementation is chosen. See
[ADR-0021](adrs/adr-0021-test-seams-for-lock-diagnostics.md) for the drivers
behind the split and the options it rejected.

The doubles both suites drive the boundaries with live in
`artefact_lock_fakes.rs`, shared so `lock_holder_tests` and `lock_settle_tests`
cannot disagree about what a boundary answers. `FakeProcFs` is keyed on the
rendered form of each newtype — the newtypes expose no `get()`, by design — and
a pid the test did not describe has no descriptor table at all, which is how
the kernel behaves for a process that has exited. That default is the trap in
the suite: `an_undescribable_process_is_named_as_such` first failed because it
gave its pid an empty table, which is a *complete* scan in which "no
descriptor" is the correct answer, rather than the unreadable listing the test
meant.

Re-run the suites that exercise this directly:

```sh
# The gated suites, at the parallelism the failures were observed under.
cargo test -p ortho_config_macros --lib -- --test-threads=32

# The ignored fork diagnostic, which asserts strictly and reports the holder.
cargo test -p ortho_config_macros --lib -- --ignored --exact \
  derive::generate::localization::artefact::lock_stress_tests::probes_survive_a_concurrent_fork
```

Running the test binary directly needs the sysroot's target library directory
on the loader path, or it fails to find `libstd`:

```sh
LD_LIBRARY_PATH="$(rustc --print target-libdir)" \
  target/debug/deps/ortho_config_macros-<hash> --test-threads=32
```

`--test-threads` controls libtest's concurrency only. It does not bound the
compiler jobs a `cargo build` uses, and it is not a Nextest setting — this
repository runs the lock suites under libtest, so Nextest's per-test process
model is unavailable here. The ticket's baseline was one failure in roughly
four full-binary runs on 2026-10-16 and six consecutive passes on 2026-10-19,
so a green run is weak evidence. **A green `make test` does not establish that
the flake is gone**; only the settling budget doing its job, with the strict
diagnostic still able to reproduce the window, does.

A second opt-in, `ORTHO_CONFIG_ARTEFACT_REPORT=1`, turns on the observation
channel that explains the same sequence when a build is slow or fails. It
writes three files below the artefact root, none of which is part of the
inventory and none of which the prune matches.
`cli-identifiers.lock-wait.<pid>.json` is written once a publication has been
blocked on the lock for five seconds, and refreshed every second while the wait
continues, so a build that appears hung can be diagnosed as waiting rather than
deadlocked. `cli-identifiers.build-report.<pid>.json` records the process, the
expansion, the stage the publication reached — `lock_wait`, `fragment_write`,
`merge`, `render`, `prune`, or `publish` — with its lock-wait and total
durations in whole milliseconds, a bounded `completed`/`failed` outcome, a
`written_at_ms` timestamp, and, on failure, a bounded `io`/`serialization`
error category. `cli-identifiers.observation-errors.<pid>.jsonl` is the
channel's own failure record: it appends one JSON Lines record per observation
that could not be written, carrying the operation, the same bounded category,
and the underlying error's text.

All three are per-process because `OUT_DIR` is package-scoped and several
compiler processes may publish into one directory; the error record is what
makes the best-effort contract safe, since a build with no report at all is
otherwise indistinguishable from one whose report was dropped. Every write is
best effort: the channel explains builds and must not be able to fail one, so
an unwritable directory leaves the publication's own result untouched — the
report write on the acquisition-failure path is attempted even though no lock
was taken, precisely so that the build which could not start is still explained.

**A marker's presence is not evidence of contention now.** The wait marker is a
snapshot, not a lock: a process killed mid-wait never retires its marker,
failed cleanup leaves one behind and records that in the error log, and process
ids are reused, so a live pid does not prove the writing process is still
running. Read `written_at_ms` against the build's own timeline; a marker older
than the build under investigation is a leftover, not a clue. This is why the
filename carries the pid *and* the body carries a timestamp — neither alone
establishes freshness.

**A report describes the last publication its process completed.** A report is
named for the process, and each publication replaces what that process reported
before, so a crate with several derives leaves the report of its last one
rather than a file per derive per build. A replacement that fails leaves the
*earlier* report in place — the write is atomic, so a failed rename never
truncates the destination — which is the other reason `written_at_ms` and the
recorded expansion are load-bearing rather than decorative.

`artefact/artefact_report.rs` owns the channel's vocabulary, serialization, and
the build report; `artefact/artefact_wait_marker.rs` owns the announcement and
its retirement; `artefact/artefact_channel_log.rs` owns the failure record;
`artefact/artefact_observation.rs` owns the stage and duration state one
publication accumulates; `artefact/publish.rs` is its only producer. A build
that did not opt in takes the plain blocking `lock`, so the common case pays no
polling cost for a channel it never enabled. Because a blocked publisher does
not hold the lock, the wait marker is written through `write_private_atomic`,
whose temporary derives from the already-unique destination; the shared
`atomic_write` temporary would let two blocked publishers collide.

`artefact/publish.rs` owns that whole write path. It takes the lock, writes the
fragment, merges, renders, prunes, and publishes — one function,
`publish::publish`, called by `emit` and by the lock tests alike, so the
exclusivity the tests observe is the exclusivity the compiler runs. The guard
is threaded by reference into each step rather than merely bound in `publish`:
a local that is never read can be dropped early by a later edit while every
test still passes, because a publisher that acquires and immediately releases
still *blocks* on acquisition and is therefore indistinguishable to an outside
observer. Passing `&LockGuard` makes releasing it early a borrow-check error
instead of a silent regression. `emit` is correspondingly the **only** reader
of the ambient environment (`OUT_DIR`, `CARGO_CRATE_NAME`, and the opt-in
flag); everything below it takes a `publish::Publication` of explicit values.
That boundary is what lets a test publish into a temporary root without
mutating the process environment, which matters because build scripts and tests
share one `OUT_DIR` per package and an unset variable would otherwise be
indistinguishable from a stale one.

`artefact/artefact_probe.rs` owns the stale-fragment policy:
`source_still_exists` is its only entry point, `probe_metadata` is its only
`std::fs::metadata` call site in production code, and `classify_metadata` is
the only copy of the rule that `NotFound` alone means stale while every other
metadata error aborts the merge. `merge_fragments` is the single production
caller; the identity artefact's merge and the merge-level regression tests are
its only call sites. For OS-independent policy tests, `with_metadata_outcome`
is a test-only, thread-local injection that matches one exact probe path and is
compiled out of non-test builds. It exists because no filesystem layout
provokes the same metadata error portably: a regular file in a parent position
yields `NotADirectory` on Unix and `NotFound` on Windows. Which `ErrorKind` a
platform reports for a given layout is an implementation mapping, not a
portability guarantee, so a policy test built on a real layout would assert a
different kind per platform. The policy tests in
`artefact/artefact_probe_tests.rs` inject the outcome and drive the shared
classification, while the merge-level tests in
`artefact/artefact_fragment_tests.rs` inject through the same boundary and
assert the diagnostic retains the path and the injected error marker. It is
**not** a general-purpose filesystem abstraction and must not grow readers, an
enumeration capability, or call sites beyond this probe.

Normalized argument-ID collisions within one derived struct fail at compile
time. Hand-built and dynamic command trees retain the runtime panic contract.
Cargo does not include proc-macro environment reads in its rebuild fingerprint;
after changing the opt-in variable or source, refresh the artefact with
`cargo clean -p <package> && ORTHO_CONFIG_EMIT_IDENTIFIERS=1 cargo build -p <package>`.
Do not rely on a warm build to observe changed artefact output.

Use `LocalizedParse` for default-base localized clap parsing and
`parse_localized_command` when callers need to pass a command that has already
been localized with `LocalizeCmd::with_base`. Keep the two parse-error paths in
that helper distinct: errors from `try_get_matches_from_mut` already have the
command available, while `FromArgMatches::from_arg_matches` errors must be
enriched with `with_cmd(&command)` so missing-subcommand translations retain
`valid_subcommands`.

`localization_args` fills `valid_subcommands` in this precedence order. A
nonempty `ContextKind::ValidSubcommand` value on the error wins and is
forwarded verbatim, preserving parity with the stock `clap` rendering that
consumes the same context; the formatter does not sanitize it, and `clap`'s
parser supplies every declared subcommand name there, hidden ones included.
Otherwise the fallback lists the direct subcommands of the supplied command, in
declaration order, filtering out any child whose `Command::is_hide_set` is
true. It does not recurse and does not expand aliases. When the visible set is
empty the key is omitted, the shipped catalogue fails to format the
placeholder, and the formatter returns the original `clap` error. The filter
therefore governs only errors where `clap` supplies no context, notably the
`FromArgMatches` conversion path, where the derive raises a raw
`MissingSubcommand` error.

Compile-time coverage for this API belongs in `trybuild` pass/fail cases that
exercise the public trait bound (`LocalizedParse: clap::Parser`). Fluent-unsafe
command identifiers are still a documented runtime panic contract owned by
`message_id_for` and `LocalizeCmd::localize`, so keep that coverage in ordinary
runtime panic tests until derive-emitted identifiers move validation to compile
time.

`ortho_l10n` owns the shared fallible identifier normalizer. The runtime panic
and macro spanned diagnostics wrap that implementation; argument fragments use
the shared separator without imposing the root rule. See
[ADR-0015](adrs/adr-0015-localization-runtime-boundary.md). Generated docs IR
receives mounted paths through path-aware trait methods; handwritten trait
implementations use their provided fallback. The optional identifier artefact
uses per-expansion fragments and a deterministic merge below `OUT_DIR`; its
schema has standalone scope until a downstream consumer joins it to docs IR.

## CLI localization surface

Phase 11 promotes the localization helpers from the example into the public
crate surface. `LocalizeCmd`, `LocalizedParse`, and `parse_localized_command`
are implemented; `#[derive(OrthoConfig)]` also emits the public
`OrthoConfigLocalization` contract and supports opt-in identifier artefacts.
Their current contracts are documented above. `localized_default` is recognized
by the derive but rejected with a deferral diagnostic, so the derive-level
default-value feature remains future work.

That deferral is about the derive attribute, not about catalogues. `ortho_l10n`
now owns the runtime and its embedded English and Japanese resources;
`FluentLocalizer::embedded` loads them, and `FluentLocalizer::builder` layers a
consumer's catalogue over them. See
[ADR-0015](adrs/adr-0015-localization-runtime-boundary.md) for why the runtime
is a separate crate and why `ortho_config` re-exports its actual types instead
of adding bridge traits.

`FluentLocalizerBuilder::with_use_isolating` controls the bidirectional
isolation marks `Fluent` writes around interpolated values. An unset
`Option<bool>` preserves each bundle's own setting, so resource-built bundles
keep `Fluent`'s `true` default and a supplied prebuilt bundle keeps whatever it
chose. An explicit value is applied once in `try_build` to the embedded
defaults and the consumer bundle, including a prebuilt one, which makes setter
order irrelevant and keeps fallback copy and the built-in Clap error text
consistent with the consumer catalogue. The option changes one `Fluent`
formatting setting; it does not sanitize catalogue text. See
[the design document](design.md#412-localization-architecture) for the contract
and why a locale-script default was rejected.

The remaining proposals belong at clear ownership boundaries: locale lifecycle,
Clap coverage, and translation interfaces in the core localizer; identifier
generation in `ortho_config_macros`; and aggregate translation reports in
`cargo-orthohelp`. These proposals are not available crate APIs yet:

- `BootLocalizer` / `BootHandle` define the boot-to-final typestate lifecycle.
- `FluentEmbedLocalizer` adapts an application-owned loader. No
  `i18n-embed-bridge` feature currently exists; the design proposes a dedicated
  optional feature for this adapter and dependency. `cargo-orthohelp`
  translation tooling is an integration point: the bridge adapts an
  application-owned loader and neither creates nor owns it.
- `ClapErrorCoverage` and the exhaustive error-kind count gate remain proposed.
  The proposed `ortho_config/build.rs` emits
  `ORTHO_CONFIG_CLAP_ERROR_KIND_COUNT` for the total variant count of the
  supported resolved `clap_builder` identity and verifies the compiled `clap`
  facade re-export. Only then is `const_assert_eq!` against the matrix length a
  mechanical gate. `ClapErrorCoverage` reports translated identifiers the
  supplied localizer cannot resolve. See
  [design §6.1.1](cli-localization-design.md#611-proposed-coverage-gate) and
  §6.2 for the contract.
- `MissingTranslationReporter` / `MissingTranslationEvent` and
  `cargo-orthohelp` JSON translation coverage reports remain roadmap work; the
  proposed reporter aggregates events under
  `target/orthohelp/missing-translations/<locale>.json`.

The proposed lifecycle treats each parse as a locale snapshot: parsing uses
`BootHandle<Boot>`, and finalization consumes it to produce `BootHandle<Final>`
after configuration is merged. Finalization does not swap the locale of a
running service. A long-lived service that supports locale changes must own a
swap primitive (the design's baseline is `arc_swap::ArcSwap<dyn Localizer>`)
and load the current snapshot at each request boundary. See
[the design](cli-localization-design.md), §§5.2–5.3 and §12. Translator
diagnostics and aggregation are specified in
[design §9](cli-localization-design.md#9-translator-diagnostics) and roadmap
§11.

Add agent-native warning and hard-failure report fields to
`cargo_orthohelp::policy` while `cargo-orthohelp` is the only emitter. Use
`ORTHO_POLICY_REPORT_SCHEMA_VERSION` for compatibility and keep rule
identifiers, finding codes, severities, and source locations machine-stable.
Extract the report model into `ortho_config` only after a new ADR approves
shared ownership.

The `--check-agent-native` lint runs without the bridge build and writes
exactly one JSON `PolicyReport` document atomically to `policy-report.json` in
the output directory, plus a one-line human-readable summary to stderr. It
evaluates the package's policy configuration; the bridge-driven behaviour rules
below are exported as library API because they need a compiled agent context
that a policy-only run deliberately does not build.

The behaviour rule IDs live under `agent-native.behaviour.*` and their machine
codes are stable across runs:

- `agent-native.behaviour.destructive-bypass` / `destructive_bypass_missing`;
- `agent-native.behaviour.prompt-bypass` / `prompt_bypass_missing`;
- `agent-native.behaviour.bypass-unknown` / `bypass_flag_unknown`;
- `agent-native.behaviour.undeclared` / `interaction_unknown` and
  `mutation_unknown`.

`cargo_orthohelp::policy::rules::behaviour::check_behaviour(context, mode)` is
the entry point, and it is total: `PolicyMode::Off` returns an empty report
without evaluating any rule. Each `PolicyResult.location` is `null` because
agent context carries no source spans; keep the `message` self-contained
(command path plus the exact annotation to add).

Use `rstest` for schema unit tests. Add `rstest-bdd` behavioural scenarios and
end-to-end tests when a change affects observable CLI behaviour, generated
artefacts, persisted output, integration contracts, stdout, stderr, or exit
codes. Do not add Kani, Verus, or property-test tooling unless the change
introduces a substantive invariant across a range of inputs, states, orderings,
or transitions.

When adding metadata fields, record the legacy default beside the field
definition and cover the absent-field case in tests. Defaults must be explicit:
do not infer JSON support, mutation effect, interaction mode, exit classes,
pagination, profile support, capability provenance, delivery support, feedback
support, or execution-ledger support from command names or missing data. Apply
defaults in OrthoConfig readers, generators, or transforms; do not rely on JSON
Schema validation to mutate payloads.

Keep generated human documentation compatible unless a roadmap item approves a
versioned migration. The `cargo-orthohelp` `ir`, `man`, `ps`, `agent-context`,
and `all` formats, their accepted spellings, generated paths, and process
success/failure contract are externally visible behaviours. Add policy and JSON
status surfaces beside those formats rather than changing them.

Keep schema ownership aligned with ADR-0003. Localized human-documentation data
belongs in `ortho_config::docs`, compact reusable agent context belongs in
`ortho_config::agent_context`, and policy reports stay in
`cargo_orthohelp::policy` until a later ADR extracts a shared report model. Do
not introduce crate dependency cycles to share convenience helpers; move shared
contracts downward instead.

### Generating agent-context output

`cargo-orthohelp --format agent-context` reads the same bridge `DocMetadata` as
the human documentation generators and writes `<out>/agent-context.json`.
`cargo-orthohelp --format all` writes the same file beside IR, man-page, and
PowerShell artefacts. Keep the transform projective: it may copy or derive
compact command metadata from the bridge IR, but it must not inspect rendered
roff, PowerShell help, or localized IR output.

`--format agent-context` is the generator format. Downstream applications that
emit their own runtime payload expose `context --json` as defined by
[ADR-0007](adrs/adr-0007-downstream-context-command-naming.md).

Agent-context output is not locale-scoped. The transform resolves
`AgentCommand.summary` from one catalogue chosen by `summary_locale`: the first
parseable `--locale`, or the first parseable metadata locale when no `--locale`
is given; then `en-US`, then a discovered locale matching an earlier
candidate's language, then the embedded `en-US` defaults. It must not copy
localized long help, Fluent identifiers, roff fragments, or PowerShell wrapper
structures into `ortho_config::agent_context`. Selection emits `info` with
`locale` and `source`, and warns when the choice falls through from the first
preference or uses the embedded defaults; keep those events structured rather
than embedding prose in the document. A candidate counts only when the package
ships resources for it and the localizer builds. The chosen localizer is reused
for localized output only for its exact locale identifier and only when it was
built from package resources; the embedded-defaults fallback is summary-only
and must never mask a malformed catalogue during human-document generation.

#### Summary-locale selection internals

`cargo-orthohelp/src/summary_locale/` owns the selection policy. The general
locale resolver in `locale.rs` keeps its `--locale` and `--all-locales`
behaviour, and the Fluent adapter remains in `locale.rs`.

- `candidate.rs` defines the domain vocabulary: `SummaryLocaleSource`,
  `SummaryLocaleCandidate`, `SummaryLocaleSkip` and `SummaryLocaleSkipKind`,
  `InvalidSummaryLocale`, `SummaryPreferences`, `SummaryLocalizer`, and
  `SummarySelection`.
- `plan.rs` holds the pure policy. `summary_locale_preferences` orders the
  first parseable requested or metadata locale before `en-US`;
  `plan_same_language_candidates` matches any parseable discovered name by
  language, so script- and variant-bearing locales (`zh-Hans`, `ca-valencia`)
  are eligible and only an unparsable name is skipped. `unic-langid` accepts
  `_` as a separator, so `en_backup` and `en-backup` collapse to one candidate.
  `same_language_summary_locales` is the only fallible function there: it
  returns the discovery error rather than converting it into absence.
- `mod.rs` runs the resource loop and returns the typed outcome without
  logging. `diagnostics.rs` turns that outcome into the `info`, `warn`, and
  `debug` events emitted by `build_agent_context_localizer_if_requested` in
  `generation.rs`.
- `SummaryLocalizer::is_reusable_for` is the only gate for reusing the chosen
  localizer in localized output: it requires the exact locale and
  `has_package_resources`.

`locale.rs` splits `build_localizer` into resource loading and
`build_localizer_from_resources`, exposes `parse_locale` and
`pub(crate) discover_locale_dirs` to the summary policy, and resolves a locale
directory by exact name, then a case-insensitive match, then the parsed
identifier, so a canonical `en-GB` finds `locales/en-gb` or `locales/en_GB`.

`cli_test_support.rs` is test-only (`#[cfg(test)] mod cli_test_support;`). It
builds shared `Args` and `PackageSelection` values, owns temporary package
roots, and provides the thread-scoped tracing capture used by the warning
tests, recording each event's level and structured fields. It has no production
callers and needs no public API entry.

Represent positional inputs by leaving `AgentInput.long` absent. The adapter
detects a positional input from existing CLI metadata when
`cli.long.is_none() && cli.short.is_none() && cli.takes_value`. Do not add a new
`AgentInput` kind field unless a later ADR or roadmap item changes the schema
ownership decision.

Treat `AgentInput.default` as display-only. It is normalized for stable
goldens, but it is not executable or machine-parseable.

`AgentCommand` carries the declared behaviour surface populated by the bridge
from the documentation IR `behaviour` block:

- `interaction_mode` — `InteractionMode::Unknown` when undeclared;
- `mutation_effect` — `MutationEffect::Unknown` when undeclared;
- `bypass_flag` — `Option<String>`, explicit `null` when absent;
- `dry_run_flag` — `Option<String>`, explicit `null` when absent.

The bridge maps IR `InteractionKind`/`MutationKind` onto the agent-context
enums, copying `bypass` and `dry_run` verbatim. It never infers these values
from command names, verbs, or flags: absence stays `unknown`/`null` (design doc
§8.1). The derive-side keys and grammar are recorded in
[ADR-0010](adrs/adr-0010-behavioural-metadata-attribute-surface.md).

Evolve the schema through the compatibility policy in
[agent-native-cli-design.md](agent-native-cli-design.md) §8.2. Bump
`ORTHO_AGENT_CONTEXT_SCHEMA_VERSION` for breaking changes such as field
renames, enum wire-string changes, null-versus-omitted changes, required-field
changes, or `deny_unknown_fields`. Additive optional fields stay within the
same version, and consumers must ignore unknown fields.

Pin every schema change with the `ortho_config` wire snapshot and
variant-exhaustive enum tests. Add end-to-end `cargo-orthohelp` goldens by
using the existing multi-root fixture pattern: add a root type to
`tests/fixtures/orthohelp_fixture` and select it with `--root-type` rather than
creating a new workspace crate. Keep the 6.2.2 nested agent-context assertions
separate from the 6.1.2 roff, PowerShell, and IR nested-renderer assertions. Do
not duplicate a per-field schema table here; use the rustdoc for
`ortho_config::agent_context`, the §3.2 JSON example, and the committed wire
snapshot as the canonical field references.

Run `coderabbit review --agent` after major milestones that change schemas,
documentation contracts, or externally visible behaviour. Clear its concerns
before moving to the next milestone.

### Public API

The following functions form the stable agent-context surface for 6.2.2.

`cargo_orthohelp::agent_context`:

```rust
/// Convert bridge documentation IR into an `AgentContext` payload.
///
/// `package` is used to populate `AgentContext.package`.  Pass `None` for
/// `localizer` to omit command summaries; pass the selected summary
/// `Localizer` to include them.
#[must_use]
pub fn bridge_ir_to_agent_context(
    meta: &DocMetadata,
    package: &str,
    localizer: Option<&dyn Localizer>,
) -> AgentContext
```

`cargo_orthohelp::output`:

```rust
/// Serialise `payload` as pretty-printed JSON and write it atomically to
/// `<out_dir>/agent-context.json`.
///
/// Returns the path of the written file on success.  Fails with
/// `OrthohelpError::Io` for filesystem errors and `OrthohelpError::IrJson`
/// for serialisation failures.
pub fn write_agent_context(
    out_dir: &Utf8Path,
    payload: &AgentContext,
) -> Result<Utf8PathBuf, OrthohelpError>
```

`cargo_orthohelp::cli::OutputFormat`:

```rust
/// Emit a compact, non-localized agent-context JSON manifest.
/// Writes `<out_dir>/agent-context.json`.
AgentContext,
```

### Internal default-display normalizer

`cargo_orthohelp::agent_context::normalize_default_display` is a crate-internal
helper of the agent-context bridge, not part of the stable surface listed
above. It rewrites a displayed default value so Rust path separators render
consistently, removing whitespace around `::` outside quoted strings, character
literals, and raw strings, whose contents it copies verbatim. Whitespace inside
a literal is data, so only the surrounding path separator is normalized.

Ownership stays with the agent-context bridge: the bridge's input projection
(`agent_context::input`) calls it when populating `AgentInput.default`, and
nothing outside `cargo-orthohelp` may depend on it. The normalization is
display-only. `AgentInput.default` is not executable or machine-parseable, so a
consumer needing the original rendering must read the documentation IR rather
than this output. Keep the helper `pub(crate)`; exposing it publicly would make
a display detail of one bridge a compatibility promise, and widening it belongs
with a documented agent-context API decision, not a refactor.

### Consumer dependency tiers

[Agent-native CLI assistance design](agent-native-cli-design.md) §2.2 is the
authoritative source for the hard and soft ship-time dependency tiers that
apply to Weaver, Netsuke, and other downstream consumers. When changing a
hard-dependency capability, update §2.2 and the cited roadmap item in the same
change. When changing a soft-dependency capability, also record which roadmap
item any temporary local consumer adapter shadows, so its eventual replacement
can be tracked.

Run `coderabbit review --agent` after major milestones that change schemas,
documentation contracts, or externally visible behaviour. Clear its concerns
before moving to the next milestone.

## Agent-native architecture boundary

Agent-native CLI assistance is contract modelling work inside OrthoConfig, not
a transfer of downstream application execution into this repository. The
canonical contract and boundary document is
[Agent-native CLI assistance design](agent-native-cli-design.md).

Contributors should keep reusable command-contract policy in OrthoConfig:

- command, option, output, and workflow metadata;
- documentation IR, agent-context schema, and related versioning policy;
- generated human documentation and compact agent-facing context;
- vocabulary, structured-output, and bounded-list lint policy; and
- optional shared primitives for profiles, delivery targets, feedback stores,
  skill manifests, and execution-ledger metadata.

Downstream applications own the execution side of those contracts. Weaver,
Netsuke, or another consumer remains responsible for command execution, domain
side effects, sandboxing, safety policy, long-running job semantics, provider
routing, build graph behaviour, and application-specific persistence. If
OrthoConfig executes downstream commands or owns downstream side effects, stop
and revisit the boundary in the agent-native design.

### Skill-manifest validation internals

`cargo_orthohelp::skill_validation` is the reusable half of that boundary. Its
modules divide by one job each:

- `input` holds the supplied claims, the effective surface, and the typed
  `CommandSurfaceError` that rejects an ambiguous surface before any claim is
  read;
- `resolve::CommandIndex` builds the path lookup once per call;
- `validate::manifest_index` answers duplicate and ownership questions once per
  call;
- `validate` orchestrates the reference checks, and `validate::examples` the
  example checks;
- `policy_check` turns the 7.1 policy and the §5 glossary into advice;
- `surface` adapts an `AgentContext` plus an explicit `GlobalOption` list into
  an effective surface, inventing no inheritance; and
- `report` holds the finding, coverage, and status types plus the stable
  finding codes.

Four conventions are easy to break and expensive to debug:

1. **Declarations and invocations are different policy questions.** A
   declaration (`--color` in a command reference) asserts only that the option
   exists; it is silent when the name is a known concept. An invocation (an
   example's `--color always`) also asserts a value, so it is the only place
   value advice applies. `flag_name_advice` and `option_use_advice` keep that
   split; do not fold them back into one function.
2. **The effective surface is per command.** Never union a root command's
   options into its children. The surface is the consumer's statement of what
   each command accepts, and the tests pin the negative case.
3. **Global-option classification is supplied, never inferred.** Only
   `EffectiveOption::is_global` opens the glossary rules; a matching name on a
   domain command must stay silent in value advice. `from_agent_context` marks
   an option global only because the caller listed it in `GlobalOption`.
4. **One finding per offending claim.** A reference's flag and an example's
   option each produce at most one finding. The option checks chain —
   ownership, then reality — so an undeclared option is reported once and not
   re-reported as unaccepted.

Avoid `expect` and `unwrap` in these modules, including test-only helpers
outside a `#[test]` body; `support.rs` returns values instead. Test helpers
live in `support`, `tests`, `tests_bridge`, `tests_examples`, `tests_policy`,
`tests_policy_exceptions`, `tests_surface`, `proptests`, `proptests_controls`,
and `proptests_examples`; each module holds one facet, so a table that outgrows
the 400-line cap moves whole rather than losing cases. The property tests use
independent linear oracles rather than calling the validator's own index, and
`proptests_controls` holds the fixed-input mutation controls: a property that
compares two computations needs a case where a changed rule changes the
prediction, which a generated comparison alone cannot show. `tests_surface`
builds an `AgentContext` by hand, which pins the adapter but not the bridge, so
`tests_bridge` drives `bridge_ir_to_agent_context` and reuses the bridge's own
IR fixture builders rather than a second copy. Coverage counts extraction
(`examples_checked`) separately from binding (`examples_bound`), and
`ValidationStatus::Complete` requires the two to agree with no unsupported
examples.

The report is the only product of a validation run, so its queries are
`#[must_use]`: a caller who discards `is_complete` or `has_structural_findings`
has thrown the result away. Each public must-use function that matters this way
gets a `cargo-orthohelp/tests/ui/` case, as the policy evaluator and the IR
bridge already have, with its `.stderr` emitted by the compiler rather than
written by hand. `must_use_skill_validation` covers the three report queries,
the surface adapter, and the glossary lookup in one fixture, and
`skill_validation_public_api` compiles the consumer path that builds the input
from struct literals. `CommandPath` and `OptionName` are crate-private, so
their type-safety guarantee has no fixture: the guarantee is that the crate
compiles at all.

The consumer fixtures in `cargo-orthohelp/tests/fixtures/skills/` are ordinary
skill directories: one `SKILL.md` per skill, plus the `command-surface.json`
that a consumer would supply. They carry no Weaver or Netsuke semantics, so a
test states the contract instead of borrowing a domain. Add a fixture only for
a whole-document shape the current pair cannot express; input shapes belong to
the property suite.

## Profile layering (roadmap 9.1.1)

Profile support is opt-in at the struct level through the derive attribute
`#[ortho_config(profiles)]`. A struct that does not opt in keeps the four-tier
merge order, gains no `--profile` flag, and treats a `[profile.*]` table in a
shared file as an ordinary key rather than extracting it. The accepted design is
[ADR-0012](adrs/adr-0012-profile-selection-and-layering.md); the user-facing
view is the
[named profiles section](users-guide.md#switch-between-named-profiles) of the
users' guide.

Opted-in structs merge five tiers, lowest to highest: built-in defaults,
configuration files, the selected profile, environment variables, and CLI
flags. An explicit flag beats the profile even when the flag value equals the
built-in default: the generated CLI layer is sparse and contains only fields
whose clap value source marks them as explicit, so presence never depends on
comparing values.

Extraction runs over the *resolved file chain* — the first successful discovery
candidate plus its `extends` chain — not over every candidate the discovery
walk considered. Every file layer in that chain has its reserved `profile` root
key stripped, and one profile layer is produced for each file that defines the
selected profile, in chain order (base first). The environment layer has the
selector stripped too, and the generated flag is excluded from the serialized
CLI layer, so the selector never merges as an ordinary configuration value.
Subcommand loading uses a separate pipeline and ignores profiles; a `cmds` key
inside a profile body is rejected rather than silently ignored.

The merge API and the post-load surface divide as follows:

- `MergeProvenance::Profile` tags a profile layer's provenance;
- `MergeLayer::profile(value, path)` constructs one, and
  `MergeComposer::push_profile` pushes it after the file layers and before the
  environment layer;
- `extract_profile_layers` is the extraction and validation entry point,
  returning an `ExtractionOutcome` with `file_layers` and `profile_layers`;
- `ProfileLoadOutcome` is the post-load runtime type that reports the active
  selection, with `config()`, `into_config()`, and `selection()` accessors; and
- the generated profile entry points named below return a `ProfileLoadOutcome`.

Keep the [ADR-0007](adrs/adr-0007-downstream-context-command-naming.md)
static/runtime split: profile *support* is agent-context metadata and is
static, while the *active selection* is runtime-only and reported by
`ProfileLoadOutcome`. Selected-profile output is deliberately not part of the
static agent-context contract, which documents the mechanism rather than the
moment.

### Generated profile entry points

Opting in with `#[ortho_config(profiles)]` adds methods that an opted-in struct
does not otherwise have. They divide into a process-backed pair and an injected
pair, and the split matters: the process-backed methods read the live
environment, so a test that calls them cannot be hermetic, whereas the injected
methods take their environment from the caller.

The process-backed pair, generated on both the CLI struct and the config struct:

- `load_with_profile_from_iter(iter)` composes the five tiers from an argument
  iterator plus the live process environment. Both surfaces return the
  configuration type rather than the type that owns the method:
  `ProfileLoadOutcome<Config>` on the CLI struct, which performs the load, and
  `ProfileLoadOutcome<Self>` on the config struct, whose delegate returns
  whatever the CLI loader produced; and
- `load_with_profile()` is its convenience form over `std::env::args_os()`.

The injected pair, which mirror the source-aware loaders described under the
[environment access boundary](#environment-access-boundary):

- `load_with_profile_from_iter_with_sources(iter, discovery_source, merge_source)`
  is the hermetic counterpart of `load_with_profile_from_iter`; and
- `load_with_profile_with_sources(discovery_source, merge_source)` is the
  hermetic counterpart of `load_with_profile`.

The two sources are deliberately separate types, and the separation is a safety
property rather than an ergonomic detail. `discovery_source` is a
`SharedEnvSource` (`Arc<dyn EnvSource>`), which resolves a named variable only;
`merge_source` is a `SharedScanEnvSource` (`Arc<dyn ScanEnvSource>`), which can
enumerate everything the source holds. Discovery needs to look up a handful of
names — the configuration-path selector, the XDG base directories, the Windows
application-data variables, and the home directory fallback — while the
environment merge layer has to scan an application prefix. Typing the
capabilities apart means a lookup-only discovery source physically cannot
enumerate the merge environment, so a caller cannot accidentally hand the
discovery walk a scanner that sweeps unrelated process secrets into a layer. A
single `MapEnv` can back both roles by coercing two `Arc` clones, one to each
type. The `EnvSource` boundary itself is documented under the
[environment access boundary](#environment-access-boundary).

Opted-in structs also gain the primitive form
`compose_layers_with_selection_from_iter_with_sources(iter, discovery_source,
merge_source)`,
which returns the `LayerComposition` together with the resolved
`Vec<SelectedProfile>` instead of merging immediately. It is the primitive the
injected pair is built on: `load_with_profile_from_iter_with_sources` calls it
and maps `into_merge_result` over the composition. It is generated on the CLI
struct only; the config struct receives delegating wrappers instead. Both
structs also gain the injected `compose_layers_from_iter_with_sources`, which
the config struct delegates to the CLI struct.

The injected methods, and the compose helpers they build on, carry
`#[allow(dead_code, reason = "Generated method may not be used in all builds")]`
because a generated method can be unused in a consumer that never calls it;
the process-backed `load_with_profile_from_iter` and `load_with_profile` are
not annotated, since a consumer that opts into profiles is expected to call one
of them. See [issue #584](https://github.com/leynos/ortho-config/issues/584)
for the tracked follow-up that would replace that blanket allow.

Of the injected pair, only `load_with_profile_from_iter_with_sources` carries
the hooks itself; `load_with_profile_with_sources` is a thin delegation that
reaches them through the `from_iter` form. Those hooks label the event
`operation = profile_load`, `source = injected`, where the process-backed pair
emit `source = process`; the
[environment merge telemetry](#environment-merge-telemetry) section lists the
full closed vocabulary. Because the delegation supplies its own argument vector
from `std::env::args_os()` while taking the environment sources from the caller,
`load_with_profile_with_sources` is injected-labelled on the strength of its
*environment* sources alone — the argument vector is never injected.

## Profile field disclosure (roadmap 9.1.2)

An author classifies a field with `profile_field = "secret"` or
`profile_field = "reference_only"`. The contract is
[ADR-0026](adrs/adr-0026-profile-field-redaction.md) and the user-facing view is
[the users' guide](users-guide.md#keep-profile-values-out-of-generated-documentation).

`ortho_config::docs::profile_redaction` owns the single projection,
`DocMetadata::redacted_for_output`, and every consumer applies it at a public
boundary instead of repeating the rule: the derive projects emitted metadata,
the `cargo-orthohelp` pipeline projects deserialized IR, the generated bridge
projects before writing IR JSON, and the IR-to-agent-context bridge projects
before deriving records. A new renderer therefore needs no redaction code, and
adding a value-bearing slot to `FieldMetadata` means extending the projection,
the model, and the sentinel catalogue together.

Apply the projection once per public boundary, over the whole document that
boundary returns. `ir::localize_doc` is the pattern to follow: it projects its
argument at entry and recurses through a private function, because the
command-example rule is decided from the entire tree and a nested call would
clone and re-scan every subtree. A caller that already owns the document uses
`into_redacted_for_output`, which projects in place without the copy; the
derive and the binary's pipeline entry do this. A boundary that returns several
documents at once uses `redacted_group_for_output`, which decides the
command-example rule over the group; the generated `OrthoConfigSubcommandDocs`
methods do this, because a variant is composed through the child's public
`OrthoConfigDocs` method and a handwritten child may answer with unprojected
metadata. The projection is idempotent, so a boundary may still apply it to
input it did not project itself. Derived metadata composes boundaries: each
generated `OrthoConfigDocs` and `OrthoConfigSubcommandDocs` method projects its
own subtree or group, and a parent embeds the projected children. That costs
one decision-and-projection pass per boundary rather than per node, which
`derived_deep_chain_projects_once_per_boundary` in
`ortho_config/src/docs/profile_redaction/derive_tests.rs` pins. The selector's
group pass then re-walks every member of the group it returns: the scan that
decides the command-example rule stops at the first protected member, but the
projection pass visits all of them, clearing protected value slots and applying
the group decision. A member a child boundary already projected keeps its own
projected slots, because the projection is idempotent, but it is **not** exempt
from the group decision: a clean member keeps its command examples under its
own single-document projection and loses them here when any sibling is
protected. `protected_sibling_suppresses_the_plain_command_examples` in
`ortho_config/tests/subcommand_docs.rs` pins exactly that case. The re-walk is
therefore deliberate rather than redundant: a selector member produced by a
child boundary is traversed twice in the composed tree, and the traversal-count
regression counts both passes.

### Agent context

The declaration carries the protected-field view in two private metadata
fields, set only through validating builders:

- `with_redaction(records)` attaches one `ProfileFieldRedaction` per protected
  field and canonicalizes their order by `(command_path, field_name)`. The
  record carries the tokenized command path, the emitted field name, the
  optional existing file key spelling, and the exposure label; it carries no
  value. A repeated identity is rejected with
  `OrthoError::DuplicateProfileRedaction` rather than resolved arbitrarily, and
  records attached to an unsupported declaration are rejected with
  `OrthoError::ProfileMetadataOnUnsupported`.
- `with_available_names(names)` attaches the consumer's catalogue of validated
  `ProfileName` values, sorted and deduplicated. The catalogue holds names
  only: a profile body must never be added to it. Supplying a catalogue does
  not opt an application into profiles, so an unsupported declaration ignores
  the call instead of failing it.

`redaction()` and `available_names()` are the read-only accessors. Both lists
are omitted from the wire when empty, so the unsupported
`{ "supported": false }` shape stays byte-identical, and serialization refuses
a declaration whose public `supported` flag was cleared after metadata was
attached. Deserialization runs the same validation, so a hand-edited document
cannot smuggle records onto an unsupported declaration or repeat an identity.

The `cargo-orthohelp` bridge derives the records from the *projected* metadata,
never from the raw tree, so the redaction list and the redacted command
metadata describe the same disclosure boundary. Keep that ordering when the
bridge is restructured.

### Cache invalidation

`cargo-orthohelp/src/cache.rs` folds the literal salt `profile-redaction-v1`
into every cache key. Change the set of slots the projection removes in the
same commit as bumping `DISCLOSURE_POLICY_VERSION`; an entry produced under the
old policy then misses instead of being reused with a raw value still in it.
`cache_key_hash_matches_the_documented_vector` pins the digest of a fixture
key, so deleting the salt or its separator fails the test; a change-detection
test alone would keep passing because it only compares two computed hashes.

### Redaction assertions

The disclosure suites assert in both directions: a protected literal is absent
*and* a public sibling is present, so an artefact that failed to render cannot
pass by being empty.
`cargo-orthohelp/tests/fixtures/profile_redaction_sentinels.rs` is the shared
catalogue of value-bearing literals, and the behavioural, golden, and contract
suites all scan it; add a fixture literal there first, then the suite that
consumes it. The fixture crate's own `redaction` module must keep each sentinel
out of public descriptions, because a literal that also appears in help text
makes an absence assertion ambiguous.

Run the focused suites with:

```bash
cargo test -p ortho_config --lib profile_redaction
cargo test -p cargo-orthohelp --lib cache_key
cargo test -p cargo-orthohelp --test rstest_bdd profile_redaction
cargo test -p cargo-orthohelp --test golden_tests redaction
cargo test -p cargo-orthohelp --test agent_context_contract redaction
```

A redaction assertion is evidence only if it fails when the projection is
disabled. Seed a fault by retaining a protected default, confirm that the
behavioural, golden, and contract suites fail, then restore the source byte for
byte and rerun. `cargo test --test <target>` does not rebuild the
`cargo-orthohelp` binary, so rebuild it explicitly before trusting a seeded
fault that a spawned process is supposed to observe.

## Behavioural test layout

Behavioural suites live in crate-local integration test targets. The repository
layout guide records the current target and feature-file inventory.

The `ortho_config` BDD target is rooted at `tests/rstest_bdd.rs`; it declares
the shared `tests/fixtures/` module and the `tests/rstest_bdd_support/` module
with conventional `mod` declarations. `cargo-orthohelp` also uses a top-level
`tests/rstest_bdd.rs` entry point and keeps its BDD modules under
`tests/rstest_bdd_support/`. Keep the PowerShell golden-test fixture at
`cargo-orthohelp/tests/golden/powershell_fixture.rs` with the golden tests that
consume it.

Step definitions use `rstest-bdd` macros (`#[given]`, `#[when]`, `#[then]`) and
consume `rstest` fixtures. Scenario-local mutable state is modelled with
fixtures and `Slot<T>` values inside `#[derive(ScenarioState)]` structs.
Cross-scenario mutable sharing is forbidden; use `#[once]` only for expensive,
effectively read-only infrastructure.

Keep richer fixture families isolated. For example, `NestedDocsConfig` and
`NestedDocsContext` back `docs_ir_nested.feature`, and their steps live in a
fixture-specific module rather than expanding unrelated step files. Likewise,
`CargoContext` and its `#[fixture]` provider plus the `cargo` steps live in
`tests/rstest_bdd_support/behaviour/steps/cargo_steps.rs`, backing
`cargo_entry_point.feature` (scenarios: Cargo dispatch parses the inner
options; bare invocation without the injected token is rejected), also isolated
in a fixture-specific steps module. Future contributors should extend the
existing fixture families rather than duplicate them.

### Policy configuration test layout

Agent-native policy configuration (roadmap 7.1.1) follows the same layout. The
canonical vocabulary is a single source of truth in
`cargo-orthohelp/src/policy/vocabulary/mod.rs` (Decision D2); the agent-context
verb mapper currently imports its constants, so that consumer cannot drift. The
unimplemented 7.1.2 lint rules do not import them yet. Assertions in new policy
tests split by crate: `assert!`-style boolean checks in `cargo-orthohelp`, and
matcher- or collection-shaped checks in `ortho_config` agent-context tests
(Decision D8).

The human-facing global-option glossary is a second table with one owner,
`cargo-orthohelp/src/policy/vocabulary/global_options.rs`. Each entry pairs a
concept with its canonical long name, the values it accepts, and the legacy
spellings that should be reported. `skill_validation::policy_check` is its
current consumer: it turns a resolved flag or option use into advice naming the
canonical spelling. Add a new canonical option, accepted value, or near miss in
that table only; consumers look concepts up rather than restating them.

Fixtures: `tests/fixtures/orthohelp_policy_warn_fixture/` (mode `warn`, one
redundant exception, one scoped exception) and
`tests/fixtures/orthohelp_policy_deny_fixture/` (mode `deny`, one malformed
exception) back the policy golden and behavioural suites; `orthohelp_fixture`
keeps no policy table and serves the "off by default" scenario (Decision D10).
`tests/fixtures/orthohelp_policy_adoption_fixture/` omits `root_type` and the
`ortho_config` dependency so the check-first pipeline (Decision D11) stays
covered for packages still adopting the toolchain. The CLI-level policy
behaviour is exercised end-to-end by
`cargo-orthohelp/tests/features/orthohelp_policy.feature` with steps in
`cargo-orthohelp/tests/rstest_bdd_support/behaviour/steps_policy.rs`, and the
report wire format is snapshotted in
`cargo-orthohelp/tests/golden/policy_report_tests.rs`.

The policy boundary keeps `PolicyConfig` and `evaluate` as pure domain code.
`run_policy_check` performs the check early, before generation, and writes the
machine-readable report through `output::write_policy_report`, which uses an
atomic artefact write. `apply_policy_to_context` maps the configured policy to
agent context while deliberately excluding exception reasons. The CLI exposes
`--check-agent-native` and the `--policy-mode <off|warn|deny>` report override;
the latter requires the check flag. The fixture layout above remains the
canonical policy coverage, and `googletest` plus `pretty_assertions` are
`cargo-orthohelp` development dependencies used by those tests.

The stdout writers `output::write_agent_context_stdout` and
`output::write_policy_report_stdout` serialize one compact JSON document,
append a newline, then write and flush the locked stdout handle. Keep tracing
on stderr: stdout is a machine-readable channel and must not contain
diagnostics. The policy check writes and emits its report before deciding
whether generation may continue. With `--check-agent-native` alone, it returns
after the report; with an explicit generator format, a successful check
proceeds to generation. That generation writes `agent-context.json` for
`agent-context` and `all`, but suppresses AgentContext JSON on stdout whenever
policy checking is enabled. A deny-mode finding fails after the report is
retained and emitted, before any generator artefacts are created.

### Policy rule API testing

The behaviour and structured-output rules are library APIs over a compiled
agent context, so they are tested at three levels rather than through
`--check-agent-native`.

- Finite tables. `cargo-orthohelp/src/policy/rules/output_tests.rs` enumerates
  every (JSON support, stdout purpose, enforcement mode) combination and
  derives the expected verdict from the written specification, not from the
  production predicate. Additional cases vary `stderr_diagnostics` and
  `exit_classes` to show unrelated declarations cannot change the verdict. Keep
  that expected column independent when adding cases.
- Sampled properties. `output_proptests.rs` generates command vectors of length
  0–64 and checks additivity, permutation invariance for distinct paths, stable
  ties for equal paths, and an unchanged input context.
- Executable specification. `tests/features/structured_output.feature`, with
  steps in `tests/rstest_bdd_support/output_policy.rs`, builds a context in
  process, calls `check_output`, and asserts stable machine fields. Each
  scenario declares one command in one mode, which keeps the
  `OutputPolicyState` fixture free of cross-scenario sharing.

Red–green evidence matters as much as coverage here. Before implementing the
predicate, confirm the table fails for the missing capability, and demonstrate
at least one negative control — omit undeclared JSON support, or duplicate a
finding — so the suite is known not to be vacuous.

Process-level contracts live beside these unit suites and must pin the exact
status, not merely success or failure. `tests/cli_dispatch.rs` pins `0`, `1`,
and `2` for help, runtime failure, and Clap rejection; `policy_report_contract`
pins `0` for a completed report and `1` for denial; `documented_command.rs`
pins the same numbers against the commands the users' guide prints, including
that a denied check still writes and streams its report.

These obligations are finite or sampled. No unbounded invariant is claimed for
the metadata transport or the one predicate, so the repository selects no Kani
or Verus proof here; the production-proof inventory in this guide records the
proofs that do exist. Revisit that selection only if a new unbounded semantic
invariant appears, and revise the ExecPlan before writing a proof.

### Integration test targets

`ortho_config` also carries plain `rstest` integration suites that are distinct
from the behavioural (`rstest-bdd`) suites above. Each directory-style suite
needs its own `[[test]]` stanza in the crate manifest; a suite without a stanza
is not compiled or run by Cargo. The repository-layout guide records the
current suite and module inventory.

Run either suite on its own for focused debugging:

```bash
cargo test -p ortho_config --test <target>
```

### Public documentation examples

The documentation-example registry covers both the root and `cargo-orthohelp`
READMEs, `docs/users-guide.md`, `docs/cargo-orthohelp-api-guide.md`,
`docs/v0-10-0-migration-guide.md`, and `docs/v0-12-0-migration-guide.md`. Give
every fenced block in a registered document a unique `tested-example` marker on
the preceding line. The documentation-example test support owns parsing and
lookup for these examples. Its callers are documentation integration tests.

The loader is shared by the documentation integration-test targets. Each target
loads and parses the documents once, then borrows examples from its cached
registry. The cache is immutable and has no reset operation within an
integration-test process. Tests that need fresh input should call the pure
parser with owned text or use a separate integration-test target. Keep the
loader's scope limited to loading exact fence bodies, rejecting unmarked or
malformed fences, and querying stable identifiers. Put scenario policy in the
test target that consumes it: compile and run Rust, parse data formats, execute
documented commands, and compare observable output. Do not copy a fence into a
fixture because the copied text can pass after the published example has
drifted. Identifiers use a closed filename-safe grammar: start with a lowercase
ASCII letter, then use lowercase ASCII letters, digits, or single hyphens. The
parser and temporary workspace both enforce this boundary before constructing
paths.

The documentation-example workspace helper owns temporary Cargo package
assembly for Rust examples. Reuse it only from documentation tests that compile
an exact fence body. A workspace has one owner: operations that add, build,
run, or write require an exclusive mutable borrow. Concurrent scenarios must
create an independent workspace per thread rather than share one workspace. The
helper may add the dependencies needed to compile a published example, but it
must not rewrite that source. Workspace setup copies the repository's
`Cargo.lock`, when present, into the private example workspace to reuse its
dependency versions without editing the parent lockfile. This helper belongs to
the documentation layout and is separate from production bridge seeding. Keep
the expected identifier registry closed so adding an example without choosing
its behavioural contract fails a test.

`ExampleWorkspace::from_recipe` builds a package from a published dependency
recipe instead of the generated manifest. `layout::recipe_manifest` parses the
recipe's TOML fence and substitutes only the `ortho_config` requirement: it
keeps the published version requirement and gains a path to this checkout, so
the recipe's own package metadata and dependency settings are what the build
exercises. An empty `[workspace]` table keeps the package out of the repository
workspace. The recipe path changes only the generated manifest, never the
published source.

The documentation-example Cargo runner owns isolated Cargo process setup for
these documentation tests; reuse it only when executing a documented Cargo
workflow with caller-owned temporary state. The build-tool environment is a
closed allow-list, separate from the narrower environment used by documented
applications. It retains the configured Cargo home and shared package cache,
Rust toolchain, compiler and documentation wrappers, applicable wrapper
settings, build-job limits, warning flags, and platform paths. It also forwards
`RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_LLVM_COV`, and the LLVM
profile-output controls unchanged, so a nested build reuses the parent's
compiler flags and dependency fingerprints instead of compiling a second,
instrumentation-free copy. Those variables are therefore not sanitized:
rewriting them would split the fingerprint and defeat the shared cache.

The allow-list is closed: unlisted application variables do not cross it.
Target-specific forwarding is limited to
`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER`. Proxy and registry settings come
from Cargo's project and home configuration, including configured credentials;
the documentation-test environment forwards no proxy or registry environment
variable. Registry tokens, `SSH_AUTH_SOCK`, `ACTIONS_RUNTIME_TOKEN`, cache
credentials, application secrets, and other unlisted variables do not cross
this boundary. The non-secret `SCCACHE_GHA_ENABLED` cache-mode setting is
preserved. Documented binaries receive only the non-sensitive Windows runtime
variables, LLVM profile-output controls, deterministic home directories, and
deliberate scenario overrides named by the workspace policy. Do not clear or
relocate the shared Cargo cache to make a test pass.

Documentation Rust examples use Cargo's resolved parent target for compiler
artefacts. Their separate ownership state and OS-level lock live under
`<parent-target>/documentation-examples/v2`; this is not another Cargo target.
The shared test-only `BuildState` module handles metadata discovery, lock
ownership, and the recovery marker for both Rust-example builds and the CLI
documentation integration test. The Rust-example build helper additionally
parses compiler-reported Cargo JSON paths and snapshots those executables into
private workspaces. This protects same-named binaries across separate test
processes; a process-local mutex is insufficient. Cargo 1.89 released its
profile build lock before running tests in the observed workflow. A regression
test checks this lock-order contract; it can report an inconclusive result when
another Cargo process owns the profile lock.

The CLI integration test lives in the `cargo-orthohelp` package and snapshots
the executable path Cargo supplies through `CARGO_BIN_EXE_cargo-orthohelp` into
a private run directory. It does not rebuild that CLI executable from Cargo
JSON while another test might be using it. The test then runs the documented
Cargo external-subcommand flow; its generated bridge is built and snapshotted
by the production bridge helper. Keep manifests, source inputs, run
directories, and copied executables private to their owner. A successful
operation requires confirmation that the owned process tree has completed and
its output streams have drained; root exit and pipe EOF alone do not establish
that descendants have stopped. If that completion cannot be confirmed within
the cleanup deadline, fail the operation and retain any cache ownership marker
for owner recovery.

A direct Cargo build error from the subprocess runner retains its marker even
when OS-tree cleanup completes: an externally admitted compiler may outlive the
cancelled Cargo process, so its lifetime is unconfirmed. A fully observed Cargo
nonzero exit and preparation or snapshot errors keep the existing cleanup path;
remove the marker only after owned-process completion is confirmed. An opaque
nested CLI callback error retains its marker because internal capture pipes
hide compiler writer lifetime from the outer runner. Never clear an unconfirmed
marker automatically or terminate an unrelated process.

During `cargo llvm-cov`, `show-env` exports its selected target as
`CARGO_LLVM_COV_TARGET_DIR`, not `CARGO_TARGET_DIR`. Metadata discovery
promotes that value to `CARGO_TARGET_DIR`, so it resolves the instrumented
parent target instead of silently selecting a cold default target. Otherwise
metadata follows the caller's Cargo target configuration. Nested Cargo builds
preserve coverage flags and LLVM profile-output variables, while omitting the
coverage CLI from `RUSTC_WRAPPER`; configured Cargo wrappers and warning policy
remain active. Regression cases cover target precedence, wrapper selection, and
secret exclusion.

Keep fallible host-tool discovery and environment preparation at the runner
boundary; command construction consumes prepared values without starting
subprocesses or writing files. The process runner is test infrastructure for
these documentation tests only: route Cargo, host-tool, and documented-binary
commands through it, while command construction and exit-status policy remain
with their existing owners. Its build, execution, discovery, and cleanup
policies use one monotonic overall scenario deadline, keep per-stream capture
to 1 MiB while continuing to drain output, and report truncation and
unavailable evidence on failure. Output activity does not extend a deadline.
The runner must prove that owned descendants have completed before it reports
success, on every supported platform. The mechanism is platform-specific; the
contract is not. This ownership applies only to test subprocesses and must not
terminate unrelated processes or shared cache services.

The shared process-tree owners and cancellable pipe readers live in
`test_helpers/src/process/`. Crates whose package boundaries permit the helper
dependency use `ortho_config_test_helpers::process`: call `run_with_deadline`
for one bounded command and `run_with_deadline_until` when an enclosing test
sequence supplies a deadline. The `ortho_l10n` boundary fixture keeps its own
implementation in `tests/boundary/fixture_cargo/process.rs`: its calls are
already bounded by a scenario-wide budget and a process-wide serialization lock
that the shared runner does not model, and `ortho_l10n` bans the workspace
test-helper package in its resolved graph and packaged manifest. Do not weaken
that boundary or copy the process implementation elsewhere.

The shared runner keeps every captured byte, because its callers report Cargo
and compiler diagnostics in full; both streams are drained concurrently, so a
full pipe never blocks the child, and the test process's memory grows with what
the child writes. A caller that starts a child with unbounded output owns that
bound. The documentation-example runner keeps its own diagnostics policy, so
its per-stream capture stays capped at 1 MiB and reports truncation; the two
policies are deliberate, and neither may be described as the other.

Callers retain ownership of command construction, environment policy, any
serialization lock, and interpretation of the returned status and output. Use
the lower-level reader or platform tree modules only when a specialized test
runner needs its own diagnostics or capture policy; do not add another
process-group, Job Object, or blocking pipe-reader implementation to a package.
These helpers are for tests and must not be used by production code.

The runner's own failure branches are tested against real children, and the
deadline cases assert the child's fate rather than only the message: a runner
that reported a timeout and then left the child running would satisfy a
message-only assertion. Each case gives its child a survival marker — the child
writes a file only after it has outlived its budget, the case waits past that
point, and the case asserts no marker appeared. The marker covers the owned
group rather than the root alone, so killing only the root while a descendant
slept on is caught. A pid probe on the root would miss that case, and would
also depend on whether the shell `exec`s the sleep or forks it, so prefer the
marker. The detached-writer case needs `setsid`; it probes for the executable
and skips where it is absent, because `setsid` is not POSIX and a `cfg(unix)`
target does not imply it.

Documentation example scenarios start a fixed 956-second monotonic envelope
inside their 960-second nextest override, reserving two two-second cleanup
allowances. Individual build, execution, and discovery operations have 956, 60,
and 30-second caps, each further limited by the scenario time remaining. The
`cargo-orthohelp` BDD target uses the same 956-second operation envelope. A
local direct-Cargo run reached its 595.791-second build deadline with only
repeated Cargo package-cache lock messages and no compiler-progress evidence.
The 956-second envelope is 1.60 times that observed lower bound. Its deadline
counts cache and compiler-admission waits without estimating or subtracting
them, and preserves two seconds for child cleanup and two for test reporting.
Output does not reset either deadline. The workflow contract checks this
ordering against nextest's configured 2,300-second whole-run limit, the
3,300-second Cargo watchdog, and the enclosing job ceiling. See
[Test timeouts](#test-timeouts-the-tiers-this-repository-sets) and
`documentation_budget_test.py`.

Shared Cargo-runner and process-runner regressions live in the owning
`documentation_examples_rust_tests` target. Other callers use runtime-only
wrappers, so the same child-process probes do not run again in each integration
binary. Build-heavy Rust documentation tests share a named in-process serial
lock, and the matching nextest binaries share one test group. This prevents a
test from spending its scenario deadline waiting behind another test that owns
the same build-and-snapshot lock. The independent-workspace regression still
performs its two workspace operations concurrently inside one test.

Nested Cargo commands discover the configured target directory with
`cargo metadata` and reuse that target and Cargo's default shared package
cache. Documentation workspaces keep their source, manifest, run files, and
executable snapshots in private directories; a sidecar `fs4` lock protects
build-and-snapshot ownership across processes. The BDD scenarios use a separate
filesystem lease under the selected target while reading and updating their
shared bridge cache. The identifier-artefact test owns a private target nested
under the configured workspace target, so `cargo clean -p` cannot remove
workspace test executables. That directory has a fixed name rather than a
per-run temporary one, and only the phases that must force a rebuild start with
`cargo clean -p orthohelp_fixture`: the first, opt-in and forced-rebuild builds
do, while the warm-build phase deliberately does not, because its contract is
that an ordinary warm build leaves the emitted artefact alone. After a clean,
the fixture and its build script are rebuilt and report their output directory,
while the dependency build beneath them is reused between runs; the final
forced rebuild asserts that Cargo reports fresh dependency units and recompiles
only the fixture package. A per-run target rebuilt `ortho_config`, its macros,
Clap and Serde from cold on every invocation, so all four phases paid a full
dependency build. That recurring cost is what the fixed target removes, but it
does not by itself attribute an earlier deadline exhaustion: the failing run
discarded the child's output, the test compiles with `--all-features` while the
fixture builds with its own default features, and both share Cargo's package
cache, so dependency reuse was already available. What the retained tail now
distinguishes is a nested build waiting for compile admission from one that has
hung. Under saturated admission even a single cold dependency build can outlast
the envelope; the fixed target makes that cold phase pay once rather than once
per phase. The fixture still uses Cargo's default shared package cache. Cargo
retains compiler wrappers, job limits, warning enforcement, coverage settings,
and allow-listed native build inputs. Application secrets and arbitrary
application variables are excluded. Run-file paths must contain normal relative
components only.

Because the target is fixed, it is shared state. nextest's `boundary_packaging`
group and the test's `#[serial]` attribute coordinate tests inside one runner,
but neither excludes a second test process on the same checkout. The identifier
test therefore holds an exclusive operating-system file lease (a loop over
`File::try_lock`) inside the private target from discovery until the fixture is
dropped, so another process's `cargo clean -p orthohelp_fixture` cannot
interleave with this test's build or artefact read. Discovery itself only reads
workspace metadata and is safe to run while another process holds the lease.
The wait is bounded by the same scenario envelope the build uses, captured
before discovery rather than after the wait: metadata, the wait and every build
share the one per-test allowance nextest grants. Discovery's own 30-second cap
is charged to that envelope too, so the two phases cannot add up past nextest's
ceiling. A target held by another runner therefore produces a diagnostic naming
the lease rather than consuming the allowance and leaving nextest to kill the
test without saying which wait it was in. A two-process regression drives a
second copy of the test binary: it proves the second process blocks on a held
lease, sees the first process's artefact intact, and rebuilds it after the
lease is released.

`ORTHO_CONFIG_FIXTURE_TELEMETRY` names a file to which each fixture build phase
appends one record. The sink is inert unless the variable is set, so an
ordinary test run writes nothing. The path must name a file: a path with no
file name, such as `/`, is refused at the boundary, and the file name must be
UTF-8. The parent directory must already exist because it is opened as a
capability; a relative name resolves against the process working directory.
Records are appended, one line per build phase, in the form
`at_ms=<unix milliseconds> emit=<true|false>` followed by the counts
`fresh=<n>, rebuilt=<n>, rebuilt_fixture=<n>`, then `admission_lines=<n>` and
`package_cache_lines=<n>`. `admission_lines` counts the build's stderr lines
containing `[build-limits]`; `package_cache_lines` counts lines containing
`waiting for file lock`. A clock failure is reported to the caller rather than
recorded as zero, so a phase is never stamped `at_ms=0` without saying so. The
environment is read once at the test boundary and the sink is passed explicitly
to the build, so the record format and the clock can be driven directly by a
regression.

The contracts are split across integration-test targets by concern, following
the layout used in Netsuke:

- `documentation_examples_tests.rs` owns the closed identifier registry, the
  packaging contract for the README, and static contracts for data fences such
  as configuration files, JSON documents, and command spellings;
- `documentation_installation_tests.rs` owns installation and upgrade
  manifests. It sweeps every TOML fence that depends on `ortho_config` and
  requires the version to equal `CARGO_PKG_VERSION`. The
  `scripts/bump_version.py` helper delegates the version and documentation
  rewrites to `lading bump`, keeping the README and user's guide in step. The
  `[bump.documentation]` globs in `lading.toml` also name
  `ortho_l10n/README.md`, which is a doctest target of `ortho_l10n`. The
  `MIGRATION_GUIDES` list excludes guides whose version snippets describe a
  fixed upgrade path. The parameterized cases check the before and after
  versions while preserving features, including the
  `migration-v0-12-dependencies-before` and
  `migration-v0-12-dependencies-after` examples. The same target checks that
  the documented source install selects the bridge-cache `metrics` feature;
- `documentation_examples_rust_tests.rs` compiles every Rust fence into one
  temporary workspace and runs it. Examples whose contract is their output for
  fixed arguments belong in the table in
  `documentation_examples/simple_runs.rs`; examples that need fixture files,
  environment overrides, or transcripts belong in a feature-named flow module
  such as `guide_flows.rs`, `migration_flows.rs`, `cargo_flows.rs`, or
  `cargo_derive.rs`. The derive template module compiles each published fence as
  `cargo-demo` and probes both invocation forms, help output, rejected forms,
  and the recipe-backed build; and
- `cargo-orthohelp/tests/documented_command.rs` runs the documented
  `cargo orthohelp` command flows against workspace packages, using the
  executable Cargo has already built for the package, and checks the artefacts
  and streams they produce. The command text itself is pinned by the static
  contracts, so the executed flags and the published flags cannot drift apart.

A console transcript is tested in two halves: assert the exact published text,
then run the binary under the conditions each command line names and compare
the output with the lines that follow it. Placeholder package names in command
examples, such as `my-cli`, are mapped onto workspace fixture packages whose
manifests carry the documented configuration.

The first-run flow in `documentation_examples/rust_flows.rs` checks port
precedence using a file-only baseline, then `ACME_PORT`, then an explicit
`--port`. The same module checks that the missing-values example exits with
status 2 and empty stdout, with stderr matching `guide-missing-values-output`
exactly.

The `ortho_config` crate publishes the repository README itself: its manifest
sets `readme = "../README.md"`, and `cargo package` copies that file into the
crate root. Do not add `ortho_config/README.md`; it would collide with the
copied file and reintroduce a second README to keep in step. Because crates.io
and docs.rs render the README away from the repository, every link in it must
be absolute, which `repository_readme_links_are_absolute` enforces.

### Production bridge build ownership

The production bridge used by `cargo-orthohelp` has a separate build helper
from the documentation-test workspace helper. The stable IR cache entry stays
under `target/orthohelp/<hash>/`; each invocation writes its generated
manifest, bridge source, a private copy of the selected workspace's
`Cargo.lock` when present, and its executable snapshot into a temporary
directory under that entry. Cargo builds into the selected package's
Cargo-resolved target. This reuses compiler output across cache keys without
sharing mutable bridge inputs or running a binary from an artefact path that
another build can overwrite.

The production helper is scoped to bridge compilation. It uses an `fs4`
operating-system file lock in Cargo's selected target directory across the
JSON-reported build, its copy into the private run directory, and cleanup of
the generated binary outputs. The generated manifest selects a target name
derived from the package root and private invocation directory, so an ordinary
workspace binary named `orthohelp_bridge` cannot replace the reported
executable after Cargo releases its own target lock. Once the private snapshot
succeeds, the helper removes only Cargo-reported files whose names belong to
that generated binary. Missing files are accepted; other cleanup failures are
logged without invalidating the snapshot. Dependencies and the shared Cargo
cache remain under Cargo's ownership. The generated IR cache path and its
atomic, idempotent publication remain unchanged. Cargo's configured wrappers,
job limits, warning flags, and coverage settings remain active. The helper does
not rewrite Rust flags or relocate the default shared Cargo cache. Its Cargo
JSON reader retains at most 1 MiB of rendered diagnostics; `run_cargo` forwards
that bounded output to the supervising CLI after draining the stream and marks
truncation explicitly. The nested build asks for Cargo's plain `json` message
format, so rustc's rendered diagnostics travel in that bounded stream rather
than through inherited stderr. The build environment is an explicit allow-list,
and three families of Cargo setting are also recognized structurally rather
than by name: target-specific `LINKER` and `RUSTFLAGS` settings, and registry
`INDEX` locations. Proxy endpoints and registry indexes cross only when their
values contain no user information, query, or fragment, because a URL can carry
credentials that a name check cannot see. An omitted value is reported by
variable name, never by value. See the
[cargo-orthohelp bridge design][bridge-build-ownership] for the ownership and
data-flow details.

[bridge-build-ownership]:
  cargo-orthohelp-design.md#633-bridge-build-ownership-and-recovery

The lock is not a recovery signal. The fail-closed marker is
`<selected-target>/orthohelp-bridge-build.in-progress`. If an interruption
leaves it behind, confirm no Cargo, rustc, or wrapper-managed build process is
still using that target before removing only the marker file and rerunning the
command. Let healthy compiler admission and Cargo lock waits complete; do not
infer that a build has stopped from a queued wrapper alone. The bridge helper
must not clear an unconfirmed marker, kill unrelated processes, remove the
shared cache, or restart a cache service. The existing nextest serialization
groups remain until their shared-state assumptions are independently disproven.

#### Windows nested Cargo builds

The bridge performs a nested Cargo build, so a Windows developer or CI runner
needs a discoverable MSVC toolchain and Windows SDK before any gate that
compiles Rust. The hosted `build-test (windows)` lane performs this setup in
its "Configure MSVC for nested Cargo builds" step; reproduce the equivalent
environment locally.

Prerequisites are Visual Studio with the **Desktop development with C++**
workload and the x64 compiler tools. Discovery uses `vswhere`, which hosted
runners ship at
`${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe`,
filtered on `Microsoft.VisualStudio.Component.VC.Tools.x86.x64`.

`VsDevCmd.bat -arch=x64 -host_arch=x64` configures the x64 toolchain by setting
environment variables in the process that runs it; it does not print those
values for a parent PowerShell or Bash shell to export. Keep that process in
the ancestry of the build instead. The simplest route is to open an **x64
Native Tools Command Prompt** for the installed Visual Studio and run the gates
from it, so every gate inherits the `INCLUDE`, `LIB`, `LIBPATH`, and SDK
variables the script set.

A shell that cannot inherit them, such as the Bash coverage step the hosted
lane runs, has to read them back from a child `cmd.exe` that calls the script
and then lists its environment:

```powershell
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$installation = & $vswhere -latest -products '*' `
  -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
  -property installationPath | Select-Object -First 1
$env:MSVC_VSDEVCMD = Join-Path $installation 'Common7\Tools\VsDevCmd.bat'
$environment = & $env:COMSPEC /d /s /c `
  'call "%MSVC_VSDEVCMD%" -arch=x64 -host_arch=x64 >nul && set'
```

`>nul` hides the script's banner so only the resulting `NAME=value` lines
remain, and `set` with no arguments prints every variable the child now holds.
Import only the toolchain names the gates need — `INCLUDE`, `LIB`, `LIBPATH`,
`VCINSTALLDIR`, `VSINSTALLDIR`, `VSCMD_ARG_TGT_ARCH`, `WindowsSdkDir`, and
`WindowsSDKVersion` — rather than the whole environment, which also carries
application credentials.

Two checks make the setup fail closed rather than produce a confusing linker
error later. `LIB` must be present, and at least one directory on it must
contain `kernel32.lib`, which proves the Windows SDK search path resolved. The
x64 `link.exe` found under `VC\Tools\MSVC\**\bin\Hostx64\x64` is then placed on
`PATH`, and its full path is exported as
`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` so the nested build selects it
rather than whatever `PATH` resolves first.

That ordering matters: the coverage action runs under Bash, and Git's
`/usr/bin` precedes Visual Studio on `PATH`. Configure MSVC before coverage or
any other step that builds Rust, or the nested bridge build links against the
wrong tools. The setup is a CI and local-development requirement only; it does
not change the production allow-list beyond the linker variable already
documented above.

### Python docstring examples

The helper scripts under `scripts/` carry NumPy-style `Examples` sections, and
those examples are executed rather than read. `PYTEST_FLAGS` in the Makefile
hands `--doctest-modules` the modules to collect, and `make test` runs them
beside the script tests.

The list is written by hand, which is the mechanism that fails, and it fails in
both directions. A module that gains an example is collected only if somebody
remembers to name it, and the spelling helper had gained one that nothing ran,
so it could have gone untrue without a gate noticing. A module the list still
names after a deletion is the other direction, and the same helper supplied it:
it was removed with the legacy spelling generator while the list still named
it, which ends the whole lane rather than quietly collecting less.

`scripts/tests/test_doctest_collection.py` is the guard. It sweeps `scripts/`
for modules containing `>>>` and fails when one is neither named by
`PYTEST_FLAGS` nor covered by a directory the list names, which is how
`scripts/tests` covers the test modules. A second contract fails when the list
names a path that no longer exists, because that ends the whole lane rather
than quietly collecting less. A third pins the sweep itself: both of the others
are satisfied by a discovery that returns nothing, so the sweep must find
`scripts/bump_version.py`, which carries the wrapper's runnable examples.

Three mutations are caught: a module dropped from the list, a named path
misspelled, and a sweep narrowed to a suffix no file uses.

### Shared test-support helpers

The shared test-support modules own the `ToAnyhow` trait, which converts an
`OrthoResult<T>` (`Result<T, Arc<OrthoError>>`) into an `anyhow::Result<T>`,
preserving the original error as the `anyhow` source. It is the single
conversion point for integration-test targets that report failures through
`anyhow`; before it existed, each suite grew its own free function or inline
`map_err(|err| anyhow!(err))` call, and those copies agreed on behaviour by
accident rather than by construction. New local `to_anyhow`-style conversions
are not permitted — depend on this module instead.

The shared discovery-builder helper owns `discovery_with`, a pure builder that
returns an independent `ConfigDiscovery` wired to the caller's `MapEnv` only;
it reads no other environment variables and touches no filesystem, and it
resolves its sole project root to a fixed test root. It is owned by the
injected-source discovery suites — candidates, properties, telemetry, and
metrics — which need a `ConfigDiscovery` configured identically so that their
results remain comparable. Any test needing a deterministic discovery over an
injected environment may reuse it.

The shared isolated-environment helper owns `with_host_overrides`. It serves
suites that load through the *derived* entry points, where the derive macro
builds its own `ConfigDiscovery` and no attribute can select a project root.
`with_host_overrides` points the XDG search bases at the caller's fixture root,
which ranks them above the platform default `/etc/xdg`; an empty
`XDG_CONFIG_DIRS` still falls back to that default, so leaving the variable
unset is not isolation. It is owned by the CLI integration and
error-aggregation suites.

The derived loader's project rung used to resolve its root from
`std::env::current_dir`, so a `.config.toml` beside the test binary's working
directory could still be discovered. That hole is closed: the rung asks the
injected source for its working directory (`EnvSource::current_dir`, pinned on a
`MapEnv` with `with_current_dir`), and the `_with_env` loaders put one such
source behind both layers. An unpinned `MapEnv` still reports the process's
directory, so a hermetic test pins one. A *relative* path the source names — a
config-path selector, `XDG_CONFIG_HOME`, or `HOME` in derived discovery —
resolves against that same directory rather than the process's. When it cannot
be anchored, a **configuration-path selector** produces a required error (its
selector-state telemetry says `dropped`, but the load still fails), while the
other named paths contribute no candidate. In subcommand path discovery a
relative `HOME` counts as unset, as the XDG variables there already do.

### Windows path shapes in an injected working directory

Windows has two path shapes between fully qualified and plainly relative, and
both would otherwise reach process state. A *drive-less rooted* path such as
`\config.toml` or `/users/x` has a root but no prefix: it names a location on
whichever drive is current, which is the process's. A *drive-relative* path
such as `C:config.toml` has a prefix but no root: Windows resolves it against
that drive's own current directory, which no injected value names. Only
`Path::is_absolute()` means complete on Windows.

The two resolvers apply the same completeness rule with their own relative
behaviour:

- Derived discovery joins a drive-less rooted path to the source's working
  directory, and `Path::join` keeps the base's prefix — drive, UNC share, or
  verbatim prefix — so the result names the injected drive. A drive-relative
  path is dropped, and the selector telemetry reports `dropped`. Its home
  ladder does not retry after a drop: a drive-relative `HOME` leaves the home
  rung empty even when a fully qualified `USERPROFILE` is also set.
- Subcommand path discovery requires `Path::is_absolute()` for a named home and
  for a source fallback, so both shapes are unusable and the ladder falls
  through to its next rung — a drive-less rooted or drive-relative `HOME` there
  *does* reach `USERPROFILE`. That resolver has no working directory to anchor
  against.

The policy is recorded in
[ADR-0029](adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md).
Its consequences for tests:

- **Pin a fully qualified working directory on Windows.** The shared injected
  discovery fixture reports `C:\workspace` there and `/workspace` elsewhere
  (`WORKING_DIR` in `support/discovery_builder.rs`). A bare `/workspace` would
  leave a drive-less rooted expectation's drive to the runner.
- **Route a drive-less rooted expectation through `expect::anchored`.** It joins
  the fixture value to `WORKING_DIR`, which is the same rule discovery applies,
  so one helper states the expectation for both platforms.
- **State a Windows-only case as a literal.** The matrix in
  `ortho_config/tests/injected_windows_paths.rs` repeats its expected candidate
  groups rather than sharing the Unix helpers, so the Windows rule has an
  independent witness. That file is `#![cfg(windows)]`, so the Linux host
  compiles it only under the cross-target check; state expectations exactly,
  and rely on the Windows CI leg for execution.
- **Do not expect a drive-relative path to be anchored.** There is nothing in
  the injected directory to anchor it to; the test asserts absence.

The common behavioural-step helper module owns `set_scalar_once`,
`set_nonblank_scalar_once`, and the `SlotTakeOrExt` extension trait's
`take_or`. The first two centralize the repeated "guard, validate, and populate
a scalar slot" shape used to fill scenario `Slot` state exactly once; `take_or`
centralizes the repeated "take the slot's value or fail with a descriptive
error" shape. Both are scoped to behavioural step modules; step modules must
use these helpers rather than re-implementing slot-guard boilerplate.

The common behavioural-step helper module also owns `config_fixture`,
`shared_sources`, and `isolated_home_env`. `config_fixture` writes `contents`
into `file_name` inside a fresh temporary directory and returns the
`tempfile::TempDir` guard together with the absolute file path; passing `None`
for `contents` derives the path without writing, which preserves scenarios that
deliberately leave a selected file absent, such as those in
`merge_composer_steps`, `cli_default_as_absent_steps`, and `subcommand_steps`.
`shared_sources` splits one owned `MapEnv` into the `SharedEnvSource` and
`SharedScanEnvSource` handles that loader APIs require for their separate
discovery and merge roles, both reading that single environment.
`isolated_home_env` returns a `MapEnv` pinning `HOME`, `XDG_CONFIG_HOME`, and
`XDG_CONFIG_DIRS` under a supplied root, so subcommand scenarios do not inherit
the machine's home directory; it is gated on the `serde_json` feature because
only the subcommand step modules use it. These helpers are owned by the
behavioural step modules under `behaviour/steps/`, which must use them rather
than re-implementing temporary-directory, config-file, or
environment-source-pair boilerplate. Callers must keep the `tempfile::TempDir`
guard alive until the loader has read the fixture, because dropping it deletes
the directory.

The shared helper crate's coverage module, `test_helpers/src/coverage.rs`, owns
`resolve_profile_path`. Tests that launch a child process clear its
environment, which also drops `LLVM_PROFILE_FILE`; an instrumented child would
then write its profile to a default location, either inside a fixture directory
the test deletes or inside the working tree where no collection step expects it.
`resolve_profile_path` returns an absolute profile path unchanged and joins a
relative one to the parent's working directory, which is the only stable anchor
once the child runs in a fixture directory. It is owned by the child-process
probes in `hello_world`'s layer tests and the `subcommand` integration target:
any probe that calls `.env_clear()` and forwards coverage must read the
parent's path through `ProcessEnv` and pass the resolved value to the child
rather than restating the anchoring rule. Both crates already depend on
`ortho_config_test_helpers` under the `test_helpers` import name.

The subcommand fixture module, `ortho_config/tests/subcommand/fixtures.rs`,
owns the `isolated_root` fixture and the `close_discovery` constructor. The
fixture returns a temporary root paired with a discovery source closed against
the ambient environment, and `close_discovery` pins the Unix global rung to
that root so the search cannot walk out into the developer's own
`XDG_CONFIG_DIRS`. It is owned by the `subcommand` integration target, whose
child modules reach it as `super::fixtures`; suites in that target must take
their discovery source from here rather than repeating the `#[cfg]`-guarded
construction inline, because a hand-rolled copy that omits one platform branch
silently reads the ambient environment on that platform instead of failing.
File contents and merge-source values stay with their tests — those are the
behaviour under test. Other integration targets keep their own setup: in
particular, `basic.rs` retains a private `write_config` because its cases need
nested fixture paths with parents created first, and the discovery suites use
`discovery_with`, which owns no temporary root.

The decoding fixture module,
`cargo-orthohelp/tests/fixtures/powershell_decoding.rs`, owns the
byte-order-mark aware decoders `decode_utf16` and
`decode_probable_utf16le_without_bom`, their `Endianness` selector, and the
`to_u16` code-unit join. It is owned by the `powershell_windows` integration
target, which reaches it as `super::fixtures::powershell_decoding` and whose
`decode_help_output` composes the two decoders in the order it wants to try
them.

The module lives in the shared fixture tree rather than beside that test
because of where the test can run. `powershell_windows` is gated on
`cfg(windows)`, and it declines to exercise the decoders at all when neither
`powershell.exe` nor `pwsh` is on the machine, so a copy of the decoders inside
it would be untested everywhere except a Windows host with a shell installed.
As a module of `fixtures`, it rides along in every integration target that
declares `mod fixtures` unconditionally — `agent_context_contract`,
`cli_dispatch`, `golden_tests`, `nested_subcommand_end_to_end`,
`policy_report_contract`, and `rstest_bdd` — so on Linux, where
`powershell_windows` compiles to nothing at all, the decoders are still
compiled and still tested, with no shell involved. Suites must reach the
decoders here rather than re-deriving byte-order detection, because the
zero-high-byte threshold, the two different trailing-byte policies, and the
rule that a byte-order mark must be the mark its order implies are the
behaviour under test, and a second copy would drift in exactly the cases that
are hard to see.

## Isolated filesystem tests

Unit tests under `ortho_config/src/file` stage their configuration trees in a
per-test temporary root rather than changing the process working directory or
using Figment Jail. The generic fixture shape is documented under
[temporary-file fixtures][temporary-fixture-guide]; the rules below are
specific to these tests.

[temporary-fixture-guide]: rust-testing-with-rstest-fixtures.md#a-fixtures-for-temporary-files-and-directories

`ortho_config/src/file/tests/mod.rs` owns the convention and consolidates the
ambient-filesystem ceremony into two entry points, imported by submodules as
`use super::{TestRoot, test_root};` and `use super::with_fresh_root;`:

- `test_root` is a fallible `rstest` fixture returning `Result<TestRoot>`. A
  test takes it as `test_root: Result<TestRoot>` and binds the whole value with
  `let root = test_root?;`. Renaming the binding keeps the lint configuration's
  denied `shadow_*` lints satisfied; the guard still outlives the test body.
- `with_fresh_root` is a callback helper for tests that need an isolated
  configuration root. Its callback receives the capability, the canonical root,
  and the current `config.toml` path. The loader creates its own
  cycle-detection state per call, so the fixture hands none in and two loads
  can never share traversal state.

`TestRoot` pairs a private `TempDir` guard, the canonical `root: PathBuf`, and a
`dir: cap_std::fs::Dir` capability opened with `open_ambient_dir` over the
same directory; the fixture is the only place in the test module that opens a
capability. The guard is held rather than exposed so it outlives the test;
dropping it deletes the directory that `root` points into.

Fixture files are written through the capability
(`dir.write("config.yaml", b"...")`) and passed to production helpers as
canonical absolute paths. `load_config_file` canonicalizes the file it is
given, and `resolve_base_path` canonicalizes `current_path`'s parent before
joining a relative `extends` base to it, so a test that speaks in
`Dir`-relative names still observes absolute, symlink-resolved paths in merge
results and error messages.

`resolve_base_path` canonicalizes the base, not `current_path`; the
missing-file error interpolates `current_path` as supplied. Pass a canonical
`current_path` when a test asserts absolute paths in that error; a relative
value appears as supplied.

Do not destructure `TestRoot` with `..`: the `TempDir` guard drops at the end
of the `let` statement, deleting the root before the test body runs, and the
test then fails with `No such file or directory`. Bind the whole value instead.

Tests must not reintroduce Figment Jail, `std::env::set_current_dir`, or writes
outside the temporary root. This work is part of the migration tracked by
[#452](https://github.com/leynos/ortho-config/issues/452).

The `ortho_config_test_helpers::figment` module (`with_jail` and
`figment_error`) is removed in v0.11.0. Its replacement is an injected
environment: stage files through a `cap_std` handle, name the file with an
absolute `CONFIG_PATH` selector in a `MapEnv`, and call the generated
`load_from_iter_with_sources` or `_with_env` family. The
[v0.11.0 migration guide](v0-11-0-migration-guide.md) gives the steps. A test
that expects no discovered file pins the working directory and the XDG bases to
an empty root (`support/hermetic_env.rs`), so neither the process's directory
nor the host can contribute a file.

## Tests do not change process state

No test changes the process environment or working directory. Doing so forces
the whole binary to serialize behind a lock, which leaves runner cores idle,
and Rust 2024 makes `std::env::set_var` unsafe. `clippy.toml` disallows
`std::env::set_var`, `std::env::remove_var` and `std::env::set_current_dir`;
the only `#[expect(clippy::disallowed_methods)]` sites are the deprecated
`ortho_config_test_helpers` guards, which remain for downstream crates.

A test controls its inputs in one of two ways:

- **Inject them.** Build a `MapEnv`, pin the working directory with
  `MapEnv::with_current_dir`, name `XDG_CONFIG_HOME` and `XDG_CONFIG_DIRS` so
  no host directory contributes, and call a `_with_env` or `_with_sources`
  loader. `discovery_attributes.rs` shows the shape.
- **Run a child process.** A path that reads the live process environment on
  purpose (`load_from_iter`, `load_and_merge`) runs through
  `tests/support/process_child.rs`, which re-runs the test binary with an exact
  environment and working directory. A child test is an ordinary `#[test]` that
  returns at once unless `process_child::case()` names a case; the parent
  passes the case and requires the child to report one passing test.

`#[serial]` that remains guards a shared Cargo build tree or artefact lease,
and says so beside the attribute. It is never for the environment.

## Snapshot tests

Use `insta` for renderer golden coverage that would be noisy as handwritten
string assertions. Place snapshots beside the integration test that owns them,
and redact dates, absolute paths, and other environment-specific substrings with
`insta::with_settings!` filters before committing baselines.

Review snapshot changes with `cargo insta review`. For non-interactive baseline
creation in a controlled milestone, use `INSTA_UPDATE=always` and then verify
that no `.pending-snap` or `.snap.new` files remain before running the normal
quality gates.

## `rstest-bdd` migration strategy

Status: adopted at v0.6.0. See `docs/execplans/migrate-rstest-bdd-v0-6-0.md`
for the current migration and `docs/execplans/adopt-rstest-bdd-v0-5-0.md` for
the previous one. The imported upstream guides are
`docs/rstest-bdd-users-guide.md`, `docs/rstest-bdd-v0-6-0-migration-guide.md`
and `docs/rstest-bdd-v0-5-0-migration-guide.md`; their exact upstream revision
is pinned in `docs/rstest-bdd-doc-provenance.md`.

Migration guidance for contributors:

- Workspace pins are `rstest-bdd = "0.6.0"` and
  `rstest-bdd-macros = "0.6.0"`. The workspace floor stays at Rust 1.89.0 and
  the pinned toolchain did not move, but the reason is not simply that upstream
  requires 1.88: `rstest-bdd-macros` 0.6.0 depends unconditionally on
  `rstest-bdd-harness`, which pulls `cargo_metadata` 0.23.1 and hence
  `cargo-platform ^0.3.0`, whose floating resolution to 0.3.3 declares a 1.91
  floor. `Cargo.lock` therefore holds `cargo-platform` at 0.3.2 (declared
  1.88). Do not drop that constraint when refreshing the lockfile, and re-check
  the whole graph before raising the floor.
- To re-check the floor after any dependency change, use `Cargo.lock` to
  enumerate resolved registry packages, then read each package's `rust-version`
  from its registry manifest or full `cargo metadata` output. Compare those
  values with the workspace's declared floor. The offending package is not
  necessarily one this workspace names directly; here it was a third-level
  transitive dependency reached through a crate that upstream does not require
  for a plain-BDD consumer.
- The MSRV breakage surfaced only as a `trybuild` failure in
  `cargo test -p ortho_config --test compile_fail`, because the generated
  trybuild sandbox resolves its own lockfile. A green workspace build is not
  evidence that the floor holds.
- A step returning an alias of `Result<T, E>` now fails the scenario when it
  returns `Err` and injects `T` when it returns `Ok`. `E` must implement
  `Display`. This replaced the v0.5.0 advice to avoid return type aliases;
  aliases are now classified correctly and are safe to use.
- A unit payload never overrides a fixture, so `Ok(())` from a
  `Result<()>` step is safe even where a `Slot<()>` flag fixture exists.
- Scenario functions must return `()` or an explicit fallible result;
  `#[scenario]` return classification is unchanged from v0.5.0.
- Prefer `scenarios!(..., fixtures = [...], tags = ...)` for large feature
  bindings to reduce handwritten wrapper boilerplate.
- Prefer descriptive placeholder names over generic `{string}` placeholders so
  step signatures remain explicit and compile-time checked.
- Implicit fixture names strip exactly one leading underscore, so `world` and
  `_world` both bind the fixture named `world`. Use an explicit `#[from(...)]`
  when a genuinely underscore-named key is intended.
- Remove file-wide lint suppressions used only for historical generated-fixture
  warnings; retain only narrow, item-level `#[expect(...)]` annotations when
  still required.
- Keep scenario isolation as the default and reserve `#[once]` for shared
  infrastructure only.
- If a sync step needs async bridging, use
  `rstest_bdd::async_step::sync_to_async`.
- Keep tag names filter-friendly (`@name_part` style). Avoid dots in tag names
  used with `tags = "..."` expressions.
- Feature-file paths passed to `scenarios!` are manifest-relative and stay
  that way; diagnostics, the JSON reporter, and the JUnit `classname` attribute
  all render them relative to the manifest, so no path handling changes are
  needed in this workspace.

## Adding or changing behavioural tests

When adding scenarios or steps:

1. Add or edit the `.feature` file first.
2. Implement or update step definitions under the matching
   `tests/rstest_bdd_support/` module tree in `ortho_config` or
   `cargo-orthohelp`.
3. Bind scenarios using `scenarios!` where possible; use explicit `#[scenario]`
   only when a feature needs bespoke fixtures or per-scenario control.
4. Keep assertions user-observable (`Then` steps) and avoid asserting private
   internals unless the behaviour cannot be observed externally.
5. Run the full required quality gates before finalizing.

## Observability

OrthoConfig and `cargo-orthohelp` follow a single observability convention so
that downstream applications can attach the subscribers and exporters they
prefer without contending with this workspace for global state.

- Use the `tracing` crate for all diagnostic output. Prefer structured
  `tracing::{trace, debug, info, warn, error}` events and spans over `println!`,
  `eprintln!`, or direct `log` macros. Attach fields for identifiers, state,
  and error context so subscribers can filter and correlate events without
  parsing message text.
- Wrap meaningful units of work in spans. Use `#[tracing::instrument]` or
  explicit spans around request handling, command execution, retries, and
  background jobs. Do not hold a `Span::enter()` guard across `.await`; use
  `Instrument::instrument` or scoped synchronous spans instead.
- Use the `metrics` crate where usage, uptake, failure, or mitigation metrics
  are required. Choose `counter!` for cumulative events, `gauge!` for values
  that rise and fall, and `histogram!` for distributions such as latency or
  payload size.
- Describe emitted metrics with `describe_counter!`, `describe_gauge!`, or
  `describe_histogram!` whenever the unit or purpose is not obvious from the
  metric name. Keep metric names stable and labels low-cardinality. Do not put
  user input, request identifiers, unbounded path parameters, or raw error
  strings into labels.
- Respect the library and application boundary. Libraries in this workspace,
  including `ortho_config` and `cargo-orthohelp`'s reusable modules, may emit
  `tracing` events and `metrics` instrumentation, but must not install global
  subscribers or recorders. Applications and binaries should initialize their
  chosen exporters and subscribers once, as early as practical in startup.

Use `tracing` and `metrics` together where it aids diagnosis: spans give the
contextual envelope, events describe what happened inside, and metrics
aggregate the same activity for monitoring. New observability primitives, such
as additional metric families or span fields used across crates, should be
mentioned in the relevant design or component architecture document, so the
contract stays discoverable.

### Environment merge telemetry

The environment merge boundary emits a `merge.layer` tracing event at the
decision and terminal points of source-aware and profile-aware work. Events use
only these bounded fields:

- `operation`: `csv_env`, `derived_load`, `profile_load`, or `subcommand_load`;
- `source`: `process` or `injected`;
- `outcome`: `attempt`, `success`, or `failure`; and
- `category`: `none`, `opaque_key_transform`, `invalid_nesting`,
  `value_parser`, `cli`, `default_value_conversion`, `file`, `cyclic_extends`,
  `extends_depth`, `gathering`, `merge`, `validation`, `profile`, `aggregate`,
  or `missing_required_values`.

`CsvEnv` emits process-backed events, or injected events when `with_source`
supplies a scanning source. The source label tracks the environment the entry
point actually reads, and for the generated loaders that means the
`*_with_sources` suffix rather than the operation name. Derive-generated and
subcommand source-aware loads (`*_with_sources`) take injected sources and emit
`source = injected`; so do the profile-aware injected pair
(`load_with_profile_from_iter_with_sources` and
`load_with_profile_with_sources`), which are covered in
[generated profile entry points](#generated-profile-entry-points). The
profile-aware entry points without that suffix (`load_with_profile_from_iter`
and `load_with_profile`) accept no injected source and read the live process,
so they emit `source = process`. A profile-enabled struct's
`load_from_iter_with_sources` emits `source = injected` under
`operation = profile_load`, not `derived_load`, because it resolves a selection
on that boundary; the operation label distinguishes what the call does, and the
source label distinguishes where its environment came from. The events never
contain environment values, keys, paths, configuration data, caller-supplied
prefixes, or raw error text. Error categories are reduced to the closed
vocabulary before emission so subscribers can aggregate failures without
receiving sensitive input.

#### `CsvEnv` lifecycle

`CsvEnv::data` emits one `attempt` event, then exactly one terminal event for
every normal return. An empty environment layer is a `success`: the event
describes layer gathering only, so later extraction, validation, or CLI merging
cannot retroactively change it. Unparsable scalars fall back to strings and
absent variables are skipped, so neither produces a failure.

Failure categories describe the cause carried from the failure origin, not the
provider's configuration. The opaque rejection is conservative: `map`,
`filter_map`, and a provider built by `From<Env>` all hide their transform
history, so an injected read through any of them is refused. A process-backed
provider with the same state reads Figment's iterator directly and is not a
failure on that account. The `invalid_nesting` category is defensive for the
non-object branch (both Figment's iterator and the injected replay drop empty
key components before nesting) and is also the cause reported when a scalar
parent collides with an object child. `CsvEnv` retains the original Figment
error and returns it unchanged, so the caller's message can still contain the
offending key; only the cause reaches telemetry. A panic raised by a
caller-supplied `map`, `filter_map`, or value parser unwinds without a terminal
event, leaving the attempt as the last emitted event.

A `CsvEnv` provider whose registered per-path parser rejects a value fails the
collection on the first such error, so a later field's parser never runs for
that layer. The failure is categorized `value_parser` whether the value came
from the process or an injected source, and the key path it reports lives only
in the returned error, never in the event. Test the hook through a `MapEnv`
source rather than by mutating the process environment.

Capture tests must cover successful and failing paths for each emitting
operation. They assert the operation, source, outcome, and category fields, and
verify that captured events contain neither injected values nor keys or paths
from the test inputs. The library does not install a global subscriber;
applications attach their own capture or export layer at the boundary.

With the optional `metrics` feature enabled, the same merge boundaries also
increment `ortho_config.merge.attempts` and `ortho_config.merge.outcomes`. Both
counter families use only the bounded `operation`, `source`, `outcome`, and
`category` labels described above; the attempt counter uses `attempt` and
`none` for its outcome and category. No metrics recorder is installed by the
library.

### Discovery telemetry

Configuration discovery emits its events from two co-located modules, both of
which are written so that leaking an input is not the easy path: the helpers
are module-private and take closed-vocabulary labels, and the suite below
asserts that no captured field carries an injected value:

- `discovery/telemetry.rs` owns the closed label vocabulary, the three counter
  families, and six event callsites whose field lists are fixed;
- `discovery/telemetry_events.rs` owns the remaining event callsites, one per
  field subset, because a `tracing` event's field *names* are fixed at the
  macro call even when a value is absent.

The split is described under [emitter structure](#emitter-structure) below.
Nothing outside these two modules emits a `discovery.*` event, and nothing
outside `telemetry.rs` calls the second module: the entrypoints that choose a
field subset are dispatchers, so a caller states which facts it has and the
dispatcher picks the callsite whose static metadata matches.

| Event                       | Fields                                                                                                                                                                                                                                                                                                                                            | Emitted from                |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| `discovery.source_selected` | `source`: `process`, `injected`                                                                                                                                                                                                                                                                                                                   | `builder::build`            |
| `discovery.selector`        | `state`: `not_configured`, `unset`, `empty`, `accepted`, `dropped`                                                                                                                                                                                                                                                                                | `candidates::push_selector` |
| `discovery.xdg`             | `config_home` and `dirs`: `absent`, `empty`, `present`; `resolution`: `default`, `list`                                                                                                                                                                                                                                                           | `candidates::push_xdg`      |
| `discovery.home`            | `source`: `home`, `userprofile`, `fallback`, `none`                                                                                                                                                                                                                                                                                               | `candidates::push_home`     |
| `discovery.attempt`         | `operation`: `discover_first`, `compose_layers`, `policy_resolve`                                                                                                                                                                                                                                                                                 | `load`, `policy`            |
| `discovery.candidate`       | `operation`; `outcome`: `optional_failure`, `required_failure`; `required`; `source`: `required_explicit`, `explicit`, `selector`, `xdg`, `windows`, `home`, `project`; `category`: `file`, `cyclic_extends`, `extends_depth`, `gathering`, `validation`, `other`; `scope` (scoped walks only): `system`, `user`, `project`                       | `load`                      |
| `discovery.project_root`    | `state`: `cwd_unavailable`                                                                                                                                                                                                                                                                                                                        | `builder::build`            |
| `discovery.load`            | `operation`: `discover_first`, `compose_layers`, `policy_resolve`; `outcome`: `success`, `not_found`, and under `policy_resolve` also `required_failure`, `optional_failure`; `source` (success only): `required_explicit`, `explicit`, `selector`, `xdg`, `windows`, `home`, `project`; `scope` (scoped walks only): `system`, `user`, `project` | `load`, `policy`            |
| `discovery.policy`          | `operation`: `policy_resolve`; `selector_class` (optional): `cli`, `environment`                                                                                                                                                                                                                                                                  | `policy`                    |

Table: Structured events emitted during configuration discovery, with the
closed field vocabulary each carries and the module that emits it.

Behind the optional `metrics` feature, discovery also increments three counter
families using the same bounded labels:

| Metric                                      | Labels                            |
| ------------------------------------------- | --------------------------------- |
| `ortho_config.discovery.attempts`           | `operation`                       |
| `ortho_config.discovery.outcomes`           | `operation`, `outcome`            |
| `ortho_config.discovery.candidate_failures` | `operation`, `source`, `category` |

Table: `metrics`-feature counter families and their bounded labels, mirroring
the `tracing` event fields above.

Rules for extending this set:

- **Extend only through the closed-vocabulary constants in `telemetry.rs`.**
  A new event or field starts as a `pub(super) const` in that module, next to
  the set it belongs to, and the emission helper takes it as a `&'static str`.
  That type accepts any string literal, so the vocabulary is a convention the
  call sites follow, not something the signature enforces. The helpers are
  `pub(super)`, so no downstream crate can reach them, and there is
  deliberately no helper that accepts caller-formatted text.
- **Every field is a `&'static str` from a constant declared in
  `telemetry.rs`, or a `bool`.** Discovery's inputs and outputs — variable
  values, resolved paths, file contents — are exactly what must not reach a
  log. The module-private helpers, plus the discipline of passing the declared
  constants, keep them out of it; the type alone would not, because a
  handwritten literal also satisfies `&'static str`. The same property keeps the
  `metrics` labels bounded; an unbounded label here becomes an unbounded
  time-series in a consumer's monitoring system. Declare the constant in
  `telemetry.rs` even when its only callsite is in `telemetry_events.rs`: one
  module owning the whole vocabulary is what makes the closed set readable in
  one place.
- **Add an event spelling, not a parameter.** A new combination of optional
  fields is a new function in `telemetry_events.rs` plus a new arm in its
  dispatcher, never a wider signature on an existing emitter.
- **The discovery telemetry suite enforces it.** The suite feeds discovery
  distinctive values and asserts no captured field contains any of them. Adding
  a field that formats a path fails that test rather than shipping.
- **A separate suite pins field *names*, not just values.**
  `ortho_config/tests/discovery_telemetry_metadata.rs` reads `Metadata::fields`
  for events whose optional fields are absent and asserts the name is missing —
  the check a value-level assertion cannot make, because a `None` value already
  renders as nothing.
- **Counters go behind the optional `metrics` feature**, per the library
  and application boundary above. The `tracing` events are unconditional.

#### Emitter structure

`tracing` builds an event's static `Metadata` from the macro's *field list*.
Recording a `None` for an `Option` field records no value, but the field's name
stays in the metadata either way, so a subscriber filtering on
`Metadata::fields` would see a field the design document promises is absent.
"Omitted" therefore has to mean omitted from the metadata, and the only way to
write that is one macro call per field combination. `telemetry_events.rs` holds
those callsites:

- `policy_resolution_with_selector` and `policy_resolution_without_selector`
  for `discovery.policy`;
- `candidate_failure_scoped` and `candidate_failure_unscoped` for
  `discovery.candidate`, whose `scope` is present only on a scoped walk;
- four `load_outcome_*` emitters for `discovery.load`, where the independent
  `source` and `scope` options combine into four spellings.

Three small declarative macros provide the bodies, so each function expands to
a single statement. The bodies would otherwise be near-identical, because the
difference between them *is* the field list, and hand-writing them drew a
measured `CodeScene` duplicacy finding. Keep the macros private to the module:
the contract is the set of functions and the metadata each produces, not the
expansion.

Two rules keep this structure from decaying:

- **One `tracing` emission per function.** When a dependent crate enables
  `tracing`'s `log` bridge, Cargo's feature unification expands every event
  into a branch ladder. Clippy's `cognitive_complexity` would count those
  branches, so it is not enabled: Whitaker's experimental
  `macro_aware_cognitive_complexity` gates complexity at 9 (`dylint.toml`),
  skipping branching a macro generated. In this workspace the enabling crate is
  `rstest-bdd`, a dev-dependency, so the ladder appears in every test build
  even though the shipped libraries never enable it. A function that reports
  two facts still delegates each to a small `fn log_<fact>` helper, as
  `bridge/telemetry.rs` and the atomic-write helpers in `output/mod.rs` do;
  their module docs record the reason.
- **Split by size, not by taste.** The vocabulary, the entrypoints and their
  documentation together reach the 400-line module cap, which is why the
  emitters and the counters live in sibling modules. Moving code back would
  fail that cap before it failed a test.

When adding an event, add its row below, its constants to `telemetry.rs`, its
emitter or dispatcher arm to the module that owns the relevant shape, and a
metadata-level assertion to `discovery_telemetry_metadata.rs` if it carries an
optional field.

One trap worth recording: `tracing`'s global maximum level is recomputed as
dispatchers register and drop, so concurrent tests each installing a
thread-local subscriber can drop the maximum out from under one another and
silently lose events. `pin_global_max_level` in the shared test support holds
one dispatcher for the lifetime of the binary. This was an observed
intermittent failure, not a precaution.

### `cargo-orthohelp` bridge and output telemetry

`cargo-orthohelp`'s diagnostics follow the same one-emission rule but a
different boundary rule: every event here is diagnostic only. None decides
anything, none is a contract a consumer may filter against, and no control flow
returns through an emitter. The modules are grouped by the fact they report:

- `bridge/telemetry.rs` — the IR cache only (`hit`, `miss`, `unchanged`,
  `write`), one function per spelling so the function that decides something
  never spells an event.
- `bridge_build_telemetry.rs` — the build's recovery markers and generated
  output cleanup.
- `bridge_observability.rs` — the completed/failed pairs for the Cargo build,
  executable snapshot, bridge execution, and cache operations. Each pair
  carries a closed operation and outcome vocabulary plus elapsed time, and
  omits paths, cache keys, error strings, and child output.
- `output/mod.rs` — the atomic JSON write: the start, the completion with its
  byte count, the stdout path, and one failure event per fallible step
  (prepare, open, write, flush, sync, rename, and parent-directory sync).
- `output/agent_context.rs` — the agent-context document's own
  start/completion/failure trio.

The output events carry real paths, artefact names, byte counts, and error
renderings, so they are not held to discovery's closed-vocabulary rule. The
bridge lifecycle outcome events are the exception, and the distinction is a
boundary rather than a licence: those events carry a closed operation and
outcome vocabulary plus elapsed time, never child output. A failed bridge build
reports its diagnostics through the returned error rather than through the
event. Do not extend the same treatment to `discovery`, whose inputs are
configuration values and are exactly what the closed vocabulary exists to keep
out.

The IR cache is a persistence unit with no observability of its own.
`bridge/ir_cache.rs` returns a closed `PublishOutcome` (`Unchanged` or
`Updated`) and a `PublishError` tagged with the `Read` or `Write` stage that
produced it; it never records a span or a counter. `bridge/mod.rs` owns the
publish policy: `publish_ir_cache` maps that outcome onto
`bridge_observability`, onto `bridge/telemetry.rs`, and, behind the `metrics`
feature, onto `bridge/telemetry_metrics.rs`. Keep the split. A second caller
recording the same fact would double-count it, and a persistence test should
not need a metrics recorder.

Publishing compares the existing `ir.json` with the new payload through a
bounded comparison. `cached_ir_matches` opens the entry and reads its metadata;
`compare_cache_entry` rejects a non-regular entry, returns `false` when the
metadata length differs from the payload, and otherwise reads through
`take(json.len() + 1)` before comparing bytes. Check the length first, so a
large mismatched entry costs one metadata read and no allocation; the extra
byte keeps an entry that grew between the metadata read and the body read from
matching on a truncated prefix. `CacheEntry` in `bridge/ir_cache.rs` is the
only route for a body read on the publish path; its inner handle is private,
and only its `Read` implementation exposes the bytes. Route a new read through
it, or the publish-path test will not observe it.

On Unix the entry is opened with `O_NONBLOCK` through `rustix`, because a
read-only open of a FIFO waits indefinitely for a writer. The opened handle is
then rejected as a `PublishStage::Read` failure when it is not a regular file.
`rustix` is therefore a Unix runtime dependency of `cargo-orthohelp`, not a
dev-dependency; it is part of the `cfg(unix)` build and must stay there.

`bridge/ir_cache_read_observation.rs` is a test-only, thread-local read counter.
`CacheEntry`'s `Read` implementation records each returned byte count, and the
publish-path test resets the counter before `write_ir_cache` and asserts zero
after a size-mismatched publish. It exists because the `compare_cache_entry`
seam tests drive the comparison directly and cannot see a read added above it.
It is **not** a metrics or tracing facility: it must stay compiled out of
non-test builds and must not gain recorders, labels, or production call sites.

The counter is `cargo_orthohelp.bridge_cache.events`, and both of its labels
(`operation`, `outcome`) are drawn from the closed enums in
`bridge/telemetry_metrics.rs`. Never attach a path, cache key, or error string.
The `metrics` facade drops every update unless the process installs a recorder,
so the `cargo-orthohelp` binary installs `src/metrics_recorder.rs` before any
bridge work. That recorder emits one `tracing` event per update under the
`cargo_orthohelp::metrics` target and leaves the process-wide slot alone when a
host has already claimed it. Its contract test drives a real cache emission
through the installed recorder, so a regression in the event shape or in the
install hook fails the suite rather than silently dropping the counter.

## Digest rendering

`cargo-orthohelp` hashes cache inputs with SHA-256 and renders the digest as
lowercase hexadecimal digits. From `sha2` 0.11 the `finalize` and `digest`
methods return `hybrid_array::Array<u8, _>`, which dereferences to `[u8]` but
does not implement `core::fmt::LowerHex`, so the `{:x}` formatting the cache
previously used no longer compiles. `sha2` 0.11 also no longer implements
`std::io::Write`, so `std::io::copy` cannot stream into a hasher.

- Render digest bytes through the crate-internal `to_lower_hex` helper. It is
  scoped to `cargo-orthohelp`, owns no state, and may be called from any
  crate-internal site that needs lowercase hex. Do not reintroduce `{:x}` or
  per-byte `format!` calls.
- The helper maps each nibble arithmetically rather than indexing a digit
  table, because the workspace denies `clippy::indexing_slicing`. Keep it that
  way instead of adding a scoped suppression.
- Keep the helper private. The crate exposes no hex-encoding contract to
  downstream consumers, and publishing one would commit it to supporting that
  contract. Add a dedicated dependency such as `hex` only if a public surface
  genuinely needs one.
- Pass the digest by reference, as in `to_lower_hex(&hasher.finalize())`, so
  `Array` coerces to `&[u8]` through `Deref`.
- Render only a prefix by `zip`ping the digest into a fixed-size array, never
  by slicing. The workspace denies `clippy::indexing_slicing`, and a zipped
  copy has no panic path; a `const` assertion pairs with it to prove the array
  cannot be wider than the digest it is filled from.
- Feed a hasher with `update` from a bounded buffered read loop, or through a
  small `std::io::Write` adapter newtype that forwards to `update`. Do not
  reach for `std::io::copy` with a hasher as the sink.
- The sibling RustCrypto crates move in lockstep and carry the same break:
  `sha1`, `sha3`, and `md-5` go to 0.11, and `hmac`, `hkdf`, and `pbkdf2` go to
  0.13. Apply the same rules when introducing any of them.

The rendered form is byte-for-byte identical to the previous `{:x}` output, so
the change does not invalidate cache directories. A bounded exhaustive unit
test covers the whole `u8` range, and `cache.rs` pins the canonical SHA-256
digest of `b"abc"` so a self-consistent but wrongly ordered or zero-truncated
encoder cannot pass.

### The bridge cache key

`CacheKey::hash` names the bridge directory under `target/orthohelp/`, and that
name is one component of every path the bridge's `cargo build` hands to the
linker. The directory name starts with `v1-`, followed by the leading
`CACHE_DIRECTORY_DIGEST_BYTES` bytes of the full SHA-256 digest — 16 bytes, 32
hexadecimal digits — rather than all 64. The prefix versions this cache-key
encoding so a future format change can use a fresh cache namespace.

The limit is not a tuning choice. Cargo 1.100 made the new build-directory
layout unconditional, so every artefact of the bridge build lands in
`target/debug/build/<package>/<hash>/out/` instead of `target/debug/deps/`.
That adds roughly 50 characters, and Windows still applies a 260-character
`MAX_PATH` to the file names `link.exe` opens. Halving the directory name
bought back 32 of them; `build-test (windows)` had failed with `LNK1104` on
`orthohelp_policy_warn_fixture` before the change.

Two rules follow from this:

- The truncation happens at rendering time, in `CacheKey::hash`. Keep it there.
  The digest is still computed over the full SHA-256 output, so truncation
  cannot mask a defect in how the inputs are combined.
- Treat the width as a path-length budget, not a security boundary. A
  collision costs a stale IR reuse, not a corrupt result, and 128 bits is
  already far wider than the input space. A test asserting the exact rendered
  length lives beside the hash, and `cargo-orthohelp/src/tests.rs` reconstructs
  the hosted Windows runner's longest linker path so the next lengthening fails
  on Linux instead.

### Bridge build environment

The bridge build starts a nested `cargo build`. Its environment policy lives in
`cargo-orthohelp/src/bridge_build_environment.rs`. `BuildEnvironment` selects
named build controls from the parent process, then clears the child's inherited
environment and reapplies only those selected values. This keeps unrelated
application variables out of the build while preserving the Cargo and toolchain
settings the nested command needs.

The policy combines a closed allow-list with two narrow dynamic name patterns:
Cargo target linker or rustflags settings, and Cargo registry index settings.
Proxy and registry-index values are omitted when they are non-UTF-8 or contain
`@`, `?`, or `#`, preventing credential-bearing URLs from reaching the child. If
`RUSTC_WRAPPER` names `cargo-llvm-cov`, that wrapper is omitted because the
coverage CLI is not a compiler wrapper for the nested Cargo process. Other
selected Rust flags and profile settings pass through unchanged.

The selection rules are tested with injected environment lookups and inspected
child command environments. Tests verify both which values are selected and
that unrelated inherited variables do not reach the nested build.

### Root type parsing before bridge generation

The configured root type — from `--root-type` or
`package.metadata.ortho_config.root_type` — is spliced into the generated
bridge's `main`, which is then compiled and run. It is therefore untrusted
input that reaches executable source, and it is parsed before generation rather
than escaped at the splice point.

`cargo-orthohelp/src/root_type.rs` owns that grammar. `parse_root_type` parses
the value as a `syn::TypePath`, rejects forms that cannot name a configuration
type from the separately compiled bridge, and renders the accepted path from
its parsed segments. Two rules keep the boundary narrow:

- **One call site.** `metadata::select_package` is the only caller, and it
  parses the merged CLI-or-metadata candidate before the cache key and the
  bridge template see it. Nothing downstream may re-read the raw value, and no
  other module may build a root type from text.
- **Render, never copy.** The rendered value is identifiers joined by `::`.
  Because it is rebuilt from the syntax tree, spacing variants such as
  `crate :: Config` render canonically and a statement or expression cannot
  survive parsing, however it is spelled.

Rejected forms are a qualified self type, a leading `::`, generic or
parenthesized path arguments, a bare `crate`, a leading `self`, `super`, or
`Self`, and any `crate`, `self`, `super`, or `Self` segment after the first.
That last rule is why the parser inspects the whole path: `syn` accepts those
keywords in any position, while Rust allows them only at the start, so
`demo::crate::Config` would otherwise fail in the bridge instead of here. Each
rejection reports `OrthohelpError::InvalidRootType`, which carries the caller's
original spelling alongside the reason. Adding a form to the grammar means
adding its rejection message here and a case to the `rstest` table.

`cargo-orthohelp/src/root_type_tests.rs` pins the named accepted and rejected
forms with an `rstest` table. `cargo-orthohelp/src/root_type_proptests.rs`
covers the remaining input space with four properties in two pairs. Over
arbitrary strings, whatever the parser accepts renders as identifier path
syntax only, and a rendering re-parses unchanged under a different crate name;
the second is what proves the rendering is already qualified, so a later
consumer cannot silently re-qualify it. Over paths generated from the grammar's
own building blocks — raw identifiers, combining marks, spacing variants, and a
leading `crate` — the parser must accept the input, so a run cannot pass by
accepting nothing. The oracle uses Rust's XID character classes rather than
`char::is_alphanumeric`, because an identifier may continue with a combining
mark that the alphanumeric test rejects.

`cargo-orthohelp/tests/cli_dispatch.rs` exercises both input sources with
injection-shaped values, asserting the diagnostic and the absence of the
payload's marker file.

#### The parser dependencies

`cargo-orthohelp/Cargo.toml` declares the parser with its default features
disabled:

```toml
syn = { version = "2", default-features = false, features = ["derive", "parsing"] }
```

`derive` supplies the `TypePath` syntax tree and `parsing` parses the caller's
value into it. `printing` is deliberately not enabled: the bridge renders the
validated path itself, from the segmented syntax tree, so nothing here turns a
tree back into tokens. Leaving the printer out also removes the easy route back
to the caller's spelling, which is what the boundary above requires.

The oracle needs one further crate: `unicode-ident = "1"`, a dev-dependency
that supplies `is_xid_start` and `is_xid_continue` for
`root_type_proptests.rs`. It is a dev-dependency because only the property
oracle asks which characters may appear in an identifier; the parser hands the
text to `syn` and never inspects character classes itself.

The dependency sits inside that boundary, so it reaches the
[bridge cache key](#the-bridge-cache-key) and the
[bridge build environment](#bridge-build-environment) only through the rendered
value those steps receive. The grammar it implements is specified in
[`cargo-orthohelp` design §6.1.2](cargo-orthohelp-design.md#612-root_type-grammar).
No ADR records the dependency: it implements a grammar the design document
already fixes and introduces no boundary or invariant of its own.

## Scoped and policy-based configuration discovery

Automatic discovery historically resolved one file: the candidate list was
scanned most-preferred first and the scan stopped at the first success. The
build tool that motivated the change needed an ordered, fail-closed explicit
selector chain and a stack of every file that exists, with project keys
overriding user keys while user-only keys survive. The resulting runtime types
live in `ortho_config/src/discovery/`, and RFC 0002
(`docs/rfcs/rfc-0002-config-layer-resolution-policy.md`) is their design
record: it fixes the semantics tables, the suppression gate, the drain
precedence, and the stability surface that must settle before the first release
shipping them. Read it before changing any behaviour here.

Candidate provenance is owned by candidate generation. The co-located
`ortho_config/src/discovery/candidates/provenance.rs` groups the bounded
telemetry source/scope pair and XDG decision labels. Candidate call sites
assign these values where the source is known; keep raw paths and environment
values out of them. Explicit paths and selectors remain outside
`CandidateOrigin` because they have no automatic scope. The accumulator keeps
the first source and list position while merging later scopes for duplicate
paths.

This section is about file-layer *resolution*. The agent-native,
`cargo-orthohelp` policy configuration described in
[Policy configuration test layout](#policy-configuration-test-layout) is a
different feature that shares only the word "policy".

### Type roles and how they compose

Four layers of responsibility, each thin enough to test on its own:

- `ConfigDiscovery` and `ConfigDiscoveryBuilder` own the candidate search space:
  the file names, the project roots, and the injected `EnvSource`. See
  [Environment access boundary](#environment-access-boundary).
- `ConfigFilePolicy` sits above that builder and adds the explicit selector
  chain, the two mode enums, and the scope order. `from_builder` is the
  constructor; the builder methods are chainable.
- `FileLayerOutcome` is the replayable result of `resolve_layers`. It is a
  struct rather than an enum because a successful chain can coexist with an
  earlier ignorable probe, and because a fatal selected-file failure must still
  carry the winning selector.
- `ResolvedSelection` records which selector won and where it pointed, on both
  the success and the failure path, so an error can name the selector that
  chose the offending file.

`resolve_layers` reads the environment once, at resolve time, and never returns
`Err`; failures are carried in the outcome's classified error buckets and
realized only when it is drained. Two exhaustive lists in RFC 0002 describe the
surface and are worth checking against any change: the "Reusable file-layer
resolver" section for the accessors, and "File-layer error policy" for the
four-case mapping. That document also records what has deliberately not changed:
`compose_layers`, `compose_layer`, `load_first*`, `DiscoveryLayersOutcome`,
`LayerComposition`, `MergeComposer`, and `MergeLayer` keep their signatures and
behaviour, because the new types are additive.

### First-wins and scope stacking are two code paths

`AutomaticMode` decides what automatic discovery does once it runs, and the two
variants do not share a traversal.

- `AutomaticMode::FirstWins` is the default. `compose_scoped_layers` preserves
  `ConfigDiscovery::compose_layers` exactly, by calling it directly and
  returning no origins. `compose_layers` walks the flat candidate list that
  interleaves explicit, environment, and platform entries, and stops at the
  first candidate whose `extends` chain loads.
- `AutomaticMode::StackScopes` resolves every requested scope in `scope_order`
  and appends the layers of every applicable candidate that loads, so a project
  file layers over a user file instead of replacing it.

Scope is not a concept under `FirstWins`, so a scope request is never
dereferenced there and no scope can be an origin. Within `StackScopes`, every
candidate in a scope is attempted rather than only the first that loads: that
is the mode, and it is also what makes the diagnostics complete, since a
candidate's defect is only discoverable by opening it. A failed lower-preferred
candidate therefore does not prevent the layers that did load from being
returned.

The legacy `compose_layers` is retained unchanged and the scoped engine groups
the platform generators only; explicit and environment selection belong to the
selector chain. They are two tested code paths, not one path wearing two
signatures, so a fix to one is not automatically a fix to the other.

### Selector precedence, and why it suppresses

`ConfigFilePolicy::selectors` takes an ordered chain. `resolve_layers` walks it
with `find_map` and the first selector that resolves a path wins. Resolution
reads a CLI-supplied `PathBuf` directly, and for `ConfigPathSelector::env`
reads the named variable through the discovery `EnvSource`, treating an unset
or empty value as "no selection".

A winning selector suppresses every later selector and all automatic probing.
Exclusivity is the policy's own gate, applied before automatic discovery runs;
`add_required_path` has no equivalent, because it adds a candidate rather than
suppressing the search. A required path does make a missing or failed explicit
path fatal to `ConfigDiscovery::load_first`, but a later automatic file can
still contribute layers. `ExplicitMode` decides what happens once a rung wins:

- `ExplicitMode::RequiredExclusive` is the default. A missing or malformed
  selected file produces a single terminal `selected_error` carrying the winning
  `ResolvedSelection`; automatic discovery never runs, and there is no
  fallback.
- `ExplicitMode::Optional` is exclusive but tolerant. An absent selected path
  yields no file layers while still suppressing automatic discovery; a
  malformed file is still an error.

Draining follows a fixed precedence, and the change is worth knowing because it
alters which failures surface: a `selected_error`, when present, is the sole
surfaced error and the layers are empty; otherwise `reportable_errors` always
surface, and `ignorable_errors` surface only when no layer loaded. The
reportable bucket is the genuinely new expressiveness. Previously a malformed
*automatic* file landed in `optional_errors` and was dropped whenever a later
candidate succeeded, so a broken project file could vanish behind a valid user
file.

### Scope order, and the two opposite orderings

Two orderings meet in `discovery/scoped.rs` and they run in opposite directions.
`docs/design.md` states the point authoritatively and should be read in full;
the short form is:

- The candidate list is a **preference** order, most-preferred first, because
  index 0 is the location the historic first-wins scan selects.
- A composed layer list is a **precedence** order, because a `MergeComposer`
  applies layers in the order given and the last one wins.

A scope therefore walks its candidates in reverse preference order, applying
the least-preferred location first and the most-preferred last, so the historic
winner still wins while every lower-preferred location contributes a base layer
for the keys it alone sets. This keeps "later applied wins" as the single rule
for the whole system. Emitting candidates in preference order instead would let
a fallback such as `~/.demo.toml` silently override
`$XDG_CONFIG_HOME/demo/config.toml`, inverting established behaviour the moment
a second location starts loading.

The reversal happens in one named place, `ConfigDiscovery::scope_candidates`,
so that no call site has to hold two opposite orderings in mind: everything
downstream of it merely appends in application order. A maintainer changing the
traversal should keep that property — a second reversal, or a call site that
"fixes up" the order it receives, would restore the inversion this design
exists to prevent.

`scope_order` is a *request*, not a record. The default is
`[System, User, Project]`, and later scopes override earlier ones, so project
layers naturally override user layers. A scope contributes nothing when none of
its candidates loads, or when every layer it produced was already contributed
by an earlier scope.

Two invariants make that stacking deterministic, because the loader
de-duplicates and detects `extends` cycles only within a single chain:

- De-duplication is by **canonical** path across the whole composition, keeping
  the earliest position in application order, which within a scope is the
  lowest-precedence one. Keying on the canonical path the loader already stored
  collapses aliases and symlinks without changing public layer metadata, and it
  stops a file reachable from two places from contributing two layers and
  silently doubling append-strategy vectors. A parent reached by two children
  applies once, at the position its first child gave it; both children still
  override it.
- The `extends` chain of each file remains parent-first, so a parent is still
  applied before the child that overrides it. `extends` resolution is
  chain-local, with each file resolving its own parents against its own visited
  set, and a cross-scope cycle is reported with the same cyclic-extends error
  as a within-chain cycle.

### Inspecting and replaying a `FileLayerOutcome`

The load-bearing requirement is that the layers are resolved once and reused:
the same outcome is peeked for an early scalar read, then replayed into the
merge. The accessors split by purpose rather than by field.

- Early inspection, before any merge runs. `selection()` returns the winning
  `ResolvedSelection`; `selected_error()` returns the fatal selected-file error;
  `reportable_errors()` returns the non-fatal errors that should always be
  reported; and `merged_file_value()` folds the loaded layers into one JSON
  object for a scalar-only peek, such as a diagnostics flag that governs how
  later errors are rendered.
- Provenance for an operator-facing "what loaded" trace. `origins()` returns the
  scopes that actually contributed, and it does **not** echo `scope_order`: a
  requested scope whose candidates were all absent, or whose every layer was
  already contributed by an earlier scope, is not an origin. Under `FirstWins`
  it is always empty, and a failed explicit selection reports none either,
  because selection is not automatic discovery. That is why the report is
  computed inside the scoped engine rather than reconstructed by the policy.
- Replay, which reads no files because the layers are already resolved.
  `push_into` drains the layers into an existing `MergeComposer`;
  `into_layers_and_errors` drains them plus the classified errors into a
  caller-owned buffer, which is the shape the generated loader already feeds to
  `LayerComposition::new`; and `into_result` is the convenience form that
  aggregates into an `OrthoResult` instead. Both drains call one private
  helper, so the order above has a single source of truth rather than two
  restatements.

`merged_file_value` is deliberately narrow. The fold covers scalar keys only: a
collection-typed key reflects last-file-wins rather than the field's append or
keyed-merge strategy, so only scalars should be read from it. Widening it later
would be safe; broadening the claim and then narrowing it would not.

### The derive attribute plumbing

A struct opts into this path by setting any policy key alongside the existing
discovery keys:

```rust
#[ortho_config(discovery(
    app_name = "demo",
    env_vars = ["DEMO_CONFIG"],
    explicit_mode = "required_exclusive",
    automatic_mode = "stack_scopes",
    scope_order = ["user", "project"],
    project_file_name = "demo.toml",
    project_root_from = "directory",
))]
struct DemoConfig { /* ... */ }
```

`ortho_config_macros/src/derive/parse/discovery_attrs.rs` parses the keys, and
`uses_policy` is what selects the emitter: a struct setting only the
pre-existing keys keeps generating the legacy loader verbatim, while an opt-in
struct routes through `build_policy_based_loading` in
`ortho_config_macros/src/derive/policy_impl.rs`, which assembles a
`ConfigFilePolicy`, calls `resolve_layers`, and drains it with
`into_layers_and_errors`.

- `env_vars` is an ordered alias chain, resolved into `ConfigPathSelector::env`
  rungs in the order written. It is mutually exclusive with the single
  `env_var`, which is a compile error because the combined precedence would be
  ambiguous. A struct that sets only `automatic_mode` still honours `env_var`;
  the emitter prefers `env_vars` when it is non-empty, so opting into the
  policy path cannot silently drop the override a non-policy struct already
  honours.
- `explicit_mode` and `automatic_mode` accept the string forms of the runtime
  enum variants and are validated at compile time. Their defaults reproduce the
  existing behaviour: `first_wins` for automatic mode, and `required_exclusive`
  for explicit mode. An unrecognized string is a compile error naming the
  accepted set.
- `scope_order` lists scopes by name — `system`, `user`, or `project` — and is
  validated at compile time.
- `project_root_from` names a CLI field to read at run time, which is the part
  static attributes cannot otherwise reach: the generated code checks the
  parsed CLI value and calls `project_root` when it is present. The macro
  rejects the attribute unless the field exists, is not `skip_cli`, and is a
  `PathBuf` or `Option<PathBuf>`. The value is the Rust field identifier, not
  the serde rename, because the wiring is code-level.
- An injected environment source still reaches the builder on this path, so a
  `load_from_iter_with_sources` caller's `MapEnv` is honoured for both the
  selector rungs and automatic discovery. Without that step, discovery would
  read the real process environment instead.

The derive grammar and the runtime enum strings become a public grammar once
shipped, which is why RFC 0002 stages the derive extension last. The static
grammar also cannot express every policy — a root derived from two fields, or
conditional scopes — so the runtime `ConfigFilePolicy` remains the escape hatch
for an application that builds one by hand and bypasses the derive.

### Testing these diagnostics

Each refusal above has two tests, and they are not duplicates of one another.
The unit tests in
`ortho_config_macros/src/derive/parse/tests/discovery_validation.rs` call the
parser directly and assert the *message string* and the variant it belongs to;
that is the place a message is changed. The trybuild fixtures under
`ortho_config/tests/ui/` compile a small derive and pin the *rendered form* —
the message together with the span the compiler points at — which is the only
way to catch a diagnostic that still says the right thing in the wrong place.

Five fixtures cover the policy and discovery vocabulary:

- `policy_explicit_mode_invalid_value` and
  `policy_automatic_mode_invalid_value` for the two mode enums, each using a
  near-miss spelling so the fixture exercises the rejection rather than a typo;
- `policy_scope_order_invalid_value` for a scope name outside the three;
- `policy_project_root_from_skipped` and
  `policy_project_root_from_wrong_type` for the two `project_root_from`
  refusals the field lookup reaches. The third — a name matching no field at
  all — is covered by a parser unit test, which is why no fixture mirrors it.

Each `.stderr` is compiler output rather than a handwritten guess: emit it with
`TRYBUILD=overwrite cargo test -p ortho_config --test compile_fail`, then
re-run the same command with `TRYBUILD` unset to confirm. A snapshot that
drifts fails under the default, which is what makes the pair a check rather
than a record; a fixture whose code compiles clean is reported by trybuild as a
case that failed to fail, so add the `.rs` and `.stderr` together.

## Environment access boundary

`EnvSource` is the crate's injectable environment. `ProcessEnv` is the default
and preserves the historical behaviour; `MapEnv` models a closed set of
variables for tests.

### Ownership and permitted call sites

- `EnvSource` is owned by the discovery subsystem. `ConfigDiscovery` holds one
  as `Arc<dyn EnvSource>`, supplied through
  `ConfigDiscoveryBuilder::env_source` and defaulting to `ProcessEnv`.
- `ScanEnvSource` is owned by the merge boundary. `CsvEnv` accepts one through
  `with_source`, and the derived loader receives it through
  `OrthoConfig::load_from_iter_with_sources`.
- The discovery candidate reader and subcommand file discovery are the only
  production readers of `EnvSource`, and neither calls `std::env::var_os`
  directly: both go through the `EnvSource` implementation they are handed.
- The process-backed loaders are the legacy/default wrappers. They route their
  lookups through `ProcessEnv`, whose `get` is the crate's only
  `std::env::var_os` call.
- `GlobalConfigSources` is the `hello_world` application's narrow composition
  context. Its global and greeting-default loaders pass lookup and scan sources
  to the appropriate boundaries. Greeting-default loading also requires an
  explicit file base for `SubcommandFileContext`, so its source-aware path does
  not inspect the process working directory. It supplies clap match metadata
  with no explicit options so a clap default does not override an injected file
  or environment value. The existing no-argument loaders remain process-backed.
  File-only greeting overrides take a lookup source without acquiring the scan
  capability. This context belongs only at the example's configuration-loading
  call sites, not in command construction.
- `message::build_take_leave_plan_with_greet_loader` is a private composition
  seam owned by the `hello_world` message module. The public
  `build_take_leave_plan` supplies the process-backed greeting loader; message
  tests may supply explicit defaults or load them through
  `load_greet_defaults_with_sources` and `GlobalConfigSources`. Keep this seam
  within greeting/farewell composition and its tests; source selection remains
  with the configuration-loading caller.
- `test_support::sample_config` is the `rstest` fixture that loads the shipped
  sample files through closed sources. It is the single place that copies
  `config/baseline.toml` and `config/overrides.toml` into a fixture root and
  resolves the sample greeting defaults, so message tests inject it rather than
  repeating that setup. It belongs to the example's test support surface, not
  to production composition.
- Example tests may pass a `ConfigDiscovery` with explicit project roots to the
  crate-private override loader. Source injection alone does not disable
  project-root or current-directory candidates. Tests needing no ambient
  candidates must configure the discovery builder and set `XDG_CONFIG_DIRS` to
  a fixture directory when applicable, since an unset value selects the
  platform's system fallback.
- The `hello_world` override-test setup functions each stage one explicit,
  XDG, or local-app-data fixture and return its closed `MapEnv`. They belong
  only to the override scenario table; other tests use `ConfigFixture` and
  select their own source to keep setup and precedence assertions visible.
- The `extends` integration tests keep their `ConfigFixture` in
  `ortho_config/tests/support/extends_fixture.rs`. It writes a temporary
  `.config.toml` through `cap_std::fs_utf8::Dir` with `camino` paths, requires
  it with the generated `--config-path` flag, and passes an injected discovery
  `MapEnv` plus a separate merge `MapEnv`. Keep discovery tests on explicit
  builder setups so their candidate and environment cases remain visible; this
  fixture composes the existing lookup and merge boundaries rather than
  expanding the environment API. Cycle and missing-file cases inject a valid
  merge value to isolate the file error.
- It is **not** a general environment service. Adding readers elsewhere in the
  crate requires a decision about scope, not a call site.
- Subcommand file loading may use `SubcommandFileContext` for named lookup of
  `HOME`, `USERPROFILE`, and XDG configuration keys while resolving candidate
  files from its explicit base. On non-Unix and non-Redox targets it may also
  use the source's native platform configuration-directory fallback. It must
  not enumerate variables or become a general-purpose environment service.
- `first_existing_xdg_candidate` is private to subcommand path
  discovery and is called only by `push_xdg_candidates`. It skips `NotFound`
  and propagates other metadata errors with the candidate path.
- The derived `SelectedSubcommandMerge::load_and_merge_selected_with_sources`
  uses that file context and a separate `SharedScanEnvSource` to merge the
  selected enum variant. Its file base and environment values are supplied by
  the caller; the existing `load_and_merge_selected` remains process-backed.
  `SelectedSubcommandSources` groups the two capabilities only for
  `load_globals_and_merge_selected_subcommand_with_sources`; its global loader
  remains caller-owned. Manual trait implementations must override the injected
  method or receive `SourceInjectionUnsupported`, without falling back to the
  process environment.

### Composition rules

- **Lookup by name only.** There is deliberately no enumeration method. RFC 0001
  makes "the crate never scans the whole process environment" a safety property
  of environment access: a process holding unrelated secrets must never have
  them enumerated, copied, or logged. An enumeration method here would void
  that guarantee for every holder of an `EnvSource`, however careful individual
  callers were.
- **The merge layer uses a different abstraction.** `CsvEnv` legitimately scans
  a prefix because `figment::providers::Env` does, so its injectable path takes
  `ScanEnvSource`, a separate explicitly named type. The scanning capability is
  visible in the signature rather than latent in a trait whose other users must
  not scan. Callers can use one `Arc<MapEnv>` by coercing cloned `Arc`s to
  `SharedEnvSource` and `SharedScanEnvSource`;
  [#412](https://github.com/leynos/ortho-config/issues/412) completed this path.
- **`EnvSource` injection into `CsvEnv` remains out of scope.** The merge
  layer accepts only the scanning capability; `EnvSource` is discovery-only.
  Adding an `EnvSource`-shaped constructor to `CsvEnv` would either require
  enumeration on that trait — voiding the guarantee above — or silently read
  the process environment behind an injected-looking API.
- **Injected merge providers are declarative.** Injected `CsvEnv` loading
  replays only the declarative prefix, case, split, and CSV options. Calling
  `CsvEnv::with_source` after `map()` or `filter_map()` is rejected because
  arbitrary closures cannot be replayed against an injected `ScanEnvSource`.
- **Nested environment keys merge recursively.** `csv_env::merge` is private to
  the provider and is not a general merge engine. It accumulates one nested
  dictionary per variable: sibling keys under a shared parent are unioned, two
  leaves at one key take the later value, and an object paired with a leaf is
  rejected with a `figment::error::Error` naming the dotted path and both type
  names. The check is order-independent because `ScanEnvSource` adapters may
  enumerate in any order; see
  [ADR-0028](adrs/adr-0028-reject-scalar-object-collisions-when-merging-environment-keys.md).
- **Value parsers are values, not key transforms.** A `CsvEnv::value_parser`
  registration is a callable held in the provider, like a `map` closure, but it
  never changes a key. Both source paths therefore apply it to the same
  transformed key, and the registry is part of the cloneable provider state so
  a cloned provider keeps its parsers.
- **Owned returns, deliberately.** An `impl Iterator` return would be
  return-position `impl Trait` in traits (RPITIT) and make the trait unusable
  behind a trait object, forcing `ConfigDiscovery<S>` generics to leak through
  the derive-generated `load()` and every call site. Configuration resolves
  once per process, so the allocation is immaterial.
- **`home_fallback` defaults to `None`.** `ProcessEnv` overrides it by
  default, and custom sources may too. See the users' guide for why an injected
  source must be able to suppress the platform lookup.
- **`config_dir_fallback` defaults to `None`.** Only non-Unix and non-Redox
  subcommand discovery uses it. `ProcessEnv` retains `directories::BaseDirs`
  native-path behaviour; `MapEnv` stays closed, and custom sources may supply
  an explicit native configuration root for deterministic tests.

### Value parser dispatch

`CsvEnv::value_parser` is the public builder for the per-path hook described in
[the design document](design.md#49-comma-separated-environment-lists),
and the registry behind it is deliberately private. `ValueParsers` in
`csv_env/value_parser.rs` is a map from case-insensitive `Uncased` paths to
`Arc`-shared callbacks of type `Parser`, whose signature is
`Fn(&str) -> Result<Value, Error> + Send + Sync`. It offers only `insert`,
`get`, and `is_empty`. The `Options` struct in `csv_env/options.rs` owns the
registry as its `value_parsers` field, so the parsers are part of the cloneable
provider state: cloning a `CsvEnv` shares the callbacks through the `Arc` and
keeps exactly the parsers it had when it was cloned.

Dispatch is shared between the two environment sources. `collect_data` in
`csv_env/mod.rs` gathers entries either from Figment's process iterator or from
an injected `ScanEnvSource`, and then calls `parse_entry_value` for every entry
before nesting it. Both paths therefore reach the same hook, and a provider
with no registrations pays nothing: `parse_entry_value` consults `is_empty`
first and otherwise falls back to the default `parse_value` and `parse_scalar`
rule whenever no parser matches the key.

Two newtypes make that contract explicit. `RawValue` keeps the raw, untrimmed
text a registered parser receives distinct from the trimmed text the default
rule parses, so a strict parser can reject whitespace the default accepts.
`ConfigKey` is the already-emitted, normalized dotted path used to attribute a
parser failure. Both are `Copy` borrows, so wrapping a key or a value does not
itself allocate; the default rule and error attribution still allocate where
they already had to.

Registration and lookup differ on purpose. `insert` trims whitespace around
each dot component so a caller can write `" database.enabled "`, but `get`
compares the emitted key exactly. Figment trims the whole key while preserving
whitespace inside a component, so an emitted `database. enabled` is a distinct
path and must not inherit the parser registered for `database.enabled`. A path
containing an empty component, including the empty path, registers nothing;
that is a silent no-op rather than an error, because the builder stays
infallible and no emitted key can contain an empty component. Registering the
same path twice keeps the later parser.

A parser failure becomes a `CollectError`, which pairs a `CsvEnvFailure`
category with the boxed provider error. `prefix_path` prepends the non-empty
components of the `ConfigKey` to the error's path and preserves the parser's
own relative suffix; only the head of a chained error is attributed, so later
entries keep their own paths. `Provider::data` then reduces the category through
`merge_telemetry::csv_env_failed`, which also selects the `process` or
`injected` source label. `CsvEnvFailure` is the closed set of collection
failures: `OpaqueKeyTransform` maps to `opaque_key_transform`, `InvalidNesting`
to `invalid_nesting`, and `ValueParser` to `value_parser`. Adding a variant is
the only way to introduce a category, so keep the enum and the vocabulary in
[environment merge telemetry](#environment-merge-telemetry) in step.

### Process-backed environment test probes

Tests that compare `CsvEnv` process behaviour with an injected `MapEnv` must
run the process-backed provider in a child with a cleared environment and only
the explicit probe inputs. Keep the probe ignored during ordinary test runs and
require a dedicated opt-in environment marker before it reads or emits process
data, so accidental direct invocation cannot expose ambient variables. Run one
exact probe at a time with `--show-output --test-threads=1`, validate exactly
one dedicated output marker, and compare the child's result in the parent with
the injected provider's result. Prefix child inputs with a test-specific key so
runtime variables such as LLVM coverage settings cannot enter the comparison.
Coverage settings are the one deliberate exception: `.env_clear()` also drops
`LLVM_PROFILE_FILE`, so a probe running under instrumentation forwards it
through `test_helpers::coverage::resolve_profile_path` to keep the child's
profile next to its parent's.

Telemetry probes follow the same child-process boundary for the real process
source. Exercise injected sources separately in the parent, and assert both
that the event vocabulary stays bounded and that input sentinels never appear
in captured fields. This keeps process collection, injected-source coverage,
and redaction checks explicit without copying the parent's environment into a
probe.

## Dependency management

Cargo dependencies in this workspace follow strict version pinning rules so
that builds remain stable and reproducible across contributors and continuous
integration (CI) environments.

- Use SemVer-compatible caret requirements for every dependency declared in
  `Cargo.toml`, for example, `some-crate = "1.2.3"`. This is Cargo's default
  and accepts non-breaking minor and patch updates while rejecting breaking
  changes from a new major version.
- Do not use wildcard (`*`) or open-ended inequality (`>=`) version
  requirements. They admit unpredictable upstream changes into the build and
  are forbidden in this workspace.
- Reserve tilde (`~`) requirements for the narrow case where a dependency must
  be locked to patch-level updates for a specific, documented reason. Record
  the rationale alongside the dependency entry or in the related design
  document, so a later reader can re-evaluate the constraint.
- Keep dependencies current. When upgrading a crate, run the full quality
  gates (`make check-fmt`, `make lint`, `make test`) and, where the upgrade
  changes behaviour or public API, update the relevant design document, ADR, or
  migration guide.
- Capture substantive dependency choices, such as adopting or replacing a
  crate, in an ADR following the documentation style guide. Reference the ADR
  from the design document and from this guide where future contributors should
  be aware of the decision.

### Workflow pins and Dependabot

Dependabot owns scheduled dependency updates through `.github/dependabot.yml`:

- Root GitHub Actions updates run daily and use the `dependencies` and
  `github-actions` labels.
- Root Cargo workspace updates run daily and use the `dependencies` and
  `cargo` labels.
- Python test requirements in `scripts/` update daily and use the
  `dependencies` and `python` labels.
- The root `rust-toolchain.toml` updates daily through the independent
  `rust-toolchain` route, using the `dependencies` and `rust-toolchain` labels.
  [Toolchain pin and freshness](#toolchain-pin-and-freshness)
  explains why the interval is daily and carries no cooldown.
- The Cargo entry's `ortho-config-fluent-bundle` group takes `ortho_config` and
  `fluent-bundle` together, ahead of the `minor-and-patch` catch-all (the
  Concordat dependency-family rule requires a group for that pair, because the
  two share `FluentValue` types). `ortho_config` is a workspace crate that
  Dependabot never offers, so the group in practice keeps `fluent-bundle` in
  one pull request. `tests/workflow_contracts/dependabot_family_group_test.py`
  holds it.

GitHub Actions updates include calls into `leynos/shared-actions`. Contract
tests that assert a caller's exact commit SHA create a lockstep dependency:
every time Dependabot opens a bump PR, the test fails until a human edits the
pinned constant to match. That defeats the purpose of automated dependency
updates and turns a routine bump into a manual chore.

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

One narrow exception exists, and it is worth stating because it looks like a
violation. `sccache_wiring_test.py` names `32c8ea64` in a set of pins that
install sccache while exporting neither half of its wiring, and fails if the
workflows return to one of them. That is not a lockstep on the current value:
it never fails a forward bump, it hard-codes nothing that Dependabot will
change, and it exists because reverting the pin is the one edit that would undo
this wiring while leaving every other assertion here green.

### sccache: the wrapper and the backend

sccache needs two halves to do anything. The rustc wrapper makes the compiler
run through it; the backend gives the cache somewhere to live. Either half
alone is worse than neither, because the job pays the install and reports
nothing amiss.

This repository ran with neither. The shared Rust setup action installs sccache
whenever `use-sccache` is true, which is its default, and at pin `32c8ea64` it
exported no wrapper and selected no backend. Every Rust job installed sccache
and compiled uncached, which is visible only as a slow build.

The two halves are now set in different places, deliberately:

| Half                  | Where it is set                        | Why there                                                                                         |
| --------------------- | -------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `RUSTC_WRAPPER`       | the shared action, not this repository | it must be the absolute path of the sccache the action installed                                  |
| `SCCACHE_GHA_ENABLED` | job-level `env:` in this repository    | it is a choice about where the cache lives, and the action stands aside when a caller has made it |

*Table 1: Which half of the sccache wiring is set where, and why.*

`RUSTC_WRAPPER` is deliberately absent from every workflow here. A bare
`RUSTC_WRAPPER: sccache` resolves through `PATH`, and an invocation that
resolves nothing compiles uncached without entering the hit-rate denominator,
so the statistic a reader would check cannot show the failure; whitaker #409
measured 69 such invocations after switching to the action's absolute path. The
action also stands aside when the caller has already set the variable, so a
value here would silently replace the path with the bare name.

Three jobs run the shared Rust setup and select the backend: `build-test` and
`binstall-packaging` in `ci.yml`, and `coverage-upload` in `coverage-main.yml`.

Two Rust lanes are outside this, each for its own reason:

- `mutation-testing.yml` calls a reusable workflow. Caller job `env:` does not
  propagate into one, and that workflow exposes no sccache input, so there is
  nothing to set from here.
- `verify-published-assets` in `release.yml` runs the setup but compiles
  nothing: it dry-runs `cargo binstall` against already published archives.
  Note that it is *not* excluded by the action's own
  `github.event_name != 'release'` guard, which a reader might assume. This
  workflow triggers on a tag push and on `workflow_dispatch`, never on the
  `release` event, so that guard never fires here.

`rust-build-release` and `mutation-cargo` are exempt from the one-SHA
assertion. Every other reference into the shared-actions tree sits at
`0eabb6bc0714` today, where the repin that brought in install-whitaker 0.2.12
left them; those two stay at `7d751eded578`. The exemption remains an allowance
for them to diverge without the contract reporting a partial repin, as they did
after the CodeScene coverage adoption's repin: neither serves a lane this
wiring governs, `rust-build-release` is the release build the action excludes
from sccache, and `mutation-cargo` is a reusable workflow, which caller job
environments cannot reach. Moving either is a separate change that needs its
own evidence.

The allowance is proved in both directions rather than assumed. Moving
`rust-build-release` to a SHA of its own leaves the contract passing, which is
the exemption working; adding a sibling whose path merely begins with an exempt
one, such as a `rust-build-release-extra`, fails it, because the exemption is
keyed by the whole path inside the shared-actions tree and matched by equality
rather than by prefix.

`sccache_wiring_test.py` holds four things: that every reference into the
shared-actions tree sits at one SHA, so a partial repin cannot pass while the
guide claims otherwise; that the pin is not one of the revisions known to
export neither half; that no workflow sets `RUSTC_WRAPPER`; and that every job
discovered to run the shared Rust setup selects a backend, with the exclusions
named individually and with their reasons rather than as a blanket allowance.
The discovery is itself pinned, because the other assertions are all satisfied
by a sweep that finds no jobs.

Two of its sweeps are open rather than enumerated, and both had to be widened
after review found them closed. References are matched by the
`leynos/shared-actions/` prefix with `rust-build-release` and `mutation-cargo`
named as the exceptions, rather than by listing the four paths in use today: a
governed reference added later under an unlisted path would otherwise sit at
any SHA it liked while the contract reported agreement. And workflows are read
from both `*.yml` and `*.yaml`, because GitHub runs either, so a sweep over one
suffix claims repository-wide coverage while ignoring half the places a Rust
job can be declared.

Each caching job also ends with a `Report sccache statistics` step, and the
contract requires it. The wiring is invisible from the outside: a job with a
wrapper and a job without one both succeed, and only sccache's own compile
request and hit counts tell them apart. The step invokes the binary through
`SCCACHE_PATH` rather than by name, for the same reason the wrapper is not set
by name, and it runs on failure too, because the statistics of a failed build
are often what explain it.

Read the second run of a branch, not the first. The first stores into an empty
cache, so its hit rate says nothing about whether the wiring works. Compare
compile requests as well as hit rates: an invocation that resolved no wrapper
never enters the denominator, so a wrapper defect raises the request count
rather than lowering the rate.

Nine mutations are caught: one reference left at the old pin, the backend
removed from a job, `RUSTC_WRAPPER` set by name, the sweep narrowed so it finds
nothing, an excluded job quietly gaining a backend, the statistics step
removed, the statistics reported through a bare `sccache` rather than
`SCCACHE_PATH`, a governed reference added under a new path at a different SHA,
and a Rust job declared in a `.yaml` workflow without a backend. The last two
passed before the sweeps were widened, which is how they were shown to be real
rather than theoretical.

### Workflow contract gate

`make test-workflow-contracts` runs two stages against the checked-in workflow
and Make sources. The first is the shared CV-005 contract library,
`cv005-contracts check --repository .`, run through `uv tool run` on Python
3.13 from the full commit named by `CV005_CONTRACTS_REF`; it needs `uv` and
network access to fetch that commit. The second is the repository's own
contracts in `tests/workflow_contracts`. The target is separate from
`make test` because it needs neither a Rust toolchain nor the workspace's
Python test requirements. The second stage is this command:

```bash
uv run --with 'pytest>=8,<10' --with 'pyyaml>=6,<7' \
    --with 'hypothesis>=6,<7' pytest \
    tests/workflow_contracts --doctest-modules -q
```

Three things about that command are deliberate. The requirements are named
inline rather than taken from `scripts/requirements-test.txt`, so the gate
stays runnable on a checkout with no virtual environment. Each carries an upper
bound, because the target has no lockfile and a future major release of any of
them could change collection or doctest behaviour with no edit to this
repository. And `--doctest-modules` collects the examples in the support
modules, so an example that stops matching the helper it documents fails the
gate rather than ageing quietly.

`tests/workflow_contracts/makefile_support.py` holds the helpers the contracts
share for reading a Makefile: recognizing a recipe line, and extracting the
subcommand a target hands to a tool. It is support code, not a contract, so it
contains no test functions; its own executable examples are what
`--doctest-modules` collects. Contracts that read a workflow parse the YAML
document rather than matching its text, so a re-indentation cannot change a
verdict.

### Whitaker in continuous integration

In continuous integration (CI), the Linux lint leg installs Whitaker through
the shared `leynos/shared-actions/.github/actions/install-whitaker` action,
pinned to a full commit hash (SHA, the Secure Hash Algorithm identifier of a
Git commit), in a step named `Install Whitaker` that is guarded to
`matrix.platform == 'linux'`. The action owns the install: it takes a
digest-verified, prebuilt `whitaker-installer` (0.2.12 by default), passes
`--no-source-fallback`, preinstalls the prebuilt `dylint-link`, authenticates
with `github.token`, and caches the installer itself. The repository therefore
carries no resolve, cache or install script for it. Whitaker's lint suite is a
rolling release, so the suite is not pinned here; the pinned action revision is
what stays fixed.

The concordat QG-002 rule accepts a revision of that action only if it is a
shared-actions commit, from the revision that first carried the install rules
onwards, that either leaves the action directory content-identical to an
approved root or is itself approved as a new root (concordat #331 approved the
revision that defaults whitaker-installer to 0.2.11; the pin now sits at one
that defaults to 0.2.12), so the pin moves with the other shared-actions
references (the one-SHA contract in `sccache_wiring_test.py`, which exempts
`.github/actions/rust-build-release` and
`.github/workflows/mutation-cargo.yml`; those two may sit at their own full
commit hashes, and the Whitaker pin follows the rule for every non-exempt
reference). The workflow contract `whitaker_install_test.py` asserts exactly one
`Install Whitaker` step, using the action at a full commit hash, with no
script of its own, on the Linux leg only.

Whitaker takes none of the
[development build standard](#development-build-standard). `make lint-whitaker`
deliberately assigns `STRICT_RUSTFLAGS` alone and never `GATE_RUSTFLAGS`,
because Whitaker runs on the toolchain its installer manages rather than on
this repository's pinned nightly, and `mold` is not a prerequisite it can rely
on. `build_standard_routing_test.py` holds the assignment to exactly
`-D warnings`.

### Responding to `bumpy_road_function` findings

`bumpy_road_function` reports a function whose separated clusters of nested
conditional and early-return logic run together. Because the suite is a rolling
release, a suite revision can change how an existing construct is scored
without any commit in this repository, so a branch that passed yesterday can
fail after a reinstall. Reproduce a finding with `make lint-whitaker` before
changing code, record the installed suite revision, and confirm the check is
not vacuous: the lint must still fire on a deliberately bumpy function.

Findings are refactored, not suppressed. Split each flagged function into named
helpers with declared inputs and outputs, preserving its observable behaviour,
its error variants, and its diagnostic spans. Do not change the threshold in
either direction, or exclude a crate, without a maintainer decision; the lint's
strictness is repository policy, and the shared suite already tunes its
weighting upstream.

The derive parsing entry points are the worked example. A top-level matcher
routes each attribute family, and each recognized key delegates the actual
value parsing to a helper such as `parse_default_from_meta`,
`apply_struct_doc_attr`, `apply_field_attr`, or `parse_field_entry`. Keeping
each helper to one decision keeps the weighted clusters apart while leaving
each parse contract in one readable place.

Test and helper targets are in scope too. A hosted lint log can stop at the
first failing library target, before the suite reaches a `tests/` target or a
test-support crate, so a log that ends at a library failure says nothing about
them. A successful hosted run covers those targets, and `make lint-whitaker`
reaches them locally because it passes `--all-targets`; run it, or the whole
`make lint`, before concluding that they are clean. The boundary-test and
test-helper findings for issue #697 were resolved the same way: the render
helpers and the serialization regressions now name the steps they used to
inline, and every concurrency, deadline, ordering and closure assertion stayed
in place.

### The advisory Clippy-on-beta lane

`clippy-beta` is the early-warning job for lints that have landed on the Rust
beta channel but not yet on the pinned toolchain. It is advisory at the *job*
level, through `continue-on-error: true` next to `runs-on` rather than inside
the lint step. Job scope is what keeps a new beta lint from blocking a merge
while still leaving each leg's own result visible; the pinned-toolchain
`build-test` job remains the required one, and `clippy-beta`'s own
`fail-fast: false` is what stops a failing Linux leg from cancelling the
Windows one before it reports.

The job runs on `ubuntu-latest` and `windows-latest`, and the Windows leg earns
its machine. `make lint-clippy` compiles materially different source on the two
platforms: `cargo-orthohelp/tests/powershell_windows.rs` is gated behind
`cfg(windows)` and is not compiled anywhere else, and the same is true of the
MSVC branch of `ortho_config/tests/documentation_examples/cargo_runner.rs`. On
2026-09-28 the job failed on four lints in the first of those — a `Result`
predicate and three constant-size chunk iterators — none of which a Linux-only
leg can see.

The lane's strictness is not written into the workflow. Both this job and the
pinned `build-test` job call `make lint-clippy`, whose flags come from the
Makefile's `CLIPPY_FLAGS`
(`--workspace --all-targets --all-features -- -D warnings`). CI states the
strictness once, in the Makefile, and
`tests/workflow_contracts/clippy_beta_test.py` asserts both ends: the job's
platforms and advisory scope, and the target it calls.

The beta step also sets `BUILD_STANDARD: '0'`. Beta refuses the nightly-only
flags the [development build standard](#development-build-standard) restates,
`-Zthreads=8` among them, so the lane turns the standard off for the whole
invocation. That also makes the build-tools preflight a no-op, so the job
installs neither `mold` nor the pinned nightly. `clippy_beta_test.py` asserts
that the step selecting beta sets the switch to `0`.

## Development build standard

The development build standard is what a contributor's builds, tests, lints and
type checks use unless a route opts out. It is the parallel `rustc` frontend
(`-Zthreads=8`) on every host with the default LLVM backend, plus the `mold`
linker on Linux. These compiler options require the pinned dated nightly; see
[Toolchain pin and freshness](#toolchain-pin-and-freshness). Cranelift's
unwinding limitation and the tests it ignores are recorded in the "Cranelift
development backend" section (now an opt-in) and
[ADR-0019](adrs/adr-0019-use-cranelift-for-development-builds.md).

The maintainer has made four decisions that this section records: development
and formatting use a dated nightly, dev-fast uses the parallel frontend (with
Cranelift as a disabled opt-in since 14 November 2026), Linux uses `mold`, and
Dependabot keeps the pin fresh.

### Where the flags live

For a bare `cargo` invocation, `.cargo/config.toml` is the whole statement of
the standard:

```toml
[build]
rustflags = [
  "-Zthreads=8",
  # Cranelift disabled estate-wide on 14 November 2026 (concordat ADR; review 14 May 2027). Uncomment to opt back in.
  # "-Zcodegen-backend=cranelift",
  # "--cfg=ortho_config_dev_fast",
  "--check-cfg=cfg(ortho_config_dev_fast)",
]

[target.'cfg(target_os = "linux")']
rustflags = [
  "-Zthreads=8",
  # Cranelift disabled estate-wide on 14 November 2026 (concordat ADR; review 14 May 2027). Uncomment to opt back in.
  # "-Zcodegen-backend=cranelift",
  # "--cfg=ortho_config_dev_fast",
  "--check-cfg=cfg(ortho_config_dev_fast)",
  "-Clink-arg=-fuse-ld=mold",
]
```

The estate standard is LLVM, so LLVM is the default backend here; see the
[concordat decision record](https://github.com/leynos/concordat/blob/main/docs/adrs/adr-0004-cranelift-is-not-part-of-the-rust-build-standard.md),
with review due 14 May 2027. The commented lines are the opt-in: uncomment the
backend and the `ortho_config_dev_fast` cfg together (and
`STANDARD_BACKEND_FLAG` and `STANDARD_DEV_FAST_CFG` in the Makefile). Cranelift
does not run destructors while unwinding, so the cfg ignores the
unwind-dependent tests under it. A persistent opt-in also changes the
default-only expectations in
`tests/workflow_contracts/build_standard_*_test.py` and
`cargo-orthohelp/tests/compile_time/flags_tests.rs`; a one-off `--config` or
`RUSTFLAGS` override needs neither.

The `[unstable]` table carries `embed-metadata = false`, the dev-build
footprint standard's DF-003 setting. On a dated nightly from
`nightly-2026-07-31` it keeps metadata out of the rlibs (Cargo still writes the
`.rmeta` files), which shrinks `target/`. It is a nightly-only key, so it
depends on the pinned toolchain, and it applies to every profile. A tool that
reads a standalone rlib needs the `.rmeta` file as well. Cargo does not copy
that file to the top-level profile output directory, and placing it beside the
rlib is not enough when `rustc` is invoked by hand with an explicit rlib path:
pass the `.rmeta` file from the `deps` directory with an additional `--extern`
argument. `tests/workflow_contracts/build_standard_routing_test.py` asserts the
key stays set.

`mold` ships for Linux only, so it appears under the Linux target table alone.
It is never in `[build]`, and never under `cfg(unix)`, which macOS builds also
match. macOS and Windows get the parallel frontend and keep the platform linker.

Cargo selects one `rustflags` source and does not merge them. A matching
`[target.*]` table replaces `[build] rustflags` outright, and an assigned
`RUSTFLAGS` outranks every table. `-Zthreads=8` is therefore repeated in each
source, and each Makefile recipe that assigns `RUSTFLAGS` restates the standard
through four variables:

- `STANDARD_RUSTFLAGS` is the standard for the host: `-Zthreads=8` and the
  registered `ortho_config_dev_fast` cfg name, plus `-Clink-arg=-fuse-ld=mold`
  when `BUILD_HOST_OS` is `Linux`. `STANDARD_BACKEND_FLAG` is empty by default;
  it carries the Cranelift flag only for an opt-in. `STANDARD_RUSTFLAGS` is
  empty when `BUILD_STANDARD` is not `1`.
- `GATE_RUSTFLAGS` is `-D warnings` followed by `STANDARD_RUSTFLAGS`. Every
  gate recipe that runs Cargo through the standard uses it.
- `DEBUG_RUSTFLAGS` is `STANDARD_RUSTFLAGS` alone, so a debug build keeps the
  caller's warning policy rather than imposing one.
- `RELEASE_RUSTFLAGS` is an empty assignment, which displaces the configuration
  and so gives release builds none of the standard.

`BUILD_HOST_OS` is the output of `uname -s`, or `Windows_NT` on Windows.
Recipes invoke Cargo as `$(CARGO)`, so the executable is injectable.

A gate that assigned only `-D warnings` would silently lose the standard and
still be green. `build_standard_routing_test.py` therefore holds the Make
variables equal to the configuration file for each host it names; change one
without the other and that contract fails.

Cargo ranks `CARGO_ENCODED_RUSTFLAGS` above `RUSTFLAGS`, and an empty value
still wins. A value inherited from an enclosing Cargo run would therefore
displace every route above, however carefully it was written, so the Makefile
un-exports it. A dry run cannot show an `unexport`, so the same contract reads
the directive from the file.

### Routing matrix

Which flags reach Cargo depends on the route, and three things must not be
blurred:

- Bare Cargo behaviour is the configuration file. A bare `cargo build`,
  `cargo test` or `cargo check` reads `.cargo/config.toml` and nothing else.
- Make restates the flags, because an assigned `RUSTFLAGS` displaces the file.
  The restatement is what keeps `make test` and `cargo test` building the same
  way on the same host.
- Explicit non-development routes assign `RUSTFLAGS` on purpose, and say so in a
  comment where they do. Release, coverage, packaging and the Whitaker suite
  are not development builds and take none of the standard.

The table lists, for each invocation, the flags that reach Cargo and the route
they take.

| Invocation                                           | Flags that reach Cargo                                                       | Route                |
| ---------------------------------------------------- | ---------------------------------------------------------------------------- | -------------------- |
| Bare `cargo` build, test or check (Linux)            | `-Zthreads=8` and `mold`, from the Linux table                               | Development          |
| Bare `cargo` build, test or check (macOS or Windows) | `-Zthreads=8`, from `[build]`                                                | Development          |
| `make test`, `make typecheck`                        | `-D warnings` and the host's standard, restated                              | Development          |
| `make boundary`                                      | `-D warnings` and the host's standard, restated                              | Development          |
| `make lint-clippy`: the `cargo doc` line             | `-D warnings` and the host's standard, restated                              | Development          |
| `make lint-clippy`: the `cargo clippy` line          | `-D warnings` and the host's standard, restated                              | Development          |
| `make build`                                         | The host's standard, restated; no `-D warnings`                              | Development          |
| `make release`                                       | None: an empty assignment displaces the configuration                        | Production           |
| `make lint-whitaker`                                 | `-D warnings` alone                                                          | Whitaker's toolchain |
| `make msrv-build`                                    | `-D warnings` alone, on the stable MSRV compiler                             | MSRV                 |
| `clippy-beta` lane                                   | `-D warnings` alone, with `BUILD_STANDARD=0` on `cargo +beta`                | Advisory beta        |
| Coverage in CI                                       | `-D warnings` from the job; `cargo llvm-cov` appends `-Cinstrument-coverage` | Coverage             |
| Release builds and packaging in CI                   | `-D warnings` from an explicit job-level `RUSTFLAGS`                         | Production           |
| `cargo +1.95.0 install merman-cli` in CI             | `-D warnings` from the job-level `RUSTFLAGS`                                 | Shielded             |
| Mutation testing                                     | `-D warnings` from the shared action's default                               | Shared workflow      |

*Table: How each invocation obtains its Cargo flags, and whether it takes the
development standard.*

Notes on individual rows:

- `make lint-clippy` runs two Cargo commands, `cargo doc` and `cargo clippy`,
  and the routing contract proves each separately. `make build` omits
  `-D warnings` by design.
- `make lint-whitaker` assigns `STRICT_RUSTFLAGS` (`-D warnings`) alone.
  Whitaker runs on its installer-managed toolchain and takes none of the
  standard.
- `make msrv-build` runs on a stable compiler, which refuses the nightly-only
  flags, so it assigns `STRICT_RUSTFLAGS` alone to displace the configuration.
- Releases are not a development route and are not built on a stable compiler:
  they use the pinned nightly with production flags only. See
  [Releases use the pinned nightly](#releases-use-the-pinned-nightly).
- Coverage is `generate-coverage` in the `build-test` job and in
  `coverage-main.yml`. The job-level `RUSTFLAGS: -D warnings` displaces the
  configuration, so a coverage build uses LLVM and has neither Cranelift,
  `mold` nor the parallel frontend. The custom cfg is also absent, so the
  unwind-dependent mutex-poisoning test runs in coverage. The Linux coverage
  jobs in `ci.yml` and `coverage-main.yml` put the target under `RUNNER_TEMP`
  and set `CARGO_TARGET_DIR` and `CARGO_LLVM_COV_TARGET_DIR` to the same path.
  This keeps trybuild's nested Cargo projects from discovering the checkout's
  development configuration. The Windows leg in `ci.yml` also uses a drive-root
  path to keep compiler command lines under the `CreateProcess` limit; see
  [The Windows coverage command line](#the-windows-coverage-command-line).
- The `cargo-orthohelp` trybuild harness uses `target-tuple` to identify the
  compiled target when forwarding target-specific Cargo flags to its child.
- Release builds (`release.yml`, job `build-assets`) and packaging (`ci.yml`,
  job `binstall-packaging`) set the same explicit job-level value and take the
  production route.
- `cargo +1.95.0 install merman-cli` reads this checkout's configuration on a
  stable compiler that refuses `-Zthreads`. The job-level `RUSTFLAGS` shields
  it.
- Mutation testing is a shared reusable workflow whose `setup-rust` default
  exports `RUSTFLAGS=-D warnings`, so the configuration is displaced. This
  repository does not set that value and no repository contract covers it; the
  route depends on the shared action's default.

An empty `RUSTFLAGS` assignment displaces the configuration, which is how
`RELEASE_RUSTFLAGS` works. An empty `rustflags` input to the shared
`setup-rust` action is different: it leaves `RUSTFLAGS` unset and so leaves the
configuration in force. `build_exclusions_test.py` refuses that in the excluded
jobs.

Installed tooling need not be active in every job. The coverage publisher
installs `mold` although its flags exclude it, because the suite that runs
under coverage is the suite the Linux leg runs, and that suite needs the pinned
linker.

### Installing and checking the build tools

The standard needs the pinned toolchain and Cranelift component on every host,
plus the pinned `mold` release on Linux. Two targets provision and verify them:

- `make install-build-tools` runs `scripts/install-build-tools.sh`. It downloads
  the pinned `mold` release (`tools/mold/VERSION`) for the host architecture
  and verifies it against `tools/mold/SHA256SUMS`. It refuses an unlisted
  artefact, an ambiguous file and a mismatch, and installs nothing in any of
  those cases. It then unpacks the release under `BUILD_TOOLS_PREFIX` (default
  `~/.local`) and runs `rustup toolchain install` with the channel, profile and
  components from `rust-toolchain.toml` passed explicitly. This prevents a
  `RUSTUP_TOOLCHAIN` override from selecting another toolchain. Only binary
  releases are fetched; there is no source-build fallback.
- `make check-build-tools` runs `scripts/check-build-tools.sh`. On Linux,
  `ld.mold` must be on `PATH`, must run, and must equal the pin; `rustup`, the
  pinned toolchain and its Cranelift component must be present. Every failure
  names `make install-build-tools`, and all failures are reported in one pass.
  Off Linux the linker half prints a note and passes.

The check runs before `test`, `typecheck`, `lint-clippy` (and therefore `lint`)
and the debug `build`. It never runs before `release`, `lint-whitaker` or
`msrv-build`, so a release build does not fail for want of a linker it will not
use. Under `BUILD_STANDARD=0` it is a no-op.

The Makefile puts `$(BUILD_TOOLS_PREFIX)/bin` first on `PATH` on every host
except Windows, because `-fuse-ld=mold` resolves by `PATH` order and the pinned
release must outrank any distribution `mold`. Running the scripts outside Make
means arranging that order separately.

In CI, `build-test` and the coverage publisher job `coverage-upload` call the
shared `setup-rust` action, pinned by SHA, with `install-mold: 'true'` and a
`mold-version` equal to `tools/mold/VERSION`. The call is unconditional, in the
same job, and before the first step that reaches the suite. The action is a
notice-only no-op on Windows, so no platform guard exists or is allowed. It
sets no linker flag; `.cargo/config.toml` does. The Windows leg installs
nothing because the action does nothing there, and `clippy-beta`, `msrv`,
packaging and release do not call the installer.

### The Windows coverage command line

Windows enforces two different length limits, and they fail differently. The
first is `MAX_PATH`, 260 characters, which `link.exe` reports as `LNK1104`; the
bridge cache key is sized to stay inside it (see
[The bridge cache key](#the-bridge-cache-key)). The second is the command line
`CreateProcess` accepts for a spawned process: 32,767 characters, reported as
`os error 206` before the process ever starts.

The coverage build reaches the second limit. Cargo repeats a single target root
across dependency search paths and `--extern` arguments. In run 39893695039 the
`ortho_config` library test's invocation was 33,497 characters, 730 over;
`D:\a\_temp\cov\llvm-cov-target` appeared 302 times.

`cargo-llvm-cov` normally appends `llvm-cov-target` to `CARGO_TARGET_DIR`,
while trybuild independently reads that variable through Cargo metadata. A
drive-root target makes trybuild's normalizer treat source paths as target
paths, so the Windows-only `Choose the coverage target root` step derives the
drive from `RUNNER_TEMP`, then sets both `CARGO_TARGET_DIR` and
`CARGO_LLVM_COV_TARGET_DIR` to the same `llvm-cov-target` directory. The
LLVM-specific value prevents the action from appending the suffix again. The
effective `D:\llvm-cov-target` is outside the checkout, shortens each of the
302 measured occurrences by 12 characters, and leaves 2,894 characters of
headroom. Linux also sets both variables to one target directory under
`RUNNER_TEMP`; there the reason is to keep trybuild's nested Cargo projects
outside the checkout so they cannot discover its Cranelift development flags
while compiling with LLVM coverage. Two consequences are easy to undo by
accident:

- The coverage steps must not set either target-directory variable themselves.
  The platform-specific chooser steps publish them through `GITHUB_ENV`, with
  equal values so `cargo-llvm-cov` does not append its default suffix again.
- The selected directory must stay a direct child of the drive root and
  outside the checkout. A drive-root value prefixes every source path in
  trybuild diagnostics; a longer directory spends command-line headroom once
  for every dependency path.

`coverage_command_line_test.py` holds both rules and re-derives the arithmetic
from the measured invocation, so a change that restores the long root, shortens
the margin, or moves the assignment fails the contract rather than the Windows
job.

The contract is arithmetic over measured numbers, not a runtime observation. It
derives the chosen root from the runner constant `D:\a\_temp` by taking only
its drive, prices that root at the 302 occurrences the failed invocation
contained, and holds every other part of the measured line fixed. Two limits
follow. A temporary directory longer below its drive cannot change the chosen
root, because the chooser uses only the drive, so its length is not part of the
arithmetic at all. And because the occurrence count is an input rather than a
re-measurement, an invocation that repeated the root more often would spend the
2,894-character margin without moving this projection. The hosted Windows leg
is what observes the runner the arithmetic assumes.

#### Verifying the coverage target root in use

The choosers publish through `GITHUB_ENV`, which records intent. The two
`Verify the … coverage target root` steps read it back after the second
coverage action and require the chosen directory to exist, so a chooser left
with an empty value fails the leg that owns it instead of surfacing later as a
refused command line. Reordering is caught only while the expected directory is
absent: a chooser moved after both actions can still publish the expected
values before the verification runs, and when the directory already exists the
check passes even though the actions used another root. Each step recomputes
its expected root from the chooser's own expression — the Windows step
re-derives the drive root from `RUNNER_TEMP`, the Linux step rebuilds
`$RUNNER_TEMP/llvm-cov-target` — so there is no second copy of the path to
drift.

A step-level `env` block declaring either variable is a different case, and the
steps cannot see it: the block applies only to its own step, so the check still
reads the chooser's value and passes when either pass created the expected
directory. `coverage_target_root_verification_test.py` rejects such a block at
workflow, job and step level, so that edit fails in the contract suite rather
than in the lane.

The Linux step is plain Bash, and `coverage_target_root_behaviour_test.py`
exercises its acceptance and rejection paths on every host. The Windows step
derives its root from the drive containing `RUNNER_TEMP`, which on a POSIX host
is `/`; the suite leaves acceptance to the hosted Windows leg, which runs the
step with the real directory present. Both Windows rejection tests skip where
`pwsh` is unavailable (`PWSH_REQUIRED`), and the missing-directory test also
skips when the derived directory already exists, so a passing suite on a POSIX
host establishes neither path. The check observes the environment and the
directory, not the length of any command line: a root chosen correctly but
still too long passes the check and fails at the compiler, which is what the
projection arithmetic above guards. It also observes them once, not per pass.
Both coverage actions inherit one job environment, so the variables record what
each pass was given rather than what it did, and the directory check
establishes only that the chosen directory exists, not which action wrote it.
The steps therefore report that the chosen root exists and the published
variables match, and a pass that built elsewhere would leave both checks
passing.

### Opting out with `BUILD_STANDARD`

`BUILD_STANDARD=0` turns the standard off for one invocation: the recipes then
assign no standard flags, and the build-tools check prints a note and checks
nothing. Only the advisory `clippy-beta` lane uses it, because beta refuses the
nightly-only flags. Use it for any toolchain that is not the pinned nightly,
together with `CARGO`:

```bash
make lint-clippy BUILD_STANDARD=0 CARGO="cargo +beta"
```

### Contract tests

`make test-workflow-contracts` (see
[Workflow contract gate](#workflow-contract-gate)) holds the standard in place
with four contracts, a case in a fifth, and two support modules under
`tests/workflow_contracts/`. Their method is a dry run:

```bash
make --dry-run <target> CARGO=probe-cargo
```

Make expands every variable and conditional as a real run would, and the
contract judges the command line that would have reached Cargo. Case
identifiers are distinct, so each appears by name in `pytest --collect-only`.

- `build_standard_routing_test.py` compares each development route with the
  configuration for each of four named hosts: Linux on x86_64, Linux on
  aarch64, macOS and Windows. It proves that release, Whitaker, MSRV and the
  `BUILD_STANDARD=0` opt-out are excluded, and that every standard route
  reaches the preflight before its first Cargo line. A real `make` run proves
  that a failing preflight stops the build before Cargo runs.
- `build_tools_provisioning_test.py` derives the Linux jobs that reach the suite
  from the workflows and from Make's dry run rather than listing them. Each
  must install the pinned tools first, unconditionally, without
  `continue-on-error`, with the pinned version.
- `build_exclusions_test.py` requires the coverage, release and packaging jobs
  to set a non-empty `RUSTFLAGS` with none of the standard, and requires that
  nothing re-empties it. It also holds the MSRV job; see
  [The MSRV lane](#the-msrv-lane).
- `build_tools_scripts_test.py` drives the preflight with fixture tools in place
  of the linker and `rustup`, and observes every refusal. The separate
  `build_tools_install_test.py` exercises archive verification, installation
  and the supported and unsupported architecture names with offline fixtures.
- `build_tools_test_support.py` owns the fake tools and offline archive fixtures
  used only by those two build-tools script contracts; it is not shared
  subprocess infrastructure.
- `clippy_beta_test.py` carries a case that the beta step sets
  `BUILD_STANDARD` to `0`.
- `build_standard_make.py`, `workflow_legs.py` and `workflow_shell.py` are
  support code: the first evaluates the Makefile and reads the Cargo
  configuration, the second derives a job's legs and the steps that reach the
  suite, and the third reads only enough shell syntax to identify Make goals
  and command-line `NAME=value` variables in workflow `run` steps.
  `workflow_shell.py` belongs to this interpreter and is not a general-purpose
  shell parser. A Make variable can arrive from the job `env`, the step `env`,
  or the invocation itself; the command line wins, as it does in Make.
- `workflow_legs_properties_test.py` holds Hypothesis property tests of the
  `workflow_legs` interpreter: matrix product completeness, `include` entries
  augmenting the cells whose axis values they keep (and becoming cells of their
  own when they match none), an `exclude` entry removing exactly its matches,
  degenerate matrices giving one empty leg, the string, list and mapping forms
  of `runs-on`, `matrix.<key>` substitution including the fork fallback,
  unreadable runners raising, and step `if` conditions agreeing with an
  independent oracle. They are derandomized, bounded and use no example
  database, so they are deterministic and fast. Each property is also run
  against a deliberately wrong interpreter (a dropped axis, an ignored
  `exclude`, includes appended verbatim, a swapped comparison operator, an
  always-true condition, an unsubstituted reference) and must reject it. They
  exist because the repository's workflows use one spelling of everything, so
  the real workflows cannot tell a working interpreter from a broken one, and
  the provisioning contract depends on it. Hypothesis is already declared for
  `make test-workflow-contracts` (`--with 'hypothesis>=6,<7'` in the Makefile
  target).

These contracts judge this repository's own invocations. Estate-wide policy is
audited by Concordat (`concordat artefact rule run rust-build-defaults`,
`rust-toolchain-policy` and `dependabot-update-shape`, each with `--repo .`),
which this repository does not replicate.

## Toolchain pin and freshness

### The pin

`rust-toolchain.toml` pins a dated nightly. The file is authoritative, and this
guide does not copy its date. The profile is `minimal` and the components are
`rustfmt`, `clippy`, `rust-analyzer`, `rustc-codegen-cranelift-preview` and
`llvm-tools-preview`. The pin is the newest nightly for which every component
exists on Linux (x86_64 and aarch64), Windows MSVC and macOS, checked against
the published rustup manifests.

- The nightly is needed because `-Zthreads=8`, the parallel `rustc` frontend, is
  nightly-only.
- `llvm-tools-preview` is for local `cargo llvm-cov`.
- `rustc-codegen-cranelift-preview` is the optional Cranelift backend for an
  opt-in; development builds use LLVM by default.

`scripts/build-tools-common.sh` reads the channel from `rust-toolchain.toml`,
so the installer and the check follow the pin and no second copy exists.

### Releases use the pinned nightly

Releases stay on the pinned nightly; this is a maintainer decision.
`rust-build-release` resolves the toolchain from an explicit input, then from
`rust-toolchain.toml`, then from the manifest `rust-version`. `release.yml`
passes no `toolchain` input and names no toolchain, so the
Dependabot-maintained pin governs releases. They take production flags only:
`RUSTFLAGS: -D warnings`, LLVM and the platform linker. No workflow names a
dated nightly other than the pin (estate rule RT-027).

### Dependabot keeps the pin fresh

`.github/dependabot.yml` carries a `rust-toolchain` entry on `/`. It runs
daily, sits in the catch-all `minor-and-patch` group (patterns `*`, update types
`minor` and `patch`), uses the `dependencies` and `rust-toolchain` labels, and
has no cooldown. The reasoning is:

- The estate audit requires a Dependabot `rust-toolchain` entry that is daily or
  weekly (RT-024), and a pinned dated nightly no older than 56 days (RT-023).
- The estate Dependabot-shape rule requires every entry to be daily with a final
  catch-all group (DB-005). Daily is the one interval that satisfies both
  interval rules.
- No rule asks for a cooldown, and a nightly's age is its date, so a cooldown
  would spend part of the 56-day window before the bump pull request opened.

### Bumping the pin

Dependabot proposes the bump. A human reviewing the pull request must:

1. Regenerate the trybuild `.stderr` snapshots from the compiler, never by
   hand, then re-run with `TRYBUILD` unset to confirm. Ten test binaries use
   trybuild, and they share one project directory under
   `target/tests/trybuild`, so run them one at a time (`cargo test` does; a
   parallel runner must serialize them):

   ```bash
   for t in boolean_cli_trybuild compile_fail crate_path_trybuild \
     declarative_merge_trybuild env_source_trybuild generated_lint_trybuild \
     localization_trybuild localized_parse_trybuild subcommand_trybuild; do
     TRYBUILD=overwrite cargo test -p ortho_config --test "$t"
   done
   TRYBUILD=overwrite cargo test -p cargo-orthohelp --test compile_time
   ```

   See [Testing these diagnostics](#testing-these-diagnostics).
2. Confirm from the diff that only compiler wording changed.
3. Read a red test run for layout assumptions as well as compiler wording. A
   nightly can change where Cargo writes build output: the first bump moved
   build-script output from `target/<profile>/build/<hash>/out` to
   `target/<profile>/build/<package>/<hash>/out`, which broke
   `identifier_artefact_e2e.rs` ("fixture identifier artefact was not emitted")
   after a complete build. Tests should ask where an artefact is, by bounded
   search or Cargo's JSON `out_dir`, rather than encode one layout.
4. Check the length of the longest path the Windows leg builds. Cargo 1.100
   made the new build directory layout unconditional: every artefact now lands
   in `target/<profile>/build/<package>/<hash>/out/`, and there is no flag to
   restore `deps/`. On the pin at the time of writing this moved
   `orthohelp_policy_warn_fixture`'s `.rlib` from 210 to 262 characters on a
   hosted Windows runner, over the 260-character `MAX_PATH` that `link.exe`
   still applies, and `build-test (windows)` failed with `LNK1104`. The bridge
   cache-directory name was shortened from 64 to 32 hexadecimal digits to make
   room; see [*The bridge cache key*](#the-bridge-cache-key). A newer
   dependency also widens the coverage compiler command line, which is bounded
   by `CreateProcess` rather than by `MAX_PATH`; see
   [The Windows coverage command line](#the-windows-coverage-command-line).
   Platform-specific length limits are invisible to a Linux-only gate, so check
   them by hand rather than waiting for the runner to say so.
5. Re-read the remeasurement instruction in the "Cranelift development backend"
   section of this guide.
6. Run `make install-build-tools` and `make check-build-tools` locally to pick
   up and verify the new channel.

### The MSRV lane

The workspace `rust-version` is 1.89.0 and CI exercises it. The `msrv` job in
`ci.yml` is a matrix job keyed by `toolchain`, with one leg, `"1.89"`, quoted
in YAML so that it is not read as a number. The leg installs
`${{ matrix.toolchain }}` through the pinned `dtolnay/rust-toolchain` action
and runs `make msrv-build MSRV=${{ matrix.toolchain }}`. That target is:

```bash
RUSTFLAGS="$(STRICT_RUSTFLAGS)" $(CARGO) +$(MSRV) build --workspace --all-targets --all-features
```

`MSRV` defaults to the manifest's `rust-version` as major.minor (currently
1.89), so a local run cannot drift from the promise; CI passes the matrix value
explicitly. The leg builds every workspace target with all features and runs no
test.

The lane builds rather than checks by a deliberate maintainer choice. The
estate rule RT-026 states a cost rule of `cargo check --all-targets` on the
MSRV and never a second test run. A build is stronger than a check, because it
also links, and it is still not a test run. The numeric leg, equal in
major.minor to the MSRV, is what RT-026 detects. Behaviour is established on
the pinned toolchain by `build-test`, so a test run here would only repeat it.
The command was proved by running it on 1.89.

The leg must not inherit the nightly flags. `.cargo/config.toml` carries
`-Zthreads=8`, which a stable compiler rejects, so the recipe assigns
`RUSTFLAGS` to displace it, as the coverage route does. `mold` is not required
on this leg.

`build_exclusions_test.py` and `build_standard_routing_test.py` hold the lane
in place:

- The matrix leg equals the manifest's `rust-version` as major.minor, so the
  two cannot drift, and it is quoted in YAML.
- The job installs `matrix.toolchain` and runs only
  `make msrv-build MSRV=${{ matrix.toolchain }}`. It runs no test command and
  sets no nightly flag in its environment.
- The Make recipe builds, and does not test, with
  `--workspace --all-targets --all-features`. It selects `+toolchain`, assigns
  `RUSTFLAGS` without any standard flag, and takes the toolchain it is given.

### The workspace-package warning

On the pinned nightly, Cargo warns `cargo::unused_workspace_package_fields` for
`version`, `readme`, `keywords` and `categories` in `[workspace.package]`,
because no member inherits them. They cannot simply be removed: Lading, which
`scripts/bump_version.py` delegates the bump to, and
`scripts/release_archive_naming.py` read `workspace.package.version`.

## Cranelift development backend

This section records the known limitation of the selected dev-fast backend, the
measurements that established it, and how to remeasure after a toolchain bump.
The current route is defined in
[ADR-0019](adrs/adr-0019-use-cranelift-for-development-builds.md).

Current record: Pinned channel `nightly-2026-10-16`; initial measurement on
2026-10-16; dev-fast adopted on 2026-10-23 with the test routing below.

Tracking: [issue #598](https://github.com/leynos/ortho-config/issues/598)
requires a re-measurement by 2027-04-18, whatever the pin has moved to by then.
Rewrite the record line above when that measurement is taken.

The pinned nightly is `rustc 1.101.0-nightly (2026-10-15)`. The
`rustc-codegen-cranelift-preview` component of the same date stays installed by
`rust-toolchain.toml`, so a re-measurement needs no toolchain edit.

### Known limitation

Cranelift, an opt-in since 14 November 2026, has a known unwind limitation: a
panic raised in Cranelift-compiled code does not find the unwind handler. As a
result:

- `catch_unwind` fails to catch the panic.
- Destructors do not run during unwinding.
- A panic on a spawned thread aborts the whole process with
  `fatal runtime error: failed to initiate panic, error 5, aborting` (SIGABRT).

The direct `#[should_panic]` path works. The three external-subcommand
debug-assertion tests and the empty-aggregate test use that path, so they stay
active under dev-fast. The spawned-thread mutex-poisoning test is marked
ignored only when `ortho_config_dev_fast` is set; coverage overrides
`RUSTFLAGS`, uses LLVM, and runs it.

The measurement host was x86_64 Linux (Rocky 10). Cranelift was selected the
way the standard would have carried it: `-Zcodegen-backend=cranelift` in
`rustflags`, together with `-Zthreads=8` and `-Clink-arg=-fuse-ld=mold`. A
`[profile.dev] codegen-backend` key was rejected on other grounds; see Option A
in
[ADR-0018](adrs/adr-0018-adopt-a-dated-nightly-and-the-development-build-standard.md).

### The probe

The probe is a five-case crate: a `#[should_panic]` test, `catch_unwind` on the
main thread, a `Drop` guard observed after `catch_unwind`, a spawned thread
that is joined, and a scoped thread caught with `catch_unwind`.

```rust
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
#[should_panic(expected = "boom")]
fn should_panic_is_observed() {
    panic!("boom");
}

#[test]
fn main_thread_catch_unwind_catches() {
    assert!(catch_unwind(AssertUnwindSafe(|| panic!("boom"))).is_err());
}

#[test]
fn spawned_thread_panic_unwinds_to_join() {
    assert!(std::thread::spawn(|| panic!("boom")).join().is_err());
}

#[test]
fn scoped_thread_panic_unwinds_to_scope() {
    let result = catch_unwind(AssertUnwindSafe(|| {
        std::thread::scope(|scope| {
            scope.spawn(|| panic!("boom"));
        });
    }));
    assert!(result.is_err());
}

#[test]
fn drop_runs_during_unwind() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DROPPED: AtomicBool = AtomicBool::new(false);
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            DROPPED.store(true, Ordering::SeqCst);
        }
    }
    let _ = catch_unwind(|| {
        let _guard = Guard;
        panic!("boom");
    });
    assert!(DROPPED.load(Ordering::SeqCst));
}
```

| Case                        | Cranelift (with `-Zthreads=8` and `mold`) | LLVM control (`-Zthreads=8` and `mold`, the prior standard) |
| --------------------------- | ----------------------------------------- | ----------------------------------------------------------- |
| `#[should_panic]`           | Passes                                    | Passes                                                      |
| Main-thread `catch_unwind`  | Fails                                     | Passes                                                      |
| `Drop` during unwinding     | Fails                                     | Passes                                                      |
| Spawned-thread panic joined | Aborts the process                        | Passes                                                      |
| Scoped-thread panic caught  | Aborts the process                        | Passes                                                      |

*Table: Results of the initial five-case probe on `nightly-2026-10-16`,
measured on 2026-10-16.*

As an attribution control, `-Zcodegen-backend=cranelift` as the only flag, with
neither `mold` nor `-Zthreads`, aborts the probe the same way. Neither `mold`
nor the parallel frontend is the cause.

### Initial repository-suite measurement

The results below are the initial measurement before the test adaptation
described above. They preserve which existing tests exposed the unwind
limitation; they are not the current `make test` result.

The suite ran as `cargo nextest run --workspace --all-features --no-fail-fast`
with
`RUSTFLAGS="-Zthreads=8 -Zcodegen-backend=cranelift -Clink-arg=-fuse-ld=mold"`,
which is equivalent to the configuration file. It selected 1924 tests in 97
binaries. Of these, 1902 completed and 1876 passed. Nine test executions (seven
distinct test functions) failed, all by unwinding.

| Failure mode                                                              | Test functions                                                                                                                                                                                                                                                      |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `catch_unwind` fails: assertion failed (4 executions)                     | `ortho_config` `cargo::tests::empty_subcommand_name_trips_debug_assertion`, `cargo::tests::reserved_help_name_trips_debug_assertion`, `cargo::tests::transposed_names_trip_debug_assertion` and `error::tests::aggregate_panics_on_empty`                           |
| Panic on a spawned thread aborts the test process: SIGABRT (5 executions) | `process_runner::tests::reader_thread_diagnostic_names_the_stream` cases `case_1_stdout` and `case_2_stderr`, compiled into two test binaries (`ortho_config::documentation_examples_tests` and `ortho_config::documentation_examples_rust_tests`; four executions) |
| Panic on a spawned thread aborts the test process: SIGABRT (continued)    | `rstest_bdd_support::scenario_state::scenario_state_tests::take_issues_recovers_from_poisoned_mutex` in `ortho_config::rstest_bdd`, where a thread panics while holding a mutex (one execution)                                                                     |

*Table: Test functions that failed under Cranelift, by failure mode.*

The LLVM control on the same tree, under the then-committed standard
(`-Zthreads=8` and `mold`, LLVM backend), passed all 1731 tests in the 80 fast
binaries. That includes the five unwinding tests that failed above, and the four
`reader_thread_diagnostic_names_the_stream` executions pass when run by name.

Under Cranelift these mechanisms, which the estate watches, passed:

- All five `#[should_panic]` tests:
  `localizer::clap_command::tests::localize_panics_on_colliding_argument_identifiers`,
  the matching test for subcommand identifiers,
  `localizer::identifier::tests::message_id_for_rejects_ids_without_leading_letter`
  (its cases), the `..._unrepresentable_segments` test (its cases), and
  `localized_parse::agreement::fluent_unsafe_identifier_panics`.
- The proc-macro crate `ortho_config_macros`. Its 281 unit tests passed, and a
  type generated by the Cranelift-compiled macro still rejects invalid input:
  `#[ortho_config(cli_long = "help")]` fails with "reserved `cli_long` 'help'
  conflicts with global clap flags", identically under LLVM.
- 116 `cargo-orthohelp` bridge tests (`golden_tests`, `agent_context_contract`,
  `policy_report_contract`, `nested_subcommand_end_to_end` and `rstest_bdd`).
  They spawn child `cargo build` processes that inherit the configuration.
- Doctests: `cargo test --workspace --doc --all-features` with the same
  `RUSTFLAGS` passed all 124 doctests across the workspace crates, with none
  failing. Rustdoc builds the doctest binaries and does not read `RUSTFLAGS`,
  so Cranelift compiled their dependencies only.
- The trybuild corpus, with its nine test binaries serialized: all 10 tests
  passed (see the next subsection).

### What is not attributed

The following are not attributable to Cranelift and are not part of the
exception:

- The earlier result that `ortho_config::compile_fail` reported all 33 of its
  UI cases as compiling was an artefact of running the trybuild binaries
  concurrently. They share one project directory
  (`target/tests/trybuild/ortho_config`) and must run one at a time. It is not
  a Cranelift failure. With the nine trybuild test binaries serialized
  (`--test-threads 8` and a nextest group allowing one at a time), all 10 tests
  pass under the same flags: `cargo-orthohelp::compile_time`
  (`must_use_compile_tests`), `ortho_config::compile_fail` (two tests),
  `crate_path_trybuild`, `declarative_merge_trybuild`, `env_source_trybuild`,
  `generated_lint_trybuild`, `localization_trybuild`,
  `localized_parse_trybuild` and `subcommand_trybuild`.
- `identifier_artefact_e2e` failed in the Cranelift run, but not because of the
  backend. It assumed the older Cargo build-directory layout
  (`build/<hash>/out`), while the pinned nightly writes
  `build/<package>/<hash>/out`. It now reads the build-script `out_dir` from
  Cargo's JSON messages and passes under the standard, so it is not an
  exception test.
- Of the ten tests terminated when the first run was stopped, nine were
  trybuild tests, now measured as above. The tenth, the
  `cargo-orthohelp::rstest_bdd` scenario
  `orthohelp_agent_context_generate_agent_context_json_from_the_simple_fixture`,
  was not re-run.

At the time that initial run ended, these had not been measured under Cranelift:

- 22 selected tests were never reached when the first run was stopped.
- Five documentation-example tests failed at their 1,200-second in-process
  deadline. They fail identically under LLVM on this saturated host, so the
  deadline reflects host load and not the backend.
- The one `cargo-orthohelp::rstest_bdd` scenario named above.

A later measurement that covers these belongs in the tables above.

Windows and macOS were not included in that initial full-suite measurement,
which ran on Linux. The pinned nightly publishes the Cranelift component for
x86_64 Windows MSVC, aarch64 and x86_64 macOS, and Linux aarch64. The current
CI build-test jobs exercise the configured development route on supported
platforms; coverage remains LLVM-only.

### Remeasuring after a toolchain bump

Remeasure on every toolchain bump, because Dependabot moves the pin daily.
Rewrite the record line near the top of this section with the current pin and
measurement date. Compare the probe and suite with the historical results above
and keep the test routing aligned with the observed backend behaviour.

The flags below select Cranelift the way the standard would carry it:

```bash
CRANELIFT_FLAGS="-Zthreads=8 -Zcodegen-backend=cranelift -Clink-arg=-fuse-ld=mold"
```

1. Read the pinned channel from `rust-toolchain.toml` before leaving the
   checkout, because a scratch crate outside the repository does not inherit
   that file and the flags above need the pinned nightly:

   ```bash
   CHANNEL=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
   ```

   Run the probe above in the scratch crate with
   `RUSTFLAGS="$CRANELIFT_FLAGS" cargo "+$CHANNEL" test`. The component is
   installed by `rust-toolchain.toml` and checked by `make check-build-tools`.
2. Run the suite with the same `RUSTFLAGS` and
   `cargo nextest run --workspace --all-features --no-fail-fast`, serializing
   the trybuild binaries.
3. Keep the known limitation and cfg-gated test if unwind behaviour is
   unchanged. Remove the dev-fast test exception only after the five-case probe
   and all affected tests pass under Cranelift. Coverage must continue using
   LLVM instrumentation.

## Publish dry run

`make publish-check` runs `lading publish` over the workspace. lading copies
the workspace, then packages and dry-run publishes each crate in the order
`lading.toml` declares. That per-crate packaging is the point: `cargo package`
builds each crate from its own packaged sources, so it is the only thing here
that sees what a published crate exports. A symbol that is public within the
workspace but missing from a crate root compiles under the workspace test run
and under Clippy, and fails only in this step. Issue #414 is this repository's
own instance: `OrthoConfigSubcommandDocs` is exported by the workspace
`ortho_config_macros` but not by its published release of the same version, so
tarball verification resolves the re-export against the published crate and
fails with "no `OrthoConfigSubcommandDocs` in the root". Nothing else in CI
sees that.

The order is a claim about the workspace graph, so it is checked against the
graph rather than restated beside it.
`tests/workflow_contracts/publish_order_test.py` derives the published set from
the manifests (a member publishes unless it sets `publish = false`) and the
edges from the `path` dependencies they declare. It asserts that the order
names exactly the publishable members, and that a crate appears after
everything it depends on. A wrong order still builds locally, because Cargo
resolves the path; it fails only when a publisher asks crates.io for a version
that is not there yet.

Dev dependencies are real edges here. The workspace has no dev-dependency cycle
today: the macros crate once dev-depended back on `ortho_config`, which made
the pair mutually dependent, and that edge has since been removed. The contract
keeps a narrow exemption for mutually dependent pairs, so a future cycle cannot
fail the ordering check for a reason no order can fix. Every other edge is
enforced, including `ortho_config`'s dev dependency on
`ortho_config_test_helpers`, which is why the helper crate is published before
it. That edge has already been broken once.

Before it packages, lading runs a pre-flight:
`cargo check --workspace --all-targets`, then `cargo test`, both into a
throwaway target directory. `lading.toml` sets `preflight.unit_tests_only`,
which narrows the second of those to the library and binary unit tests.

In CI the pre-flight is skipped outright. The `Publish dry run` step sets
`LADING_SKIP_PREFLIGHT`, because both `Test and Measure Coverage` steps are
unconditional and run ahead of it, so the pre-flight would be a second
execution of a workspace this job has already passed and failed its lane on.
The skip drops the auxiliary builds and the cargo check and test pair, and
nothing else. The `Cargo.lock` freshness guard still runs, and the working-tree
guard is unaffected: it is opt-in through `--forbid-dirty` either way, and
`PUBLISH_CHECK_FLAGS` is empty, so neither a skipped nor an executed pre-flight
enforces a clean tree here. The packaging still runs.

The variable is set on the step rather than in `lading.toml`, because a
configuration file cannot tell a CI run from a local one. On a workstation
nothing has run the tests first, so `make publish-check` still runs the full
pre-flight. `tests/workflow_contracts/publish_preflight_scope_test.py` pins
both halves of that arrangement, and pins the packaging from both ends: the
step's command as tokens, and the Make target's recipe handing lading the
`publish` subcommand. Either half alone is defeatable.

lading itself is pinned. `LADING_REF` in the Makefile holds the full commit SHA
of the `v0.4.0b1` tag, which is also the merge commit of lading PR #411. That
revision carries the publish pre-flight skip (v0.3.1 first carried it) and the
bump confinement preflight, which validates every write target before it
mutates anything. The pin names a SHA rather than the tag because a tag can be
repointed. Without any pin at all, `uvx --from git+...` tracks lading's default
branch and would change what the release gate runs with no edit to this
repository. lading 0.4 needs CPython 3.14 or later, so the `uvx` call names
`--python cpython@3.14` rather than relying on whichever interpreter `uv` finds
first. `scripts/bump_version.py` names the same revision, and
`tests/workflow_contracts/bump_helper_pin_test.py` keeps the two pins equal.

## Releasing `cargo-orthohelp` binaries

`cargo-orthohelp` is installed by downstream continuous integration (CI) under
a no-source-build policy, so every release must carry prebuilt archives that
`cargo binstall` can resolve. `.github/workflows/release.yml` publishes them
for five targets, each built on a runner of its own architecture and operating
system rather than cross-compiled:

*Table: `cargo-orthohelp` release targets and native runners.*

| Target                      | Runner             |
| --------------------------- | ------------------ |
| `x86_64-unknown-linux-gnu`  | `ubuntu-24.04`     |
| `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` |
| `x86_64-apple-darwin`       | `macos-15-intel`   |
| `aarch64-apple-darwin`      | `macos-latest`     |
| `x86_64-pc-windows-msvc`    | `windows-latest`   |

Table: Release targets for `cargo-orthohelp` and the runner each archive is
built on, one runner per target architecture and operating system.

### Archive layout

`scripts/release_archive.py` builds one target and writes
`dist/cargo-orthohelp-<target>-v<version>.tgz`, holding exactly one member,
`cargo-orthohelp-<target>-v<version>/cargo-orthohelp` (with `.exe` on Windows),
plus a `sha256sum`-compatible `.sha256` sidecar. Member metadata and the gzip
timestamp are fixed, so rebuilding a tag reproduces the same bytes.

That layout is a contract with the `[package.metadata.binstall]` templates in
`cargo-orthohelp/Cargo.toml`: `pkg-url` renders the archive name and `bin-dir`
renders the member path. Change one and the other must change with it.
`scripts/tests/test_release_archive.py` renders the real templates against the
staged archive, and `tests/workflow_contracts/release_workflow_test.py` pins
the workflow shape, so a mismatch fails on the pull request.
`scripts/verify_release_archives.py` applies the same checks to a directory of
archives; the workflow runs it on the staged output and again on the downloaded
draft assets.

### Release flow

The workflow creates a draft release, builds and uploads every target's archive
and sidecar, audits the draft, publishes it, then resolves the real asset URLs
with `cargo binstall --dry-run`. Two details are load-bearing and have broken
releases elsewhere in the estate:

- The jobs that call `gh` without an `actions/checkout` step set `GH_REPO`.
  Otherwise `gh` infers the repository from a git remote and fails with
  `not a git repository`, skipping every downstream job.
- The auditing job requests `contents: write` even though it only reads.
  Draft releases are invisible to read-scoped tokens.

A tag with a suffix, such as `v1.2.3-beta.1`, is published as a prerelease. The
workflow serializes on the effective tag, so a tag push and a manual dispatch
for the same tag cannot both pass the "does this release exist" check before
either creates it.

Build jobs check the release tag out, so the packaging script comes from the
tagged tree. Tags cut before this workflow landed carry no packaging script and
cannot be republished; cut a new tag instead.

`cargo binstall` reads `[package.metadata.binstall]` from the crates.io
release, not from this repository, so a version must be published to crates.io
with that metadata before `cargo binstall cargo-orthohelp@<version>` resolves
the archives. 0.9.1 is the first such version.

`cargo-orthohelp` carries its own version rather than inheriting the workspace
one, so a tooling-only release is a patch bump of that crate alone. Edit
`cargo-orthohelp/Cargo.toml`, refresh the lock with
`cargo update -p cargo-orthohelp`, and tag `v<version>`. Use
`scripts/bump_version.py` only when the whole workspace is being released.

`scripts/bump_version.py` delegates a whole-workspace bump to the same pinned
Lading revision the publish gate uses. It accepts one target version and an
optional `--dry-run`:

```bash
./scripts/bump_version.py 0.12.0 --dry-run
./scripts/bump_version.py 0.12.0
```

The wrapper needs `uv` and `cargo` on `PATH`; the first run also needs network
access so `uvx` can fetch the pinned revision. It rejects anything that is not
strict SemVer 2.0.0, including the leading-zero core component that Lading's
own validator would accept. Before it writes anything, Lading:

- rejects empty, absolute, drive-qualified, UNC, and parent-traversing member,
  exclusion, and documentation patterns;
- expands each pattern one component at a time without following a symlink,
  rejects a matched symlink or special file, and requires each member to hold a
  regular `Cargo.toml`;
- proves every write target stays beneath the canonical workspace root, so a
  workspace reached through a symlink in its own ancestry is still accepted
  while a symlink inside it is not;
- fails closed when a member pattern matches nothing or a declared member has
  no manifest, and computes every manifest, documentation, README, and lockfile
  write before committing the first.

A rejected plan exits non-zero with a `Preflight error:` diagnostic and leaves
the tree untouched. A live bump rewrites the root manifest, every member
manifest (including each internal `path` requirement), the documentation globs
configured in `lading.toml`, any crate README adopted through
`package.readme.workspace`, and the tracked `Cargo.lock`, which Cargo
regenerates and therefore needs registry access unless the dependency set is
already available offline. The write set is the root manifest and every member
declared by `[workspace].members`, every documentation glob configured in
`lading.toml`, any crate README adopted through `package.readme.workspace`, and
each planned `Cargo.lock`: the workspace root's lockfile, which is written even
when it is absent or untracked, plus configured and Git-discovered nested
lockfile destinations. No other file is a bump target.

Once writing starts there is no rollback. A Cargo failure after the manifests
change leaves the tree partially bumped, and the confinement checks do not
protect against another process replacing a path between validation and the
write. Restore the pre-bump tree before retrying: a same-version retry sees no
manifest change and therefore skips lockfile regeneration, so it can report
success while `Cargo.lock` is stale. If the manifests are already correct, run
the repair command Lading reports for each failed lockfile,
`cargo update --workspace --manifest-path <manifest>`. A nested workspace needs
its own manifest path; running only the root command would leave its lockfile
stale. A rejected plan is different: every check and every content transform
run before the first write.

The confinement policy governs which paths a bump may write. It does not govern
Cargo, which the lockfile step runs from the helper's working directory, and it
does not sandbox Cargo.
[ADR-0031](adrs/adr-0031-cargo-configuration-trust-boundary-for-the-release-helper.md)
accepts that boundary and records why the wrapper does not isolate; the
upstream fix is [lading#438](https://github.com/leynos/lading/issues/438),
because Lading owns the Cargo invocations.

Cargo merges every configuration source it can see, highest precedence first:
environment variables, then the nearest `.cargo/config.toml` walking up from
the working directory through every ancestor, then the same files under
`$CARGO_HOME`, then `/etc/cargo/config.toml` on Unix. Where both
`.cargo/config` and `.cargo/config.toml` exist in one directory, the legacy
`.cargo/config` wins. An `include` key loads a list of paths relative to the
including file, at lower precedence than the file naming it. A source can
replace the registry or set `credential-process` and `cargo:token-from-stdout`,
which run arbitrary commands as the maintainer, so a configuration file the
maintainer did not write defeats the path preflight.

Before a live bump, review every effective source, not only this checkout's:

- the checkout's `.cargo/config.toml` and any `.cargo/config` beside it;
- every Cargo configuration file in the ancestors of the working directory,
  which in CI may lie outside the checkout;
- `$CARGO_HOME/config.toml` and `$CARGO_HOME/config`, in the same precedence;
- `/etc/cargo/config.toml` on Unix;
- every file named by an `include` key in any of the above;
- ambient `CARGO_*`, `RUSTC_WRAPPER`, and `RUSTDOC` variables, which also
  propagate to the child. `build-limits-rustc` admission is inherited the same
  way.

`cargo -Z unstable-options config get` reports the merged values for the
current directory and is the quickest check; on the pinned nightly the `-Z`
flag is required. Run the helper the way any other `cargo` command is run: only
in a checkout and environment whose configuration you trust.

`make test-bump-confinement` runs the real pinned Lading revision against
temporary workspaces and asserts that absolute patterns, parent traversal,
symlinked members and ancestors, symlinked or special manifests, symlinked
documentation, unmatched patterns, and missing manifests all leave every file
unchanged. CI runs it in the Linux lane.

### Verifying the packaging locally

`make test` covers the packager and the auditor; `make test-workflow-contracts`
covers the workflow shape. To exercise the real build:

```bash
uv run --script scripts/release_archive.py "$(rustc -vV | sed -n 's|host: ||p')"
uv run --script scripts/verify_release_archives.py --dist-dir dist \
  --target "$(rustc -vV | sed -n 's|host: ||p')"
```

The pull-request job `binstall-packaging` runs those two commands plus a smoke
test of the extracted binary on Linux, macOS, and Windows.

## Spelling gate

`make markdownlint` enforces en-GB-oxendict (Oxford) spelling over the
repository's Markdown prose with [`typos`](https://github.com/crate-ci/typos),
as required by the [documentation style guide](documentation-style-guide.md).
Run the gate on its own with `make spellcheck`; `make spelling` is an alias for
it, because the shared `AGENTS.md` spelling block names that command. The whole
gate is the shared
[`typos-config-builder`](https://github.com/leynos/typos-config-builder), run
through `uv tool run` and pinned by the Makefile `TYPOS_CONFIG_BUILDER_VERSION`
variable, so local runs and CI use the same version of both the builder and the
`typos` binary it pins:

```bash
make spellcheck
```

The gate renders `typos.toml`, runs `typos` over the tracked Markdown files,
and then enforces the shared `[phrases.corrections]` policy, which rejects the
hyphenated form of "handwritten". Any stage that reports findings fails the
gate.

The generated configuration lives in the repository-root `typos.toml` and works
in three layers:

1. The `en-gb` locale corrects American spellings (`color` to `colour`,
   `behavior` to `behaviour`, `analyzed` to `analysed`).
2. The shared estate dictionary supplies generated `extend-words` entries that
   restore Oxford spelling, which the locale alone would not enforce: identity
   entries accept `-ize` inflections that the locale would otherwise "correct"
   to `-ise`, and `-ise` entries are corrected to `-ize`. Stems taking `-yse`
   (`analyse`, `paralyse`) are left to the locale, which already enforces them.
3. `typos.local.toml` adds only repository-specific names, quotations,
   deliberate fixtures, and exclusions that do not belong in the shared base.

`typos.toml` is a generated file. Never edit its entries by hand. The gate
regenerates it on every run from the live shared dictionary, which it refreshes
into untracked `.typos-oxendict-base.toml`, merged with the `typos.local.toml`
overlay. A word added to the shared dictionary therefore reaches this
repository on its next run, with no change here. Because the dictionary is live,
`typos.toml` must never be drift checked in continuous integration; any hand
edit is overwritten on the next run. When a run changes the tracked
`typos.toml`, commit the regenerated file; if the change is unrelated to the
work in hand, commit it in a separate base pull request and stack the branch on
it. `TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the release the gate
runs (currently `v0.1.4`); raise it together with the regenerated `typos.toml`,
never on its own.

Generic Oxford stems and corrections belong in the shared dictionary maintained
by `leynos/agent-helper-scripts`. Keep local entries narrow: this repository's
overlay preserves its library names, non-English fixtures, tool and standards
names, and ExecPlan headings. Quoted APIs keep US spelling per the
documentation style guide. Inline code is spellchecked, so add a narrowly
backtick-bound pattern to `typos.local.toml` for an upstream API or identifier
rather than adding a word-level exception. Fenced code blocks remain ignored.

The gate passes `--force-exclude` so the `typos.toml` excludes also apply to
explicitly passed paths, for example Markdown that appears inside `target`
build output. To fix findings mechanically, run `typos` directly against the
generated configuration with `--write-changes`:

```bash
uv tool run typos --config typos.toml --force-exclude --write-changes <files>
```

Review automated rewrites before committing; spelling corrections must not
touch code samples, API names, or quoted material.

Bumping `TYPOS_CONFIG_BUILDER_VERSION` is only needed for builder code changes;
dictionary changes need no bump.

## Cancelling superseded pull-request runs

Every push to a pull request starts a fresh run of each gate. The run already
in flight is answering a question about a commit nobody will merge, and left
alone it holds a runner until it finishes, so the branch pays twice for one
answer. Every workflow a pull request can start therefore carries a concurrency
block:

```yaml
concurrency:
  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.run_id }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

Two halves matter, and each fails in a way nothing else would notice.

- **The group keys on the pull request.** A group built only from
  `github.run_id` is unique to one run, so it matches no predecessor and
  cancels nothing while reading exactly like a concurrency control; the run
  identifier is only the fallback for events without a pull request, which
  gives each push, schedule and dispatch a group of its own. A constant group
  is the opposite failure: every open pull request shares one queue, and the
  first push anywhere cancels the gates running everywhere else.
- **Cancellation is conditioned on the event.** A literal
  `cancel-in-progress: true` reads as the stricter setting and is a regression.
  A push to `main`, a schedule, and a dispatch have no successor waiting, and
  the run on `main` writes the warm cache and records the coverage that no
  later run repeats.

`pull_request_target` workflows are out of scope. They run against the base
repository to carry a token, and the ones here automate pull-request
housekeeping rather than building, so cancelling one mid-flight is a hazard
with no minutes to win.

## Development build footprint

The Concordat `rust-dev-build-footprint` rule keeps default development builds
small. The workspace `Cargo.toml` sets `incremental = false` and `debug = 0` in
`[profile.dev]`, and the test profile inherits both, so builds keep no
incremental compilation state and no debug information. The trade-off is that a
debugger sees no symbols or line tables in a default development build and
every rebuild recompiles whole crates. To debug, run with
`CARGO_PROFILE_DEV_DEBUG=true`; to rebuild incrementally, set
`CARGO_INCREMENTAL=1`. The workspace pins `nightly-2026-10-16` for development,
formatting and Clippy; stable MSRV builds use the separate `make msrv-build`
route. `tests/workflow_contracts/build_footprint_test.py` holds both settings.

## Test timeouts: the tiers this repository sets

Four independent timers can end a test run, and the canonical statement of how
they must be ordered lives in the `generate-coverage` README in
[`leynos/shared-actions`][shared-actions-coverage]. All four are set here now;
until this branch, tier one covered two trybuild binaries and nothing else, and
tier two did not exist at all.

| Tier                     | What it bounds                     | Where it is set                            | Current value                                                                                               |
| ------------------------ | ---------------------------------- | ------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| Per-test `slow-timeout`  | one test                           | `.config/nextest.toml`                     | 600 s (60 s x 10) base; 960 s (120 s x 8) for the trybuild, child-cargo, BDD and boundary packaging classes |
| nextest `global-timeout` | the whole test run                 | `.config/nextest.toml`                     | 2,300 s (38 m 20 s)                                                                                         |
| Cargo watchdog           | one `cargo` invocation, wall clock | `RUN_RUST_CARGO_WAIT_TIMEOUT` at job level | 3,300 s (55 m)                                                                                              |
| Job `timeout-minutes`    | the whole job                      | job level                                  | 190 m in `ci.yml`, 140 m in `coverage-main.yml`                                                             |

*Table: the timers that can end a run, innermost first.*

### Documentation subprocess budgets on shared hosts

Executable documentation examples use the fixed 956-second scenario envelope
described above. Build, execution, and discovery are capped at 956, 60, and 30
seconds respectively; each operation also inherits the scenario's remaining
time. `cargo-orthohelp` BDD scenarios use the same 956-second envelope. These
scenarios run under a 960-second nextest allowance, count Cargo lock and
compiler admission time, and have no environment override; controlled
regression tests inject short-lived policies directly so they cannot change
parallel test processes.

The earlier separate-target implementation of the documented CLI flow took 56.5
s and 120.7 s on hosted runners, 588.0 s and 593.6 s on a shared host, and
600.5 s on a saturated shared host, where the old 600-second limit ended the
run. Those wall times did not include correlated admission-delay or reliable
cache hit/miss evidence. This change reuses Cargo's configured target and
shared cache, removing the duplicate cold dependency build. The finite scenario
ceiling remains tied to nextest's per-test allowance rather than being
increased to absorb unmeasured queue time.

### The outermost tier was missing

Neither coverage job declared `timeout-minutes` before this was written, so
both inherited GitHub's six-hour default. That is not a budget anyone chose,
and the Windows leg of `ci.yml` already runs for 86 minutes, so a hang there
cost six hours of a paid runner before anything stopped it.

### Two watchdogs per job, not one

Each coverage job runs the action twice, once with `serde_saphyr` and once
without, and each invocation gets its own watchdog. So the job must be able to
contain both budgets before it contains anything else, and the requirement is
the watchdog multiplied by the number of coverage steps in that job, plus the
work outside them. The canonical rule does not spell this out because most
callers invoke the action once.

### The per-test budget is a product, not a period

`terminate-after` counts warning periods, so the budget a test gets is `period`
multiplied by it. The longest override here is 120 s with a multiplier of
eight, so reading the period alone would report 120 s where the real figure is
960 s. The contract asserts that reading outright rather than leaving it
implied.

Two tiers can also name the *same* product while meaning different things,
which is worth knowing before sizing one by the other. The trybuild override
was 120 s x 5 and the default profile is 60 s x 10, so both allowed 600 s and
the override changed only how often the warning appeared. A binary added to the
override for its larger-looking period therefore gained nothing at all.

### Tier one covered two binaries, and tier two did not exist

The only `slow-timeout` in `.config/nextest.toml` was the trybuild override.
Two binaries were bounded at 600 s and every other test in the suite ran with
nothing under the job ceiling to stop it, because nextest's built-in 60 s
`slow-timeout` warns and never terminates: it names no `terminate-after`. The
sampled Windows run below reported 22 tests as slow and terminated none of
them. No `global-timeout` was set either, so a hung run was bounded only by the
cargo watchdog, which names `cargo` rather than the test still running.

Both are set now, and both were sized from this repository's own run history
rather than chosen. Three `build-test` jobs were read line by line, across
successful and failed runs and both platforms:

| Sample                                | Slowest single test | Longest nextest run | Run         |
| ------------------------------------- | ------------------- | ------------------- | ----------- |
| `build-test (windows-latest)`         | 364.8 s             | 1,023.6 s           | 34119577952 |
| `build-test (ubuntu-latest)`          | 301.8 s             | 620.0 s             | 34120845807 |
| `build-test (windows-latest)`, failed | no test output      | none                | 34124529877 |

*Table: per-test and whole-run durations, read from the nextest output of each
job. Each job runs the suite twice, so the two successful samples carry four
runs between them: 1,023.6 s and 648.2 s on Windows, 620.0 s and 417.7 s on
Linux, over 2,228 and 2,244 timed test results.*

The slowest test outside the trybuild override was
`cargo-orthohelp::compile_time must_use_compile_tests` at 364.8 s. The base
allowance is 600 s, ten warning periods of 60 s, about 1.6 times that worst
case: enough that a legitimately slow test finishes, small enough that a hang
is caught well inside the whole-run budget.

### The trybuild allowance was raised after it killed two tests

The trybuild class outgrew its 600 s. It is budgeted apart from the base
allowance because each of these binaries spawns a child `cargo` in a separate
target directory, so none shares cargo-llvm-cov's warmed cache and, unless
matching artefacts are already present, each can pay a cold dependency build
(the setup script described under "The nested builds are warmed before any
timed test starts" supplies a warm-up for the binaries the Makefile lists, and
an earlier run may have left them; the allowance was sized from runs that
predate it). They also share one package cache and so block on its lock while
their neighbours build, which the logs show directly: run 36070786646 recorded
four `Blocking waiting for file lock on package cache` lines, and run
36068184976 recorded none.

Two measurements set the new figure:

| What                             | Duration | Of its budget   | Run         |
| -------------------------------- | -------- | --------------- | ----------- |
| `crate_path_trybuild`, passed    | 572.5 s  | 0.95 of 600 s   | 36068184976 |
| `must_use_compile_tests`, killed | 600.2 s  | the whole of it | 36070786646 |

*Table: the worst trybuild durations observed. The first passed with only 27 s
to spare, so the old allowance was already too small rather than merely
unlucky; the second was still cold-compiling its first dependencies
(`proc-macro2`, `unicode-ident`) when it was stopped, so it was slow rather
than hung.*

The allowance is now 960 s, eight warning periods of 120 s, which is 1.68 times
the 572.5 s worst observed — the same headroom the base allowance was sized
with against its own 364.8 s. The filter names all ten trybuild binaries rather
than the two it used to; eight end in `trybuild` and `compile_fail` and
`compile_time` do not, so no single glob covers the class and the names are
enumerated instead. Ten is the count `trybuild_tier_test.py` enforces, so a
trybuild binary that arrives after the enumeration is written is reported by
the contract rather than silently left on the base allowance:
`subcommand_trybuild` arrived that way on `main`, and `localization_trybuild`
and `boolean_cli_trybuild` arrived that way from branches, and the contract is
what caught each.

The largest per-test allowance is 960 s, taken by the trybuild, `rstest_bdd`,
documentation and boundary scenarios, and lower than the 2,300 s whole-run
budget, which the ordering contract asserts. That comparison does not by itself
guarantee a test using its full allowance finishes before the run deadline,
since a test that starts late spends part of the budget waiting to be
scheduled; it establishes that the allowance cannot exhaust the run on its own.

The whole-run budget has to fit inside the watchdog with nextest's termination
procedure and a cold build counted, which is 2,300 s plus 70 s plus 600 s, or
2,970 s, so the watchdog rises to 3,300 s. That is what moves the ceilings: the
requirement is the watchdogs a job contains plus the work outside them plus the
margin, and each job runs the action twice.

### The whole-run budget was resized from a cold run

The budget was 1,800 s, about 1.76 times the 1,023.6 s warm sample above.
Pinning the dated nightly invalidated that sample, and it is now 2,300 s, sized
from a run that was cancelled rather than from one that finished.

`sccache` keys its entries by compiler, so the toolchain change cold-missed the
whole Windows dependency graph. The leg's hit rate fell from 89.00 % — 2,282
hits against 282 misses — on the previous toolchain to 35.67 %, or 824 hits
against 1,486 misses, on this one.

A cold cache does not merely move the build out of the way. It lands inside
nextest's clock, because the binaries whose tests spawn their own `cargo` each
pay for a fresh dependency build. Three of them more than quadrupled while the
tests that compile nothing rose by under half again:

| Binary                               | Previous toolchain | Pinned nightly | Ratio |
| ------------------------------------ | ------------------ | -------------- | ----- |
| `cargo-orthohelp::compile_time`      | 71.4 s             | 335.9 s        | 4.7   |
| `ortho_config::compile_fail`         | 45.2 s             | 195.8 s        | 4.3   |
| `ortho_config::boolean_cli_trybuild` | 37.7 s             | 178.0 s        | 4.7   |
| `documentation_examples_rust_tests`  | 235.7 s            | 315.3 s        | 1.3   |
| `cargo-orthohelp::golden_tests`      | 96.5 s             | 136.0 s        | 1.4   |

*Table: the Windows `build-test` leg's first coverage pass, run 39633413142 on
the previous toolchain against run 39658769738 on the pin. Both ran 2,070 tests
with the same features.*

Over that same work, the leg ran 1,044.1 s on the old toolchain and 1,810.1 s
on the pin, where nextest cancelled it with two tests still running:

```text
Cancelling due to global timeout: 2 tests still running
Summary [1810.068s] 2070 tests run: 2068 passed (17 slow), 2 failed, 30 skipped
```

Both survivors were far inside their own 600 s allowance — 192.3 s and 157.3 s
— so no per-test tier is what failed. How much the run still needed is bounded
rather than guessed. The younger survivor started at 1,652.8 s and had used
157.3 s when cancellation was reported at about 1,810.1 s. Its own 600 s
allowance therefore ended at 2,252.8 s, so no outcome of that run could have
taken longer. That is the figure 2,300 s was chosen against: it covers the
bound with 47 s to spare, where 1,800 s fell 452.8 s short of it.

The bound is not a comfortable margin, and none of the three runs on the
enlarged budget widens it. All three were later runs on the pin, so all three
inherited the entries the cancelled run had written, at 88.77 %, 89.04 % and
89.20 % hit rates rather than the cold 35.67 %. Every Windows pass completed
inside the budget:

```text
Summary [1519.887s] 2070 tests run: 2070 passed (16 slow), 30 skipped
Summary [1142.681s] 2042 tests run: 2042 passed (12 slow), 30 skipped
Summary [1507.403s] 2070 tests run: 2070 passed (16 slow), 30 skipped
Summary [1164.063s] 2042 tests run: 2042 passed (12 slow), 30 skipped
Summary [1186.471s] 2070 tests run: 2070 passed (16 slow), 30 skipped
Summary [ 887.980s] 2042 tests run: 2042 passed ( 9 slow), 30 skipped
```

The warm runs on the pin span 1,186.5 s to 1,519.9 s over the same 2,070 tests,
against main's 1,044.1 s: between 14 % and 46 % slower at a hit rate at least
as good. That spread is itself the finding — it is too wide to read as a fixed
cost of the toolchain, and it means the warm sample cannot bound the cold case.
So the pin costs time with the cache already behind it, and the cold figure is
not an anomaly to be explained away. What recurs is the cold case: Dependabot
moves the pin, every entry keyed by the old compiler becomes unreachable, and
the first run on the new pin pays the whole graph again. The warm figures
measure the floor, not the peak, and the cold budget rests on the bound above.

That the margin is 47 s is the argument for fixing the cause rather than the
figure.

Raising the figure again would be the wrong repair. The lever was letting the
nested builds reach `sccache` at all, which they could not when this was
measured: `ortho_config/tests/documentation_examples/cargo_runner.rs` cleared
the environment and restored no `RUSTC_WRAPPER`. It now forwards the variable
through an allow-list and drops it only when it names `cargo-llvm-cov`, so the
lever exists, and
[issue 614](https://github.com/leynos/ortho-config/issues/614) still tracks
whether the cold bound holds. A cold cache is inherent to a dated nightly that
Dependabot moves daily, so the budget has to carry it rather than the sample
that predates the pin.

[Issue 483](https://github.com/leynos/ortho-config/issues/483) asked for these
measurements and named the constraint they had to satisfy, that each coverage
job invokes the action twice so raising the watchdog costs twice as much
ceiling here. It is answered above.

### Documentation subprocess and cache ownership

The documentation process runner applies a hard overall deadline to each
subprocess. Build, execution, and discovery budgets are 956, 60, and 30
seconds, with two seconds reserved for bounded cleanup. A fixed scenario
deadline is never extended by output. The runner drains both streams while
retaining at most 1 MiB per stream for callers, reports truncation and
available evidence on timeout or wait failure, and limits reader completion
during cleanup. Callers that parse a child's stdout keep that head window.
Failure diagnostics additionally hold a 64 KiB tail of each stream: a child
that stalls prints nothing while it waits, so the last lines it wrote are the
only evidence of what it was waiting for, and a diagnostic built from the head
alone would hide exactly that. Its platform-specific process-tree ownership and
cancellable readers are shared through `ortho_config_test_helpers::process`;
the documentation runner keeps its operation policies, diagnostics, and capture
limits locally.

These operations do not create a new Cargo target for each example workspace.
They resolve the caller's configured target directory, including the target
selected by `cargo llvm-cov`, and reuse Cargo's default shared package cache. An
`fs4` sidecar lease under `target/documentation-examples/v2` serializes
documentation builds through their JSON artefact snapshot; Cargo remains the
owner of compiler output and package-cache locking. Each example's generated
manifest, run directory, inputs, and executable snapshots remain private. BDD
scenarios hold their own cross-process lease while exercising the shared bridge
cache. These helpers are confined to documentation tests and do not change
application environment policy or terminate processes outside the owned
subprocess tree.

### What the ceilings are sized against

The allowance for work outside the watchdogs is per lane, because the two
differ by an order of magnitude and holding the trunk lane to the pull-request
lane's figure would demand a ceiling its own runs cannot justify.

| Lane                                   | Coverage steps  | Worst whole job | Outside those steps | Run         |
| -------------------------------------- | --------------- | --------------- | ------------------- | ----------- |
| `ci.yml` `build-test` (windows-latest) | 1,323 s + 950 s | 5,530 s         | 3,257 s             | 33447440225 |
| `coverage-main.yml` `coverage-upload`  | 563 s + 495 s   | 1,342 s         | 284 s               | 31908409573 |

*Table: measured coverage-step and whole-job durations. The last column is the
job's duration less its two watchdog-bounded coverage steps, so it is the work
the job timer covers and the watchdogs do not.*

The sample is 103 `ci.yml` coverage jobs, 100 successful and the rest failed or
cancelled, and 31 runs of `coverage-main.yml`, 29 successful and 2 failed. Runs
of every conclusion are read, not only successful ones: a run cancelled at its
ceiling is the case the sizing exists to prevent. No run in either sample was
ended by any of the four timers, the worst `ci.yml` job reaching 5,530 s.

On the Windows leg the work outside the coverage steps is dominated by cache
saving. So `ci.yml` is allowed 60 minutes and `coverage-main.yml` 15. With the
watchdog at 3,300 s and two coverage steps per job, the minimum ceilings are
185 and 140 minutes: 6,600 s of watchdog, plus the lane's allowance, plus a 900
s margin. The margin is a term of the minimum rather than slack above it,
because a ceiling equal to the sum it contains cancels the job at the moment
the watchdog would have reported the overrun, and the report is the only thing
that makes an overrun actionable. The configured ceilings are 190 and 140
minutes, leaving five extra minutes on `ci.yml` and none on `coverage-main.yml`.

A lane in a workflow the contract has not measured is held to the larger
allowance until someone measures it and records a run id.

The first version of this section recorded 2,717 s for `ci.yml` and two
different figures for `coverage-main.yml`, 68 s here and 138 s in the contract.
Both came from counting the coverage steps differently: the numbers above
subtract the two `generate-coverage` steps and nothing else, which is exactly
what the watchdogs bound.

None of those runs was genuinely cold. One run is the coldest seen so far, not
a measurement of the cold case.

### The contract

`tests/workflow_contracts/timeout_ordering_test.py` asserts this by value over
every job invoking the coverage action, in both the `.yml` and `.yaml`
extensions. Jobs are its unit rather than steps, because the ceiling belongs to
a job and has to contain every watchdog inside it; counting the steps is what
makes the two invocations visible to the arithmetic. It reads a step's own
environment before the job's, as GitHub resolves it, and it fails on a
coverage-invoking job that declares no ceiling at all. The readings it rests on
live in `nextest_budgets.py`, `nextest_document.py`, `nextest_durations.py`,
`nextest_errors.py`, `timeout_budgets.py` and `coverage_lanes.py`, and are
driven with controlled values in `timeout_reading_test.py`.

Which binaries a raised allowance covers is a question about the Rust sources,
so that contract reads them rather than a list. `child_cargo_tier.py` decides
which test binaries drive a child `cargo` of their own, `rust_module_graph.py`
answers which files a binary compiles, and `child_cargo_tier_test.py` compares
the class with what `.config/nextest.toml` selects. `trybuild_tier.py` asks a
different question of the same sources — membership of the trybuild class is a
dependency fact rather than a call-site one — and reads them through
`source_scan` instead.

Membership here is decided by reaching files, not by grepping the `tests/`
tree, and the difference is not academic. A grep for `Command::new("cargo")`
also matches `clap::Command::new` and a probe that re-runs the test binary, and
it matches every binary that merely mentions a helper without declaring it, so
it is wrong in both directions at once.
`#[path = "test_utils.rs"] mod other_name;` is legal and this repository uses
it, so a rule keyed on the declared name would link a binary to a file it never
compiles. Both readings are therefore taken from what each crate root actually
compiles.

A marker that has gone dead is the failure this reading is most exposed to,
because the class simply comes back smaller and every downstream comparison
agrees with it. `child_cargo_tier.marker_binaries` therefore reports each label
separately and the contract requires every one of the three to select a binary
somewhere in the audited crates — workspace-wide, not per crate, since
`cargo_orthohelp_exe` is a `cargo-orthohelp`-only export and no honest
`ortho_config` source could supply it. A bare `prepare_cargo_command` marker
did go dead when the helper it named was renamed, and the replacement carries
the old name in its pattern so the same rename cannot recur silently.

Run them with `make test-workflow-contracts`. The target provisions `pytest`,
`pyyaml` and `hypothesis` through `uv run --with` rather than from the
project's own dependencies, so the contracts need no virtual environment of
their own and nothing they need reaches the published package. They are Python
because what they read is YAML and TOML; `make test` does not run them.

Each reading takes what it reads rather than fetching it. `coverage_jobs_of`
queries supplied workflow documents and reaches no filesystem and no parser,
`workflow_documents` is the acquisition that reads a directory, and
`coverage_jobs_in` is the two together, defaulting its directory to the
repository's own so the contract can call it with no argument at all while the
query below it can never reach a file. The pair is named for what each takes,
because a call site has to say which it is doing. The budget readings are
driven with Hypothesis as well as with named cases, in
`timeout_budget_properties_test.py`: the unit table and the duration grammar
are where a single wrong entry would leave every comparison downstream an
inequality between two plausible numbers, which a fixed case only catches when
it happens to be the case somebody wrote.

The nextest configuration is parsed with `tomllib` rather than matched as text.
A text match finds a key inside a comment, inside a `filter` string, or in a
table nextest never consults, and reports a budget the runner does not use.
`.config/nextest.toml` sets `global-timeout = "2300s"`, and the ordering
assertion requires that value to sit above the largest per-test allowance and
inside the watchdog; it skips only when no whole-run budget is set at all. A
scraping reader would read a commented-out or filtered budget as one in force,
and comparing against a budget nobody had written is the failure this avoids.
`terminate-after` is optional, and a `slow-timeout` without it marks a test
slow and never stops it, so the reading refuses that form rather than reporting
one period as the budget. Every table in `.config/nextest.toml` sets it
explicitly, so no value here changes.

Durations are read with the grammar `humantime` accepts, which is what nextest
deserializes them with: a sequence of components each carrying a unit, written
`60s`, `2h 37m` or `2h37m`, with the long unit spellings. The reader used to
take one value and one of four short units, so `2h 37m`, `300 sec` and `30d`
were each refused as malformed while nextest loads all three, and two of them
sat in the contract's refusal list asserting the reader's own limitation as
though it were the file's fault. The grammar was measured against humantime
2.3.0, which is what the lockfile of the pinned cargo-nextest release resolves,
by compiling that parser and running the cases through it. Naming the version
matters: an earlier note here cited 2.4.0, which is the newest release rather
than the one the shared coverage action installs, `cargo-nextest@0.9.145`,
whose lockfile resolves the same humantime 2.3.0. A value may carry a
fractional part, and whitespace is tolerated around the point, so `1.5m` and
`1 . 5 m` are both ninety seconds. Whitespace inside the number is ignored too,
so `1 0s` is ten seconds and `1 2 . 3 4 s` is 12.34. The short spellings `wk`,
`wks`, `yr` and `yrs` are units alongside the longer ones. The bare `0` is the
one duration humantime reads without a unit, and it is the exact text: its
parser special-cases `0` before reading a character, so `" 0 "` is refused and
a reader that stripped whitespace first would accept a duration nextest
rejects. Case is significant, so `m` is minutes and `M` is months.

The watchdog is resolved at the innermost scope that declares it, blank
included. GitHub takes the most specific declaration of an environment
variable, and an empty string is a declaration: a step setting
`RUN_RUST_CARGO_WAIT_TIMEOUT` to `""` hands that step's process an empty value,
not the job's. A reader that skips blanks and carries on outward credits the
lane with a budget nothing enforces, and the ordering assertion then passes
over a ceiling that does not exist. A case covers it, and restoring the
skip-and-continue reading fails that case alone.

Whitespace is Rust's, not Python's, and the class is written out for the same
reason the digit class below is. Rust's `char::is_whitespace` is the Unicode
White_Space property; Python's `\s` is that property plus U+001C to U+001F, the
file, group, record and unit separators, and `str.strip` and `str.split` carry
the same excess. Measured over the whole of Unicode, that is the only
disagreement, and it runs one way: Rust matches nothing Python does not. So a
reader spelling its whitespace `\s` skips a separator wherever it skips a
space, and reads `1\x1cs` as one second from a configuration nextest refuses at
startup.

Five sites carry the class, not one: the digit run, the fraction, the unit, the
outer trim, and the join that collapses a spaced number's digits. The join
cannot change an answer while the pattern refuses a separator, so no input
through the reader distinguishes a correct join from `str.split`; it is written
correctly anyway and tested through the widest whitespace the class allows,
because a later widening of the pattern would otherwise turn a refusal into a
silently different number.

Two contracts hold it. Four refusal cases name the separators, including one
between a digit and its unit, which is the shape nobody would notice in a file.
The other pins the class in both directions: Python's whitespace must exceed
the reader's by exactly those four, and the reader's must exceed Python's by
nothing. The second direction is the one the refusal cases cannot see, because
a class that had lost a genuine space would make the reader refuse
configurations nextest loads.

A digit is `0` to `9` and nothing else. Python's `\d` matches every Unicode
decimal digit and `int` reads them, so a reader written with it returns three
hundred seconds for `\u0663\u0660\u0660s` and for the mixed `3\u0660\u0660s`,
both of which humantime refuses: its parser compares against `'0'..='9'`,
reporting "expected number at 0" for the run that opens with such a digit and
"invalid character at 1" for the run that does not. The mixed spelling is the
sharper case because a reader that checked only its first character would still
accept it. That is the wrong direction for a contract, which would then certify
a configuration nextest cannot load.

The arithmetic is exact and in integers, because humantime's is: its parser
works in checked `u64` throughout and reports every failure as an overflow.
Reading a value through a float instead rounds what humantime refuses into
something plausible and certifies a configuration nextest cannot load.

Which integer depends on the unit, and this is the part a reader working in
nanoseconds alone gets wrong. A fraction of an hour or anything longer is
converted into whole *seconds*, so `0.000001h` is refused although its value is
a whole 3,600,000 ns, while `0.25h` is fifteen minutes. A fraction of a minute
or anything shorter is converted into whole nanoseconds, so `1.999999999s` is
accepted and `0.0000000015s` is not. A fraction of a nanosecond is refused
outright, whatever it spells, so even `1.0ns` will not load. The unit tables
are therefore split by which of the two a unit is measured in.

Four ceilings come with it, and they are different. A numeric literal must fit
the `u64` humantime reads it into, so `1000000000000000000000ns` is refused
even though its value in seconds is small. A fraction's own arithmetic is
checked, so `0.1000000000000000000s` overflows on the multiplication and
`1.00000000000000000000s` on the denominator, although both would fit as
durations. The accumulated seconds must fit the `u64` they are summed into, so
`18446744073709551615s` loads and one second more does not.

And the nanosecond remainder has a ceiling of its own, which is the one that
catches a reader summing into an unbounded integer. `add_current` opens with
`(out.subsec_nanos() as u64).add(nsec)?`, before any carry, so the remainder
held so far plus the component's nanoseconds must fit a `u64` by themselves.
Two values of `u64::MAX` nanoseconds carry the first to 18,446,744,073 seconds
and then overflow on the second. The duration they name, about 36.9 billion
seconds or some 1,169 years, is nowhere near the seconds ceiling; it is the
remainder that overflows, and it overflows first. That is exactly why checking
only the accumulated seconds afterwards reports a duration for text nextest
will not start under.

The reading was checked against the parser rather than against its
documentation: 4,016 generated durations, spanning every unit spelling,
fractions of up to twenty-one digits, values around the `u64` boundary and
humantime's tolerated whitespace, were run through both this reader and
humantime 2.3.0 compiled from the pinned release, and the two agreed on every
one.

It pins the condition each lane carries, which is none today. A skipped step
runs no `cargo`, so its watchdog never arms and the tiers say nothing about it:
`if: false` on the step or on its job would leave a lane that looks bounded and
is not. Adding a condition has to change the contract and this section with it,
and the lane coordinates are compared both ways, so a coverage lane appearing
without an entry fails rather than passing unexamined.

A document whose shape the reading does not expect fails on the assertion it
belongs to rather than with a Python fault several frames away. Each malformed
shape had its own way of raising during derivation: a `jobs` value that is a
scalar reaches `.items()`, and a non-mapping `env` or an unreadable
`timeout-minutes` reached arithmetic they could not survive. Each would have
failed the contract on a workflow that has nothing to do with coverage.

The two outcomes are not the same. A `jobs` value that is not a mapping yields
no lane at all: nothing in that document is a coverage job, so the document
contributes nothing to the assertions. A malformed value inside a job that does
run coverage keeps the lane because the lane is real. It reads the affected
budget as unset: an `env` that is not a mapping leaves the watchdog unset, and a
`timeout-minutes` that is not a positive whole number of minutes leaves the
ceiling unset. Both then fail the assertion that a coverage lane must declare
the tier in question, which is what a maintainer can act on.

It also pins how many coverage steps each job runs. The ceiling's requirement
is the sum of the watchdogs found, so deleting one of a job's two coverage
steps lowers that requirement by 3,300 s and every timing assertion still
passes while the lane measures half of what it did.

`tests/workflow_contracts/timeout_budget_properties_test.py` holds the readings
themselves, driven with synthetic workflows and synthetic nextest
configurations rather than the repository's own. Every ceiling here sits well
above its requirement, so a missing term in the derivation changes nothing
observable in this tree; against controlled numbers it does not. The lane
reading requires its documents, so `coverage_jobs_of(documents)` reaches no
filesystem and no parser; `workflow_documents(directory)` is where the
filesystem access and the YAML parsing happen, defaulting its directory to the
repository's own; and `coverage_jobs_in(directory)` composes the two. The
boundary is one named function rather than a default inside the derivations.

The `binstall-packaging` job also declares no ceiling. It invokes no coverage
step, so it is outside this contract, and bounding it is separate work.

[shared-actions-coverage]: https://github.com/leynos/shared-actions/blob/main/.github/actions/generate-coverage/README.md

### Reading the child-cargo class, and checking the reader

The class is derived from the Rust sources, which makes the reading itself
something that can be wrong. `scripts/verify_child_cargo_reader_equivalence.py`
compares what one revision's readers find against another's, so a change in the
reading can be told apart from a change in the sources it reads:

```sh
python3 -I scripts/verify_child_cargo_reader_equivalence.py <older> <newer>
```

Both revisions are named rather than defaulting to `HEAD`, because a comparison
whose input moved is not a comparison. It exits `0` when the class, the
per-marker attribution, the root inventory and every source text agree; `1`
when any of them differs, printing the member or path that disagreed; and `2`
when a revision names no commit, because a mistyped name is a usage error
rather than a reading that changed. The `Makefile` lists the script in
`PYTEST_FLAGS`, so `make test` runs its doctests, and
`scripts/tests/test_verify_child_cargo_reader_equivalence.py` drives it over
synthetic repositories: two revisions that agree, a widened class, a source
tree that changed, a root present in only one revision, and an unknown revision.

The readings it shares with the contract are split by the question each
answers. A contract that needs one should import it rather than write a second
copy, because a second copy is what lets two classifications disagree about the
same file:

- `child_cargo_source_markers.py` holds the three call sites that count as
  starting a child `cargo`.
- `rust_module_graph.py` follows `mod` declarations, `#[path]` attributes and
  inline modules to decide which files one binary compiles.
- `rust_source_mask.py` blanks comments and literals while keeping offsets, so
  a brace in prose or in a string cannot change that walk.
- `nextest_override_reader.py` returns one profile's override entries in
  declaration order, leaving a platform gate visible to its caller.
- `nextest_filterset.py` reads the `binary(...)` and `binary_id(...)` terms a
  filter may consist of, refusing a shape it cannot read.
- `nextest_precedence.py` resolves the effective `slow-timeout` for a binary,
  including entries that shadow one another and a tier no entry decides.
- `source_scan.py` is the read layer beneath all of them, refusing a source it
  cannot read rather than reporting it absent.

A refusal is only observable where a mode actually denies a read, so the tests
that exercise one skip on Windows and as root; `unreadable_support.py` holds
that guard and the helper that denies the access.

## Runner placement

The Linux leg of `ci.yml`'s `build-test` runs on Ubicloud's
`ubicloud-standard-4`. On GitHub-hosted runners, its queue wait over the ten
runs before the move had a 10-min median and reached 29 min, against a 27-min
median wall. That made it the worst hosted-queue case in the estate.

The size is set for disk, not for wall time. `ubicloud-standard-2` is the
estate's starting shape, but on it this leg ran out of disk in both measured
runs (36308332712 and 36354295154). The second run began lint with 6,869 MB
free. After lint 5,297 MB remained, and the discard below freed about 1 GB. The
first coverage pass then took it down to 791 MB and failed with "No space left
on device". `ubicloud-standard-4` offers 150 GB, against 75 GB on `-2`.

A pull request from a fork cannot obtain an Ubicloud runner, so the leg falls
back to `ubuntu-latest` for forks. So does a pull request Dependabot opened:
hosted minutes cost nothing on a public repository, and Dependabot opens many
pull requests. The expression tests the pull request's author, not
`github.actor`, because the actor is whoever triggered the run, so a person
pushing to a Dependabot branch would flip the runner. A Dependabot pull request
therefore builds cold on the hosted pool:

```yaml
runs-on: >-
  ${{ (github.event.pull_request.head.repo.fork
  || github.event.pull_request.user.login == 'dependabot[bot]')
  && matrix.fork-runner || matrix.runner }}
```

Each matrix entry names its `platform`, its `runner` and its `fork-runner`. The
Windows leg names `windows-latest` for both. The job is named
`build-test (${{ matrix.platform }})`, so the required check contexts are
`build-test (linux)` and `build-test (windows)` whichever runner serves the
event. A name built from the runner would exist on only one of a fork's and a
branch's pull requests. The steps choose their platform through
`matrix.platform`, never through a runner label.

The Ubicloud leg exports the cache proxy's credentials before Setup Rust, which
starts the sccache server. That step is guarded on
`runner.environment == 'self-hosted'` because on a hosted runner there is no
proxy and the action fails closed. The Windows leg and the three packaging legs
stay GitHub-hosted.

Before coverage starts, the Linux leg runs `scripts/discard_build_trees.py`,
which removes the rustdoc and Clippy output (`target/debug`, `target/doc`) and
Whitaker's (`target/dylint`), prints each tree's size, and reports a tree that
was not there. It accepts only a single relative name for a direct child of the
target directory, and refuses one that is nested, absolute, escapes the target
or reaches its tree through a symlink, so a link such as
`debug -> llvm-cov-target` cannot delete another tree. A missing target
directory or a filesystem failure while resolving, examining, measuring or
removing a tree ends the step with a one-line diagnostic on standard error and
status 1. It keeps the registry and sccache. Trybuild's child builds land under
the coverage target directory, which trybuild takes from `cargo metadata`, so
they cannot be redirected independently. Removing them between the two coverage
passes would throw away the warm builds the second pass reuses. The leg prints
`df -BM /` at each boundary: before lint, before and after the discard, and
after each coverage pass.

[ADR-0009](adrs/adr-0009-linux-build-test-runner-placement.md) records the
decision.

`runner_placement_test.py` holds all of this. It reads the fallback by position
(the condition is exactly the fork test or the Dependabot author test), checks
each leg's runners, and checks that no fork reaches Ubicloud, that the names
are runner-independent, and that the job has a ceiling. It also checks the
credentials step's guard and position, that the packaging legs stay hosted, and
that the Linux leg discards the lint build trees before coverage.

## CodeScene coverage belongs to main

`coverage-main.yml` is the only workflow in this repository that runs a
CodeScene action. It runs on pushes to main, generates ratcheted coverage, and
uploads with `mode: upload`. No workflow serving pull requests names a
CodeScene action, invokes `cs-coverage`, or puts `CS_ACCESS_TOKEN` in reach of
any process.

This is the estate rule `main-owned-codescene-coverage`, and it is a policy
rather than a gap. A pull request from a fork cannot read the repository's
secrets, so the changed-line check on that lane was a silent skip for exactly
the contributions least likely to have been measured already. On a branch it
put a second tool on the critical path, and when this CodeScene project stopped
returning a gates configuration that tool failed every pull request here over a
defect in none of them.

What a pull-request lane keeps is the ratchet. `ci.yml` runs
`generate-coverage` with `with-ratchet` on the Linux leg
(`with-ratchet: ${{ matrix.ratchet }}`, true for the Linux matrix entry alone),
comparing against the baseline `coverage-main.yml` writes, which applies the
same "do not go backwards" gate from this repository's own history with no
token and no second tool.

`build-test` takes the default depth-1 checkout. It used to fetch full history
only so `cs-coverage check` could diff against the pull request's merge base,
and that gate has gone. At the pinned revision `generate-coverage` runs no git
command. The job's other git readers are `git ls-files` (mdtablefix `--git`,
and lading's lockfile guard) and `git status` (lading's working-tree guard),
and neither reads history. A future step that diffs against the merge base,
walks the log or describes a tag has to restore `fetch-depth` for itself.
`test_the_pull_request_lane_checks_out_shallowly` fails until that change also
updates the contract.

**The two lanes must be built the same way.** Both run two feature legs, paired
by the report each writes. The ratchet compares this commit's report against
that baseline, so the inputs deciding *what* is measured must agree across the
pair: the output path, the format and the feature selection.

That was wrong before this adoption. The pull-request leg compiled `metrics`
and the publisher's did not, so every line of the metrics facade read as newly
uncovered against a baseline that had never compiled it. The failure is silent,
because the ratchet reports a number either way: nothing distinguishes a fall
in coverage from two runs having built different code. The fix is on the
publisher rather than the lane, since the comment on that leg records why
`metrics` is there at all, namely that it is off by default and the facade
would otherwise never be compiled in CI.

**The merge accepts two checked reports.** Both workflows use Bun `1.2.21` to
invoke `lcov-result-merger@6.0.0` with only `lcov-serde-saphyr.info` and
`lcov-no-serde-saphyr.info`. A pre-merge guard requires both reports to be
non-empty and rejects every other `lcov-*.info` file; the merged `lcov.info`
must be non-empty and contain an `SF:` source-file record with a non-whitespace
path. The registry publishes integrity
`sha512-RsXi/N4J9b37mu83d3L8WdCGU0jsftN6GlXaJySK6fu+zD48joHC579hpA3K4brPvwWOhbNX5NoT7mghxDi5qw==`
for this release. The digest is a review reference, not a workflow check; the
inline `bun x` invocation has no checked-in lockfile for this package or its
transitive dependencies. Dependabot does not track this pin, so review and
update both workflows together. Remaining risks are unlocked transitive
dependencies and same-runner persistence between report generation and upload.

**The publisher is guarded on the ref, and runs one at a time.** It declares no
`workflow_dispatch` today, so `github.ref` is always main and the guard changes
nothing now; it is there because a dispatch can be aimed at any branch and the
upload carries no ref, so adding one later would let a run from a feature
branch publish that branch's coverage as the trunk's. The contract holds the
guard as one `&&` term and refuses any `||`, because a substring match passes
`... && ref == main || dispatch`, which makes every conjunct optional. The
concurrency group queues a superseded run rather than cancelling it: two runs
racing would decide the baseline by which finished last, and a cancelled run
abandons both its upload and its baseline write, while a queued one publishes
later and the later push still wins. The group is exactly
`coverage-main-${{ github.ref }}`, keyed on the ref alone. A static group would
let a dispatch aimed at another branch, if one were ever allowed, displace a
pending main run and then skip its upload on the ref guard. A group keyed on
the event as well would let an older run upload after a newer one.

**The token reaches the upload as an input, and no `env` block holds it.** A
`codescene-token` step with no `if:` and no `env` runs exactly
`echo "available=${{ secrets.CS_ACCESS_TOKEN != '' }}" >> "$GITHUB_OUTPUT"`.
The expression is evaluated before the shell starts, so the step writes `true`
or `false` and no process ever holds the token. The upload is guarded on
exactly that output and the main ref, and passes the secret directly as
`access-token`. The upload action is composite and hands its step `env` to its
nested artefact-upload and cache steps, so the contract refuses the token in
every `env` block of the publisher. The old guard, `env.CS_ACCESS_TOKEN != ''`
on a step-level binding, also passed with the binding deleted, after which the
upload would skip forever. The contract therefore asserts the check step and
its command positively, and the shared CV-005 library names each of those
failures.

**The upload job runs in the `codescene` environment.** `coverage-upload`
declares `environment: codescene`, whose deployment policy admits `main` alone.
The token belongs there, but moving it is a pending owner step: until it moves,
`CS_ACCESS_TOKEN` is a repository secret, and the pull-request clauses above,
not the environment, keep it out of what a pull request can start. Once it
moves, the policy refuses every run whose ref is not `main`. It does not
inspect what a job executes: a `main` run that checked out and ran pull-request
code would still hold the secret, so no such job may exist. The publisher
declares no `workflow_dispatch`, so no dispatch is refused today; one added
later and aimed at a branch would be refused for the whole job. The shared
library holds the placement: every job invoking the uploader declares the
environment, no other job does, and no job a pull request can reach does. Names
are compared without case, as GitHub compares them, and a name computed by an
expression is refused because its placement cannot be proved. The pull-request
surface there also seeds from review and comment events, the merge queue,
`workflow_run` chains and pushes not confined to `main` or to tags, and it
follows `$/` calls as well as `./`, because an environment declaration is safe
only where no branch can start the job.

**No checksum input.** `installer-checksum` is rejected outright when non-empty
from the pinned uploader, and `archive-checksum` is not a rename of it: it
digests the action's CLI manifest archive, while the `CODESCENE_CLI_SHA256`
repository variable holds the installer script's digest. Carrying the old value
across under the new name fails every run. The action pins the CLI through its
own manifest now, which is what that variable stood in for; the variable is
unreferenced and can be removed from the repository's settings.

`make test-workflow-contracts` holds the shape by running
`cv005-contracts check`, the shared contract library in
`leynos/shared-actions`, from the full commit named by `CV005_CONTRACTS_REF` in
the Makefile; a fix to the rules is a pin bump. The library reads workflows
with a loader that refuses duplicate keys, follows the pull-request lane as a
closure through local calls and composite actions (a workflow declaring only
`workflow_call` runs on a pull request when a pull-request workflow calls it,
and `secrets: inherit` hands it the token), refuses the CodeScene action, the
CLI, the token and the `codescene.io` host anywhere a pull request reaches, and
drives every clause against breaching fixtures in its own suite, so this
repository keeps no copy of the readers. `workflow_reading.py` stays for the
runner-placement contract.

`.github/cv005.toml` holds the repository's parameters. Its two `[[pairing]]`
tables map each pull-request feature leg to the publisher leg that writes its
report; the broad leg ratchets in the Linux cell of the matrix, through
`with-ratchet: ${{ matrix.ratchet }}`, which the library reads in. Its
`[selection]` pins the publisher's coverage-generation inputs, so a change made
to both lanes at once is still a reviewed change. It does not define the files
accepted by the later merge. `coverage_lane_facts_test.py` keeps the two facts
the shared rules do not know: only the Linux leg ratchets, and the pull-request
checkout is shallow. `coverage_merge_test.py` owns the merger pin, exact report
filenames, input guards and merge/upload order; `coverage_merge_output_test.py`
checks generated LCOV-like output against the source-path guard, and
`coverage_merge_real_test.py` checks the pinned package's no-record rejection
and preservation of records from both reports. These tests own merge inputs;
`.github/cv005.toml` owns generation selections.

**The ratchet has to stay switched on.** Pairing the legs' selections proves
the comparison is fair, not that it happens. The library counts the broad leg
as the job's one ratchet in its declared Linux cell and refuses a job that
ratchets in none or in two, and `coverage_lane_facts_test.py` holds the matrix
`ratchet` value to true for Linux alone.

**Workflows are loaded strictly.** `workflow_reading.py`, kept for the
runner-placement contract, refuses a mapping that declares one key twice, since
PyYAML otherwise keeps the last value silently and a job declaring `runs-on`
twice would read as the half GitHub may not run. The library's loader does the
same for the CV-005 shape and exits 2 on a file it cannot read, rather than
passing.

## Code health rules

`.codescene/code-health-rules.json` holds every deviation from CodeScene's
built-in code health rules. Write only the overrides, never a full copy of the
rule set: a rule a file does not mention keeps its default weight, so the file
stays a list of deliberate exceptions rather than a second, drifting rule
catalogue.

A rule set needs a `matching_content_path` glob and should carry a
`matching_content_path_doc` saying why that path is different. Prefer the
narrowest glob that covers the case, and prefer a partial weight to `0.0`. Do
not disable a critical rule; prefer reshaping the code, which is what most
findings ask for.

Test-only fixture builders are the one recurring exception. A helper such as
`command(&[&str], &[&str])` takes the literal flag and path names the test is
about, which is exactly what a string-heavy signature is for, so the "String
Heavy Function Arguments" factor is disabled for those modules alone.
Production code takes the struct instead: `policy_check` binds the policy,
path, and name once in a `ClaimPolicy` borrow, and `validate` builds findings
through `FindingData` constructors rather than a three-field literal at every
call site.

Check a change before pushing it:

```bash
cs rules-config validate
cs check-rules cargo-orthohelp/src/skill_validation/support.rs
cs delta main --output-format json --pretty
```

`cs rules-config validate` rejects a malformed file, `cs check-rules` confirms
which rule set a path matches, and `cs delta` reports only the issues the
change introduces.

## Command checklist

Run from repository root.

For first-time setup, install the pinned `mold` linker and the pinned
toolchain, then confirm them (see
[Installing and checking the build tools](#installing-and-checking-the-build-tools)):

```bash
make install-build-tools
make check-build-tools
```

Then run the gates:

```bash
set -o pipefail; make check-fmt 2>&1 | tee /tmp/make-check-fmt.log
set -o pipefail; make lint 2>&1 | tee /tmp/make-lint.log
set -o pipefail; make markdownlint 2>&1 | tee /tmp/make-markdownlint.log
set -o pipefail; make test 2>&1 | tee /tmp/make-test.log
```

Two further targets complete the set. `make msrv-build` builds every target on
the declared MSRV toolchain without running tests (see
[The MSRV lane](#the-msrv-lane)), and `make test-workflow-contracts` runs the
workflow and build-standard contracts (see
[Workflow contract gate](#workflow-contract-gate)):

```bash
set -o pipefail; make msrv-build 2>&1 | tee /tmp/make-msrv-build.log
set -o pipefail; make test-workflow-contracts 2>&1 | tee /tmp/make-test-workflow-contracts.log
```

For targeted behavioural debugging:

```bash
cargo test -p ortho_config --tests
cargo test -p hello_world --tests --all-features
```

For a single `ortho_config` integration target, for example the subcommand or
clap-parsing suites described in
[Integration test targets](#integration-test-targets):

```bash
cargo test -p ortho_config --test subcommand
cargo test -p ortho_config --test clap_integration
```
