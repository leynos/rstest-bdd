//! Shared parser and schema validation for the step-resolution corpus table.
//!
//! Each layer reads the same tab-separated rows so runtime lookup, compile-time
//! validation and editor diagnostics compare one vocabulary. Schema validation
//! keeps the table internally consistent before a layer drives its production
//! entry point.

/// One expected outcome row of the shared step-resolution corpus.
#[derive(Debug, Clone)]
pub struct CorpusOutcome<'a> {
    /// Closed scope selecting the candidate libraries.
    pub scope: &'a str,
    /// Scenario name in the matching feature file.
    pub scenario: &'a str,
    /// Step text authored in that scenario.
    pub phrase: &'a str,
    /// Canonical step keyword (`Given`, `When`, or `Then`).
    pub keyword: &'a str,
    /// Expected resolution status: `unique`, `tied`, or `missing`.
    pub status: &'a str,
    /// Expected sorted `(library, pattern)` identities.
    pub identities: Vec<(&'a str, &'a str)>,
    /// Expected runtime execution outcome.
    pub runtime: &'a str,
    /// Attached docstring content, or `None` when the step has none.
    pub docstring: Option<&'a str>,
    /// Expected language-server diagnostic code, or `None` when clean.
    pub server: Option<&'a str>,
}

impl CorpusOutcome<'_> {
    /// Check that the row's columns describe one consistent outcome.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic naming the first field whose value is outside the
    /// corpus schema or contradicts another column of the same row.
    pub fn validate_schema(&self) -> Result<(), String> {
        self.validate_labels()?;
        self.validate_identities()?;
        self.validate_runtime()?;
        self.validate_server()
    }

    /// Check scope, phrase and keyword labels.
    fn validate_labels(&self) -> Result<(), String> {
        if !matches!(self.scope, "scoped" | "global") {
            return Err(format!("unknown corpus scope {:?}", self.scope));
        }
        if self.scenario.is_empty() || self.phrase.is_empty() {
            return Err(format!(
                "scenario and phrase must not be empty: {:?}",
                self.scenario
            ));
        }
        if !matches!(self.keyword, "Given" | "When" | "Then") {
            return Err(format!("unknown step keyword {:?}", self.keyword));
        }
        if self.docstring.is_some_and(str::is_empty) {
            return Err(format!("empty docstring in row {:?}", self.scenario));
        }
        Ok(())
    }

    /// Check status and identity-list consistency.
    fn validate_identities(&self) -> Result<(), String> {
        let expected_count = match self.status {
            "missing" if self.identities.is_empty() => Ok(()),
            "unique" if self.identities.len() == 1 => Ok(()),
            "tied" if self.identities.len() >= 2 => Ok(()),
            "missing" | "unique" | "tied" => Err(format!(
                "status {:?} has {} identities in row {:?}",
                self.status,
                self.identities.len(),
                self.scenario
            )),
            other => Err(format!("unknown resolution status {other:?}")),
        };
        expected_count?;
        for (library, pattern) in &self.identities {
            if library.is_empty() || pattern.is_empty() {
                return Err(format!(
                    "identity entries must name a library and pattern: {library:?}/{pattern:?}"
                ));
            }
        }
        Ok(())
    }

    /// Check that runtime and status columns agree.
    fn validate_runtime(&self) -> Result<(), String> {
        let is_handler = self
            .runtime
            .strip_prefix("handler:")
            .is_some_and(|name| !name.is_empty());
        let matches_status = match self.status {
            "missing" => self.runtime == "not-found",
            "tied" => self.runtime == "ambiguous",
            "unique" => is_handler || self.runtime == "pattern-mismatch",
            _ => false,
        };
        if matches_status {
            Ok(())
        } else {
            Err(format!(
                "runtime {:?} contradicts status {:?} in row {:?}",
                self.runtime, self.status, self.scenario
            ))
        }
    }

    /// Check that the expected diagnostic code belongs to the corpus schema.
    fn validate_server(&self) -> Result<(), String> {
        let expected_code = matches!(
            (self.status, self.server),
            ("missing", Some("unimplemented-step"))
                | ("tied", Some("ambiguous-step"))
                | ("unique", None | Some("docstring-not-expected"))
        );
        if expected_code {
            Ok(())
        } else {
            Err(format!(
                "server diagnostic {:?} contradicts status {:?} in row {:?}",
                self.server, self.status, self.scenario
            ))
        }
    }
}

/// Parse the tab-separated corpus outcomes table.
///
/// # Errors
///
/// Returns a diagnostic when a non-comment row has the wrong column count or
/// a malformed identity entry.
pub fn parse_outcomes(source: &str) -> Result<Vec<CorpusOutcome<'_>>, String> {
    let mut outcomes = Vec::new();
    for (index, line) in source.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [
            scope,
            scenario,
            phrase,
            keyword,
            status,
            identities,
            runtime,
            docstring,
            server,
        ] = fields.as_slice()
        else {
            return Err(format!(
                "outcome row {} has {} columns, expected 9",
                index + 1,
                fields.len()
            ));
        };
        outcomes.push(CorpusOutcome {
            scope,
            scenario,
            phrase,
            keyword,
            status,
            identities: parse_identities(identities)
                .map_err(|error| format!("outcome row {}: {error}", index + 1))?,
            runtime,
            docstring: parse_optional(docstring),
            server: parse_optional(server),
        });
    }
    Ok(outcomes)
}

/// Parse the semicolon-separated `library|pattern` identity list.
fn parse_identities(field: &str) -> Result<Vec<(&str, &str)>, String> {
    if field == "-" {
        return Ok(Vec::new());
    }
    field
        .split(';')
        .map(|entry| {
            entry
                .split_once('|')
                .ok_or_else(|| format!("identity {entry:?} is missing '|'"))
        })
        .collect()
}

/// Treat the dash marker as an absent field.
fn parse_optional(field: &str) -> Option<&str> { if field == "-" { None } else { Some(field) } }
