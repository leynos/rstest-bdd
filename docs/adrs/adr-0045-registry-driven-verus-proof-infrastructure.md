# Architectural decision record (ADR) 0045: registry-driven Verus proof infrastructure

Renumbered from 0043 on 2027-01-01 (duplicate number): `main` allocated
ADR-0043 to capability-scoped filesystem access in the nested-Cargo preparation
before this record was rebased onto it, and the GPUI 0.3 branch reserved
ADR-0044.

## Status

Accepted (2027-01-01): one registry maps each production-linked Verus proof
root, its production sources, bridge check, witness symbols, proof inputs, and
seeded negative controls; the Make targets and proof workflow derive their work
from that mapping.

## Date

2027-01-01.

## Context and problem statement

The first Verus proof verified the harness-borrow kernel against
`verus/harness_borrow/main.rs` and six seeded controls. The Makefile named that
single proof file, the bridge checker and its tests named the same paths, and
the proof workflow watched only the harness-borrow production source. Adding a
second production-linked proof, the step-resolution fold from issue
[#1137][issue-1137], would duplicate those lists in at least four places. A
root omitted from one list could be verified locally but skipped in CI, run by
negative controls and silently excluded from the trust audit, or checked by a
bridge script whose files had moved.

The verification-provider runner already supported multiple `--proof-file`
arguments and multi-path trust audits. A batch invocation stops at the first
failing root and reports one transcript, so it cannot attribute a failure to a
root or retain per-root evidence. A combined trust-audit invocation also
collided on module-path resolution for the checked-in trees; per-target
invocations preserved attribution.

Issue [#1147][issue-1147] asks for a production-linked second proof while
preserving the existing harness-specific bridge checks, all six harness
controls, and the six-step proof-control posture from
[testing strategy](../testing-strategy.md). It also asks that copied or
disconnected proof material fail linkage, and that a missing control,
wrong-region failure, timeout, or missing tool cannot pass a negative check.

## Decision drivers

- One authoritative mapping is easier to review than parallel Makefile,
  checker, test, and workflow lists.
- The production files verified must be the files Cargo builds, not a proof
  copy that can drift.
- Failure attribution and retained evidence are required for every root and
  control.
- Existing pinned `rust-prover-tools` commands and Make target names should be
  reused rather than replaced by local proof machinery.
- Path-filtered CI must include production-only changes, shared verifier
  helpers, tool pins, and manifests, while preserving scheduled and manual runs.
- The distinction between manually seeded proof controls and generated Rust
  mutation controls must remain explicit.

## Decision outcome

The repository uses one schema-versioned registry, `tools/verus/roots.json`, as
the source of truth for every registered proof root. Each entry names its `id`,
Cargo `module_entry`, `production_sources`, `proof_root`, selected
`bridge_check`, `witness_symbols`, `proof_inputs`, and `controls` with each
control's entry file and diagnostic region. Shared workflow trigger paths live
in the same document.

`scripts/verus_proof_registry.py` loads and validates the registry. Validation
refuses missing files, duplicate ids, roots, inputs, controls, sources, or
triggers, entries outside a root's proof tree, malformed regions, and unknown
bridge checks. It also requires every positive proof file under `verus/` and
every negative `main_*.rs` entry to be registered.

`scripts/check_verus_proofs.py` runs the generic linkage checks in
`scripts/verus_proof_linkage.py` and dispatches the existing bridge handlers:

- each registered production module must resolve from its Cargo module entry
  and be imported by the proof root through an unconditional top-level
  `#[path]` module declaration;
- every registered proof input must be reachable from the root, with no
  unregistered or conditional modules;
- proof inputs must not redefine production items, so a copied implementation
  fails instead of proving a disconnected copy;
- the witness module must import and assert the registered contract symbols
  named by production; and
- each negative control must import the file named by its diagnostic region.

The Makefile retains thin targets. `make verus-check` runs the linkage check;
`make verus`, `make verus-negative`, and `make verus-trust-audit` delegate to
`scripts/run_verus_proofs.py`, which reads the registry and runs the pinned
`prover-tools` command for every registered root, control, or audit target.
Each invocation creates a fresh evidence directory and writes per-root
transcripts and analyser JSON. Positive and negative runs require the pinned
analyser's full-run JSON to confirm the expected outcome; a control that
verifies, fails outside its region, times out, cannot start the tool, or has
unconfirmed process cleanup fails the gate. The trust audit writes one JSON
report per target plus `summary.json` and requires zero trusted items.

The proof workflow derives both its push and pull-request path filters from the
registry trigger paths. It keeps the weekly schedule, manual dispatch,
read-only default permissions, and uploaded transcripts and evidence. The lint
target runs the registry linkage check instead of naming the two bridge scripts
directly.

### Scope boundary

The linkage checker is syntactic and understands the Rust shapes used by this
repository. It complements rather than replaces Verus: a changed kernel body
can invalidate a proof while linkage still passes. Adapter candidate
construction, regex matching, runtime lookup wiring, editor diagnostics, and
mutation parity remain obligations of property, parity, behavioural, and
mutation tests. Kani is not used for these two kernels because bounded
enumeration would duplicate an already-unbounded Verus theorem; any future
bounded Kani coverage must record its bounds and command separately.

## Rationale

A registry lets a new proof root be added in one reviewable file, with the
Makefile, runner, lint check, and workflow contract tests all following the
same entries. Validated model code keeps that file honest without turning the
Makefile into a parser. Dispatched bridge handlers preserve the existing
domain-specific contract checks while generic linkage rejects the failure modes
that are identical for every root.

Per-root calls to the already supported `prover-tools` runner cost a little
process startup but give exact attribution, per-root evidence, and no fail-fast
masking of later roots. Per-target trust audits work around the observed
module-path collision without changing the pinned tool or weakening the
zero-trusted-items policy.

## Options considered

### Option A: extend the Makefile and workflow lists by hand

Add the step-resolution files to `VERUS_PROOF_FILES`, control variables,
checker imports, tests, and workflow paths.

Rejected: every addition would edit several lists, and a missed entry would
silently narrow CI or skip a control. The issue explicitly asks for one
authoritative mapping.

### Option B: batch every root through the pinned runner

Run one `verus run` with repeated `--proof-file` arguments and one analysis.

Rejected: the runner is ordered fail-fast, so later roots would not execute
after an earlier failure and one transcript could not attribute failures to
individual roots. Per-root calls retain evidence and reuse the same pinned
`verus run`, `verus analyse-log`, and `audit trust` commands.

### Option C: registry-driven Python validation and runner over the pinned tool

Use a typed registry, generic linkage checks, thin Make delegation, and
per-target evidence directories around the existing runner.

Accepted: it satisfies attribution, negative-control rejection, CI path
derivation, and existing bridge-check preservation without introducing a second
Verus parser or source walker.

## Consequences

- Adding or moving a proof root requires editing `tools/verus/roots.json` and
  its proof files; forgetting a registry field fails `make verus-check`.
- `make verus`, `make verus-negative`, and `make verus-trust-audit` each run
  one pinned child per root or target and retain their evidence under a fresh
  directory in `target/verus-run/`.
- CI path filters must be regenerated when shared trigger paths change; the
  workflow contract test compares both event filters with the registry.
- Verus's verified-function counts remain revision measurements per root rather
  than a single aggregate that can hide a dropped proof.
- The trust audit's zero-item result covers the registered Verus files under
  the pinned tool's current policy, not the production Rust bodies or their
  conventional tests.

## References

- Issue [#1147][issue-1147]: extend production-linked Verus checks beyond
  harness borrowing.
- Issue [#1137][issue-1137]: step-candidate resolution fold and first
  additional kernel.
- Issue [#1134][issue-1134]: NIH reduction programme verification criteria.
- [ADR-0041](adr-0041-typed-harness-context-extractors.md): the harness-borrow
  kernel proof and its negative controls.
- `tools/verus/README.md`: registry schema, commands, evidence, and limits.

[issue-1134]: https://github.com/leynos/rstest-bdd/issues/1134
[issue-1137]: https://github.com/leynos/rstest-bdd/issues/1137
[issue-1147]: https://github.com/leynos/rstest-bdd/issues/1147
