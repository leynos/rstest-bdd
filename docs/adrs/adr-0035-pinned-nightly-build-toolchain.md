# Architectural decision record (ADR) 0035: pin the nightly build toolchain

## Status

Accepted (2026-12-11): build, test and lint on `nightly-2026-12-03` with the
parallel frontend and `mold` as defaults, and keep stable only in the MSRV
check.

## Date

2026-12-11

## Context and problem statement

The repository built on stable Rust, so the compiler's parallel frontend, which
is nightly-only, was unavailable. Compile time was a large share of every gate.
The question is how to adopt the frontend without losing the stable-compiler
guarantee that the declared `rust-version` gives consumers.

## Decision drivers

- Every gate and local build should use the frontend, because the saving applies
  to each change.
- A nightly pin must be dated so a gate result stays reproducible.
- Cargo selects one `rustflags` source rather than merging them, so each source
  and each assigned `RUSTFLAGS` must repeat the flags it relies on.
- The coverage lanes are this repository's test lanes, so they should not run
  slower than the lanes they replace.
- The MSRV job must prove the floor on a stable compiler, which rejects
  `-Zthreads`.

## Decision

`rust-toolchain.toml` pins `nightly-2026-12-03`. `.cargo/config.toml` sets
`-Zthreads=8` in `[build]` and repeats it in the Linux-only target table, which
also selects `mold`. The Makefile's `STANDARD_RUSTFLAGS`, the CI matrix's
`rustflags` key and the coverage workflow's `RUSTFLAGS` restate the same flags.
Unlike repositories whose coverage is a separate measurement, the coverage
lanes here take the frontend flag (and `mold` on Linux), because coverage is
the test lane. The CV-005 pairings carry the matching `rustflags` matrix key.

The `msrv` job and every `cargo +<version>` call stay on stable. The job exports
`-D warnings -Clink-arg=-fuse-ld=mold`, the standard flags without
`-Zthreads`, so the nightly-only flag never reaches a stable compiler while the
linker flag survives the `RUSTFLAGS` assignment. The formatter keeps its own
`FMT_TOOLCHAIN`, and Whitaker keeps the nightly its installer manages.
Cranelift stays out of the default profile.

## Consequences

- Gate results follow a dated nightly, so moving the pin is a reviewed change,
  and compile-fail snapshots are re-blessed when it moves.
- The parallel frontend does not fix the order in which rustc reports
  independent errors. A trybuild fixture therefore holds one error, so its
  snapshot cannot flake.
- The workflow contracts read the pin from `rust-toolchain.toml` rather than
  repeat the date.

## Alternatives considered

- Stay on stable. Rejected: the parallel frontend is unavailable.
- Move CI only. Rejected: local and CI results would diverge.
- Exclude the coverage lanes from the flags. Rejected: they are the test lane,
  so they would forgo the saving.

## Addendum: 2026-12-11

The pin is the Thursday-dated `nightly-2026-12-03`. Workflows take the
toolchain from `rust-toolchain.toml` and restate no date, so the CI matrix no
longer has a `rust-toolchain` key and `coverage-main.yml` no longer has
`RUST_TOOLCHAIN`, and the CV-005 `differs` lists in `.github/cv005.toml` no
longer name it. The cache keys read the channel from the file and fail if it is
empty.
