//! Step-bounded search ranges derived from the pinned `gherkin` AST.
//!
//! `gherkin::Step::span` covers only the step directive; the DocString that
//! follows has no span of its own. Both adapters must derive the same
//! bounded search range from the AST so neither can stray into a sibling
//! step, scenario or rule. The rules are:
//!
//! - the range starts at `step.span.end`, inside the directive line, and [`super::locate`] resumes
//!   at the next line;
//! - the range ends at the first of: the next step's `span.start` in the same step sequence, the
//!   attached table's `span.start` (Gherkin's grammar places a table after the DocString), the
//!   owning scenario's first `Examples` `span.start`, the owning container's `span.end`, or the
//!   source length;
//! - in `gherkin` 0.16, `Background::span` and `Scenario::span` end after the last step's DocString
//!   and table (and examples), so a scenario's last step is bounded at its first `Examples` block
//!   (the `Examples` keyword, leaving a tag on the closing line to the scanner's follower rule) and
//!   never reaches a following element's first step. The parser's `nl_eof() _` tail can consume the
//!   next line's indentation, so a container span may end a few whitespace bytes past the next
//!   element's line start; it never reaches the next element's keyword, and whitespace alone cannot
//!   open a DocString.
//!
//! The arithmetic itself lives in [`super::kernel::range_bounds`], which the
//! Verus proof root verifies over unbounded integers; this module only feeds
//! it the AST offsets.

use std::ops::Range;

use gherkin::{Background, Feature, Rule, Scenario, Step};

use super::kernel::range_bounds;

/// One step paired with its step-bounded DocString search range.
#[derive(Clone, Debug)]
pub struct StepSearch<'a> {
    /// The step whose DocString may follow.
    pub step: &'a Step,
    /// Half-open byte range, in `source` coordinates, in which the step's
    /// DocString may lie.
    pub search: Range<usize>,
}

/// The search range for `step` inside one step sequence.
///
/// `next_step` is the following step in the same sequence. `container_limit`
/// is the exclusive end of the owning container's span, or the source length
/// when the span does not cover the DocString.
#[must_use]
pub fn step_search(
    source_len: usize,
    step: &Step,
    next_step: Option<&Step>,
    container_limit: usize,
) -> Range<usize> {
    let next_step_start = next_step.map_or(source_len, |next| next.span.start);
    let table_start = step
        .table
        .as_ref()
        .map_or(source_len, |table| table.span.start);
    let (start, end) = range_bounds(
        source_len,
        (step.span.end, next_step_start, table_start, container_limit),
    );
    start..end
}

/// Derive the search range for `step` when walking a decoded `steps` slice.
///
/// This is the adapter convenience over [`step_search`]: a step in a parsed
/// sequence knows its own index, so the following step and the enclosing
/// container's limit are resolved here. `source_len` clamps the range to the
/// source actually parsed.
#[must_use]
pub fn step_search_in_sequence(
    source_len: usize,
    steps: &[Step],
    index: usize,
    container_limit: usize,
) -> Option<Range<usize>> {
    let step = steps.get(index)?;
    let next = steps.get(index + 1);
    Some(step_search(source_len, step, next, container_limit))
}

/// The exclusive upper bound for a scenario's step DocString searches.
///
/// `Scenario::span` covers the scenario's `Examples` blocks, so the last
/// step's search would otherwise run through the examples table and could
/// treat a fence-like table cell as a closing fence. The first `Examples`
/// keyword bounds the search instead; a tag list on the closing line before
/// `Examples:` lies after the `Examples` keyword in the source and is handled
/// by [`super::locate`]'s same-line follower rule. A background uses its
/// `span.end` directly because `Background` has no `Examples` blocks.
///
/// # Examples
///
/// ```
/// use gherkin::{Feature, GherkinEnv};
/// use rstest_bdd_patterns::docstring::scenario_step_limit;
///
/// let source = concat!(
///     "Feature: f\n",
///     "  Scenario Outline: s\n",
///     "    Given a step <a>\n",
///     "    Examples:\n",
///     "      | a |\n",
///     "      | 1 |\n",
/// );
/// let feature = Feature::parse(source, GherkinEnv::default()).expect("fixture parses");
/// let scenario = feature.scenarios.first().expect("the outline is present");
/// let limit = scenario_step_limit(scenario);
/// assert_eq!(
///     source.get(limit..),
///     Some("Examples:\n      | a |\n      | 1 |\n"),
///     "the limit stops at the Examples keyword, not the scenario end"
/// );
/// ```
#[must_use]
pub fn scenario_step_limit(scenario: &Scenario) -> usize {
    scenario
        .examples
        .first()
        .map_or(scenario.span.end, |examples| {
            examples.span.start.min(scenario.span.end)
        })
}

/// Derive the search range for every step in a parsed feature.
///
/// The returned searches are in source order: the feature background, each
/// feature-level scenario, then each rule's background and scenarios.
#[must_use]
pub fn step_searches(feature: &Feature, source_len: usize) -> Vec<StepSearch<'_>> {
    let mut searches = Vec::new();
    if let Some(background) = feature.background.as_ref() {
        collect_background(background, source_len, &mut searches);
    }
    for scenario in &feature.scenarios {
        collect_scenario(scenario, source_len, &mut searches);
    }
    for rule in &feature.rules {
        collect_rule(rule, source_len, &mut searches);
    }
    searches
}

/// Collect the searches for a feature or rule background.
fn collect_background<'a>(
    background: &'a Background,
    source_len: usize,
    searches: &mut Vec<StepSearch<'a>>,
) {
    collect_sequence(&background.steps, background.span.end, source_len, searches);
}

/// Collect the searches for a rule's background and scenarios.
fn collect_rule<'a>(rule: &'a Rule, source_len: usize, searches: &mut Vec<StepSearch<'a>>) {
    if let Some(background) = rule.background.as_ref() {
        collect_background(background, source_len, searches);
    }
    for scenario in &rule.scenarios {
        collect_scenario(scenario, source_len, searches);
    }
}

/// Collect the searches for one scenario's steps.
fn collect_scenario<'a>(
    scenario: &'a Scenario,
    source_len: usize,
    searches: &mut Vec<StepSearch<'a>>,
) {
    collect_sequence(
        &scenario.steps,
        scenario_step_limit(scenario),
        source_len,
        searches,
    );
}

/// Collect the search of every step in one sequence.
fn collect_sequence<'a>(
    steps: &'a [Step],
    container_limit: usize,
    source_len: usize,
    searches: &mut Vec<StepSearch<'a>>,
) {
    for (index, step) in steps.iter().enumerate() {
        let next = steps.get(index + 1);
        searches.push(StepSearch {
            step,
            search: step_search(source_len, step, next, container_limit),
        });
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests pinning `gherkin` 0.16 span behaviour on real parses.

    use gherkin::{Feature, GherkinEnv};

    use super::step_searches;

    fn parse(source: &str) -> Result<Feature, gherkin::ParseError> {
        Feature::parse(source, GherkinEnv::default())
    }

    #[test]
    fn adjacent_steps_bound_each_other() -> Result<(), gherkin::ParseError> {
        let source = concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given first\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
            "    And second\n",
        );
        let feature = parse(source)?;
        let searches = step_searches(&feature, source.len());
        assert_eq!(searches.len(), 2, "both steps must receive a search range");
        let Some(second) = searches.get(1) else {
            panic!("the second step must be present");
        };
        let next_start = source.find("And second").expect("second directive");
        assert!(
            searches
                .first()
                .is_some_and(|first| first.search.end <= next_start),
            "the first step's search must end at the second step's start"
        );
        let _ = second;
        Ok(())
    }

    #[test]
    fn a_background_bounds_its_last_step_at_the_background_end() -> Result<(), gherkin::ParseError>
    {
        let source = concat!(
            "Feature: f\n",
            "  Background:\n",
            "    Given setup\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
            "  Scenario: s\n",
            "    Given a step\n",
        );
        let feature = parse(source)?;
        let searches = step_searches(&feature, source.len());
        let Some(first) = searches.first() else {
            panic!("the background step must be present");
        };
        let next_scenario = feature
            .scenarios
            .first()
            .map(|scenario| scenario.span.start)
            .expect("the following scenario must be parsed");
        assert!(
            first.search.end <= next_scenario,
            "the background bound must stop before the following scenario's keyword: {:?}",
            first.search
        );
        let closer_end = source
            .find("      \"\"\"\n  Scenario")
            .expect("closer line")
            + 10;
        assert!(
            first.search.end >= closer_end,
            "the background bound must still include its own closing fence: {:?}",
            first.search
        );
        Ok(())
    }

    #[test]
    fn a_scenario_span_includes_its_last_docstring() -> Result<(), gherkin::ParseError> {
        let source = concat!(
            "Feature: f\n",
            "  Scenario: first\n",
            "    Given a step\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
            "  Scenario: second\n",
            "    Given another\n",
        );
        let feature = parse(source)?;
        let searches = step_searches(&feature, source.len());
        let Some(first) = searches.first() else {
            panic!("the first scenario's step must be present");
        };
        let next_scenario = feature
            .scenarios
            .get(1)
            .map(|scenario| scenario.span.start)
            .expect("the second scenario must be parsed");
        assert!(
            first.search.end <= next_scenario,
            "a scenario's last step search must not reach the next scenario's keyword: {:?}",
            first.search
        );
        let closer_end = source
            .find("      \"\"\"\n  Scenario")
            .expect("closer line")
            + 10;
        assert!(
            first.search.end >= closer_end,
            "the scenario bound must still include its own closing fence: {:?}",
            first.search
        );
        Ok(())
    }

    #[test]
    fn a_table_bounds_the_docstring_search() -> Result<(), gherkin::ParseError> {
        let source = concat!(
            "Feature: f\n",
            "  Scenario: s\n",
            "    Given step\n",
            "      | a |\n",
            "      | 1 |\n",
        );
        let feature = parse(source)?;
        let searches = step_searches(&feature, source.len());
        let Some(first) = searches.first() else {
            panic!("the step must be present");
        };
        let pipe = source.find('|').expect("the table pipe is present");
        assert!(
            first.search.end <= pipe,
            "a DocString can never lie past an attached table: {:?}",
            first.search
        );
        assert!(
            first.search.end > first.step.span.end,
            "the table bound must leave room for the step's own line ending"
        );
        Ok(())
    }

    #[test]
    fn examples_bound_a_scenario_outlines_last_docstring() -> Result<(), gherkin::ParseError> {
        // `Scenario::span` covers the Examples block, so without the
        // Examples bound a missing closer could scan into the table rows.
        let source = concat!(
            "Feature: f\n",
            "  Scenario Outline: s\n",
            "    Given a step <a>\n",
            "      \"\"\"\n",
            "      body\n",
            "      \"\"\"\n",
            "    Examples:\n",
            "      | a |\n",
            "      | 1 |\n",
        );
        let feature = parse(source)?;
        let searches = step_searches(&feature, source.len());
        let Some(first) = searches.first() else {
            panic!("the outline step must be present");
        };
        let examples_start = source.find("Examples:").expect("Examples keyword");
        let scenario_end = feature
            .scenarios
            .first()
            .map(|scenario| scenario.span.end)
            .expect("the outline must be parsed");
        assert_eq!(
            first.search.end, examples_start,
            "the last step's search stops at the Examples keyword, not the scenario end"
        );
        assert!(
            first.search.end < scenario_end,
            "the Examples bound is strictly inside the scenario span: {:?} vs {scenario_end}",
            first.search
        );
        Ok(())
    }
}
