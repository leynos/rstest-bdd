# Adopt `cap_std` for the nested-Cargo preparation filesystem access

This ExecPlan is a living document. The sections `Constraints`, `Tolerances`,
`Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Tracking issue: <https://github.com/leynos/rstest-bdd/issues/946>

Lody session:
<https://lody.ai/leynos/sessions/b61d821b-bdc2-41e8-a6de-8ffdca974390>

## Purpose / big picture

`crates/rstest-bdd-harness/src/nested_cargo/preparation/` reaches the
filesystem through `std::fs` on ambient `std::path` values. `AGENTS.md` asks for
`cap_std` / `cap_std::fs_utf8` / `camino` "in place of `std::fs` and
`std::path` for enhanced cross-platform support and capabilities oriented
filesystem access". After this change every filesystem operation in the
preparation module goes through a `cap_std::fs::Dir` capability opened at a
named root (the stamp directory, an artefact profile, an input root), and the
module has exactly one place that deliberately re-anchors ambient authority: a
private helper module that opens those roots and resolves symbolic links the
way the operating system does. Public APIs, the stamp version and grammar, the
gate's decisions and the eviction outcomes stay byte-for-byte the same.

## Requirements traced from the issue

- `AC-1`: `crates/rstest-bdd-harness` depends on `cap-std` (workspace
  dependency) as a normal dependency, not only a dev-dependency.
- `AC-2`: `nested_cargo::preparation` no longer calls `std::fs` outside
  `#[cfg(test)]`.
- `AC-3`: `cargo nextest run -p rstest-bdd-harness --lib --all-features` passes
  unchanged.
- `AC-4`: no stamp-format, digest or eviction-outcome change for equivalent
  inputs. The regressions in `preparation/tests/` and the module-level tests
  stay as they are.

## Constraints

- Public APIs in `nested_cargo::preparation` do not change: `Preparation`, its
  constructors, `input_hash`, `invalidate`, `invalidate_reported`, the
  lifecycle entry points and `cargo_config_inputs*`.
- `std::path` stays where a path is a domain value. The instruction is to stop
  using `std::fs`; `cap_std::fs::Dir` takes native `Path` components, so
  `camino` is not needed in the library and remains a dev-dependency.
- Do not refactor sibling `nested_cargo` modules or trybuild staging.
- Every file stays within the repository's 400-line budget.
- Assertion messages stay diagnostic and state the failed expectation.
- en-GB-oxendict spelling in comments and docs.

## Tolerances

- A capability handle may be opened once per operation; the walk itself
  descends through `Dir::open_dir` rather than re-opening ambient paths.
- `Dir::canonicalize` refuses to resolve an absolute symbolic-link target or to
  climb above its root, so the one helper that needs a canonical identity
  resolves component by component. That helper is the only place allowed to
  re-anchor authority mid-path.
- Windows is a supported CI platform. The identity/discovery code must compile
  and behave without Unix-only assumptions.

## Risks

- Cycle detection in `input_hash` depends on stable directory identity. The
  replacement must reproduce `fs::canonicalize`'s answer, including absolute
  symlink targets and `..` collapse; a weaker identity would either hang on a
  cyclic fixture tree or change the digest.
- `write_stamp` creates the stamp's parent directory. `Dir` cannot create the
  directory it is opened on, so creation needs an explicit ambient
  `create_ambient_dir_all` before the capability is opened.
- `layout.rs` sits exactly on the 400-line budget. The discovery walk will move
  into `layout/walk.rs` if the conversion grows the file.
- Permission, wrong-type and symlink-loop distinctions are asserted by existing
  cases (`artefacts/state/tests.rs`, `stamp/tests.rs`). Mapping capability
  errors must preserve `NotFound`, `NotADirectory` and loop behaviour.

## Progress

- [x] 2026-12-08: branch renamed, Lody session titled, issue comment posted.
- [x] 2026-12-08: ExecPlan written and committed.
- [x] 2026-12-08: `preparation/authority.rs` and its tests written; stamp read,
      stamp write and invalidation converted; `cap-std` moved to a normal
      dependency. Pending compile and gates.
- [x] 2026-12-08: discovery converted to a capability walk in
      `layout/walk.rs`; `artefacts::state::inspect` opens the profile as a
      capability.
- [x] 2026-12-08: `input_hash` walk converted; `input_hash/config.rs` and
      `profiles.rs` use `authority::canonical_path`. No `std::fs` remains
      outside `#[cfg(test)]`.
- [x] 2026-12-08: the walk outgrew the 400-line budget, so the excluded names
      and fixed markers moved to `input_hash/markers.rs`. A regression test
      now pins that `write_stamp` creates a missing stamp directory.
- [x] 2026-12-08: `cargo check -p rstest-bdd-harness --all-features
      --all-targets` passes (exit 0) after fixing the unstable
      `FilesystemLoop` kind, the `Dir::rename` arity and the re-export
      visibility.
- [x] 2026-12-08: ADR-0034 records the capability boundary, its risks and the
      remaining `std::path` predicates.
- [x] 2026-12-08: `make check-fmt` and `make markdownlint` pass.
- [x] 2026-12-08: every standalone fixture lockfile gained the `cap-std` edge
      on `rstest-bdd-harness`; the nextest setup scripts' `cargo fetch
      --locked` is the validation.
- [x] 2026-12-09: `cargo nextest run -p rstest-bdd-harness --lib --all-features
      --no-fail-fast` passes: 301 of 301 tests. The acceptance command is
      unchanged apart from `--no-fail-fast`, which only changes how many
      failures a run reports.
- [x] 2026-12-09: the first `make lint` run stopped at two Clippy findings in
      the new code — `or_fun_call` on `unwrap_or(Path::new("."))` and
      `needless_pass_by_value` on the walk's logical path. Both are fixed, and
      the re-run's Clippy pass compiles `rstest-bdd-harness` without error.
- [x] 2026-12-09: the full workspace Clippy pass finished cleanly in 84m38s
      (`Finished dev profile`), the scoped rustdoc pass in 19m28s with
      `--cfg docsrs -D warnings`, and the scoped Whitaker suite in 38m34s.
      The full `make lint` recipe was stopped during its workspace-wide
      `cargo doc` phase because the host's background limit could not cover
      it; every step that reads the changed crate has a verdict.
- [x] 2026-12-09: first CodeRabbit review raised three findings, all valid and
      fixed: the discovery walk now holds one directory handle per level
      instead of one per listed entry, `canonical_path` preserves a trailing
      separator as a directory requirement, and the plan's verification grep
      pattern uses single backslashes.
- [x] 2026-12-09: the second review raised two more, also valid and fixed: a
      final `.` component (as in `file/.`) requires a directory just as a
      trailing separator does, and a named symlink root now records the same
      path provenance as a named file (reverted after the hosted assessment,
      which showed the change altered the digest; see the 2026-12-10 entry).
      Clippy then required `Option::is_none_or` in place of the new match.
      Re-requested gates: Clippy 6m21s, rustdoc 27m00s, Whitaker 37m31s, all
      clean.
- [x] 2026-12-09: the third review raised three more, all valid and fixed: the
      provenance test's setup now uses the two directories' `Dir` handles (with
      the Unix-only `symlink_contents`, because `Dir::symlink` refuses an
      absolute target and the test needs both links to keep one); `hash_symlink`
      reads the link through the capability that listed it and joins a relative
      target to that same directory's logical path; and `hash_names` is visible
      to the test module, which now drives an unsorted `Vec<OsString>` through
      it so removing the sort changes the digest.
- [x] Milestone 4: the final harness suite passes 304 of 304 on the re-worked
      resolver, `coderabbit review --agent` reports no findings at
      `101b2e87`, and the local `make test` blocker (#1020) is recorded in the
      outcomes below.
- [x] 2026-12-09: rebased onto `3d6f7f80` after #951 and #959 landed. Main's
      ADR 0031 took the number this branch used, so the capability ADR is now
      ADR 0032; main's new `renamed_rstest` and `missing_rstest` fixture
      lockfiles gained the same `cap-std` edge as the seven older fixtures. The
      rebased harness suite runs 294 tests rather than 304, because main's #951
      removed the `replacement` module's cases; all 294 pass. The `cs delta`
      review of the rebased candidate raised three issues in the new code — two
      five-argument walk functions, `canonical_path`'s complexity and nesting,
      and a duplicated absence assertion — repaired by grouping the walk's
      digest state, splitting the resolver into one method per step, and sharing
      the test assertion.
- [x] 2026-12-10: the hosted ExecPlan assessment raised five findings, all
      valid and repaired. The named-symlink provenance added in the second
      review round changed the digest and was reverted: only ordinary named
      files record path provenance, so existing stamps stay valid.
      `canonical_path` now reproduces `std::fs::canonicalize`'s Windows verbatim
      spelling, keeping configuration roots that reach the digest byte-for-byte
      compatible. A root spelled `file/` or `file/.` is resolved as a whole, so
      the operating system's refusal is preserved. The stamp read falls back to
      the authority boundary when the capability refuses an outward link, and
      `authority::metadata` answers for a filesystem root. The same commit gates
      the Unix-only test imports that the two required Windows lanes rejected,
      and splits the component resolver into `authority/resolver.rs` after
      Whitaker's module-length gate rejected the enlarged boundary file; the
      boundary re-exports `canonical_path` and `requires_directory`, so callers
      are unchanged. CodeRabbit's pre-merge property-test warning is answered by
      `authority/prop_tests.rs`, which compares the resolver with
      `std::fs::canonicalize` over generated spellings — pinning the Windows
      spelling too — and checks idempotence; a Windows-only child module
      additionally pins the drive and UNC verbatim spellings directly; the
      absent-directory invalidation path gained its missing case, and the
      contradictory provenance test doc was corrected. On the final round the
      shared Whitaker installer served a cached experimental suite
      (`whitaker-suite-880939d`) instead of the installed released suite and
      reported `bumpy_road_function` in
      `artefacts.rs`, which this branch does not modify; the released-suite
      Lint lane is the authority and passed on the hosted Linux run.
- [x] 2026-12-10: the original-issue assessment raised three more findings,
      all valid and repaired. Recording now carries the profile capability into
      the unit and fingerprint listings, reopening every discovered directory
      relative to the same handle, so a replaced profile cannot mix trees.
      Stamp-directory creation walks the path's components beneath the volume
      capability, creating each missing component in order, instead of calling
      an ambient `create_dir_all`. On Windows the resolver asks
      `GetFinalPathNameByHandleW` for the open handle's normalized final path,
      reproducing the on-disk case and 8.3 long names the component walk cannot;
      `windows-sys` is a Windows-only dependency, and the unsafe calls are
      scoped by one item-level `expect` and SAFETY comments. The property
      strategy now generates paths through the fixture symlink.
- [x] 2026-12-11: the follow-up issue assessment found the first repair round
      introduced three regressions, all valid and repaired. An outward
      fingerprint-record link is read through the authority boundary when the
      store capability refuses it; a unit record in the profile root is listed
      through the profile handle itself instead of an empty relative name; and
      stamp-directory creation now walks components in order, so a missing
      component before `..` is created as `std::fs::create_dir_all` did. The
      record-directory symlink probe asks the listing capability first, falling
      back to the boundary only for an outward target. Each case has a
      regression test.
- [x] 2026-12-11: the next assessment round confirmed the earlier repairs and
      found two deeper defects, both fixed. Creation follows a symlinked
      component to the directory it names and steps `..` from that target, with
      regressions for an absolute link component and `link/../stamp`; outward
      record links are read with `Dir::read_link_contents` through the listing
      capability, and a regression moves the profile after its handle is opened
      and checks the listed tree's link is the one read.
- [ ] Milestone 5: draft PR, review to equilibrium, merge.

## Surprises & discoveries

- `cap_std::fs::Dir::canonicalize` is sandboxed: an absolute symlink target and
  any `..` above the capability root are `escape_attempt` errors. It therefore
  cannot replace `fs::canonicalize` directly.
- `cap_std::fs::MetadataExt` exposes no file identity on stable Windows
  (`volume_serial_number` / `file_index` are nightly-gated), so cycle detection
  cannot key on open handles portably.
- `Dir::open_ambient_dir` enforces a directory on both Unix (`O_DIRECTORY`) and
  Windows (`ERROR_DIRECTORY`), so it maps a regular file to
  `ErrorKind::NotADirectory`, which `artefacts::state::inspect` needs.
- `crates/rstest-bdd-harness/Cargo.toml` already carried `cap-std` and `camino`,
  but only as dev-dependencies.
- `Dir::entries` and `DirEntry::file_type` do not follow symbolic links, which
  is exactly what `std::fs::read_dir` and `DirEntry::file_type` gave the
  discovery walk. `record_directories` needs the opposite (`Path::is_dir`
  followed), so it stats the name through the capability instead.
- `toolchain.rs` and `lifecycle/staged.rs` still ask `Path::is_file` /
  `Path::is_dir` about the compiler and the working directory. They are outside
  the six files this issue names and outside the prepared tree, so the
  conversion stops at the gate's own filesystem access.
- A `cap_std::fs::Dir` refuses to follow a symbolic link whose target escapes
  the capability, so `hash_symlink` cannot ask the linking directory for the
  target's metadata or contents. It resolves the link with
  `authority::canonical_path` and opens the resolved target's parent (for a
  file) or the target itself (for a directory). The first draft used the
  linking capability and would have turned a fixture tree's outward link into
  an escape error.
- `io::ErrorKind::FilesystemLoop` is still unstable (`io_error_more`) on the
  pinned stable toolchain, so the traversal bound reports `io::Error::other`
  with the ELOOP message. `NotADirectory` and `NotFound` are stable and are
  what the callers distinguish.
- `cap_std::fs::Dir::rename` takes `(from, to_dir, to)`; the first draft passed
  two arguments and the compiler caught it.
- `cap_std::fs::Dir::read_link` refuses a target with a root, returning the
  same "outside of the filesystem" error as `canonicalize`. The canonical
  resolver uses `read_link_contents`, which returns the raw target, and decides
  whether to re-anchor at another volume root itself. The absolute-target tests
  caught this.
- The depth-first walk changed `discover_within`'s parameters from owned to
  borrowed, because it no longer moves them into a worklist. Clippy's
  `needless_pass_by_value` caught the stale signatures after the review fix.
- `Dir::metadata` follows a link only while it stays inside the capability, so
  the Cargo-config presence probe and the record-directory scan misread a link
  to an absolute target. `authority::metadata` resolves the path first and
  stats the target's parent; the symlinked-configuration cases caught this.
- `Dir::symlink` refuses an absolute target as an escape attempt, while the
  Unix-only `Dir::symlink_contents` performs the same call without that check.
  The provenance test needs both links to carry the same absolute target, so
  its setup uses the latter through each directory's handle.
- The existing sort cases drive `hash_sorted`, which sorts the paths a test
  hands it before opening anything; removing `hash_names`'s own sort left them
  green. The walk's sort is now tested by handing `hash_names` an unsorted
  `Vec<OsString>` and one directory handle, which fails if the sort disappears.
- The walk now reads a link's contents through the capability that listed it
  and joins a relative target to that same directory's logical path. Resolving
  the target itself still uses `authority::canonical_path`, because an absolute
  or climbing target leaves every handle; the cycle identity likewise stays a
  canonical path, because stable Windows exposes no file identity through a
  capability.
- Main's #951 rewrote the `artefacts` module while this branch converted
  `artefacts/state.rs`; the two changes met at the module boundary but not in
  the same lines, so the rebase kept both. Main's #959 added the
  `renamed_rstest` fixture after the seven lockfiles this branch updated, so
  its lockfile needed the same `cap-std` edge before `cargo fetch --locked`
  accepted it.
- Both main and this branch claimed ADR number 0031. The rebase renumbered
  this branch's record to ADR 0032 and updated the contents index and the
  plan's reference; main's attribute-path ADR keeps 0031.

## Decision log

- The capability root for the stamp is `Preparation::directory`. Reading,
  writing and removal open one `Dir` on it (or on its parent, for creation) and
  operate on the stamp's file name below it.
- The capability root for discovery is each caller-named artefact profile.
  The walk descends with `Dir::open_dir` on entries; `Layout` keeps logical
  (absolute) paths so the recorded names and the existing tests are unchanged.
- `input_hash` keeps a capability per directory it walks. A symbolic link to a
  directory is opened through the OS (the link may point outside the parent),
  which is the single deliberate authority expansion.
- Directory identity for cycle detection is a canonical path produced by
  `authority::canonical_path`, a component-by-component resolver anchored at
  the volume root. This reproduces `fs::canonicalize`, including absolute
  targets and `..`, and keeps the ancestor stack a `Vec<PathBuf>`.
- `cargo_config_inputs`' existence probe opens the containing directory as a
  capability and stats the name through it; `profiles::resolved_stem` uses
  `authority::canonical_path`.

## Outcomes & retrospective

The preparation module now reaches prepared trees only through
`cap_std::fs::Dir` handles. The stamp is read, written and removed relative to
`Preparation::directory`; discovery descends from one capability per profile;
the input hash keeps one capability per directory. The `preparation/authority`
module (the boundary file and its `resolver` child) is the only ambient
boundary, and it re-anchors deliberately for the two operations the operating
system defines: canonical resolution and following a link out of its directory.
Public APIs, the stamp grammar, the fingerprint digest and the admission and
eviction decisions are unchanged.

Evidence at revision `101b2e87`:

- `cargo nextest run -p rstest-bdd-harness --lib --all-features --no-fail-fast`:
  304 of 304 tests passed.
- Clippy: the full workspace pass finished cleanly in 84m38s at `a3a17a10`,
  and the crate-scoped pass with warnings denied succeeded on the final
  revision.
- Rustdoc: the harness crate passed on the final revision with
  `RUSTDOCFLAGS="--cfg docsrs -D warnings"`, after the earlier pass at
  `a3a17a10`.
- Whitaker: the scoped suite for `rstest-bdd-harness` passed on the final
  revision.
- `make check-fmt` and `make markdownlint` (spelling included): passed on the
  final revision. `make lint-python` and the repository's script checks passed
  earlier, and no Python or script input changed afterwards.
- `coderabbit review --agent`: no findings at `101b2e87`.
- The standalone fixture lockfiles pass the nextest setup scripts'
  `cargo fetch --locked` and `fixture_lockfile_alignment.check_alignment`.

The 2026-12-10 hosted assessment repairs reran the gates on the repaired
revision: the harness suite passes 299 of 299, and the scoped Clippy, Whitaker,
rustdoc, format and Markdown gates pass. The five findings and their repairs
are recorded in the progress section above.

The full `make lint` recipe was stopped during its workspace-wide `cargo doc`
phase, and the workspace-wide `make test` was not run, because a loaded host
makes both impractical: the known blocker is issue #1020, where the trybuild
preparation exceeds the local profile's 240-minute period. The required CI
lanes run both on their own runners.

Three discoveries shaped the implementation and are recorded above: the
`read_link` refusal of absolute targets, the `Dir::metadata` follow
restriction, and the unstable `FilesystemLoop` kind. Each was caught by a test
or the compiler rather than by a later reviewer, which is the outcome the
plan's risk list asked for.

## Conformance basis

- `AGENTS.md`, "Rust specific guidance": `cap_std` in place of `std::fs`.
- `AGENTS.md`, "Code style and structure": 400-line files, module comments,
  diagnostic assertion messages, en-GB-oxendict spelling.
- `docs/developers-guide.md` describes the nested-Cargo harness; the new
  capability boundary is documented there.

## Verification plan

1. `cargo nextest run -p rstest-bdd-harness --lib --all-features` after each
   milestone.
2. `make check-fmt`, `make lint`, `make test` before each commit that claims a
   completed milestone; logs under `/tmp` named by action and branch.
3. `coderabbit review --agent` after each major milestone; clear all concerns.
4. Confirm no `std::fs` remains in `preparation/` outside `#[cfg(test)]`
   (`grep -rn 'std::fs\|\bfs::'`).
5. Confirm `git diff` leaves the stamp grammar and recorded-name ordering
   untouched.
