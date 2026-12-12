//! Fast unit tests that avoid spawning `cargo`; subprocess coverage lives in
//! `tests/binary_test_support_cargo.rs` (non-Windows only).

use camino::{Utf8Path, Utf8PathBuf};

use super::{
    BinaryName,
    binary_path_in_target_dir,
    fallback_binary_path,
    profile_dir_of_test_executable,
};

fn as_utf8(path: std::path::PathBuf) -> Utf8PathBuf {
    let Ok(path) = Utf8PathBuf::from_path_buf(path) else {
        panic!("test paths must be valid UTF-8");
    };
    path
}

// ── profile_dir_of_test_executable ─────────────────────────────────────

#[rstest::rstest]
#[case::classic_layout("/t/debug/deps/it-abc", "/t/debug")]
#[case::build_directory_layout("/t/debug/build/pkg/abc/out/it-abc", "/t/debug")]
#[case::classic_layout_coverage_target(
    "/t/llvm-cov-target/debug/deps/it-abc",
    "/t/llvm-cov-target/debug"
)]
#[case::build_directory_layout_coverage_target(
    "/t/llvm-cov-target/debug/build/pkg/abc/out/it-abc",
    "/t/llvm-cov-target/debug"
)]
#[case::unrecognized_directory("/t/debug/examples/it-abc", "/t/debug/examples")]
#[case::out_outside_build_directory("/t/x/pkg/abc/out/it-abc", "/t/x/pkg/abc/out")]
fn profile_directory_follows_the_cargo_layout(#[case] executable: &str, #[case] expected: &str) {
    let resolved = as_utf8(profile_dir_of_test_executable(
        Utf8Path::new(executable).as_std_path(),
    ));
    assert_eq!(
        resolved,
        Utf8Path::new(expected),
        "{executable} should resolve to {expected}"
    );
}

// ── binary_path_in_target_dir ──────────────────────────────────────────

#[test]
fn binary_path_appends_debug_and_exe_suffix() {
    let target = Utf8Path::new("/workspace/target");
    let path = as_utf8(binary_path_in_target_dir(
        target.as_std_path(),
        BinaryName::new("my-tool"),
    ));
    let expected_name = format!("my-tool{}", std::env::consts::EXE_SUFFIX);
    assert_eq!(
        path,
        target.join("debug").join(expected_name),
        "binary path should append the debug directory and the exe suffix: {path:?}"
    );
}

#[test]
fn binary_path_uses_provided_target_directory() {
    let target = Utf8Path::new("/custom/target/dir");
    let path = as_utf8(binary_path_in_target_dir(
        target.as_std_path(),
        BinaryName::new("tool"),
    ));
    assert!(
        path.starts_with(target),
        "binary path {path:?} should start with the provided target directory {target:?}"
    );
}

#[test]
fn the_binary_fallback_searches_the_profile_not_the_target_root() {
    // The regression this guards: the fallback used to derive the target
    // *root* from `CACHEDIR.TAG` and join the binary name straight onto it,
    // producing `<target>/tool` where the binary is `<target>/debug/tool`.
    // It then missed and fell through to `cargo metadata`, whose answer is
    // the default target directory and can differ from the one this build
    // used. Driving the whole fallback is what makes this case fail if it
    // reverts to the root or loses the `deps` stripping; asserting on the
    // derivation alone would pass for both.
    let name = BinaryName::new("tool");
    let suffix = std::env::consts::EXE_SUFFIX;
    let expected = Utf8Path::new("/cache/debug").join(format!("tool{suffix}"));
    let from_deps = as_utf8(fallback_binary_path(
        name,
        Some(Utf8Path::new("/cache/debug/deps/test").as_std_path()),
    ));
    assert_eq!(
        from_deps, expected,
        "a deps-layout executable should anchor the fallback on its profile directory: {from_deps:?}"
    );
    // A binary that is not under `deps` — a plain `cargo run` target —
    // is anchored on the profile directly.
    let from_profile = as_utf8(fallback_binary_path(
        name,
        Some(Utf8Path::new("/cache/debug/tool").as_std_path()),
    ));
    assert_eq!(
        from_profile, expected,
        "a profile-layout executable should anchor the fallback on its own directory: {from_profile:?}"
    );
    // With no executable to inspect there is nothing to anchor on, and the
    // relative fallback must stay relative rather than guessing a root.
    let relative = as_utf8(fallback_binary_path(name, None));
    let expected_relative = Utf8Path::new(".").join(format!("tool{suffix}"));
    assert_eq!(
        relative, expected_relative,
        "an absent executable should keep the fallback relative: {relative:?}"
    );
}
