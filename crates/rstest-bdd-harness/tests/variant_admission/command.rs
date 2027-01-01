//! Command-boundary reporting for the fixture Cargo invocations.
//!
//! The cold-path validation points `RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT` at
//! a file inside its isolated target root and counts the fixture build and
//! clean invocations this binary makes. Only these helpers write here, so the
//! outer compilation of the test binary is never counted: the report records
//! the command boundary of the fixture spawns, not a scan of process output
//! where outer `Compiling` lines would be indistinguishable.
//!
//! Each fixture command files two lines: a `phase=started` attempt written
//! before the bounded wait, and a `phase=finished` line carrying the observed
//! `Compiling` count once the command returns. The started line is what makes
//! a run that is interrupted while a fixture command is running
//! distinguishable from a run that never issued one: an interrupted command
//! leaves its attempt behind even though it never returns to file a completion.

use std::{fs, io, path::Path};

use rstest_bdd_harness::nested_cargo::{CapturedOutput, count_compiling};

/// Environment variable naming the file this binary appends command records to.
///
/// The cold-path validation points it at a file inside its isolated target
/// root so a reader outside the test process can count the fixture build and
/// clean invocations this binary makes.
const COMMAND_REPORT_ENV: &str = "RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT";

/// The marker every command report line begins with.
const COMMAND_REPORT_MARKER: &str = "variant-admission-command:";

/// Append a started-attempt record before the command is spawned.
///
/// The write is best-effort, matching the sibling prepared-fixture report:
/// it is evidence for a separate checker, and a failed diagnostic file must
/// not turn a real build failure into a different one. `step` labels which
/// experiment or preparation step issued the command; `args[0]` is the Cargo
/// verb, which is what the reader counts as a build or a clean.
pub(super) fn record_attempt(step: &str, args: &[&str]) {
    let Some(path) = std::env::var_os(COMMAND_REPORT_ENV) else {
        return;
    };
    record_attempt_to(Path::new(&path), step, args);
}

/// Append one started-attempt line to `path`; split so a test can drive it.
pub(super) fn record_attempt_to(path: &Path, step: &str, args: &[&str]) {
    use std::io::Write as _;
    let verb = args.first().copied().unwrap_or("unknown");
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = writeln!(
        file,
        "{COMMAND_REPORT_MARKER} step={step} verb={verb} phase=started"
    );
}

/// Append the completion of a fixture command when the caller named a report.
///
/// Called after the bounded wait returns, whatever the outcome, so every
/// started attempt that returned has a matching `phase=finished` line.
pub(super) fn record_command(step: &str, args: &[&str], captured: &CapturedOutput) {
    let Some(path) = std::env::var_os(COMMAND_REPORT_ENV) else {
        return;
    };
    record_command_to(Path::new(&path), step, args, captured);
}

/// Append one finished line to `path`; split so a test can drive the writer.
pub(super) fn record_command_to(path: &Path, step: &str, args: &[&str], captured: &CapturedOutput) {
    use std::io::Write as _;
    let verb = args.first().copied().unwrap_or("unknown");
    let compiled =
        count_compiling(captured.stdout.as_bytes()) + count_compiling(captured.stderr.as_bytes());
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = writeln!(
        file,
        "{COMMAND_REPORT_MARKER} step={step} verb={verb} phase=finished compiling={compiled}"
    );
}

#[cfg(test)]
mod tests {
    //! The command report grammar, checked without spawning anything.

    use super::*;

    #[test]
    fn an_attempt_is_recorded_before_any_compiling_count_exists() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("report.txt");
        record_attempt_to(&path, "prepare-None", &["build", "--offline"]);
        let line = fs::read_to_string(&path)?;
        assert_eq!(
            line, "variant-admission-command: step=prepare-None verb=build phase=started\n",
            "the attempt must be recorded before the command runs, with no count yet"
        );
        Ok(())
    }

    #[test]
    fn a_command_report_line_names_its_step_verb_phase_and_compiling_count() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("report.txt");
        let captured = CapturedOutput {
            status: true,
            stdout: String::new(),
            stderr: "   Compiling variant-fixture v0.1.0\n".to_owned(),
        };
        record_command_to(&path, "first-rebuild", &["build", "--offline"], &captured);
        let line = fs::read_to_string(&path)?;
        assert!(
            line.contains("step=first-rebuild verb=build phase=finished compiling=1"),
            "the report line must carry the step, verb, phase and count: {line}"
        );
        Ok(())
    }

    #[test]
    fn a_clean_command_is_counted_by_its_verb() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("report.txt");
        let captured = CapturedOutput {
            status: true,
            stdout: String::new(),
            stderr: String::new(),
        };
        record_command_to(
            &path,
            "control-clean",
            &["clean", "-p", "variant-fixture"],
            &captured,
        );
        let line = fs::read_to_string(&path)?;
        assert!(
            line.contains("step=control-clean verb=clean phase=finished compiling=0"),
            "a clean must be recorded with its own verb: {line}"
        );
        Ok(())
    }
}
