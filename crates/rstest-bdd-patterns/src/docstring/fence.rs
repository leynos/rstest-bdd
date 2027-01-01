//! One delimiter family: recognition of its opening line and the bytes of its
//! run.

/// The delimiter run that opens or closes a Gherkin DocString.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fence {
    /// Triple double quotes (`"""`).
    Quotes,
    /// Triple backticks (```` ``` ````).
    Backticks,
}

impl Fence {
    /// The literal delimiter run.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::docstring::Fence;
    ///
    /// assert_eq!(
    ///     Fence::Quotes.as_str(),
    ///     "\"\"\"",
    ///     "the quotes fence renders as three double quotes"
    /// );
    /// assert_eq!(
    ///     Fence::Backticks.as_str(),
    ///     "```",
    ///     "the backtick fence renders as three backticks"
    /// );
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quotes => "\"\"\"",
            Self::Backticks => "```",
        }
    }

    /// Recognize the fence at the start of `line` after its indentation.
    ///
    /// Returns the fence and the opening suffix: the text between the fence
    /// and the end of the line, excluding a terminal CRLF or LF line ending.
    /// `None` when the trimmed line does not start with either delimiter.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::docstring::Fence;
    ///
    /// let Some((fence, suffix)) = Fence::from_opening_line("  \"\"\"json\r\n") else {
    ///     panic!("a quoted opener with a CRLF ending");
    /// };
    /// assert_eq!(
    ///     fence,
    ///     Fence::Quotes,
    ///     "the double-quote opener is recognized as the quotes fence"
    /// );
    /// assert_eq!(suffix, "json", "the suffix excludes the CRLF ending");
    /// assert!(
    ///     Fence::from_opening_line("  body").is_none(),
    ///     "a body line without a delimiter is not an opening line"
    /// );
    /// ```
    #[must_use]
    pub fn from_opening_line(line: &str) -> Option<(Self, &str)> {
        let line = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'))
            .unwrap_or(line);
        let trimmed = line.trim_start_matches([' ', '\t']);
        [Self::Quotes, Self::Backticks]
            .into_iter()
            .find_map(|fence| {
                let rest = trimmed.strip_prefix(fence.as_str())?;
                Some((fence, rest))
            })
    }
}
