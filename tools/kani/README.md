# Pinned Kani verifier

The reporting conversion and count table are checked with Kani bounded model
checking. The harnesses live beside the code they prove, in
`crates/rstest-bdd/src/reporting/conversion/kani.rs`, behind `#[cfg(kani)]`, so
the normal build never compiles them.

- `tools/kani/VERSION` names the Kani release, `0.67.0`.
- `tools/rust-prover-tools/REF` names the `leynos/rust-prover-tools` commit
  that installs and checks the release.

The pin stays on `0.67.0` because `rust-prover-tools` serves its prebuilt
frontend from an immutable hosted release. The `0.68.0` prebuilt frontend is
still fetched from `cargo-quickinstall`, which republished that archive on
2026-12-14; the digest pinned in `rust-prover-tools` no longer matches, so
installation fails its own integrity check before any proof runs.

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
