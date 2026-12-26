//! Run the three experiments during preparation and record what they saw.
//!
//! Each experiment recompiles its fixture, because the recompile is the
//! behaviour under test. On a busy host that compile waits in the compile
//! queue, so it must not sit inside a timed assertion. The preparation test
//! runs the experiments and writes one record per experiment; the timed
//! scenarios read the record and assert on it.
//!
//! A record carries the preparation stamp's identity (compiler, build
//! environment and inputs) plus a hash of the users' guide, which holds the
//! build script the addition experiment runs. A timed test refuses a record
//! whose key differs.

use std::{
    io,
    path::{Path, PathBuf},
    time::Instant,
};

use rstest_bdd_harness::nested_cargo;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{
    ADDITION,
    Family,
    REBUILD,
    ensure_addition_prepared,
    ensure_rebuild_prepared,
    fixture_preparation,
    prepare_all,
    workspace_root,
};
use crate::harness::{addition, build_dep_info_outcome, build_rebuild_outcome, process};

/// The time one test has to run its experiments: inside the 80-minute period
/// `.config/nextest.toml` gives the preparation tests.
const EXPERIMENT_WINDOW: std::time::Duration =
    nested_cargo::PREPARATION_COMMAND_TIMEOUT.saturating_mul(3);

/// The experiments whose observations are recorded.
#[derive(Clone, Copy)]
pub(crate) enum Experiment {
    /// The baseline build's dep-info.
    DepInfo,
    /// The `.feature` edit and rebuild.
    Rebuild,
    /// The added `.feature` file and rebuild.
    Addition,
}

impl Experiment {
    fn family(self) -> Family {
        match self {
            Self::DepInfo | Self::Rebuild => REBUILD,
            Self::Addition => ADDITION,
        }
    }

    fn ensure_prepared(self) -> io::Result<()> {
        match self {
            Self::DepInfo | Self::Rebuild => ensure_rebuild_prepared(),
            Self::Addition => ensure_addition_prepared(),
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Self::DepInfo => "dep-info.record.json",
            Self::Rebuild => "edit.record.json",
            Self::Addition => "addition.record.json",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Record<T> {
    key: String,
    outcome: T,
}

/// Where an experiment's record lives.
fn record_path(experiment: Experiment, preparation: &nested_cargo::Preparation) -> PathBuf {
    preparation.directory.join(experiment.file_name())
}

fn describe(experiment: Experiment) -> io::Result<nested_cargo::Preparation> {
    let env = process::build_child_env()?;
    fixture_preparation(&env, experiment.family())
}

/// Where a current record lives, and the key it carries.
///
/// The key is the head of the family's stamp (toolchain, build environment,
/// variant and input hash, as the harness composed it) and the users' guide.
/// Callers reach this only after preparing or verifying the stamp, so the head
/// describes the current compiler and environment.
fn location(experiment: Experiment) -> io::Result<(PathBuf, String)> {
    let preparation = describe(experiment)?;
    // The harness keeps its stamp's name private; this mirrors it.
    let stamp = std::fs::read_to_string(
        preparation
            .directory
            .join(format!(".{}.rstest-bdd-prepared", preparation.family)),
    )?;
    let (identity, _artefacts) = stamp
        .split_once("@@ recorded-artefacts")
        .ok_or_else(|| io::Error::other("the preparation stamp records no identity"))?;
    let guide = nested_cargo::input_hash(&[workspace_root().join("docs/users-guide.md")])?;
    Ok((
        record_path(experiment, &preparation),
        format!("{identity}{guide}"),
    ))
}

/// Remove an earlier run's record, so an interrupted run leaves none behind.
fn discard(experiment: Experiment) -> io::Result<()> {
    let path = record_path(experiment, &describe(experiment)?);
    match std::fs::remove_file(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Run an experiment and record its outcome under the key taken beforehand.
///
/// An input edited while the experiment runs then leaves a record whose key no
/// longer matches, rather than an old outcome under the new key.
fn record<T: Serialize>(experiment: Experiment, run: impl FnOnce() -> T) -> io::Result<()> {
    let (path, key) = location(experiment)?;
    write(&path, key, run())
}

fn write<T: Serialize>(path: &Path, key: String, outcome: T) -> io::Result<()> {
    let json = serde_json::to_vec(&Record { key, outcome }).map_err(io::Error::other)?;
    std::fs::write(path, json)
}

/// The outcome recorded at `path` under `key`, or `None` when there is none.
fn read<T: DeserializeOwned>(path: &Path, key: &str) -> io::Result<Option<T>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let record: Record<T> = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    Ok((record.key == key).then_some(record.outcome))
}

/// Prepare both fixtures, then run and record every experiment.
///
/// A failed experiment is recorded like a successful one: the scenario that
/// owns the assertion reports it.
///
/// # Errors
///
/// Returns the error from preparation, or from removing or writing a record.
pub(crate) fn prepare_and_record() -> io::Result<()> {
    let deadline = Instant::now() + EXPERIMENT_WINDOW;
    for experiment in [
        Experiment::DepInfo,
        Experiment::Rebuild,
        Experiment::Addition,
    ] {
        discard(experiment)?;
    }
    prepare_all()?;
    record(Experiment::DepInfo, || build_dep_info_outcome(deadline))?;
    record(Experiment::Rebuild, || build_rebuild_outcome(deadline))?;
    record(Experiment::Addition, || {
        addition::run_addition_experiment(deadline)
    })
}

/// The recorded observation of `experiment`, for a timed test.
///
/// A missing record is reported, not rebuilt, for the same reason a missing
/// stamp is: the caller is inside a time limit.
pub(crate) fn recorded<T: DeserializeOwned>(
    experiment: Experiment,
    abandoned: impl FnOnce(String) -> T,
) -> T {
    let found = experiment
        .ensure_prepared()
        .and_then(|()| location(experiment))
        .and_then(|(path, key)| read(&path, &key));
    outcome_of(found, abandoned)
}

/// The observation of `experiment` made here and now.
///
/// For a plain `cargo test`, which has no per-test limit and no ordering, and
/// may have just rewritten the stamp, so no record is read.
pub(crate) fn run_here<T>(
    experiment: Experiment,
    run: fn(Instant) -> T,
    abandoned: impl FnOnce(String) -> T,
) -> T {
    match experiment.ensure_prepared() {
        Ok(()) => run(Instant::now() + EXPERIMENT_WINDOW),
        Err(err) => abandoned(format!("the experiment is not prepared: {err}")),
    }
}

/// What a timed test takes from looking for a current record.
fn outcome_of<T>(found: io::Result<Option<T>>, abandoned: impl FnOnce(String) -> T) -> T {
    match found {
        Ok(Some(outcome)) => outcome,
        Ok(None) => abandoned(
            "no current experiment record; run `make prepare-nested-fixtures` first".to_owned(),
        ),
        Err(err) => abandoned(format!("the experiment record cannot be used: {err}")),
    }
}

#[cfg(test)]
mod tests {
    //! What a timed scenario accepts from a record, checked without a compile.

    use rstest::rstest;

    use super::{outcome_of, read, write};

    #[derive(Debug, PartialEq)]
    enum Read {
        Outcome(String),
        Nothing,
        Unreadable,
    }

    #[rstest]
    #[case::current(Some("key"), Read::Outcome("seen".to_owned()))]
    #[case::another_key(Some("older key"), Read::Nothing)]
    #[case::missing(None, Read::Nothing)]
    #[case::corrupt(Some(""), Read::Unreadable)]
    fn only_a_current_record_is_read(
        #[case] written_under: Option<&str>,
        #[case] expected: Read,
    ) -> std::io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("record.json");
        match written_under {
            // A killed preparation can leave a partial file.
            Some("") => std::fs::write(&path, "{\"key\":\"key\",")?,
            Some(key) => write(&path, key.to_owned(), "seen".to_owned())?,
            None => {}
        }

        let found = match read::<String>(&path, "key") {
            Ok(Some(outcome)) => Read::Outcome(outcome),
            Ok(None) => Read::Nothing,
            Err(_) => Read::Unreadable,
        };

        assert_eq!(found, expected);
        Ok(())
    }

    #[rstest]
    #[case::current(Ok(Some("seen".to_owned())), "seen")]
    #[case::missing(Ok(None), "no current experiment record")]
    #[case::unusable(Err(std::io::Error::other("no stamp")), "cannot be used: no stamp")]
    fn a_scenario_takes_only_a_found_outcome(
        #[case] found: std::io::Result<Option<String>>,
        #[case] expected: &str,
    ) {
        let outcome = outcome_of(found, |reason| reason);

        assert!(outcome.contains(expected), "{outcome}");
    }
}
