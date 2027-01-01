//! Cache-directory tag cases for the input walk.
//!
//! Cargo writes `CACHEDIR.TAG` into whichever target directory the build
//! resolved, whatever its name. These cases pin that the walk skips a tagged
//! directory by its signature rather than its basename, that a tag without the
//! signature is an ordinary input, that a tagged tree appearing later leaves
//! the digest unchanged, and that a sibling source directory is still hashed.
//!
//! The cases use [`input_hash`](super::input_hash) over small trees on disk,
//! so the exclusion is exercised through the public entry point the
//! preparation uses.

use std::fs;

use super::input_hash;

/// A Cargo-tagged target tree beneath a hashed source root never reaches the
/// hash.
///
/// Cargo places its artefacts and its `CACHEDIR.TAG` in the resolved target
/// directory whatever its name is; `CARGO_TARGET_DIR=crates/x/src/build-artefacts`
/// would put them inside the hashed `src` tree. Skipping a directory carrying
/// Cargo's cache tag keeps the hash stable while a build populates it, and a
/// real source edit still invalidates the hash.
#[test]
fn a_cargo_cache_tree_beneath_a_hashed_root_never_reaches_the_hash() {
    let directory = tempfile::tempdir().expect("temp dir");
    let source = directory.path().join("src");
    fs::create_dir_all(&source).expect("src dir");
    fs::write(source.join("lib.rs"), b"pub fn a() {}").expect("lib");
    let output = source.join("build-artefacts");
    fs::create_dir_all(&output).expect("output dir");
    fs::write(
        output.join("CACHEDIR.TAG"),
        b"Signature: 8a477f597d28d172789f06886806bc55\n# cache tag\n",
    )
    .expect("cache tag");
    let roots = vec![source.clone()];

    let before = input_hash(&roots).expect("hash before");
    fs::create_dir_all(output.join("debug/deps")).expect("deps dir");
    fs::write(output.join("debug/deps/artefact.rlib"), b"binary").expect("artefact");
    fs::write(output.join(".variant-admission-record.json"), b"{}").expect("record");
    let after = input_hash(&roots).expect("hash after");
    assert_eq!(
        before, after,
        "populating the tagged build tree with output and the published record must not \
         change the hash"
    );

    fs::write(source.join("lib.rs"), b"pub fn b() {}").expect("edited lib");
    let edited = input_hash(&roots).expect("hash edited");
    assert_ne!(
        before, edited,
        "a genuine source edit must still change the hash"
    );
}

/// A tag without Cargo's signature is not a cache tree.
///
/// The exclusion keys on Cargo's own signature rather than on the file name,
/// so an ordinary project file called `CACHEDIR.TAG` is still hashed.
#[test]
fn a_cache_tag_without_cargos_signature_is_still_hashed() {
    let directory = tempfile::tempdir().expect("temp dir");
    let source = directory.path().join("src");
    let output = source.join("build-artefacts");
    fs::create_dir_all(&output).expect("output dir");
    fs::write(output.join("CACHEDIR.TAG"), b"Signature: something-else\n").expect("tag");
    let roots = vec![source.clone()];

    let before = input_hash(&roots).expect("hash before");
    fs::write(output.join("artefact"), b"binary").expect("artefact");
    let after = input_hash(&roots).expect("hash after");
    assert_ne!(
        before, after,
        "a directory whose tag lacks Cargo's signature is an ordinary input"
    );
}

/// A tagged tree that appears later does not change the hash.
///
/// A preparation computes the hash before it creates the target tree. The
/// tagged entry is skipped before its name is hashed, so presence and absence
/// of the target tree contribute identically.
#[test]
fn a_cargo_cache_tree_that_appears_later_does_not_change_the_hash() {
    let directory = tempfile::tempdir().expect("temp dir");
    let source = directory.path().join("src");
    fs::create_dir_all(&source).expect("src dir");
    fs::write(source.join("lib.rs"), b"pub fn a() {}").expect("lib");
    let output = source.join("build-artefacts");
    let roots = vec![source.clone()];

    let missing = input_hash(&roots).expect("hash while absent");
    fs::create_dir_all(output.join("debug")).expect("output tree");
    fs::write(
        output.join("CACHEDIR.TAG"),
        b"Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .expect("cache tag");
    fs::write(output.join("debug/artefact"), b"binary").expect("artefact");
    let present = input_hash(&roots).expect("hash while present");
    assert_eq!(
        missing, present,
        "a tagged output tree must contribute nothing whether it exists or not"
    );
}

/// The skip covers only the tagged tree, not a sibling.
#[test]
fn the_cache_tree_skip_does_not_hide_a_sibling_source_directory() {
    let directory = tempfile::tempdir().expect("temp dir");
    let source = directory.path().join("src");
    let output = source.join("build-artefacts");
    fs::create_dir_all(&output).expect("output dir");
    fs::write(
        output.join("CACHEDIR.TAG"),
        b"Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .expect("cache tag");
    fs::create_dir_all(source.join("modules")).expect("modules dir");
    fs::write(source.join("modules/lib.rs"), b"pub fn a() {}").expect("lib");
    let roots = vec![source.clone()];

    let before = input_hash(&roots).expect("hash before");
    fs::write(source.join("modules/lib.rs"), b"pub fn b() {}").expect("edited");
    let after = input_hash(&roots).expect("hash after");
    assert_ne!(
        before, after,
        "a sibling of the tagged tree is still a source input"
    );
}
