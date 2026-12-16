//! Normalize annotated doc string openers before Gherkin dedents the body.

use gherkin::{Feature, GherkinEnv, Step};

/// Parse once to identify real step arguments. Only annotated features need
/// another parse. Removing the token from the parsed value would lose the
/// original indentation of whitespace-only lines.
///
/// For example, `"""json` on an opening line becomes `"""`, whereas
/// `"""json"""` on one line still supplies the literal text `json`.
pub(super) fn parse_feature(source: &str) -> Result<Feature, gherkin::ParseError> {
    let feature = Feature::parse(source, GherkinEnv::default())?;
    let lines: Vec<_> = source.split_inclusive('\n').collect();
    let steps = feature
        .background
        .iter()
        .flat_map(|b| &b.steps)
        .chain(feature.scenarios.iter().flat_map(|s| &s.steps));
    let mut rewritten = String::new();
    let mut cursor = 0;
    for step in steps {
        if let Some((index, opener)) = annotated_opener(step, &lines) {
            for line in lines.get(cursor..index).unwrap_or_default() {
                rewritten.push_str(line);
            }
            rewritten.push_str(&opener);
            cursor = index + 1;
        }
    }
    if cursor == 0 {
        return Ok(feature);
    }
    for line in lines.iter().skip(cursor) {
        rewritten.push_str(line);
    }
    Feature::parse(rewritten, GherkinEnv::default())
}

/// A step's one-based line number indexes the following line in the source.
/// Only the first non-comment, non-blank line can open its doc string.
fn annotated_opener(step: &Step, lines: &[&str]) -> Option<(usize, String)> {
    step.docstring.as_ref()?;
    let (index, raw) = lines
        .iter()
        .enumerate()
        .skip(step.position.line)
        .find(|(_, line)| {
            let content = line.trim_start();
            !content.is_empty() && !content.starts_with('#')
        })?;
    let body = raw.trim_end_matches(['\r', '\n']);
    let ending = raw.get(body.len()..)?;
    let content = body.trim_start();
    let delimiter = ["\"\"\"", "```"]
        .into_iter()
        .find(|fence| content.starts_with(fence))?;
    let suffix = content.strip_prefix(delimiter)?;
    if suffix.contains(delimiter) || !is_media_type(suffix) {
        return None;
    }
    let opener = body.strip_suffix(suffix)?;
    Some((index, format!("{opener}{ending}")))
}

/// Parameters after a semicolon belong to the annotation, as in
/// `application/json; charset=utf-8`.
fn is_media_type(suffix: &str) -> bool {
    let token = suffix
        .split_once(';')
        .map_or(suffix, |(name, _)| name)
        .trim_ascii();
    token.starts_with(|c: char| c.is_ascii_alphanumeric())
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_' | '/'))
}

#[cfg(test)]
mod tests {
    //! Compare with the pinned parser's own bare-delimiter behaviour.

    use gherkin::{Feature, GherkinEnv};
    use proptest::prelude::*;
    use rstest::rstest;

    use super::parse_feature;

    #[rstest]
    #[case("\"\"\"json\"\"\"")]
    #[case("```text/plain; literal```")]
    #[case("\"\"\"two words\n      body\n      \"\"\"")]
    #[case("```+json\n      body\n      ```")]
    fn preserves_literal_content(#[case] literal: &str) {
        let source = format!("Feature: f\n  Scenario: s\n    Given a step\n      {literal}\n");
        let bare = Feature::parse(&source, GherkinEnv::default()).expect("valid literal");
        let parsed = parse_feature(&source).expect("literal should parse");
        assert_eq!(parsed, bare);
    }

    proptest! {
        #[test]
        fn preserves_body_bytes(
            media in "[a-zA-Z0-9][a-zA-Z0-9./+_-]{0,20}",
            whitespace in "[ \\t]{1,10}",
            backticks in any::<bool>(),
            crlf in any::<bool>(),
        ) {
            let fence = if backticks { "```" } else { "\"\"\"" };
            let source = format!(
                "Feature: f\n  Scenario: s\n    Given a step\n      {fence}\n      one\n{whitespace}\n        two\n      {fence}\n"
            );
            let source = if crlf { source.replace('\n', "\r\n") } else { source };
            let annotated = source.replacen(fence, &format!("{fence}{media}"), 1);
            let bare = Feature::parse(&source, GherkinEnv::default()).expect("valid bare source");
            let parsed = parse_feature(&annotated).expect("valid annotated source");
            prop_assert_eq!(parsed, bare);
        }
    }
}
