//! Cache sharing tests for the macro feature loader.

use std::path::PathBuf;

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::{fixture, rstest};
use tempfile::TempDir;

use super::{
    super::cache::{cache_keys, lookup_cached_feature, register_feature_aliases},
    *,
};

/// A temporary feature directory and a capability rooted at it.
struct FeatureFixture {
    /// Keeps the temporary directory alive until the fixture is dropped.
    _temp: TempDir,
    /// Absolute UTF-8 path of the temporary directory.
    root: Utf8PathBuf,
    /// Directory capability rooted at `root`.
    capability: Dir,
}

impl FeatureFixture {
    /// Create a fresh temporary directory and open a capability to it.
    fn new() -> std::io::Result<Self> {
        let temp = tempfile::tempdir()?;
        let root = Utf8PathBuf::from_path_buf(temp.path().to_path_buf()).map_err(|path| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "temporary directory path is not valid UTF-8: {}",
                    path.display()
                ),
            )
        })?;
        let capability = Dir::open_ambient_dir(&root, ambient_authority())?;
        capability.create_dir("features")?;
        Ok(Self {
            _temp: temp,
            root,
            capability,
        })
    }

    /// Write `content` to `relative` through the directory capability and
    /// return its absolute path.
    fn write_feature(&self, relative: &str, content: &str) -> std::io::Result<PathBuf> {
        self.capability.write(relative, content)?;
        Ok(self.root.join(relative).into_std_path_buf())
    }

    /// Remove `relative` through the directory capability.
    fn remove_feature(&self, relative: &str) -> std::io::Result<()> {
        self.capability.remove_file(relative)
    }

    /// Return an alias path that reaches `name` through `features/..`.
    fn alias_path(&self, name: &str) -> PathBuf {
        self.root
            .join("features")
            .join("..")
            .join("features")
            .join(name)
            .into_std_path_buf()
    }

    /// Canonicalize `name` inside `features/` through the capability.
    fn canonical_path(&self, name: &str) -> std::io::Result<PathBuf> {
        let relative = self
            .capability
            .canonicalize(Utf8Path::new("features").join(name))?;
        Ok(self.root.join(relative).into_std_path_buf())
    }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn feature_fixture() -> std::io::Result<FeatureFixture> { FeatureFixture::new() }

#[rstest]
fn alias_paths_share_one_cached_arc(
    feature_fixture: std::io::Result<FeatureFixture>,
) -> std::io::Result<()> {
    let fixture = feature_fixture.expect("create feature fixture");
    fixture.write_feature(
        "features/alias.feature",
        "Feature: alias\nScenario: demo\n  Given step\n",
    )?;

    let alias = fixture.alias_path("alias.feature");
    let canonical = fixture.canonical_path("alias.feature")?;
    assert_ne!(
        alias, canonical,
        "the alias path must differ from its canonical form so the test exercises two cache keys"
    );

    let first = parse_and_load_feature(&alias).expect("first parse");
    let second = parse_and_load_feature(&canonical).expect("cached alias parse");
    assert!(
        std::sync::Arc::ptr_eq(&first, &second),
        "canonical and requested aliases must share one cache entry"
    );
    assert!(
        std::sync::Arc::ptr_eq(&first.feature, &second.feature),
        "canonical and requested aliases must share one AST allocation"
    );
    Ok(())
}

#[rstest]
fn warm_alias_hit_survives_removing_the_feature_file(
    feature_fixture: std::io::Result<FeatureFixture>,
) -> std::io::Result<()> {
    let fixture = feature_fixture.expect("create feature fixture");
    fixture.write_feature(
        "features/warm.feature",
        "Feature: warm\nScenario: demo\n  Given step\n",
    )?;

    let alias = fixture.alias_path("warm.feature");
    let canonical = fixture.canonical_path("warm.feature")?;
    let first = parse_and_load_feature(&canonical).expect("first parse");
    let keys = cache_keys(&alias, Some(&canonical));
    let registration = register_feature_aliases(&keys, &first);
    assert_eq!(
        registration.inserted, 1,
        "explicit alias registration must insert the missing alias key"
    );

    fixture.remove_feature("features/warm.feature")?;
    // A warm alias hit must answer from the cache even after removal: the
    // file is gone, so any disk access would fail instead of returning the
    // previously parsed AST.
    let warm = parse_and_load_feature(&alias).expect("warm alias hit");
    assert!(
        std::sync::Arc::ptr_eq(&first, &warm),
        "the warm alias lookup after removal must return the cached AST"
    );
    assert_eq!(
        warm.feature.name, "warm",
        "the cached AST must retain the parsed feature name"
    );
    Ok(())
}

#[rstest]
fn lookup_leaves_cache_contents_unchanged(
    feature_fixture: std::io::Result<FeatureFixture>,
) -> std::io::Result<()> {
    let fixture = feature_fixture.expect("create feature fixture");
    fixture.write_feature(
        "features/lookup.feature",
        "Feature: lookup\nScenario: demo\n  Given step\n",
    )?;

    let alias = fixture.alias_path("lookup.feature");
    let canonical = fixture.canonical_path("lookup.feature")?;
    assert_ne!(
        alias, canonical,
        "the alias path must differ from its canonical form so the test exercises two cache keys"
    );

    let first = parse_and_load_feature(&canonical).expect("canonical parse");
    let keys = cache_keys(&alias, Some(&canonical));
    let before = lookup_cached_feature(std::slice::from_ref(&canonical))
        .expect("canonical entry must be cached after parsing");
    let hit =
        lookup_cached_feature(&keys).expect("lookup through the alias key list finds canonical");
    assert!(
        std::sync::Arc::ptr_eq(&first, &hit),
        "the lookup must return the cached AST without cloning it"
    );
    assert!(
        lookup_cached_feature(std::slice::from_ref(&alias)).is_none(),
        "the lookup must not register the missing alias key"
    );
    let after = lookup_cached_feature(std::slice::from_ref(&canonical))
        .expect("canonical entry must remain cached after the lookup");
    assert!(
        std::sync::Arc::ptr_eq(&before, &after),
        "the lookup must not replace the existing canonical entry"
    );
    Ok(())
}

#[rstest]
fn canonical_load_then_alias_hit_registers_the_alias_key(
    feature_fixture: std::io::Result<FeatureFixture>,
) -> std::io::Result<()> {
    let fixture = feature_fixture.expect("create feature fixture");
    fixture.write_feature(
        "features/reverse.feature",
        "Feature: reverse\nScenario: demo\n  Given step\n",
    )?;

    let alias = fixture.alias_path("reverse.feature");
    let canonical = fixture.canonical_path("reverse.feature")?;
    assert_ne!(
        alias, canonical,
        "the alias path must differ from its canonical form so the test exercises two cache keys"
    );

    let first = parse_and_load_feature(&canonical).expect("canonical parse");
    // The alias lookup finds the canonical entry, which must also register
    // the alias key; without that, the post-removal lookup below misses.
    let alias_hit = parse_and_load_feature(&alias).expect("alias lookup hits canonical entry");
    assert!(
        std::sync::Arc::ptr_eq(&first, &alias_hit),
        "the alias lookup must return the cached AST"
    );

    fixture.remove_feature("features/reverse.feature")?;
    let after_removal =
        parse_and_load_feature(&alias).expect("alias key registered on the earlier cache hit");
    assert!(
        std::sync::Arc::ptr_eq(&first, &after_removal),
        "the alias key must serve the cached AST after the file is removed"
    );
    Ok(())
}

#[rstest]
fn parse_failure_is_not_cached(
    feature_fixture: std::io::Result<FeatureFixture>,
) -> std::io::Result<()> {
    let fixture = feature_fixture.expect("create feature fixture");
    let path = fixture.write_feature("features/retry.feature", "not gherkin at all\n")?;
    assert!(
        parse_and_load_feature(&path).is_err(),
        "the invalid fixture must fail to parse"
    );

    fixture.write_feature(
        "features/retry.feature",
        "Feature: repaired\nScenario: demo\n  Given step\n",
    )?;
    // A failed load must not leave an entry under the path's cache keys, so
    // the repaired file parses instead of replaying the earlier failure.
    let feature = parse_and_load_feature(&path).expect("repaired feature parses");
    assert_eq!(
        feature.feature.name, "repaired",
        "the repaired file must be parsed after an earlier failure"
    );
    Ok(())
}

#[test]
fn cache_keys_dedupe_a_canonical_requested_path() {
    let requested = std::path::PathBuf::from("/workspace/features/demo.feature");
    assert_eq!(
        cache_keys(&requested, Some(&requested)),
        vec![requested.clone()],
        "a requested path equal to its canonical path must produce one cache key"
    );
    let alias = std::path::PathBuf::from("/workspace/features/../features/demo.feature");
    assert_eq!(
        cache_keys(&alias, Some(&requested)),
        vec![requested, alias.clone()],
        "a canonical alias must be cached before the requested path"
    );
    assert_eq!(
        cache_keys(&alias, None),
        vec![alias],
        "a missing canonical path must fall back to the requested path"
    );
}

#[rstest]
fn missing_terminal_lf_is_appended_to_the_retained_source(
    feature_fixture: std::io::Result<FeatureFixture>,
) -> std::io::Result<()> {
    let fixture = feature_fixture.expect("create feature fixture");
    let authored = "Feature: no lf\nScenario: demo\n  Given step";
    let path = fixture.write_feature("features/no_lf.feature", authored)?;

    let entry = parse_and_load_feature(&path).expect("feature without a final LF loads");
    assert_eq!(
        entry.source(),
        format!("{authored}\n"),
        "the retained snapshot must be the authored text plus one terminal LF"
    );
    assert!(
        entry.source().ends_with('\n'),
        "the retained snapshot must end with the synthetic terminal LF: {:?}",
        entry.source()
    );
    let Some(scenario) = entry.feature.scenarios.first() else {
        panic!("the scenario must be present");
    };
    let Some(step) = scenario.steps.first() else {
        panic!("the step must be present");
    };
    let source_len = entry.source().len();
    assert!(
        step.span.end <= source_len,
        "the last step span {} must fall within the retained {} bytes",
        step.span.end,
        source_len
    );
    assert!(
        entry.source().contains("  Given step"),
        "the retained snapshot must keep the authored step text: {:?}",
        entry.source()
    );
    Ok(())
}
