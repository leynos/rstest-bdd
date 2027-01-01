# Pinned Verus proof infrastructure

The repository verifies two production-linked Rust kernels with Verus: the
harness-borrow compatibility kernel and the shared step-candidate resolution
fold. Three pins make the proof reproducible:

- `tools/verus/VERSION` names the Verus release, `0.2026.11.02.8bf68ee`.
- `tools/verus/SHA256SUMS` carries the SHA-256 digest of
  `verus-0.2026.11.02.8bf68ee-x86-linux.zip`, downloaded once from the Verus
  release page.
- `tools/rust-prover-tools/REF` names the `leynos/rust-prover-tools` commit
  that installs and runs the release.

The installer also installs Z3 4.16.0, the solver release Verus
`0.2026.11.02.8bf68ee` ships, and `make verus` selects it with `--z3 pinned`.
The Verus archive bundles the matching Rust toolchain; `prover-tools verus run`
installs it with `rustup` on first use.

## Commands

```bash
make verus-check        # validate registry, linkage, and bridge checks
make verus              # verify every registered proof root
make verus-negative     # reject every seeded control at its diagnostic region
make verus-trust-audit  # fail when a registered proof target has a trusted item
make install-verus      # download and verify the release and Z3
```

`make verus-check` does not run Verus. It validates `tools/verus/roots.json`
and checks every registered proof tree against its production owners. The other
three targets delegate to `scripts/run_verus_proofs.py`, which runs the pinned
`prover-tools` command per registered root, control, or audit target and writes
fresh evidence beneath `VERUS_RUN_DIR` (default `target/verus-run`). The
Makefile carries no root, control, or trust list of its own.

Useful overrides are `VERUS_FLAGS` (forwarded to each `verus run` by the
positive `make verus` target only), `VERUS_RUN_DIR`, `VERUS_TIMEOUT_SECONDS`
(default `900` per child process tree), and `VERUS_REPO_ROOT`. These targets
are not part of `make test`, `make lint`, or `make all`; `make lint` runs only
the linkage check. CI runs the full proof gates in
`.github/workflows/proofs.yml`.

## Authoritative registry

`tools/verus/roots.json` (schema version 1) is the single mapping of production
sources, proof roots, contract checks, witness symbols, proof inputs, and
seeded negative controls. Each root registers:

| Field                | Meaning                                                             |
| -------------------- | ------------------------------------------------------------------- |
| `id`                 | Registry identifier and `verus/<id>/` proof-tree name               |
| `module_entry`       | Cargo source that declares the production module                    |
| `production_sources` | Shipped Rust files the proof root imports with `#[path]`            |
| `proof_root`         | Positive proof root, `verus/<id>/main.rs`                           |
| `bridge_check`       | Contract-check handler selected by `check_verus_proofs.py`          |
| `witness_symbols`    | Contract symbols the witness module imports and asserts             |
| `proof_inputs`       | Every positive proof file under the root's tree                     |
| `controls`           | Seeded negative controls, each with an `entry` and failure `region` |

Shared trigger paths live in the same file; `verus_proof_registry.py` builds
the ordered, deduplicated trigger set used by the workflow contract test.
`make verus-check` runs `scripts/check_verus_proofs.py`, which loads and
validates the registry, runs the generic linkage checks in
`scripts/verus_proof_linkage.py`, and dispatches each root's selected bridge
handler:

- Missing, duplicate, escaped, malformed, unregistered, or misrouted registry
  entries are refused before any tool runs.
- Each production module must resolve from its Cargo module entry, and each
  proof root must import every registered production source with an
  unconditional top-level `#[path]` module declaration.
- Every registered proof input must be reachable from the proof root; a
  disconnected theorem or an unregistered module fails.
- A proof input must not redefine a production item. A copied implementation
  therefore fails linkage instead of proving a disconnected copy.
- The witness module must import and call every registered contract symbol, and
  the registered production sources must name those contract symbols.
- Every control must import the file named by its diagnostic region, and the
  region must lie inside the owning proof tree and within the file's lines.

The existing harness-specific checks remain in
`scripts/check_verus_kernel_bridge.py` (the exact `verus_spec` contract on
`first_harness_conflict` and the gated/shipped twin declarations) and
`scripts/verus_step_resolution_bridge.py` (imports, contract attributes,
configuration guards, and declaration pairs). Both are dispatched through the
registry rather than hard-coded in `make lint`.

## Execution and evidence

`verus_proof_runner.py` runs each registered target as its own pinned
`prover-tools` child through the shared bounded-process helper. Per-root calls
keep failure attribution and evidence paths unambiguous; the pinned runner also
accepts repeated `--proof-file` arguments, but a batch would stop at the first
failure and lose per-root transcripts. Each `verus run` passes
`--no-install-missing`, so a missing pinned Verus binary fails the gate instead
of being installed during verification. Every invocation creates a fresh
`<gate>-<random>` directory under `--run-dir`:

- Positive roots write `<root-id>/positive.log` and
  `<root-id>/positive-analysis.json`. The analyser is invoked with
  `--require-full --format json`; a pass requires schema version 1, exit 0,
  `passed: true`, `outcome: "verified"`, and `run_mode: "full"`.
- Negative controls write `<root-id>/negative/<control-id>/run.log` and
  `analysis.json`. A control that exits 0 fails as unexpectedly verified. A
  non-zero run is passed to
  `verus analyse-log --require-full --expect-failure <region> --format json`;
  only exit 0 with schema version 1, `outcome: "errors"`, `run_mode: "full"`,
  `passed: true`, and `expectation.matched: true` counts. A missing control
  file, wrong-region failure, analyser rejection, timeout, unconfirmed
  process-tree cleanup, or missing tool cannot count as a successful negative
  check.
- Trust audit writes one `<path-with-__>.json` per registered proof root and
  negative control, plus `summary.json`. Each audit must report schema version
  1, `provers: ["verus"]`, `files_audited > 0`, and an empty `items` list. The
  runner audits each target separately because the pinned tool resolves module
  paths relative to one invocation and collided when multiple entry roots were
  passed together.

## CI routing and evidence

`.github/workflows/proofs.yml` runs `make build-python`, `make verus-check`,
`make verus`, `make verus-negative`, and `make verus-trust-audit`. Its push and
pull-request path filters are generated from the registry's trigger paths, so
production-only changes, module entries, proof files, controls, shared verifier
helpers and their tests, tool pins, workspace manifests, and the workflow
itself all reach the lane. The workflow keeps its weekly schedule, manual
dispatch, read-only default permissions, and uploads the check log, all three
proof transcripts, and `target/verus-run/**` as a retained artefact. It is not
a required check because a path-filtered workflow that does not run reports no
status.

## Registered kernels and ownership

- The harness-borrow kernel is owned by
  `crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs`
  and consumed by `check_harness_borrows` in the sibling `mod.rs`. The proof
  root imports that shipped file directly.
- The step-resolution fold is owned by
  `crates/rstest-bdd-patterns/src/score.rs` and `resolution.rs`. Production
  callers are runtime selection in
  `crates/rstest-bdd/src/registry/selection.rs`, macro validation in
  `crates/rstest-bdd-macros/src/validation/steps/{scoped,registration}.rs`, and
  editor diagnostics in
  `crates/rstest-bdd-server/src/handlers/diagnostics/table_docstring.rs`. The
  independent filter-and-sort oracle in
  `crates/rstest-bdd-patterns/src/resolution_props.rs` is test-only; no copy of
  the fold exists in production.

## Layout

```text
verus/harness_borrow/main.rs               proof root; imports the kernel by #[path]
verus/harness_borrow/spec.rs               counting rule, RefCell model, kernel contract
verus/harness_borrow/kernel_lemmas.rs      count and sequence lemmas the kernel uses
verus/harness_borrow/model_lemmas.rs       T1, T2, and request-boundary uniqueness
verus/harness_borrow/neutrality_lemmas.rs  T3 and the insertion shift
verus/harness_borrow/witnesses.rs          concrete contract instantiations
verus/harness_borrow/negative/             six seeded negative controls
verus/step_resolution/main.rs              proof root; imports score.rs and resolution.rs by #[path]
verus/step_resolution/spec.rs              rank and resolution model, cmp contracts
verus/step_resolution/*_lemmas.rs          order, fold, maximal-index, and contract lemmas
verus/step_resolution/witnesses.rs         concrete contract instantiations
verus/step_resolution/negative/            five seeded negative controls
tools/verus/roots.json                     authoritative root and control registry
```

## Limits, assumptions, and outstanding claims

- Verus proves the imported kernels for every input sequence within the
  modelled specification. The proof does not establish adapter behaviour:
  candidate construction, regex matching, runtime lookup wiring, editor
  diagnostics, and mutation parity remain covered by property tests,
  cross-layer fixtures, and `cargo-mutants`.
- Linkage checks are syntactic and recognize the Rust shapes used in this
  repository; they complement the proof rather than replace it. A kernel-body
  change can invalidate a proof while `make verus-check` still passes, so the
  proof gates remain the authority.
- The pinned release and Z3 archive are Linux x86_64 artefacts. The runner
  bounds each child process tree at `VERUS_TIMEOUT_SECONDS` and confines its
  writes to a fresh evidence directory; the counts reported by Verus are a
  revision measurement and must not silently drop between revisions.
- Zero trusted items is the result under the pinned tool's current
  `audit trust` policy for the registered Verus files. It does not audit the
  production Rust bodies or their ordinary test suite.
- Kani is not used for either proof root. Bounded Kani experiments over these
  kernels would duplicate an already-unbounded Verus theorem rather than
  strengthen it; any future bounded proof on another kernel must record its
  bounds and runnable command separately from these unbounded results.
- Outstanding claims with follow-up outside #1147: candidate construction and
  matching adapters rely on existing property and parity tests; the next proof
  kernel should be registered in `tools/verus/roots.json` rather than added to
  the Makefile or workflow by hand.
