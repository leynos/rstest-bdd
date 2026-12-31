# Pinned Verus release

The repository verifies the harness-borrow compatibility kernel with Verus.
Three pins make the proof reproducible:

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
make install-verus      # download and verify the release and Z3
make verus              # verify the registered proof root
make verus-negative     # run every seeded control and locate its failure
make verus-trust-audit  # fail when the proof tree contains a trusted item
```

These targets are not part of `make test`, `make lint`, or `make all`. CI runs
them in `.github/workflows/proofs.yml`.

## Bumping the release

1. Choose a Verus release that `prover-tools verus analyse-log` is qualified
   against; the analyser refuses an unknown release.
2. Update `VERSION` and replace the documented digest in `SHA256SUMS` with the
   digest of the matching `verus-<version>-x86-linux.zip`.
3. Run `make install-verus`, `make verus`, `make verus-negative`, and
   `make verus-trust-audit`. Review the verified-function count recorded in the
   proof root's transcripts; a silent drop means part of the proof stopped
   being checked.
4. Bump `tools/rust-prover-tools/REF` only when the new release needs a newer
   installer, or to pick up a tool fix; keep the workflow's `prover-tools-sha`
   equal to the pin.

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
```

The production kernel lives at
`crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs`.
`scripts/check_verus_kernel_bridge.py` (run by `make lint`) checks that the
proof root imports that file, that the function and contract are present, and
that the `cfg(verus_keep_ghost)` and shipped type declarations agree.

The step-resolution proof root imports
`crates/rstest-bdd-patterns/src/score.rs` and `resolution.rs`, which hold the
shipped `SpecificityScore` and `resolve_candidates` fold. The proof establishes
that the exact class ranks above every regex-only row, that the score order is
total and transitive, that the returned row is maximal, and that `Tied` retains
exactly the maximal indices. Candidate construction and regex matching remain
adapter responsibilities outside the proved fold.
`scripts/verus_step_resolution_bridge.py` (run by `make lint`) checks the
imports, contract attributes, enclosing configuration guards, and gated/shipped
twin declarations. It does not inspect the seeded controls; use
`make verus-negative` for those.
