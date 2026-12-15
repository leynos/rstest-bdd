//! What a `-vV` probe records, and how it fails.
//!
//! The identity decides whether a stamp survives a compiler change. Cargo
//! hashes the complete `-vV` output for its own fingerprint, so these cases
//! pin that the probe keeps every line, including one outside the traditional
//! release/commit-hash/host triple.

use super::{CARGO, COMPILER, PROBE_OK, identity_from};

#[test]
fn the_toolchain_probe_keeps_the_complete_verbose_output() {
    // The identity decides whether a stamp survives a compiler change. Cargo
    // hashes the complete `-vV` output for its own fingerprint, so every line
    // must be kept: dropping a line such as an LLVM version would let a
    // replacement Cargo notices leave the stamp matching.
    let complete = concat!(
        "cargo 1.88.0 (1234abcd 2025-06-01)\n",
        "release: 1.88.0\n",
        "commit-hash: 1234abcd\n",
        "host: x86_64-unknown-linux-gnu\n",
        "cargo-features: some-unstable-flag\n"
    );
    let identity = identity_from(CARGO, PROBE_OK, complete)
        .expect("a complete probe identifies the toolchain");
    assert_eq!(
        identity, complete,
        "the identity must keep the complete verbose output"
    );
}

#[test]
fn the_compiler_probe_is_identified_by_its_own_program() {
    // `rustc -vV` prints the same field names as `cargo -vV`; what must differ
    // is which program a failure names. A message that said `cargo` for a
    // compiler failure would send a reader to the wrong binary when the
    // compiler path was the one that was wrong.
    let complete = concat!(
        "rustc 1.88.0 (1234abcd 2025-06-01)\n",
        "release: 1.88.0\n",
        "commit-hash: 1234abcd\n",
        "host: x86_64-unknown-linux-gnu\n"
    );
    let identity = identity_from(COMPILER, PROBE_OK, complete)
        .expect("a complete compiler probe identifies the compiler");
    assert_eq!(
        identity, complete,
        "the compiler's identity must keep its complete verbose output"
    );
}

#[test]
fn a_change_outside_the_three_identity_fields_changes_the_identity() {
    // `release`, `commit-hash` and `host` can be identical while another
    // reported line differs. Cargo hashes the complete output, so the probe
    // must move too; an LLVM version is the concrete example here.
    let one = identity_from(
        COMPILER,
        PROBE_OK,
        concat!(
            "rustc 1.88.0\nrelease: 1.88.0\ncommit-hash: 1234abcd\n",
            "host: host\nLLVM version: 18.1.8\n"
        ),
    )
    .expect("the first compiler output is usable");
    let other = identity_from(
        COMPILER,
        PROBE_OK,
        concat!(
            "rustc 1.88.0\nrelease: 1.88.0\ncommit-hash: 1234abcd\n",
            "host: host\nLLVM version: 19.1.0\n"
        ),
    )
    .expect("the second compiler output is usable");

    assert!(
        one.contains("LLVM version: 18.1.8") && other.contains("LLVM version: 19.1.0"),
        "the complete output must be recorded: {one:?} and {other:?}"
    );
    assert_ne!(
        one, other,
        "a changed verbose line must change the identity even when the three fields match"
    );
}

#[test]
fn trailing_output_is_preserved() {
    // Cargo hashes the raw stdout. Trimming would make one trailing newline
    // and two compose the same identity, hiding a change Cargo notices.
    let one = identity_from(
        COMPILER,
        PROBE_OK,
        "rustc 1.88.0\nrelease: 1.88.0\ncommit-hash: 1234abcd\nhost: host\n",
    )
    .expect("the first compiler output is usable");
    let two = identity_from(
        COMPILER,
        PROBE_OK,
        "rustc 1.88.0\nrelease: 1.88.0\ncommit-hash: 1234abcd\nhost: host\n\n",
    )
    .expect("the second compiler output is usable");

    assert!(
        one.ends_with('\n') && !one.ends_with("\n\n"),
        "the first identity must keep exactly one trailing newline: {one:?}"
    );
    assert!(
        two.ends_with("\n\n"),
        "the second identity must keep both trailing newlines: {two:?}"
    );
    assert_ne!(one, two, "trailing output must be part of the identity");
}
