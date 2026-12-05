# Architectural decision record (ADR) 0029: Windows path shapes in injected working directories

## Status

Accepted.

Date: 2026-11-30.

## Context and problem statement

An injected `EnvSource` can pin a working directory, both to anchor the
implicit project root and to resolve paths the source names.
`MapEnv::with_current_dir` sets it, and `EnvSource::current_dir` reports it. A
relative path the source names — a config-path selector, `XDG_CONFIG_HOME`,
`HOME` or `USERPROFILE` — is then resolved against that directory rather than
the process's, which is what makes an injected load hermetic.

Windows has two path shapes that are neither fully qualified nor plainly
relative, and the two resolvers did not agree on either:

- **Drive-less rooted**: `\config.toml` or `/users/x`. `Path::is_absolute` is
  false and `Path::has_root` is true. Such a path names a location on whichever
  drive is *current*, which is the process's, not the injected directory's.
- **Drive-relative**: `C:config.toml`. Neither absolute nor rooted. Windows
  resolves it against that drive's own current directory, which is process
  state no injected value names.

CodeRabbit raised both while reviewing the injected-working-directory change
(PR #694, review of head `fd22d7f`). Before this decision, derived discovery
kept drive-less rooted paths as written (it accepted `has_root`) and left
drive-relative ones to `Path::join`. Subcommand path discovery applied the same
`has_root` test, so it already refused a drive-relative value — that shape has
no root — but it accepted the drive-less rooted one. A first attempt to anchor
*every* non-absolute path rewrote the `USERPROFILE` fixture `/users/injected`
into `D:/users/injected` and failed the Windows CI leg, so the shapes needed a
decision rather than a patch.

## Decision drivers

- A candidate that escapes the injected directory defeats the purpose of
  injecting one: the test or embedder believes it has closed the load, while a
  value silently consults the process's drive or per-drive directory.
- The two resolvers have different capabilities. Derived discovery can ask the
  source for a working directory and anchor a path to it; subcommand path
  discovery has no such directory and must refuse or accept a value outright.
- Windows expectations must be deterministic on a GitHub runner, where the
  current drive and the `%TEMP%` drive are not guaranteed to match a
  developer's machine.
- Existing Unix behaviour, and the existing behaviour of fully qualified
  Windows paths, must not change.
- Policy selectors, explicit paths, and project roots are caller-supplied and
  must keep their current meaning.

## Options considered

### Option A: Keep every non-absolute path as written

Rejected. It is the behaviour the issue records as defective: a drive-less
rooted selector lands on the process's current drive, and a drive-relative one
is resolved by the operating system against per-drive process state.

### Option B: Reject every non-absolute path in both resolvers

Rejected. It would refuse plain relative paths, which derived discovery is
specified to anchor to the injected directory and which the property suite
relies on. It would also refuse the drive-less rooted shape, which *can* be
anchored safely wherever a working directory exists.

### Option C: Only `is_absolute()` is complete; each resolver applies its own relative rule (accepted)

Adopted. On Windows a path is complete only when `Path::is_absolute()` holds.
Every other shape follows the resolver's existing relative rule:

- **Derived discovery** removes the `has_root()` exemption. A drive-less rooted
  path is joined to the source's working directory, and `Path::join` keeps the
  base's prefix — its drive, UNC share, or verbatim prefix — so the result
  names the injected drive rather than the process's. A drive-relative path is
  detected before the join and dropped through the existing `Option` and
  `dropped` telemetry path.
- **Subcommand path discovery** tightens `named_absolute` and `usable_fallback`
  to `is_absolute()` alone. A drive-less rooted or drive-relative value becomes
  unusable, exactly as a plain relative value already was, and the named ladder
  falls through to its next rung.

| Topic                                 | A: as written | B: reject all | C: `is_absolute` only |
| ------------------------------------- | ------------- | ------------- | --------------------- |
| Drive-less rooted stays injected      | No            | Yes           | Yes                   |
| Drive-relative never read             | No            | Yes           | Yes                   |
| Plain relative still anchored         | Yes           | No            | Yes                   |
| Unix behaviour unchanged              | Yes           | No            | Yes                   |
| No working directory needed to decide | Yes           | Yes           | Yes                   |

*Table 1: Comparison of Windows path-shape policies.*

### Option D: Treat a drive-less rooted path as absolute

Rejected. It reproduces Option A for one shape while making the code claim
something untrue: the path has no drive, so it is not complete.

## Decision outcome / proposed direction

### The completeness rule

A path is complete only when `Path::is_absolute()` returns true. On Windows
that means a `Component::Prefix` followed by a root, so it covers drive, UNC,
and verbatim prefixes. On Unix-likes it is the ordinary absolute test, and the
two extra shapes do not arise.

### Derived discovery

`ConfigDiscovery::anchored` returns a path unchanged only when it is absolute.
It detects a drive-relative path with a portable private predicate — a first
`Component::Prefix` with no root — and returns `None` before asking for the
working directory, so no drive-relative value can be anchored by accident.
Every other incomplete path is joined to the source's working directory.

The prefix inheritance is only as good as the directory it inherits from.
Joining a drive-less rooted path keeps the base's prefix, and a base that is
itself drive-less — `\workspace` rather than `C:\workspace` — has none, so the
result would still resolve on the process's current drive. That result is
refused rather than accepted. A caller who pins an incomplete working directory
therefore gets no drive-less rooted candidates at all, instead of candidates
that silently escape the injected source; pinning a fully qualified directory
is the documented remedy.

The detection is deliberately not the `has_root()` test in reverse.
`has_root()` is true for both a drive-less rooted path and a fully qualified
one, which is why the previous exemption let the first shape through;
inspecting the first component distinguishes "names a prefix without a root"
from both.

No new telemetry label is introduced. A dropped drive-relative selector is
reported through the existing `dropped` selector state, and a dropped base is
simply absent, exactly as a relative base is when the source has no working
directory.

### Subcommand path discovery

`named_absolute` and `usable_fallback` require `is_absolute()`. The ladder is
unchanged: `HOME`, then `USERPROFILE`, then `home_fallback()`, with
`config_dir_fallback()` evaluated independently. A drive-less rooted or
drive-relative `HOME` therefore falls through to `USERPROFILE`, and an
incomplete fallback contributes nothing. This resolver has no working directory
to anchor against, so it cannot offer the derived resolver's prefix
inheritance; refusing is the only behaviour consistent with its existing
treatment of relative values.

### Excluded surfaces

- `resolve_home()` keeps its no-retry rule: `HOME` is chosen over
  `USERPROFILE` when both are non-empty, and incompleteness is judged by the
  anchoring step that follows. A drive-relative `HOME` therefore leaves the
  home rung empty rather than falling through to a fully qualified
  `USERPROFILE`. Subcommand discovery, which tests each named value for
  usability before choosing, does fall through; the two resolvers differ here
  by design, and each is pinned by its own test.
- `XDG_CONFIG_DIRS` default selection, explicit paths, required explicit paths,
  project roots, and `ConfigPathSelector` are unchanged. They are supplied by
  the caller, who decides what they mean; discovery does not reinterpret them.

### Testing

- The shared `MapEnv` fixture reports a fully qualified working directory on
  Windows (`C:\workspace`) and `/workspace` elsewhere, so a drive-less rooted
  expectation has a deterministic drive. The `empty_home_falls_through` case in
  `ortho_config/tests/injected_env_source.rs` was updated deliberately: its
  `/users/injected` value is now expected to carry the injected drive.
- `ortho_config/tests/injected_windows_paths.rs` is a Windows-only matrix
  asserting an exact candidate sequence for each shape: drive-less rooted with
  a drive, another drive, a UNC share and a verbatim prefix; drive-relative on
  the same and another drive; fully qualified drive, UNC and verbatim values
  used as written; and `HOME`/`USERPROFILE` combinations. Two cases load from a
  real fixture: a drive-less rooted selector must reach it, and a
  drive-relative selector must fall back to the defaults.
- `ortho_config/src/subcommand/paths_platform_tests.rs` exercises the
  subcommand resolver on non-Unix targets, including the fall-through cases and
  both fallbacks.

## Goals and non-goals

- Goals:
  - Make every non-absolute path resolve against the injected directory or be
    refused, never against process state.
  - Keep Unix and fully qualified Windows behaviour unchanged.
  - State the Windows expectation for each shape in a test that runs on the
    Windows CI leg.
- Non-goals:
  - Resolving a drive-relative path against the injected directory. Windows
    exposes no API for "the current directory on drive X that an injected
    value names", so there is nothing to resolve against.
  - Changing the treatment of caller-supplied selectors, explicit paths, or
    project roots.
  - Introducing new telemetry labels.

## Migration plan

- The change ships in v0.12.0 and is recorded in the v0.11.0-to-v0.12.0
  migration guide.
- Derived discovery: a drive-less rooted selector, `XDG_CONFIG_HOME`, `HOME`,
  `USERPROFILE`, `APPDATA`, or `LOCALAPPDATA` now carries the injected
  directory's prefix instead of the process's current drive. A drive-relative
  selector is reported as `dropped`.
- Subcommand path discovery: a drive-less rooted or drive-relative home or
  fallback is now unusable and the next rung is consulted. On Unix nothing
  changes, because `/x` is absolute there.
- No consumer code change is required for the defect this record removes: a
  consumer that relied on the old behaviour was reading process state through
  an injected source. A consumer that *needs* a drive-less rooted value to keep
  resolving on a particular drive must now name that drive explicitly. With the
  process on `C:` and an injected directory on `D:`, `\config.toml` changes from
  `C:\config.toml` to `D:\config.toml`; writing `C:\config.toml` keeps the old
  location, and is what the completeness rule asks for anyway.

## Known risks and limitations

- A drive-less rooted path and a fully qualified path on the same drive can
  name the same file, so deduplication depends on the joined spelling rather
  than the input spelling. Discovery has always compared the resolved path, so
  this is not new, but a fixture that mixes the two forms must compare the
  resolved one.
- The Windows matrix cannot run on the Linux development host. Its cases are
  compiled by the cross-target check and executed only by the Windows CI leg; a
  change to them is not locally observable, which is why the literals are
  repeated rather than shared with the Unix helpers.
- `Path::join` keeps the base prefix but does not normalize a drive-less path's
  own `..` components, so `\..\x` still names a location above the injected
  directory's root. This is unchanged from every other rooted join and is not
  specific to the injected case. The exception is a verbatim base (`\\?\C:`),
  where `PathBuf::push` rebuilds the components and drops `.` and `..`; the
  behaviour there follows the verbatim path rather than this rule.
- The subcommand resolver still has no working-directory seam. If a future
  change wants drive-less rooted homes to work there, it needs one; the
  decision above deliberately does not add it.
- A working directory pinned as a *relative* path (`workspace`) anchors plain
  relative values into more relative paths (`workspace/home`), which still
  resolve against the process working directory when opened. The check added
  for drive-less rooted inputs does not cover that case, because the input has
  no root to preserve. Callers must pin a fully qualified path; the rule is
  documented on `MapEnv::with_current_dir`.

## Architectural rationale

The completeness rule is domain policy shared by two adapters with different
capabilities: one can anchor, one can only refuse. Stating the rule once in
prose and applying each adapter's existing relative behaviour keeps
`Path::join`'s own semantics — which already keep a base prefix — as the single
mechanism for prefix inheritance, rather than reimplementing Windows path
resolution. Refusing in the resolver with no working directory keeps its
promise the same in every shape: a candidate is either complete or absent.

## References

- [Issue #699: Windows handling for drive-less rooted and drive-relative paths][issue-699].
- [PR #694: the injected working directory and the review that raised both
  shapes][pr-694].
- [Design document: discovery](../design.md).
- [Developers' guide: injected working directories](../developers-guide.md).
- [v0.11.0 migration guide](../v0-11-0-migration-guide.md).
- [v0.12.0 migration guide](../v0-12-0-migration-guide.md).

[issue-699]: https://github.com/leynos/ortho-config/issues/699
[pr-694]: https://github.com/leynos/ortho-config/pull/694
