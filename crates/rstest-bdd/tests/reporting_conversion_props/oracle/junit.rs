//! `JUnit`-report assertions for the oracle.
//!
//! The production writer's output is parsed by [`parse_junit`] before it is
//! compared, so the assertions are about the suite totals and the testcase
//! children a consumer reads, not about the literal bytes.

use rstest_bdd::reporting::{ScenarioRecord, junit};

use super::{Oracle, RecordStatus};
use crate::junit_parse::{Case, parse_junit};

impl Oracle {
    /// Assert the `JUnit` testcase and suite totals for one record.
    pub(crate) fn assert_junit(&self, record: &ScenarioRecord) {
        assert_eq!(
            junit::counts(record),
            self.counts(),
            "the production count table must match the oracle",
        );
        let mut output = String::new();
        if let Err(error) = junit::write(&mut output, std::slice::from_ref(record)) {
            panic!("JUnit write failed: {error}");
        }
        let suite = parse_junit(&output);
        let (tests, skipped, failures) = self.counts();
        assert_eq!(
            (suite.tests, suite.skipped, suite.failures),
            (tests, skipped, failures),
            "suite totals must match the oracle for {output}",
        );
        let [case] = suite.cases.as_slice() else {
            panic!("expected one testcase; got {:?}", suite.cases);
        };
        assert_eq!(case.name, self.name);
        assert_eq!(case.classname, self.source);
        self.assert_junit_case(case, &output);
    }

    /// Assert the testcase children for the oracle's record status.
    fn assert_junit_case(&self, case: &Case, output: &str) {
        match self.status {
            RecordStatus::Passed => assert_junit_pass(case),
            RecordStatus::Skipped { forced } => self.assert_junit_skip(case, forced, output),
            RecordStatus::Failed(_) => self.assert_junit_failure(case, output),
        }
    }

    /// Assert a skipped testcase: the `<skipped>` child and, when forced, the
    /// `<failure>` child.
    fn assert_junit_skip(&self, case: &Case, forced: bool, output: &str) {
        let Some(skipped) = case.skipped.as_ref() else {
            panic!("skipped element missing: {output}");
        };
        assert_eq!(skipped.message, self.skip_message);
        if forced {
            let Some(failure) = case.failure.as_ref() else {
                panic!("forced skip failure missing: {output}");
            };
            assert_eq!(failure.kind, "fail_on_skipped");
        } else {
            assert!(
                case.failure.is_none(),
                "a permitted skip has no failure element",
            );
        }
    }

    /// Assert a failed testcase: the `<failure>` child's kind and location
    /// text, and the absence of `<skipped>`.
    fn assert_junit_failure(&self, case: &Case, output: &str) {
        let Some(failure) = case.failure.as_ref() else {
            panic!("failure element missing: {output}");
        };
        let Some(kind) = self.failure_kind() else {
            panic!("missing failure kind");
        };
        let expected_kind = Self::wire_label(kind);
        assert_eq!(failure.kind, expected_kind);
        assert_eq!(failure.text, self.expected_terminal_text());
        assert!(case.skipped.is_none(), "a failure has no skipped element");
    }

    /// Render the terminal location text `JUnit` expects.
    fn expected_terminal_text(&self) -> String {
        self.terminal
            .as_ref()
            .map_or_else(String::new, |(path, line, column)| {
                column.map_or_else(
                    || format!("{path}:{line}"),
                    |column| format!("{path}:{line}:{column}"),
                )
            })
    }
}

/// Assert that a passing testcase carries neither child element.
fn assert_junit_pass(case: &Case) {
    assert!(case.failure.is_none(), "a pass has no failure element");
    assert!(case.skipped.is_none(), "a pass has no skipped element");
}
