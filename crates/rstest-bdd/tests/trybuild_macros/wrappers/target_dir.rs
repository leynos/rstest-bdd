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

/// The canonical staging root an already-normalized diagnostic names.
const STAGING_TOKEN: &str = "$WORKSPACE/target/tests/trybuild";

/// The workspace root prefix trybuild renders fixture paths under.
const WORKSPACE_PREFIX: &str = "$WORKSPACE/";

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

/// Fold the injected target directory and a wrapper's effective nested root
/// into the shared token without changing any other diagnostic text.
///
/// The path-only counterpart to [`super::normalize_fixture_paths`]: fixtures
/// whose snapshot keeps relative `-->` lines use it to keep their wider
/// comparison narrow.
pub(crate) fn normalize_target_paths(
    input: NormalizerInput<'_>,
    target_dir: Option<OsString>,
    effective_root: Option<&str>,
) -> String {
    let folded = normalize_target_dir(input, target_dir);
    normalize_effective_target_root(NormalizerInput::from(folded.as_str()), effective_root)
}

/// Fold each `$WORKSPACE/<run>` staging run whose run names a target directory.
///
/// Trybuild's own staging tree is `<target directory>/tests/trybuild`, so a
/// run that names a target directory and then an adjacent `tests/trybuild`
/// pair has everything up to that pair folded to the token:
/// `$WORKSPACE/target/llvm-cov-target/tests/trybuild/x` becomes
/// `$WORKSPACE/target/tests/trybuild/x`. A run with no such boundary is left
/// alone, so ordinary `$WORKSPACE/...` paths keep their spelling.
fn collapse_workspace_targets(text: NormalizerInput<'_>) -> String {
    let text = text.as_ref();
    let mut folded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(WORKSPACE_PREFIX) {
        let (before, from_prefix) = rest.split_at(start);
        folded.push_str(before);
        let Some(after) = from_prefix.strip_prefix(WORKSPACE_PREFIX) else {
            break;
        };
        let Some((run, tail_after)) = split_workspace_run(after) else {
            break;
        };
        folded.push_str(&fold_workspace_run(run));
        rest = tail_after;
    }
    folded.push_str(rest);
    folded
}

/// Split the path run after `$WORKSPACE/` from the text following it.
fn split_workspace_run(after: &str) -> Option<(&str, &str)> {
    let end = after
        .find(|c: char| c.is_whitespace() || matches!(c, ':' | '"' | '\'' | ')' | ']' | '}'))
        .unwrap_or(after.len());
    after.split_at_checked(end)
}

/// Fold one `$WORKSPACE/` run when it carries the `tests/trybuild` suffix.
fn fold_workspace_run(run: &str) -> String {
    let segments: Vec<&str> = run.split('/').collect();
    let boundary = segments
        .windows(2)
        .position(|pair| pair.first() == Some(&"tests") && pair.get(1) == Some(&"trybuild"))
        .filter(|&boundary| {
            boundary > 0
                && segments
                    .iter()
                    .take(boundary)
                    .any(|segment| segment.contains("target"))
        });
    boundary
        .and_then(|boundary| segments.get(boundary..))
        .map_or_else(
            || format!("{WORKSPACE_PREFIX}{run}"),
            |tail| format!("{TARGET_TOKEN}/{}", tail.join("/")),
        )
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
/// replaced longest-first through a sentinel. The canonical staging root is
/// masked before any candidate, so a spelling such as `target/tests` cannot
/// consume the `tests` component of an already-normalized staging path and a
/// second pass is a no-op; the bare `$WORKSPACE/target` token is masked before
/// single-segment spellings so a bare `target` cannot double its prefix.
pub(crate) fn normalize_dir_spelling(input: NormalizerInput<'_>, target_dir: &str) -> String {
    const SENTINEL: char = '\u{0}';
    const STAGING_SENTINEL: char = '\u{1}';
    let mut candidates = directory_spellings(target_dir);
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.len()));
    let mut rewritten = collapse_workspace_targets(input);
    let mask = SENTINEL.to_string();
    // Mask the canonical staging root before any candidate. A spelling that
    // extends the shared token, such as `$WORKSPACE/target/tests`, would
    // otherwise match the `tests` component of an already-normalized staging
    // path and remove it on a second pass.
    rewritten = replace_path_components(
        NormalizerInput::from(rewritten.as_str()),
        NormalizerInput::from(STAGING_TOKEN),
        &STAGING_SENTINEL.to_string(),
    );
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
    // A bare `target` spelling (from `CARGO_TARGET_DIR=./target`) would match
    // the `target` inside the shared `$WORKSPACE/target` token and double its
    // `$WORKSPACE` prefix, so mask the token before the single-segment
    // spellings and restore it afterwards.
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
    rewritten
        .replace(SENTINEL, TARGET_TOKEN)
        .replace(STAGING_SENTINEL, STAGING_TOKEN)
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

/// Fold a physical target root behind a wrapper's `target` link to the shared
/// token.
///
/// A Cargo wrapper may place the nested trybuild tree behind a symlink or
/// junction while the macro sees the resolved `CARGO_MANIFEST_DIR`. The
/// diagnostic then names that physical root, which exact root substitution
/// cannot see. Only paths beneath `<effective_root>/tests/trybuild` are
/// folded, using forward slashes like the committed snapshots; relative and
/// unrelated paths, and already-normalized output, are left alone.
pub(crate) fn normalize_effective_target_root(
    input: NormalizerInput<'_>,
    effective_root: Option<&str>,
) -> String {
    let Some(root) = effective_root.filter(|value| !value.trim().is_empty()) else {
        return input.as_ref().to_owned();
    };
    let mut rewritten = input.as_ref().to_owned();
    for spelling in effective_root_spellings(root) {
        if is_workspace_target_root(&spelling) {
            continue;
        }
        rewritten = replace_effective_root_occurrences(rewritten.as_str(), &spelling);
    }
    rewritten
}

/// Whether a root is the normalized `$WORKSPACE/target` token itself.
fn is_workspace_target_root(root: &str) -> bool {
    let trimmed = root.trim_end_matches(['/', '\\']);
    trimmed == TARGET_TOKEN || trimmed == TARGET_TOKEN.replace('/', "\\")
}

/// Spellings of a physical nested root a diagnostic may print, all folding to
/// the forward-slash token the committed snapshots use on every host.
fn effective_root_spellings(root: &str) -> Vec<String> {
    let value = root.trim_end_matches(['/', '\\']);
    let mut spellings = vec![
        value.to_owned(),
        value.replace('\\', "/"),
        value.replace('/', "\\"),
    ];
    spellings.retain(|spelling| !spelling.is_empty());
    spellings.sort_by_key(|spelling| std::cmp::Reverse(spelling.len()));
    spellings.dedup();
    spellings
}

/// Replace physical nested roots that occupy complete path components.
fn replace_effective_root_occurrences(text: &str, candidate: &str) -> String {
    let mut rewritten = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some((start, end, folded)) = next_root_match(text, cursor, candidate) {
        rewritten.push_str(text.get(cursor..start).unwrap_or_default());
        rewritten.push_str(&folded);
        cursor = end;
    }
    rewritten.push_str(text.get(cursor..).unwrap_or_default());
    rewritten
}

/// Find the next physical-root match at or after `cursor`.
fn next_root_match(text: &str, cursor: usize, candidate: &str) -> Option<(usize, usize, String)> {
    let rest = text.get(cursor..)?;
    let start = cursor + rest.find(candidate)?;
    let before = text
        .get(cursor..start)
        .and_then(|prefix| prefix.chars().next_back());
    let after = text.get(start + candidate.len()..)?;
    if before.is_none_or(is_component_boundary_before)
        && let Some(path_end) = staged_path_end(after)
    {
        let tail = after.get(..path_end)?.replace('\\', "/");
        return Some((
            start,
            start + candidate.len() + path_end,
            format!("{TARGET_TOKEN}{tail}"),
        ));
    }
    let skip = rest
        .get(start - cursor..)
        .and_then(|tail| tail.chars().next())
        .map_or(1, char::len_utf8);
    let end = start + skip;
    Some((
        start,
        end,
        text.get(start..end).unwrap_or_default().to_owned(),
    ))
}

/// End of the staged path at the start of `tail`, when it exists.
fn staged_path_end(tail: &str) -> Option<usize> {
    if !has_trybuild_staging_tail(tail) {
        return None;
    }
    Some(
        tail.find(|character: char| {
            character.is_whitespace() || matches!(character, '`' | '"' | '\'' | ')' | ']' | '}')
        })
        .unwrap_or(tail.len()),
    )
}

/// Whether text begins with the trybuild staging tail at a component boundary.
fn has_trybuild_staging_tail(tail: &str) -> bool {
    ["/tests/trybuild", "\\tests\\trybuild"]
        .into_iter()
        .filter_map(|prefix| tail.strip_prefix(prefix))
        .any(|rest| rest.is_empty() || rest.chars().next().is_some_and(is_component_boundary_after))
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
