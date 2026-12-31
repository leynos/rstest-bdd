# Pinned Kani verifier

The reporting conversion and count table are checked with Kani bounded model
checking. The harnesses live beside the code they prove, in
`crates/rstest-bdd/src/reporting/conversion/kani.rs`, behind `#[cfg(kani)]`, so
the normal build never compiles them.

- `tools/kani/VERSION` names the Kani release, `0.68.0`.
- `tools/rust-prover-tools/REF` names the `leynos/rust-prover-tools` commit
  that installs and checks the release.

`prover-tools kani check-version` compares `cargo kani --version` against
`tools/kani/VERSION`. It runs before every proof target; a mismatched verifier
is a failure, not a warning.

## Commands

```bash
make install-kani  # install the pinned Kani release through prover-tools
make kani-check    # fail unless cargo kani matches tools/kani/VERSION
make kani          # fast pull-request tier: the named smoke harnesses
make kani-full     # every harness in the package (nightly)
```

These targets are not part of `make test`, `make lint`, or `make all`. CI runs
the smoke tier in `.github/workflows/proofs.yml` on pull requests and the full
tier on the nightly schedule.

The harness inventory, bounds, required covers, and what each harness does and
does not prove are recorded in `docs/developers-guide.md`.
