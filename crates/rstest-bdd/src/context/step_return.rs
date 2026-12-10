//! Step-return insertion and its ambiguity diagnostic.
//!
//! [`StepContext::insert_value`] is the pure command that records a step's
//! return value as an override when exactly one fixture has its type.
//! [`StepContext::insert_step_return`] wraps it to keep the localized warning
//! that the generated scenario loop and the parser-neutral runner rely on.
//! Keeping the side effect in its own module makes the command/query split
//! visible in the file layout as well as in the signatures.

use std::{
    any::{Any, TypeId},
    cell::RefCell,
};

use super::{InsertOutcome, StepContext, warnings};
use crate::panic_support::{drop_guarded, report_drop_panic};

/// Classification of the fixtures whose stored type matches a step's return
/// value.
///
/// Step-return insertion needs three answers, not a boolean: a unique match
/// names the fixture to override, while no match and several matches each drop
/// the value for a different reason.
enum FixtureMatch {
    /// Exactly one fixture matches, under this name.
    Unique(&'static str),
    /// No fixture matches the value's type.
    NoMatch,
    /// More than one fixture matches the value's type.
    Ambiguous,
}

impl StepContext<'_> {
    /// Insert a prior step's value, overriding a fixture only when exactly one
    /// fixture has the same type; otherwise the value is ignored.
    ///
    /// [`InsertOutcome`] distinguishes the three results a bare `Option`
    /// previously conflated: a recorded override (carrying any displaced
    /// value), no matching fixture type, and an ambiguous match.
    ///
    /// This is a pure command for the ambiguity decision: an ambiguous match is
    /// reported as [`InsertOutcome::AmbiguousIgnored`] and emits no ambiguity
    /// diagnostic, so callers can test the decision without capturing output.
    /// A rejected value's destructor panic is still logged by `drop_guarded`.
    /// Use [`insert_step_return`](Self::insert_step_return) when an ambiguous
    /// override should also warn at run time.
    ///
    /// # A rejected value is dropped here, under its own guard
    ///
    /// Two of the three outcomes drop the step's own value on this function's
    /// own stack: [`NoMatch`](InsertOutcome::NoMatch), where nothing matched it,
    /// and [`AmbiguousIgnored`](InsertOutcome::AmbiguousIgnored), where more
    /// than one fixture did. Both drops are wrapped by
    /// `crate::panic_support::drop_guarded`, which catches the unwind and logs
    /// it, so a destructor that panics does not unwind out of the caller. That
    /// matters here rather than in the caller because `insert_value` is called
    /// from inside the runner's per-step record, and the runner's contract is
    /// that every failure reaches the caller as a returned outcome — a
    /// step-returned value whose destructor panics is a failure the runner
    /// caused to drop, so it is an unwind the runner must not emit.
    ///
    /// [`Inserted`](InsertOutcome::Inserted) guards nothing, and the distinction
    /// is not a gap. It returns the displaced override to the caller, so that
    /// drop happens on the caller's frame rather than this one — and the caller
    /// guards it there, through `ValueFate`'s conversion in
    /// `runner::outcome::step`. Claiming all three paths guard a drop here would
    /// be wrong twice over: it would credit this function with a drop it does
    /// not perform, and it would leave the displaced override looking unguarded
    /// when it is in fact covered one call away.
    ///
    /// A destructor panic is therefore logged as a warning: it does not unwind
    /// out of this function, and the outcome returned below is the one the
    /// matching rule produced rather than an error the drop introduced. The one
    /// case that still aborts is a detonation raised while an unwind is already
    /// in progress — a `catch_unwind` cannot catch a panic that begins during
    /// one, so there the process dies rather than reporting. That is the same
    /// deliberate trade D11 already made for cleanup in `runner::scope`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{InsertOutcome, StepContext};
    ///
    /// let fixture = 1_u32;
    /// let mut ctx = StepContext::default();
    /// ctx.insert("number", &fixture);
    ///
    /// let first = ctx.insert_value(Box::new(5_u32));
    /// assert!(
    ///     matches!(first, InsertOutcome::Inserted(None)),
    ///     "the first insert should record an override with no previous value"
    /// );
    /// let second = ctx.insert_value(Box::new(7_u32));
    /// assert!(
    ///     matches!(second, InsertOutcome::Inserted(Some(_))),
    ///     "the second insert should carry the displaced override"
    /// );
    ///
    /// let unmatched = ctx.insert_value(Box::new("text"));
    /// assert!(
    ///     matches!(unmatched, InsertOutcome::NoMatch),
    ///     "a value with no matching fixture type should report NoMatch"
    /// );
    /// ```
    pub fn insert_value(&mut self, value: Box<dyn Any>) -> InsertOutcome {
        match self.match_fixture_type(value.as_ref().type_id()) {
            FixtureMatch::NoMatch => {
                report_drop_panic(drop_guarded(value));
                InsertOutcome::NoMatch
            }
            FixtureMatch::Ambiguous => {
                report_drop_panic(drop_guarded(value));
                InsertOutcome::AmbiguousIgnored
            }
            FixtureMatch::Unique(name) => InsertOutcome::Inserted(
                self.values
                    .insert(name, RefCell::new(value))
                    .map(RefCell::into_inner),
            ),
        }
    }

    /// Insert a prior step's value, warning when the match is ambiguous.
    ///
    /// A thin wrapper around [`insert_value`](Self::insert_value) that keeps
    /// the runtime diagnostic: when more than one fixture matches the value's
    /// type, the outcome is [`InsertOutcome::AmbiguousIgnored`] and an
    /// ambiguity warning is emitted as a `tracing` event, mirrored to stderr
    /// when no logging listener would receive it. The warning is localized
    /// under the `step-context-ambiguous-override` key.
    ///
    /// The generated scenario runner and the parser-neutral runner call this
    /// method. Direct callers that want to handle ambiguity themselves can call
    /// [`insert_value`](Self::insert_value) instead and observe the returned
    /// variant.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{InsertOutcome, StepContext};
    ///
    /// let fixture = 1_u32;
    /// let mut ctx = StepContext::default();
    /// ctx.insert("number", &fixture);
    ///
    /// let outcome = ctx.insert_step_return(Box::new(5_u32));
    /// assert!(
    ///     matches!(outcome, InsertOutcome::Inserted(None)),
    ///     "a unique fixture match should record the override"
    /// );
    /// assert_eq!(
    ///     *ctx.try_borrow::<u32>("number").expect("override"),
    ///     5,
    ///     "the recorded override should be readable"
    /// );
    /// ```
    pub fn insert_step_return(&mut self, value: Box<dyn Any>) -> InsertOutcome {
        // The type must be captured before the value moves into the insert,
        // because the warning is built only for the ambiguous outcome.
        let ty = value.as_ref().type_id();
        let outcome = self.insert_value(value);
        if matches!(outcome, InsertOutcome::AmbiguousIgnored) {
            let message =
                crate::localization::message_with_args("step-context-ambiguous-override", |args| {
                    args.set("type_id", format!("{ty:?}"));
                });
            warnings::emit_visible_warning(&message);
        }
        outcome
    }

    /// Classify how many fixtures share `ty`.
    ///
    /// Returns the sole matching fixture's name for a unique match, so the
    /// command paths can record an override without a second lookup.
    fn match_fixture_type(&self, ty: TypeId) -> FixtureMatch {
        let mut matches = self
            .fixtures
            .iter()
            .filter_map(|(&name, entry)| (entry.type_id == ty).then_some(name));
        let Some(name) = matches.next() else {
            return FixtureMatch::NoMatch;
        };
        if matches.next().is_some() {
            FixtureMatch::Ambiguous
        } else {
            FixtureMatch::Unique(name)
        }
    }
}
