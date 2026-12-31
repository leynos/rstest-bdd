//! The single construction path for a [`ScenarioPlan`].

use std::borrow::Cow;

use crate::{
    StepKeyword,
    StepScope,
    runner::{
        plan::{ScenarioPlan, StepInvocation},
        source::{SourceLocation, SourcePath},
    },
};

/// Builds a [`ScenarioPlan`].
///
/// This is the only way to construct a plan, so every rule about what a plan
/// can contain lives here rather than being re-derived by each caller.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{StepKeyword, runner::ScenarioPlanBuilder};
///
/// let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
///     .at_line(42)
///     .allow_skipped(false)
///     .step_at(StepKeyword::Given, "a calculator", 43)
///     .step_at(StepKeyword::When, "I add 2 and 2", 44)
///     .step_at(StepKeyword::Then, "the result is 4", 45)
///     .build();
///
/// assert_eq!(plan.steps().len(), 3);
/// ```
#[derive(Debug, Clone)]
pub struct ScenarioPlanBuilder {
    /// The scenario's name.
    name: Cow<'static, str>,
    /// The frontend's own identifier for the document.
    source: SourcePath,
    /// Where in that document the scenario is declared, when known.
    source_line: Option<u32>,
    /// Tags applied so far.
    tags: Vec<Cow<'static, str>>,
    /// Whether the scenario explicitly permits skipping.
    allow_skipped: bool,
    /// Step invocations accumulated so far.
    steps: Vec<StepInvocation>,
    /// Closed library vocabulary the run resolves steps in.
    scope: StepScope,
}

impl ScenarioPlanBuilder {
    /// Start a plan from a name and a source identity.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::ScenarioPlanBuilder;
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md").build();
    /// assert_eq!(plan.source(), "notes/demo.md");
    /// ```
    #[must_use]
    pub fn new(name: impl Into<Cow<'static, str>>, source: impl Into<SourcePath>) -> Self {
        Self {
            name: name.into(),
            source: source.into(),
            source_line: None,
            tags: Vec::new(),
            allow_skipped: false,
            steps: Vec::new(),
            scope: StepScope::global(),
        }
    }

    /// Record the line on which the scenario itself is declared.
    ///
    /// # Panics
    ///
    /// Panics when `line` is zero, because a source line is one-based. Active
    /// in every profile, for the reason
    /// [`SourceLocation::new`](crate::runner::SourceLocation::new) gives: the
    /// value reaches an outcome as a rendered `path:line`, and a zero that
    /// survived would be read as a real position. This mirrors that
    /// constructor, which guards the same coordinate for steps; without it
    /// `at_line` would be the one entry point that accepts a position no parser
    /// can have observed.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::ScenarioPlanBuilder;
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md")
    ///     .at_line(42)
    ///     .build();
    /// assert_eq!(plan.source_line(), Some(42));
    /// ```
    #[must_use]
    pub fn at_line(mut self, line: u32) -> Self {
        assert!(line >= 1, "a source line is one-based");
        self.source_line = Some(line);
        self
    }

    /// Apply a tag to the scenario.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::ScenarioPlanBuilder;
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md")
    ///     .tag("@smoke")
    ///     .build();
    /// assert_eq!(plan.tags().collect::<Vec<_>>(), ["@smoke"]);
    /// ```
    #[must_use]
    pub fn tag(mut self, tag: impl Into<Cow<'static, str>>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// State whether the scenario explicitly permits skipping.
    ///
    /// This is the value a Gherkin frontend derives from the `@allow_skipped`
    /// tag; a frontend with another tagging convention supplies its own answer.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::ScenarioPlanBuilder;
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md")
    ///     .allow_skipped(true)
    ///     .build();
    /// assert!(plan.allow_skipped());
    /// ```
    #[must_use]
    pub fn allow_skipped(mut self, allow: bool) -> Self {
        self.allow_skipped = allow;
        self
    }

    /// Select the closed step-library vocabulary for this scenario.
    ///
    /// A plan built without this call resolves against [`StepScope::global`],
    /// which is RFC 0001's rule for a scenario that names no `libraries`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{
    ///     StepScope,
    ///     runner::ScenarioPlanBuilder,
    /// };
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md").build();
    /// assert_eq!(plan.scope(), StepScope::global());
    /// ```
    #[must_use]
    pub const fn scope(mut self, scope: StepScope) -> Self {
        self.scope = scope;
        self
    }

    /// Add a fully-specified step invocation.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{
    ///     StepKeyword,
    ///     runner::{ScenarioPlanBuilder, StepInvocation},
    /// };
    ///
    /// let step = StepInvocation::new(StepKeyword::Given, "a calculator")
    ///     .with_docstring("only for arithmetic");
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md")
    ///     .step(step)
    ///     .build();
    /// assert_eq!(
    ///     plan.steps().first().map(|step| step.docstring()),
    ///     Some(Some("only for arithmetic"))
    /// );
    /// ```
    #[must_use]
    pub fn step(mut self, step: StepInvocation) -> Self {
        self.steps.push(step);
        self
    }

    /// Add a step located in the scenario's own source, sharing its path.
    ///
    /// A dedicated method rather than a `.step(..).at(..)` pair, because the
    /// pair would make `.at(..)` with no preceding step type-legal and force a
    /// panic or a silent no-op — a poor look in a crate that denies
    /// `unwrap_used` and whose runner must not panic.
    ///
    /// # Panics
    ///
    /// Panics when `line` is zero, because a source line is one-based. The
    /// check is [`SourceLocation::new`]'s, which this method calls with the
    /// plan's own path; the panic is documented here as well so a caller of
    /// `step_at` need not follow the call to find it. `line` comes from a
    /// frontend's parser, so a malformed document is one route to a zero and a
    /// frontend's own off-by-one is another.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{StepKeyword, runner::ScenarioPlanBuilder};
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md")
    ///     .step_at(StepKeyword::Given, "a calculator", 43)
    ///     .build();
    /// let step = plan.steps().first().expect("one step was added");
    /// assert_eq!(
    ///     step.source().map(|source| source.path()),
    ///     Some("notes/demo.md")
    /// );
    /// ```
    #[must_use]
    pub fn step_at(
        mut self,
        keyword: StepKeyword,
        text: impl Into<Cow<'static, str>>,
        line: u32,
    ) -> Self {
        let source = SourceLocation::new(self.source.clone(), line, None);
        self.steps
            .push(StepInvocation::new(keyword, text).at(source));
        self
    }

    /// Consume the builder and produce the plan.
    ///
    /// The plan's fields are written directly rather than passed through a
    /// constructor. `ScenarioPlan`'s fields are private to the `plan` module,
    /// and privacy in Rust reaches a module's descendants, so this child
    /// module can name them. That keeps the one construction path the
    /// type-level rule this module exists to enforce — every field is written
    /// here and nowhere else — without a positional signature whose six
    /// arguments are six unlabelled values a reader has to line up against the
    /// field list to check.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::runner::ScenarioPlanBuilder;
    ///
    /// let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md").build();
    /// assert!(plan.steps().is_empty());
    /// ```
    #[must_use]
    pub fn build(self) -> ScenarioPlan {
        ScenarioPlan {
            name: self.name,
            tags: self.tags,
            source: self.source,
            source_line: self.source_line,
            steps: self.steps,
            allow_skipped: self.allow_skipped,
            scope: self.scope,
        }
    }
}
