# Repository layout

This document maps the main directories and files in the `rstest-bdd`
workspace. Use it with [Documentation contents](contents.md) when deciding
where to place code, tests, examples, documentation, and support automation.

## Workspace root

- [AGENTS.md](../AGENTS.md) defines the active instructions for agents working
  in this repository.
- [CRUSH.md](../CRUSH.md) mirrors the agent instructions for tools that read
  that filename.
- [Cargo.toml](../Cargo.toml) defines the Cargo workspace, shared dependency
  versions, features, and member crates.
- [Makefile](../Makefile) provides the canonical quality-gate targets. Prefer
  these targets over running the underlying tools directly.
- [lading.toml](../lading.toml) configures `lading publish` release ordering
  and patch-stripping policy for the `make publish-check` gate.
- [README.md](../README.md) is the public project introduction and quick-start
  reference.
- [CONTRIBUTING.md](../CONTRIBUTING.md) explains contribution expectations for
  external contributors.
- [LICENSE](../LICENSE) contains the project licence.
- [clippy.toml](../clippy.toml) configures repository-wide Clippy policy.

## Crates

The [crates](../crates/) directory contains all workspace crates.

- [crates/rstest-bdd](../crates/rstest-bdd/) is the primary user-facing crate.
  It depends on `rstest-bdd-macros`, re-exports the step attributes and
  scenario macros at its crate root, and publishes `rstest_bdd::prelude` for
  integration imports. It also exposes the runtime diagnostics and re-exports
  the shared localization helpers and panic renderer owned by
  `rstest-bdd-harness`, plus the in-crate `test_support` module its integration
  tests re-export from `tests/support/mod.rs`.
- [crates/rstest-bdd-macros](../crates/rstest-bdd-macros/) owns procedural
  macro parsing and expansion. It must never depend on `rstest-bdd`, in any
  dependency table, so the facade edge is one-way.
- [crates/rstest-bdd-patterns](../crates/rstest-bdd-patterns/) contains shared
  step-pattern parsing and matching logic.
- [crates/rstest-bdd-policy](../crates/rstest-bdd-policy/) contains policy
  types shared across macro and harness crates.
- [crates/rstest-bdd-harness](../crates/rstest-bdd-harness/) defines the base
  harness adapter API, scenario execution contracts, and shared test support.
  Its optional `localization` feature owns the shared Fluent catalogue, the
  `panic_message` renderer, and the loader state that the runtime re-exports.
  Its `nested_cargo` helper owns nested-Cargo environment filtering, command
  construction, bounded execution and coverage-profile isolation, and serves
  both the `nested_cargo_env` contract test and the
  feature-rebuild-invalidation fixture harness.
- [crates/rstest-bdd-harness-tokio](../crates/rstest-bdd-harness-tokio/)
  provides the first-party Tokio harness adapter.
- [crates/rstest-bdd-harness-gpui](../crates/rstest-bdd-harness-gpui/)
  provides the first-party GPUI harness adapter. It depends on the harness with
  `localization` enabled for panic diagnostics and has no production dependency
  on `rstest-bdd`.
- [crates/rstest-bdd-server](../crates/rstest-bdd-server/) contains server-side
  and language-service support code.
- [crates/cargo-bdd](../crates/cargo-bdd/) contains the command-line interface
  for behaviour-driven test discovery and execution support.
- [crates/rstest-bdd-test-macros](../crates/rstest-bdd-test-macros/) provides
  test-only, internal procedural macros for scoped fixture lint allowances. It
  is unpublished (`publish = false`) and used only by the workspace's own tests
  and fixtures.

## Examples

The [examples](../examples/) directory contains runnable workspace examples
used as documentation and integration coverage.

- [examples/todo-cli](../examples/todo-cli/) demonstrates command-line
  behaviour-driven tests.
- [examples/tokio-reminders](../examples/tokio-reminders/) demonstrates async
  scenario execution with the Tokio adapter.
- [examples/gpui-counter](../examples/gpui-counter/) demonstrates GPUI harness
  integration.
- [examples/japanese-ledger](../examples/japanese-ledger/) demonstrates
  localized Gherkin and diagnostic behaviour.

## Documentation

The [docs](../docs/) directory is the repository knowledge base and source of
truth for requirements, design rationale, process notes, and planning.

- Use [docs/contents.md](contents.md) as the document index.
- Use [docs/users-guide.md](users-guide.md) for user-facing behaviour.
- Use [docs/developers-guide.md](developers-guide.md) for maintainer-facing
  workflows and conventions.
- Use [docs/rstest-bdd-design.md](rstest-bdd-design.md) and related design
  documents for architecture and rationale.
- Store accepted Architecture Decision Records (ADRs) in
  [`docs/adrs/`](adrs/) using `adr-nnnn-title-slug.md` filenames.
- Store proposed Request for Comments (RFCs) in `docs/rfcs/` using
  `rfc-nnnn-title-slug.md` filenames, as defined by the
  [documentation style guide](documentation-style-guide.md).
- Use [docs/execplans](execplans/) for execution plans tied to implementation
  work.

## Automation and configuration

- [.github/workflows](../.github/workflows/) contains Continuous Integration
  (CI) workflows and GitHub automation.
- [.cargo](../.cargo/) contains Cargo configuration. Its `[env]` table sets
  `CARGO_NET_OFFLINE` for every process Cargo starts, which is the default
  layer of the offline contract in
  [ADR-0030](adrs/adr-0030-offline-nested-cargo-test-contract.md); the nextest
  policy in [.config/nextest.toml](../.config/nextest.toml) holds the fixture
  prefetch setup scripts and the `offline-proof` wrapper profile.
- The contract that keeps those two in step lives in
  [tests/workflow_contracts](../tests/workflow_contracts/):
  `offline_test_contract_test.py` pins the setup scripts against the manifests
  tests spawn, `fixture_cache_handoff_test.py` executes the configured setup
  commands and observes the Cargo argv they launch, and
  `offline_proof_contract_test.py` pins the wrapper profile and the Linux lanes
  that select it.
- [.config](../.config/) contains tool configuration used by the local and CI
  workflows.
- [scripts](../scripts/) contains repository automation and policy-enforcement
  scripts. The locked, offline fixture-cache validation one `make test`
  invocation performs lives in `scripts/validate_fixture_cache.py`, with its
  Nextest setup mode in `scripts/fixture_cache_setup.py`, the injected effects
  in `scripts/fixture_cache_context.py`, the receipt persistence and cleanup
  launch in `scripts/fixture_cache_effects.py`, the invocation-scoped evidence
  in `scripts/fixture_cache_receipt.py`, its inputs in
  `scripts/fixture_cache_inputs.py`, its JSON boundary in
  `scripts/fixture_cache_receipt_io.py`, and the failure/interrupt cleanup
  watcher in `scripts/receipt_cleanup.py`; see
  [ADR-0034](adrs/adr-0034-invocation-scoped-fixture-cache-validation.md).
  Tests for these scripts live in [scripts/tests](../scripts/tests/).
- [tools/public-api](../tools/public-api/) records the reviewed `rstest-bdd`,
  `rstest-bdd-harness`, and `rstest-bdd-patterns` public-API surfaces and the
  settings for `make public-api`; see the
  [recording contract](../tools/public-api/README.md).
- [.markdownlint-cli2.jsonc](../.markdownlint-cli2.jsonc) configures Markdown
  linting.
- [.vale.ini](../.vale.ini) configures prose linting.
- [typos.toml](../typos.toml) configures the
  [`typos`](https://github.com/crate-ci/typos) spelling checker, enforcing
  en-GB-oxendict (Oxford) spelling over the repository. `make spelling`
  regenerates it from the live shared dictionary and the
  [typos.local.toml](../typos.local.toml) overlay; never edit generated entries
  by hand.
- [codecov.yml](../codecov.yml) configures coverage reporting.

## Formal verification

The proofs sit outside the Cargo workspace: `make test`, `make lint`, and
`make all` never compile them, and the Verus toolchain never replaces the
workspace's stable channel. The [Makefile](../Makefile)'s `make lint` target
runs the bridge check described below; it checks imports, the contract
attribute, and the gated/shipped declaration pairs but does not run Verus, so a
kernel-body change can invalidate the proof while the check still passes. Run
`make verus` to validate the proofs, and `make verus-negative` for the seeded
controls.

- [verus/harness_borrow/](../verus/harness_borrow/) is the Verus proof tree for
  the harness-borrow compatibility kernel. `main.rs` is the proof root and
  imports the production kernel with `#[path]`; `spec.rs`, `kernel_lemmas.rs`,
  `model_lemmas.rs`, `neutrality_lemmas.rs`, and `witnesses.rs` hold the model,
  lemmas, and contract instantiations; `negative/` holds six seeded controls.
- [verus/docstring_location/](../verus/docstring_location/) is the second Verus
  proof root. `main.rs` imports the DocString range and splice kernel
  `crates/rstest-bdd-patterns/src/docstring/kernel.rs` with `#[path]`;
  `spec.rs` restates the range, disjointness, and splice contracts
  independently; `witnesses.rs` instantiates them; and `negative/` holds the
  four seeded controls N0–N3 (`n0_probe.rs`, `n1_kernel.rs`, `n2_kernel.rs`, and
  `n3_kernel.rs`).
- [verus/step_resolution/](../verus/step_resolution/) is the Verus proof tree
  for the shared step-candidate resolution fold in `rstest-bdd-patterns`.
  `main.rs` is the proof root and imports `score.rs` and `resolution.rs` with
  `#[path]`; `spec.rs`, `order_lemmas.rs`, `fold_lemmas.rs`,
  `max_indices_lemmas.rs`, `contract_lemmas.rs`, and `witnesses.rs` hold the
  model, lemmas, and contract instantiations; `negative/` holds six seeded
  controls.
- [tools/verus/](../tools/verus/) pins the Verus release in `VERSION`, records
  its archive digest in `SHA256SUMS`, and documents the install, run, and bump
  commands.
- [tools/rust-prover-tools/REF](../tools/rust-prover-tools/REF) pins the
  `leynos/rust-prover-tools` commit that installs and runs Verus and Z3.
- [.github/workflows/proofs.yml](../.github/workflows/proofs.yml) runs
  `make verus`, `make verus-negative`, and `make verus-trust-audit` on a weekly
  schedule, on manual dispatch, and on pull requests that touch a proof input.
- [scripts/check_verus_kernel_bridge.py](../scripts/check_verus_kernel_bridge.py)
  is the bridge check run by `make lint`. It verifies that the proof root
  imports the production kernel, that the single unconditional
  `first_harness_conflict` definition carries the `verus_spec` contract
  attribute (a duplicate or conditionally compiled definition is refused), and
  that the `cfg(verus_keep_ghost)`/`cfg(not(verus_keep_ghost))` declaration
  pairs for `HarnessAccess` and `BorrowConflict` agree. All three bridge
  checkers search a comment- and literal-blanked view from
  [scripts/kernel_bridge_source.py](../scripts/kernel_bridge_source.py), so a
  declaration-shaped string or comment cannot satisfy a check. They do not run
  Verus; use `make verus` to validate the proofs.
- [scripts/check_docstring_kernel_bridge.py](../scripts/check_docstring_kernel_bridge.py)
  is the DocString bridge check run by `make lint`. It verifies that
  `verus/docstring_location/main.rs` imports the production DocString kernel
  unconditionally by `#[path]`, that `clamp_to`, `range_bounds`,
  `ranges_disjoint`, and `spliced_len` each carry an unconditional `verus_spec`
  contract naming their specification, and that
  `verus/docstring_location/spec.rs` defines those specification functions. It
  does not run Verus; `make verus` verifies the root and `make verus-negative`
  checks the four docstring controls.
- [scripts/verus_step_resolution_bridge.py](../scripts/verus_step_resolution_bridge.py)
  is the third bridge check run by `make lint`. It verifies the step-resolution
  proof root imports the shipped `score.rs` and `resolution.rs`, that the
  contract attributes and Verus-native twins match the shipped declarations,
  and that no enclosing item conditionally compiles the verified definitions.
  Its contract-attribute checks live in
  [scripts/verus_step_resolution_contracts.py](../scripts/verus_step_resolution_contracts.py)
  to keep each script under the 400-line Python budget. It does not run Verus
  or inspect the seeded controls; use `make verus` and `make verus-negative`
  for those.

## Vendored support code

The [vendor](../vendor/) directory contains local compatibility shims used by
tests and publish validation.

- [vendor/gpui](../vendor/gpui/) provides the GPUI shim used by the first-party
  GPUI harness during local builds.
- [vendor/gpui-macros](../vendor/gpui-macros/) provides companion macro
  support for the local GPUI shim.

## Cargo-spawning fixture crates

The integration tests that drive nested `cargo` builds over copied fixture
crates own a distinct path regime:

- [crates/rstest-bdd/tests/fixtures/rebuild_invalidation/](../crates/rstest-bdd/tests/fixtures/rebuild_invalidation/)
  is the checked-in fixture crate for the feature-file rebuild-invalidation
  tests. The tests copy it to `target/tests/rebuild-invalidation/fixture`,
  mutate only the copy, and `rm -rf target/tests/rebuild-invalidation` is
  always a safe reset.
- [crates/rstest-bdd/tests/fixtures/feature_addition/](../crates/rstest-bdd/tests/fixtures/feature_addition/)
  is the second fixture (for the tested `build.rs` recipe); its scratch copy
  lives at `target/tests/feature-addition/fixture`.
- [crates/rstest-bdd/tests/fixtures/step-resolution-corpus/](../crates/rstest-bdd/tests/fixtures/step-resolution-corpus/)
  holds the shared step-resolution corpus (`steps.rs`, `scenarios.feature`,
  `scenarios_global.feature`, `binding.rs`, `binding_global.rs`, `outcomes.tsv`
  and `outcomes.rs`). The runtime test `tests/shared_resolution_corpus.rs`, the
  macro validation test `validation/steps/tests/shared_corpus.rs` and the
  language-server diagnostics test
  `handlers/diagnostics/tests/shared_corpus_resolution.rs` all read this
  directory, so one vocabulary and outcome table drives all three production
  entry points.
- [crates/rstest-bdd/tests/feature_rebuild_invalidation/](../crates/rstest-bdd/tests/feature_rebuild_invalidation/)
  holds the shared nested-cargo harness submodules.
- [crates/rstest-bdd/tests/documentation_examples/](../crates/rstest-bdd/tests/documentation_examples/)
  holds the tested-living-documentation extractor.

## Generated and ignored paths

- [target](../target/) is Cargo's generated build output and must not be used
  as a source location.
- Tool caches, build products, and editor artefacts should remain ignored
  unless they are intentionally promoted into repository configuration.
