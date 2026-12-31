//! Record acceptance and key composition, checked without a compile.

use proptest::prelude::*;

use super::*;

#[test]
fn a_current_record_is_read_under_a_matching_key() {
    let dir = tempfile::tempdir().expect("a record directory");
    let path = dir.path().join(RECORD_FILE);
    let observed = sample();
    publish(&path, "key".to_owned(), observed.clone()).expect("publish");
    let loaded = load(&path, "key").expect("current record");
    assert_eq!(loaded, observed, "the current record must round-trip");
}

#[test]
fn another_key_or_format_is_stale_and_absence_is_missing() {
    let dir = tempfile::tempdir().expect("a record directory");
    let path = dir.path().join(RECORD_FILE);
    assert!(
        matches!(load(&path, "key"), Err(RecordMiss::Missing)),
        "an absent record must report as missing"
    );
    publish(&path, "old".to_owned(), sample()).expect("publish");
    assert!(
        matches!(load(&path, "key"), Err(RecordMiss::Stale)),
        "a record for another key must report as stale"
    );
    let text = fs::read_to_string(&path).expect("read");
    let mut value: serde_json::Value = serde_json::from_str(&text).expect("json");
    let Some(object) = value.as_object_mut() else {
        panic!("the published record must be a JSON object");
    };
    object.insert("format".to_owned(), serde_json::json!(0));
    fs::write(&path, serde_json::to_vec(&value).expect("json")).expect("write");
    assert!(
        matches!(load(&path, "old"), Err(RecordMiss::Stale)),
        "a record for another format must report as stale even with its own key"
    );
}

#[test]
fn corrupt_or_truncated_records_are_malformed_and_name_the_remedy() {
    let dir = tempfile::tempdir().expect("a record directory");
    let path = dir.path().join(RECORD_FILE);
    fs::write(&path, b"{\"format\":1,").expect("write");
    let error = load(&path, "key").expect_err("a truncated record must be malformed");
    let text = error.describe();
    assert!(
        text.contains(PREPARATION_COMMAND),
        "the refusal must name the focused preparation command: {text}"
    );
}

#[test]
fn discard_removes_only_an_existing_record() {
    let dir = tempfile::tempdir().expect("a record directory");
    let path = dir.path().join(RECORD_FILE);
    discard(&path).expect("absent record is fine");
    publish(&path, "key".to_owned(), sample()).expect("publish");
    discard(&path).expect("existing record is removed");
    assert!(!path.exists(), "the discard must remove the record");
}

#[test]
fn the_key_changes_with_every_part() {
    let base = compose_key(
        "inputs",
        "rustc",
        &[("RUSTFLAGS".to_owned(), "-D".to_owned())],
    );
    let changed_inputs = compose_key(
        "other",
        "rustc",
        &[("RUSTFLAGS".to_owned(), "-D".to_owned())],
    );
    let changed_toolchain = compose_key(
        "inputs",
        "other",
        &[("RUSTFLAGS".to_owned(), "-D".to_owned())],
    );
    let changed_settings = compose_key(
        "inputs",
        "rustc",
        &[("RUSTFLAGS".to_owned(), "-W".to_owned())],
    );
    assert_ne!(base, changed_inputs, "inputs must change the key");
    assert_ne!(base, changed_toolchain, "the toolchain must change the key");
    assert_ne!(base, changed_settings, "the settings must change the key");
}

#[test]
fn a_stale_or_malformed_record_is_never_reused() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(RECORD_FILE);
    publish(&path, "old".to_owned(), sample())?;
    let prepared = prepare(&path, || Ok("new".to_owned()), || Ok(other_sample()))?;
    assert!(!prepared.reused, "a stale record must be replaced");
    assert_eq!(
        prepared.observed,
        other_sample(),
        "the replacement must publish the experiments' observation"
    );
    assert_eq!(
        load(&path, "new"),
        Ok(other_sample()),
        "the reader must see the replacement under the new key"
    );
    fs::write(&path, b"not a record")?;
    let prepared = prepare(&path, || Ok("new".to_owned()), || Ok(other_sample()))?;
    assert!(!prepared.reused, "a malformed record must be replaced");
    assert_eq!(
        load(&path, "new"),
        Ok(other_sample()),
        "a malformed record must be replaced by a complete one"
    );
    Ok(())
}

#[test]
fn a_current_record_is_reused_without_running_the_experiments() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(RECORD_FILE);
    publish(&path, "key".to_owned(), sample())?;
    let prepared = prepare(
        &path,
        || Ok("key".to_owned()),
        || {
            Err(io::Error::other(
                "a current record must not re-run the experiments",
            ))
        },
    )?;
    assert!(prepared.reused, "a current record must be reused");
    assert_eq!(
        prepared.observed,
        sample(),
        "the reuse must return the recorded observation"
    );
    assert_eq!(
        load(&path, "key"),
        Ok(sample()),
        "reusing must leave the current record published"
    );
    Ok(())
}

#[test]
fn a_failed_probe_or_experiment_leaves_no_current_record() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(RECORD_FILE);
    publish(&path, "key".to_owned(), sample())?;
    let error = prepare(
        &path,
        || Err(io::Error::other("the probe failed")),
        || Ok(other_sample()),
    )
    .expect_err("a failed probe must fail the preparation");
    assert!(
        error.to_string().contains("probe failed"),
        "the probe failure must propagate: {error}"
    );
    assert!(
        !path.exists(),
        "a failed probe must leave no previous record"
    );
    publish(&path, "old".to_owned(), sample())?;
    let error = prepare(
        &path,
        || Ok("new".to_owned()),
        || Err(io::Error::other("the experiment failed")),
    )
    .expect_err("a failed experiment must fail the preparation");
    assert!(
        error.to_string().contains("experiment failed"),
        "the experiment failure must propagate: {error}"
    );
    assert!(
        !path.exists(),
        "a failed experiment must leave no current record"
    );
    Ok(())
}

#[test]
fn a_missing_or_malformed_record_reports_the_remedy_before_probing_the_key() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(RECORD_FILE);
    let mut probed = false;
    let message = reader_outcome(&path, || {
        probed = true;
        Ok("key".to_owned())
    })
    .expect_err("an absent record must refuse");
    assert!(
        message.contains(PREPARATION_COMMAND),
        "a missing record must name the focused preparation command: {message}"
    );
    assert!(
        !probed,
        "a missing record must be reported without probing the toolchain"
    );
    fs::write(&path, b"not a record")?;
    let message = reader_outcome(&path, || {
        probed = true;
        Ok("key".to_owned())
    })
    .expect_err("a malformed record must refuse");
    assert!(
        message.contains(PREPARATION_COMMAND),
        "a malformed record must name the focused preparation command: {message}"
    );
    assert!(
        !probed,
        "a malformed record must be reported without probing the toolchain"
    );
    Ok(())
}

#[test]
fn a_failed_key_probe_still_names_the_remedy() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(RECORD_FILE);
    publish(&path, "key".to_owned(), sample())?;
    let message = reader_outcome(&path, || Err(io::Error::other("rustc probe failed")))
        .expect_err("a failed key probe must refuse");
    assert!(
        message.contains("rustc probe failed"),
        "the probe error must be reported: {message}"
    );
    assert!(
        message.contains(PREPARATION_COMMAND),
        "a failed key probe must still name the focused preparation command: {message}"
    );
    Ok(())
}

#[test]
fn a_stale_record_refuses_with_the_remedy() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(RECORD_FILE);
    publish(&path, "old".to_owned(), sample())?;
    let message =
        reader_outcome(&path, || Ok("new".to_owned())).expect_err("a stale record must refuse");
    assert!(
        message.contains(PREPARATION_COMMAND),
        "a stale record must name the focused preparation command: {message}"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn changing_any_key_part_changes_the_key(
        inputs in "[a-z]{1,8}",
        toolchain in "[a-z]{1,8}",
        key in "[A-Z]{1,8}",
        value in "[a-z]{1,8}",
    ) {
        let settings = vec![(key.clone(), value.clone())];
        let base = compose_key(&inputs, &toolchain, &settings);
        let other_inputs = compose_key(&format!("{inputs}x"), &toolchain, &settings);
        let other_toolchain = compose_key(&inputs, &format!("{toolchain}x"), &settings);
        let other_settings = vec![(key.clone(), format!("{value}x"))];
        let other_settings = compose_key(&inputs, &toolchain, &other_settings);
        prop_assert_ne!(&base, &other_inputs, "inputs must change the key");
        prop_assert_ne!(&base, &other_toolchain, "the toolchain must change the key");
        prop_assert_ne!(&base, &other_settings, "the settings must change the key");
    }

    #[test]
    fn a_published_observation_round_trips_under_its_key(
        first_hash in "[0-9a-f]{16}",
        second_hash in "[0-9a-f]{16}",
        first_units in 0usize..5,
        second_units in 0usize..5,
        missing in proptest::collection::vec("[a-z/]{1,16}", 0..4),
        before in proptest::collection::vec("[a-z/]{1,16}", 0..4),
    ) {
        let observed = Observed {
            variants: overridden_variants(
                (&first_hash, &second_hash),
                (first_units, second_units),
                missing,
            ),
            rebuild: overridden_rebuild(before),
        };
        let dir = tempfile::tempdir().expect("a record directory");
        let path = dir.path().join(RECORD_FILE);
        publish(&path, "key".to_owned(), observed.clone()).expect("publish");
        prop_assert_eq!(load(&path, "key"), Ok(observed));
        prop_assert!(matches!(load(&path, "other"), Err(RecordMiss::Stale)));
        let text = fs::read_to_string(&path).expect("the published record is readable");
        let mut value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let object = value
            .as_object_mut()
            .expect("the published record is a JSON object");
        object.insert("format".to_owned(), serde_json::json!(FORMAT_VERSION + 1));
        fs::write(&path, serde_json::to_vec(&value).expect("JSON")).expect("rewrite");
        prop_assert!(matches!(load(&path, "key"), Err(RecordMiss::Stale)));
    }
}

fn overridden_variants(
    hashes: (&str, &str),
    units: (usize, usize),
    missing: Vec<String>,
) -> ExperimentA {
    let (first_hash, second_hash) = hashes;
    let (first_units, second_units) = units;
    let mut variants = ExperimentA::sample();
    variants.first_hash = first_hash.to_owned();
    variants.second_hash = second_hash.to_owned();
    variants.first_build_units = first_units;
    variants.second_build_units = second_units;
    variants.evicted_missing = missing.clone();
    variants.expected_missing = missing;
    variants
}

fn overridden_rebuild(before: Vec<String>) -> ExperimentB {
    let mut rebuild = ExperimentB::sample();
    rebuild.after_paths = before.clone();
    rebuild.before_paths = before;
    rebuild
}

fn sample() -> Observed {
    Observed {
        variants: ExperimentA::sample(),
        rebuild: ExperimentB::sample(),
    }
}

fn other_sample() -> Observed {
    let mut observed = sample();
    observed.rebuild.rebuild_units = 7;
    observed
}
