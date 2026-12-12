//! The non-vacuity accumulator for the source properties.
//!
//! Folded across every generated case and asserted after the run, because each
//! source class this file names is satisfied trivially by a generator that
//! produces nothing interesting: a run that never stops early has no terminal
//! shape, and a run with no skip has no policy class. The floors are measured
//! under the property suite's fixed seed, so they are exact rather than
//! statistical.

use super::{
    sequence::{
        Run,
        located::{LocatedCase, Shape, TerminalClass, run_case_located, terminal_class},
    },
    sources_checks::check_located,
};

/// The minimum occurrences each source class must reach.
///
/// Measured under the fixed seed and the pinned case budget; see the `ExecPlan`'s
/// EP-M3 distribution record. A class below its floor is a generator defect to
/// fix, not a floor to lower.
const FLOOR: usize = 3;

/// The classes the source generator's non-vacuity claim names.
#[derive(Debug, Default)]
struct LocatedWitnesses {
    /// How many cases were classified.
    cases: usize,
    /// The terminal class of every run, with [`TerminalClass::None`] for a
    /// run that exhausted its steps.
    terminals: Vec<TerminalClass>,
    /// The coordinate shape of the terminal invocation, where one exists.
    terminal_shapes: Vec<Shape>,
    /// How many runs recorded a permitted skip.
    permitted_skips: usize,
    /// How many runs recorded a forced skip.
    forced_skips: usize,
    /// How many generated plans were empty.
    empty_plans: usize,
    /// How many terminals fell at index zero.
    first: usize,
    /// How many terminals fell strictly between the first and last index.
    middle: usize,
    /// How many terminals fell at the last index.
    last: usize,
    /// How many plans recorded a scenario line.
    with_line: usize,
    /// How many plans recorded none.
    without_line: usize,
}

impl LocatedWitnesses {
    /// Fold one case and its run in.
    fn record(&mut self, case: &LocatedCase, run: &Run) {
        self.cases += 1;
        self.empty_plans += usize::from(case.steps.is_empty());
        self.record_scenario_line(case);
        self.record_skip(run);
        self.record_terminal(case, run);
    }

    /// Count the scenario line's presence.
    fn record_scenario_line(&mut self, case: &LocatedCase) {
        match case.scenario_line {
            Some(_) => self.with_line += 1,
            None => self.without_line += 1,
        }
    }

    /// Count a permitted or forced skip, when the run recorded one.
    fn record_skip(&mut self, run: &Run) {
        let Some(skip) = run.outcome.skip() else {
            return;
        };
        if skip.forced_failure() {
            self.forced_skips += 1;
        } else {
            self.permitted_skips += 1;
        }
    }

    /// Classify the terminal and its coordinate shape and position.
    fn record_terminal(&mut self, case: &LocatedCase, run: &Run) {
        let Some(terminal) = run.terminal_index() else {
            self.terminals.push(TerminalClass::None);
            return;
        };
        self.terminals.push(terminal_class(&run.outcome));
        if let Some(located) = case.steps.get(terminal) {
            self.terminal_shapes.push(located.shape);
        }
        self.record_position(case, terminal);
    }

    /// Count where the terminal fell relative to the plan's ends.
    fn record_position(&mut self, case: &LocatedCase, terminal: usize) {
        if terminal == 0 {
            self.first += 1;
        }
        if terminal + 1 == case.steps.len() {
            self.last += 1;
        }
        if terminal > 0 && terminal + 1 < case.steps.len() {
            self.middle += 1;
        }
    }

    /// Assert every named class was reached at least `floor` times.
    fn assert_floors(&self, floor: usize) {
        for class in [
            TerminalClass::None,
            TerminalClass::Skip,
            TerminalClass::HandlerError,
            TerminalClass::Undefined,
            TerminalClass::MissingFixture,
            TerminalClass::Panic,
        ] {
            let seen = self
                .terminals
                .iter()
                .filter(|terminal| **terminal == class)
                .count();
            assert!(
                seen >= floor,
                "the generator produced {seen} runs ending {class:?}, below the floor of {floor}; it classified {cases} cases",
                cases = self.cases,
            );
        }
        for shape in Shape::ALL {
            let seen = self
                .terminal_shapes
                .iter()
                .filter(|candidate| **candidate == shape)
                .count();
            assert!(
                seen >= floor,
                "the generator produced {seen} terminals with shape {shape:?}, below the floor of {floor}",
            );
        }
        for (label, seen) in [
            ("permitted skip", self.permitted_skips),
            ("forced skip", self.forced_skips),
            ("empty plan", self.empty_plans),
            ("terminal at the first index", self.first),
            ("terminal in the middle", self.middle),
            ("terminal at the last index", self.last),
            ("scenario line present", self.with_line),
            ("scenario line absent", self.without_line),
        ] {
            assert!(
                seen >= floor,
                "the generator produced {seen} cases with a {label}, below the floor of {floor}",
            );
        }
    }
}

/// The generator reaches every source class often enough to be a property.
#[test]
fn the_generator_reaches_every_source_class_often_enough() {
    let mut witnesses = LocatedWitnesses::default();
    check_located(|case| {
        let run = run_case_located(case);
        witnesses.record(case, &run);
        Ok(())
    });
    witnesses.assert_floors(FLOOR);
}
