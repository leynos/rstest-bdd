//! Fixture-path normalization of the target directory.
//!
//! Trybuild substitutes its own directory with `$WORKSPACE` before the
//! fixture-path normalizer runs, and llvm-cov's nextest runner exports its own
//! absolute `--target-dir`. This module folds every spelling of the target
//! directory that either can appear in a diagnostic to one token.

use std::ffi::OsString;

use camino::Utf8Path;

use super::NormalizerInput;

/// The shared token every run-specific target-directory spelling folds to.
const TARGET_TOKEN: &str = "$WORKSPACE/target";

/// Fold the injected target-directory value into `input`'s fixture paths.
///
/// `target_dir` is the environment value the test composition boundary read
/// from `CARGO_TARGET_DIR`; pass `None` when it is unset or not Unicode. The
/// value is a parameter rather than an ambient read so tests can exercise an
/// absent value, a configured value, and a non-Unicode value through one
/// boundary.
pub(crate) fn normalize_target_dir(
    input: NormalizerInput<'_>,
    target_dir: Option<OsString>,
) -> String {
    target_dir
        .and_then(|value| value.into_string().ok())
        .map_or_else(
            || input.as_ref().to_owned(),
            |target_dir| normalize_dir_spelling(input, &target_dir),
        )
}

/// Fold each `$WORKSPACE/<run>` whose run names a target directory.
///
/// Trybuild's own staging tree is `<target directory>/tests/trybuild`, so a
/// run that names a target directory and then a `tests` segment has
/// everything up to that segment folded to the token:
/// `$WORKSPACE/target/llvm-cov-target/tests/trybuild/x` becomes
/// `$WORKSPACE/target/tests/trybuild/x`. A run with no such boundary is left
/// alone, so ordinary `$WORKSPACE/...` paths keep their spelling.
fn collapse_workspace_targets(text: NormalizerInput<'_>) -> String {
    const PREFIX: &str = "$WORKSPACE/";
    let text = text.as_ref();
    let mut folded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(PREFIX) {
        let (before, from_prefix) = rest.split_at(start);
        folded.push_str(before);
        let Some(after) = from_prefix.strip_prefix(PREFIX) else {
            break;
        };
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, ':' | '"' | '\'' | ')' | ']' | '}'))
            .unwrap_or(after.len());
        let Some(run) = after.get(..end) else {
            break;
        };
        let Some(tail_after) = after.get(end..) else {
            break;
        };
        let mut segments = run.split('/');
        let target = segments.position(|segment| segment.contains("target"));
        let tests = target.and_then(|_| {
            let mut rest = run.split('/');
            rest.position(|segment| segment == "tests")
        });
        match (target, tests) {
            (Some(_), Some(tests)) if tests > 0 => {
                folded.push_str(TARGET_TOKEN);
                let tail: Vec<&str> = run.split('/').skip(tests).collect();
                folded.push('/');
                folded.push_str(&tail.join("/"));
            }
            _ => {
                folded.push_str(PREFIX);
                folded.push_str(run);
            }
        }
        rest = tail_after;
    }
    folded.push_str(rest);
    folded
}

/// Rewrite a target directory to the shared `$WORKSPACE/target` token.
///
/// Trybuild substitutes its own directory with `$WORKSPACE` before this runs.
/// How the target path then appears depends on the host and on the value of
/// `CARGO_TARGET_DIR`:
///
/// - trybuild's own staging tree appears as `$WORKSPACE/<...>/tests/trybuild`, whatever value this
///   process holds, because llvm-cov's nextest runner exports its own absolute `--target-dir`;
/// - a relative value appears as `$WORKSPACE/<value>`;
/// - an absolute value under the workspace root appears with the root removed;
/// - a value that is not under it still appears verbatim.
///
/// The staging tree is folded by shape first. The derived spellings are then
/// replaced longest-first through a sentinel, so no candidate can match text
/// another produced and a second pass is a no-op.
pub(crate) fn normalize_dir_spelling(input: NormalizerInput<'_>, target_dir: &str) -> String {
    const SENTINEL: char = '\u{0}';
    let mut candidates = directory_spellings(target_dir);
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.len()));
    let mut rewritten = collapse_workspace_targets(input);
    let mask = SENTINEL.to_string();
    // Fold every multi-segment spelling first. A bare `target` spelling (from
    // `CARGO_TARGET_DIR=./target`) would otherwise match the `target` inside
    // the shared `$WORKSPACE/target` token and double its `$WORKSPACE` prefix,
    // so mask the token before applying the single-segment spellings and
    // restore it afterwards.
    let split = candidates
        .iter()
        .position(|candidate| !candidate.contains('/'))
        .unwrap_or(candidates.len());
    let (multi_segment, single_segment) = candidates.split_at(split);
    for candidate in multi_segment {
        rewritten = replace_path_components(
            NormalizerInput::from(rewritten.as_str()),
            NormalizerInput::from(candidate.as_str()),
            &mask,
        );
    }
    rewritten = replace_path_components(
        NormalizerInput::from(rewritten.as_str()),
        NormalizerInput::from(TARGET_TOKEN),
        &mask,
    );
    for candidate in single_segment {
        rewritten = replace_path_components(
            NormalizerInput::from(rewritten.as_str()),
            NormalizerInput::from(candidate.as_str()),
            &mask,
        );
    }
    rewritten.replace(SENTINEL, TARGET_TOKEN)
}

/// Replace `candidate` only where it occupies complete path components.
///
/// A raw replacement would let `target/t` match the start of `target/tests`
/// and rewrite it to `targetests`. Checking the characters on either side
/// keeps substitutions aligned to component boundaries.
fn replace_path_components(
    text: NormalizerInput<'_>,
    candidate: NormalizerInput<'_>,
    replacement: &str,
) -> String {
    let text = text.as_ref();
    let candidate = candidate.as_ref();
    if candidate.is_empty() {
        return text.to_owned();
    }
    let mut rewritten = String::with_capacity(text.len());
    let mut copied_until = 0;
    let mut search_from = 0;
    while let Some(rest) = text.get(search_from..) {
        let Some(relative) = rest.find(candidate) else {
            break;
        };
        let start = search_from + relative;
        let end = start + candidate.len();
        let before = text
            .get(..start)
            .and_then(|prefix| prefix.chars().next_back());
        let after = text.get(end..).and_then(|suffix| suffix.chars().next());
        if before.is_none_or(is_component_boundary_before)
            && after.is_none_or(is_component_boundary_after)
        {
            if let Some(before_match) = text.get(copied_until..start) {
                rewritten.push_str(before_match);
            }
            rewritten.push_str(replacement);
            copied_until = end;
            search_from = end;
        } else {
            search_from = start
                + text
                    .get(start..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(1, char::len_utf8);
        }
    }
    if let Some(tail) = text.get(copied_until..) {
        rewritten.push_str(tail);
    }
    rewritten
}

/// Whether `character` may precede a complete path-component match.
fn is_component_boundary_before(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '"' | '\'' | '`' | '(' | '[' | '{' | '<' | ':' | '=' | ',' | ';' | '/' | '\\'
        )
}

/// Whether `character` may follow a complete path-component match.
fn is_component_boundary_after(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '"' | '\'' | '`' | ')' | ']' | '}' | '>' | ':' | ',' | ';' | '/' | '\\'
        )
}

/// Every spelling of `target_dir` the renderer may produce.
fn directory_spellings(target_dir: &str) -> Vec<String> {
    let value = target_dir.trim_end_matches(['/', '\\']);
    let relative = value.trim_start_matches("./");
    let mut spellings = vec![
        value.to_owned(),
        relative.to_owned(),
        value.replace('\\', "/"),
        value.replace('/', "\\"),
    ];
    // Trybuild renders paths under its own directory relative to `$WORKSPACE`.
    // A relative value appears after the prefix as written; an absolute value
    // under the workspace root appears with the root removed.
    let root = workspace_root();
    for form in spellings.clone() {
        let normalized = form.replace('\\', "/");
        let root_forward = root.replace('\\', "/");
        if let Some(rest) = normalized.strip_prefix(&root_forward) {
            let rest = rest.trim_start_matches('/');
            if !rest.is_empty() {
                spellings.push(format!("$WORKSPACE/{rest}"));
            }
        }
        if !normalized.starts_with('/') {
            spellings.push(format!("$WORKSPACE/{normalized}"));
        }
    }
    spellings.retain(|spelling| !spelling.is_empty());
    spellings
}

/// The workspace root, two levels above this crate's manifest directory.
fn workspace_root() -> String {
    let manifest = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Utf8Path::parent)
        .map_or_else(|| manifest.to_string(), Utf8Path::to_string)
}
