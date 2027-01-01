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
gate's decisions and the eviction outcomes stay byte-for-byte the same, except
for the macOS execute-only-parent limitation recorded under **Recorded macOS
execute-only-parent limitation**.

## Requirements traced from the issue

- `AC-1`: `crates/rstest-bdd-harness` depends on `cap-std` (workspace
  dependency) as a normal dependency, not only a dev-dependency.
- `AC-2`: `nested_cargo::preparation` no longer calls `std::fs` outside
  `#[cfg(test)]`.
- `AC-3`: `cargo nextest run -p rstest-bdd-harness --lib --all-features` passes
  unchanged.
- `AC-4`: no stamp-format, digest or eviction-outcome change for equivalent
  inputs, with one recorded platform limitation forced by cap-std's macOS
  implementation (see **Recorded macOS execute-only-parent limitation**). The
  regressions in `preparation/tests/` and the module-level tests stay as they
  are.

### Recorded macOS execute-only-parent limitation

cap-primitives 4.0.3 opens ambient and child directories with `O_PATH` only
where the platform provides it (Linux, FreeBSD and others). On macOS it opens
them for reading (`O_RDONLY | O_DIRECTORY`), so opening a named root's parent
needs read permission on that parent, where the `std::fs` baseline needed only
search permission. A searchable but unreadable parent (`--x`) therefore fails
with `PermissionDenied` on macOS even when the named file is readable. Linux
preserves the baseline behaviour through `O_PATH`, pinned by
`input_hash::link_tests::a_named_file_in_an_execute_only_parent_still_hashes`,
and Windows opens directories through handles with
`FILE_FLAG_BACKUP_SEMANTICS`. Preserving the macOS behaviour would need a
macOS-only raw `open` with `O_SEARCH`/`O_EXEC` outside cap-std, which needs
unsafe platform flags this Linux host cannot compile or test. The requirement
is therefore reconciled by accepting and documenting the macOS narrowing rather
than shipping unverified platform code; macOS is not a CI lane here and the
case has not been verified on a macOS host. ADR 0043 records the limitation.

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
  climb above its root, so the one helper that resolves a rooted or absolute
  link target does so component by component. That helper is the only place
  allowed to re-anchor authority mid-path; relative target resolution stays
  inside the listing capability and climbs only with `Dir::open_parent_dir`.
  The shared `link_target` resolver serves both the input hash and fingerprint
  record inspection, and a Windows root-relative target is anchored at the
  volume root read from the open directory handle.
- Windows is a supported CI platform. The identity/discovery code must compile
  and behave without Unix-only assumptions.

## Risks

- Cycle detection in `input_hash` depends on stable directory identity. The
  cycle identity is taken from the open directory handle (device/inode on Unix,
  volume/file index on Windows) and only falls back to a canonical path where
  no handle identity exists. A weaker identity would either hang on a cyclic
  fixture tree or change the digest. Rooted and absolute link targets still
  reproduce `fs::canonicalize`'s answer, including `..` collapse; relative
  targets are resolved from the listing handle so a replaced path cannot
  substitute another tree.
- `write_stamp` creates the stamp's parent directory. `Dir` cannot create the
  directory it is opened on, so creation walks the path's components beneath
  the volume capability (`authority/create.rs`, re-exported as
  `authority::create_dir_all`), opening or creating each component through the
  handle reached so far; no ambient `create_dir_all` names the path.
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
- [x] 2026-12-08: ADR-0039 records the capability boundary, its risks and the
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
- [x] 2026-12-11: the next round found the relative-target base wrong (the link
      path rather than the store) and the probe unresolved against a moved
      profile. Relative targets now resolve through the profile handle from the
      store's position, so a link and target inside the profile stay bound to
      the listed tree; a relative target that escapes the profile is refused
      rather than resolved from the logical path. Regressions cover a stable
      relative link, a relative link after profile replacement, and the
      fail-safe escape.
- [x] 2026-12-13: rebased onto `a9b9ae45`, which carries the merged #1043
      fixture-graph cache and six further `main` commits. The replay was clean:
      all 13 branch commits reapply unchanged (`range-diff` reports every pair
      `=`), the only overlapping paths are `Cargo.lock`, `docs/contents.md` and
      `docs/developers-guide.md`, and both documentation files compose without
      loss. The capability ADR is 0039 on the current base (it was 0038 here,
      above the range `main` had then claimed, 0033--0037). `main` touched
      `rstest-bdd-harness/src/localization.rs` only, a different harness
      module. The root lockfile keeps main's resolution plus this branch's one
      `windows-sys` edge; every standalone fixture lockfile still validates
      with `cargo metadata --locked`.
- [x] 2026-12-13: the rebased head passes `make check-fmt`, `make lint` (Clippy,
      rustdoc, Whitaker and the Python and script steps) and `make typecheck`
      in full. `make test` reached the `prepare-nested-fixtures` pre-pass and
      prepared six of the seven families, including `trybuild_macros` (4,590 s)
      and the GPUI `macro_compile` (1,467 s), before
      `rstest-bdd-harness-tokio::macro_compile` expired. The cause is not this
      change: the `nested cargo exceeded its 1500 s wall-clock bound` failure
      comes from `PREPARATION_COMMAND_TIMEOUT`, which is byte-identical on
      `main` and this branch, and the shared admission queue held over a hundred
      requests at a host load average near 40 on six cores throughout — the
      exact condition its own documentation is sized for. The hosted lanes run
      the preparation on their own runners, where the same test took 31 s. The
      local run is recorded here as an environment bound, not as a candidate
      defect.
- [x] 2026-12-13: the seventh assessment round found two real defects, both
      repaired by anchoring record-link resolution at the listing store handle
      rather than a logical path. The first was a behaviour change: the
      previous head refused any relative target above the profile with
      `PermissionDenied`, while the baseline followed a stable outward link. The
      second was that resolution reconstructed the store position from the
      caller's logical spelling, so a store moved within the profile with a
      replacement left behind could read the wrong tree. `authority::handle_path`
      now reports the absolute path of an open directory (the `/proc` descriptor
      path on Unix; the existing Windows handle query, which the branch already
      used for 8.3 names). `records::open_link_target` resolves a link target
      from that path, so an outward or climbing target stays bound to the tree
      that was listed and a stable one is read as the baseline read it. The
      refusal test, whose premise was wrong, is replaced by
      `an_outward_record_link_above_the_profile_is_read`; a new
      `a_moved_store_resolves_its_relative_link_from_the_handle` pins the store
      identity. The head passes the harness suite (328 of 328), Clippy,
      `make check-fmt`, a per-file CodeScene 10.0, and `cs delta a9b9ae45` clear.
- [x] 2026-12-13: the eighth round rejected that fix on three counts, all valid,
      and the design changed to satisfy AC-2 rather than work around it. (1)
      Reading an open directory's path from `/proc/self/fd` called `std::fs` in
      production code; (2) `/proc` is Linux-only, so every other Unix target
      would have failed even for absolute links; (3) a link to a missing path or
      a regular file propagated an error instead of being skipped as
      `Path::is_dir` skipped it. The `handle_path` idea is removed. Record links
      are now resolved through `authority::resolve_outward`, which reuses the
      capability-only `canonical_path` resolver and the module's existing
      `std::path::absolute`, never `std::fs`. An absolute target is resolved
      from itself; a relative target is resolved from the store's logical path,
      but only after `same_directory` confirms that path still denotes the
      opened handle (device and inode on Unix, volume serial and file index on
      Windows), so a replaced store is refused rather than read. A relative
      target under a replaced profile, which no portable check can tie to the
      moved tree, now fails safe: its link is omitted and the replacement is
      never read. `outward_record_links_that_are_not_directories_are_skipped`,
      `an_outward_record_link_above_the_profile_is_read`,
      `a_moved_store_resolves_its_relative_link_from_the_handle` and
      `a_relative_record_link_after_replacement_never_reads_the_replacement`
      cover the cases. The head passes the harness suite (329 of 329), Clippy,
      `make check-fmt`, and per-file CodeScene 10.0.
- [x] 2026-12-14: the ninth round found that the fix still used ambient access:
      `Path::is_dir` on the probe, which reopens a path, and a check-then-reopen
      race in the store binding. With AC-2 barring `std::fs` and `/proc`, no
      portable capability-only method can bind a *relative* outward target to an
      opened handle, so the design stops trying. An absolute outward target is
      opened and probed at the authority boundary, whose metadata is
      capability-based (`authority::metadata`); a relative outward target is
      skipped. That is the assessment's sanctioned fail-safe (omit rather than
      read a replacement), and it matches `Path::is_dir`'s answer for every
      non-directory outcome. Every `is_dir` left in the changed code is on
      `cap_std` metadata or `FileType`, never a path. Tests:
      `an_absolute_outward_record_link_above_the_profile_is_read`,
      `a_relative_outward_record_link_is_skipped`,
      `a_moved_store_never_reads_the_replacement`,
      `a_relative_record_link_after_replacement_never_reads_the_replacement`
      and `outward_record_links_that_are_not_directories_are_skipped`. The head
      passes the harness suite (329 of 329), Clippy, `make check-fmt`, and
      per-file CodeScene 10.0.
- [x] 2026-12-14: the tenth round found the two remaining ambient probes
      (`toolchain::probe_directory` and `lifecycle/staged.rs`) and asked for the
      stable in-profile relative link to be restored. `authority::is_dir` now
      backs both probes with capability metadata. Relative outward targets are
      resolved through the *profile handle* the discovery walk holds, not the
      store's logical path, so a stable `.fingerprint/unit -> ../shared-records`
      link records as the baseline did without reopening a path a replacement
      could occupy. Only a relative target that escapes the profile is skipped;
      that single divergence from `Path::is_dir` is recorded in ADR 0039 and in
      the `resolve_link` documentation. Tests read the stable in-profile link,
      skip the escaping one, and assert the replacement profile never
      contributes. The head passes the harness suite (329 of 329), Clippy,
      `make check-fmt`, and per-file CodeScene 10.0.
- [x] 2026-12-14: the eleventh round asked for the remaining ambient file
      probe, a race-free store binding, and a real-directory test for the
      recorded exception. `authority::is_file` now backs the `beside_cargo`
      check (capability metadata, `false` on error). A race-free, capability-only
      binding of a *relative* outward target does not exist on a portable target
      without reopening a path, which AC-2 forbids and `/proc` cannot supply off
      Linux, so every relative outward target is skipped and the exception is
      recorded in ADR 0039 as the one departure from `Path::is_dir`. The
      exception test now uses a real directory holding a record, not a file.
      The head passes the harness suite (328 of 328), Clippy, `make check-fmt`,
      and per-file CodeScene 10.0.
- [x] 2026-12-14: the hosted Windows lanes caught a defect the Linux gates
      cannot:
      `use std::path::Path` in `per_unit_records.rs` is used only by `#[cfg(unix)]`
      helpers, so it was an unused import on Windows, where the strict profile's
      `-D warnings` fails the build. The import is now `#[cfg(unix)]`. The
      Windows-target cross-check of the crate (`cargo check --target
      x86_64-pc-windows-msvc --all-features --all-targets`) reports no unused
      imports, and the strict `RUSTFLAGS=-D warnings` cross-check is clean.
- [x] 2026-12-14: the next hosted Windows run, past the unused-import fix,
      failed one behavioural test: `input_hash::tests::a_root_spelled_as_a_
      directory_refuses_a_file` asserted the Unix refusal (`NotADirectory` for
      `file/` and `file/.`) on every platform. Hosted Windows reports
      `NotADirectory` (code 267) for `file/`, so that spelling is refused on
      both platforms; only `file/.` differs, because Win32 cancels a final `.`
      lexically and hashes the file, as the base's `symlink_metadata` on the raw
      spelling did. The test now asserts the `file/` refusal on both platforms
      and, for `file/.`, the refusal on Unix and a successful hash on Windows.
      Verified with the Linux `input_hash` tests (22 of 22) and the hosted
      Windows lanes. A later hosted Windows run showed `file/.` hashes to a
      *different* digest than plain `file`, because a named root records its full
      spelling as provenance; the test now asserts only that the hash succeeds
      there, which is what the base did.
- [x] 2026-12-17: rebased onto `e2ccaa57b` (main after #961, the Mermaid
      and sccache CI fixes, and #1082). Conflicts were confined to
      `preparation/input_hash.rs` and `docs/developers-guide.md` while replaying
      the capability adoption, and to `toolchain.rs` while replaying the final
      repair. The resolution kept #961's module exports and compiler selection,
      and routed its new ambient probes (`toolchain/selection.rs` sibling
      compiler check and `toolchain/selection/config.rs` configuration read)
      through `authority::is_file` and `authority::read_to_string`. All
      lockfiles keep main's resolution plus this branch's `cap-std` and
      `windows-sys` edges, and validate offline with `cargo metadata --locked`
      except `published-gpui-e2e`, whose patch root is staged by its test
      script. Documentation updated for the `selection.rs` split and the
      authority predicates; the capability ADR is ADR 0039 on this base.
- [x] 2026-12-17: rebased again onto `af6715013` (main's #1088, which gates
      harness test support and `cargo_metadata` behind the `test-support`
      feature). Conflicts were confined to the capability adoption's first
      commit (`crates/rstest-bdd-harness/Cargo.toml`,
      `preparation/input_hash.rs`, `docs/developers-guide.md`), the commit
      adding the `cap-std` edge to the new fixture lockfiles, and all ten
      fixture lockfiles. The resolution kept main's feature gating and pruned
      lockfiles, adding this branch's `cap-std` and `windows-sys` edges;
      `input_hash.rs` keeps `cargo_config_inputs_from_with` behind
      `test-support` and `effective_cargo_configs_from_with` unconditional. The
      capability developers'-guide section now follows main's new "Harness
      test-support modules" section. The previous local `make test` run at
      `5672dccde` (preparation 4 of 7 families passed) was stopped when main
      advanced and the candidate was rebased; gates on the new head are run
      below.
- [x] 2026-12-17: at `b3fc11566`, `make check-fmt`, `make markdownlint`
      (spelling included), `make typecheck`, `make lint` (Clippy, rustdoc,
      Whitaker, Python and script checks), and `cargo check -p
      rstest-bdd-harness --no-default-features` pass. The root lockfile and the
      nine fixture lockfiles whose patch root is not staged by a test script
      pass `cargo metadata --offline --locked`. `make test` and hosted CI are
      pending on this head.
- [x] 2026-12-17: a hosted assessment found that a relative input link's target
      was resolved from the listing directory's logical path, so a directory
      renamed and replaced after its handle was opened could hash the
      replacement's target, and asked for target resolution inside the listing
      capability with a replacement regression. `authority::directory_identity`
      now takes the cycle identity from the open handle (Unix device/inode,
      Windows volume/file index via `GetFileInformationByHandle`), and
      `input_hash::walk::target` resolves a relative link target through
      handles from the listing capability, climbing with
      `authority::open_parent_dir`; rooted and absolute targets still go
      through the authority boundary. `input_hash/link_tests.rs` covers
      replacement after the handle is opened (relative, climbing, chain and
      cycle), a dangling relative link, a relative loop and a trailing
      separator. The same assessment's macOS execute-only-parent finding is
      reconciled in ADR 0039 and the developers' guide as a recorded platform
      limitation, with a Linux `O_PATH` test pinning the preserved behaviour.
- [x] 2026-12-18: rebased onto `9eceb8d0e` (`origin/main` after #1089's
      callable-scenario emission and #1113's toolchain schedule move). Only
      `docs/contents.md` conflicted: both ADRs' lines are kept, and main's new
      ADR 0039 for callable emission forced our capability ADR to 0040 (later
      renumbered to 0042 on the 2026-12-19 rebase onto `47e549a4a`, after
      main's ADR 0040 public-API surface gate and ADR 0041 typed
      harness-context extractors landed). A follow-up commit renames the file
      to `docs/adrs/adr-0042-capability-scoped-preparation-filesystem-access.md`
      and updates the contents index, the developers' guide, the code doc
      comments and this plan's current references. On `c5d5055e0`,
      `make check-fmt`, `make markdownlint` (spelling included), `make
      typecheck`, `make lint` (Clippy, rustdoc, Whitaker, Python and script
      checks) and the harness library suite (408 passed) pass. `make test
      DEEP_QUEUE_PREPARE=1` reached `prepare-nested-fixtures` and failed only
      in the `trybuild_macros` preparation, where the nested build hit the
      harness's 1500 s `PREPARATION_COMMAND_TIMEOUT` with roughly 300 compile
      requests queued (the host-bound failure main's issue-1020 plan records);
      the three preparations before it passed.
- [x] 2026-12-18: the round-18 assessment raised two findings, both valid and
      repaired. (1) A Windows root-relative symbolic-link target (`\data\file`)
      reached inside a link chain was queued as a `\` component beneath the
      current capability instead of re-anchoring at the link's volume root.
      `authority::volume_root` reads the root of the volume holding an open
      directory handle through `GetFinalPathNameByHandleW` (DOS normalized,
      DOS opened, then GUID spellings), and both the shared resolver and
      `authority::Resolver::follow` re-anchor a Windows root-relative target
      there without reopening a logical path. The resolver moved to the shared
      `preparation::link_target` module, so input hashing and record inspection
      use one handle-bound implementation; `authority/resolver/paths.rs` keeps
      the component spelling helpers within the line budget.
      `input_hash/windows_link_tests.rs` installs nested root-relative file and
      directory chains, verifies the stored target is root-relative, and
      compares the digest with a test-local copy of the baseline `std::fs`
      walk; it also compares a Windows `file/.` root with the baseline digest
      for the same spelling. `authority/resolver/windows_tests.rs` pins
      `volume_root` against `std::fs::canonicalize`. (2) The recorded
      relative-outward-record-link exception was reassessed: the shared
      resolver climbs `..` from the store handle through
      `authority::open_parent_dir` and enters components below the handle
      reached, so relative and escaping record links are recorded as the
      baseline recorded them without reopening a replaceable path. The
      exception is removed from ADR 0042 and this plan, and
      `per_unit_records.rs` now asserts relative links record their targets,
      a replaced profile still reads the listed tree's link, and relative and
      absolute non-directory targets are skipped. On the repaired tree (parent
      `d20b2f8ae`), `make check-fmt`, `make markdownlint` (spelling included),
      `make typecheck`, `make lint` (Clippy, rustdoc, Whitaker, Python and
      script checks) and `make test DEEP_QUEUE_PREPARE=1` all pass. `make test`
      ran all seven nested fixture preparations (7 passed), 3550 workspace
      tests, the doctests, the `rstest-bdd --no-default-features` preparation
      and 1191-test leg, the fixture-lockfile checks and 724 pytest tests. The
      harness library suite passed 408 tests, and a Windows cross-target check
      of the harness with `-D warnings` passed; the Windows-only tests compile
      there but do not execute on this Linux host.
- [x] 2026-12-19: the round-20 assessment confirmed both round-19 repairs and
      raised one compatibility finding, valid and repaired. Creation walked
      components one at a time without carrying the symbolic-link traversal
      count, so a path with 41 `link -> .` components created its final
      directory where the baseline `std::fs::create_dir_all` returns `ELOOP`.
      `Creation` now carries a count seeded into the shared
      `preparation::link_target` resolver, and `authority::canonical_path_counting`
      continues that count through an absolute link target; the shared
      `resolve_counting` entry point keeps the existing `resolve` callers
      starting from zero. The Linux regression
      `creation_preserves_the_baseline_link_traversal_limit` compares baseline
      and capability creation for 40/41 `link -> .` components and 13/14
      three-hop link chains, confirming both agree on each side of the bound.
      ADR 0042, the developers' guide and this plan are reconciled.
- [x] 2026-12-19: the round-19 assessment confirmed both round-18 repairs and
      raised two capability-binding findings, both valid and repaired. (1)
      `read_stamp_file` resolved an outward stamp link by reopening the logical
      stamp path through `authority::read_to_string`; it now reads the target
      through the opened stamp-directory handle and resolves it with
      `preparation::link_target`, and an ordinary entry keeps its original
      permission refusal. (2) Stamp-directory `Creation::follow` and
      `Creation::ascend` reopened logical paths after earlier steps used a
      capability; creation now follows a link from the held handle with the
      shared resolver and ascends through `authority::open_parent_dir`, while
      preserving ordered `..` semantics. Regressions open a directory handle,
      rename and replace the logical directory, and check the listed tree is
      the one read: `an_outward_stamp_link_is_resolved_from_the_opened_directory`,
      `creation_follows_a_relative_link_from_the_opened_directory` and
      `creation_ascends_from_the_opened_directory`. ADR 0042, the developers'
      guide and this plan are reconciled. On the repaired tree (parent
      `f9c07e796`), `make check-fmt`, `make markdownlint` (spelling included),
      `make typecheck`, `make lint` (Clippy, rustdoc, Whitaker, Python and
      script checks) and `make test DEEP_QUEUE_PREPARE=1` pass: 7 nested
      fixture preparations, 3553 workspace tests, the doctests, the no-default
      preparation and 1191-test leg, fixture-lockfile checks and 724 pytest
      tests. The harness library suite passes 411 tests. The Windows
      cross-target check with `-D warnings` passes after gating the Unix-only
      test imports and helper for Windows; those `cfg` gates do not alter the
      Linux compiled source.
- [x] 2026-12-29: rebased onto `47e549a4a` (`origin/main` after #1111, #1084,
      #886 and the subsequent dependency and CI updates). Two conflicts were
      resolved. `docs/contents.md` conflicted in the first commit and again in
      the renumbering commit: main's ADR 0040 (public-API surface gate) and ADR
      0041 (typed harness-context extractors) are kept, and this branch's
      capability ADR moves from 0040 to 0042 with its file renamed to
      `docs/adrs/adr-0042-capability-scoped-preparation-filesystem-access.md`
      and every current reference updated. The plan conflicted while replaying
      the round-18 commit: the exception-removal side is kept, as the round-18
      repair removed the relative-outward record-link exception. `Cargo.lock`
      merged cleanly with main's updates, retaining this branch's `cap-std` and
      `windows-sys` edges and the standalone fixture lockfiles. `git range-diff`
      shows only the expected ADR renumbering difference in the two affected
      commits; the remaining commits replay unchanged. The shared
      `preparation::link_target` resolver outgrew the 400-line budget when
      the round-20 traversal count was threaded through it, so its small
      handle-relative helpers move to `link_target/parts.rs`; both files stay
      one resolver.
      On the rebased head `d84efb621`, `make check-fmt`, `make markdownlint`
      (spelling included), `make typecheck`, `make lint` (Clippy, rustdoc,
      Whitaker, Python and script checks) and `make test
      DEEP_QUEUE_PREPARE=1` pass: 7 nested fixture preparations, 4093
      workspace tests, 1259 no-default-feature tests, 3 doctests, the
      fixture-lockfile checks and 1033 pytest tests. The first `make test`
      attempt hit the harness's 1500-second preparation bound under a deep
      compile queue (issue #1020) and the retry passed after the queue
      cleared. Hosted CI run 52660981212 covers this head after an empty
      commit (round-21 assessment ID `rstest-bdd-946-plan-21`).
- [x] 2026-12-30: round-21 assessment (`rstest-bdd-946-plan-21`,
      `rstest-bdd-946-issue-21`) found two items, both repaired. CodeScene
      failed on `assert_creation_matches_baseline` having five arguments; the
      case now travels as a `LinkChain` struct. The traversal-bound refusal
      lost the platform error: `authority::loop_error` now returns
      `rustix::io::Errno::LOOP` on Unix (`ELOOP`, raw code 40 on Linux) and
      `ERROR_CANT_RESOLVE_FILENAME` on Windows, with the conventional `Other`
      message only on targets that have neither. The link-loop and creation
      regressions compare `raw_os_error`, kind and message with the
      `std::fs` baseline. `rustix` joins the harness's Unix dependencies, so
      the workspace and standalone fixture lockfiles gained that edge. The
      Linux creation limit regression, the authority loop test and the input
      hash loop test pass; the Windows cross-target check with `-D warnings`
      passes.
- [x] 2026-12-30: round-22 assessment (`rstest-bdd-946-plan-22`,
      `rstest-bdd-946-issue-22`) found two items, both repaired. Creation mapped
      a dangling symbolic link to `NotFound`, while the baseline
      `std::fs::create_dir_all` returns `AlreadyExists` with the operating
      system's `EEXIST` for both a final `link` and an intermediate
      `link/stamp`; `authority/create.rs` now classifies a final link as the
      baseline's `mkdir` followed by `is_dir` does (success only when the link
      resolves to an existing directory; otherwise `AlreadyExists`, including
      a loop and a link to a file) and maps a dangling link in an
      intermediate position to `authority::exists_error`. A file or link to a
      file in an intermediate position reports `authority::not_a_directory`
      (`ENOTDIR` from `rustix::io::Errno::NOTDIR` on Unix,
      `ERROR_DIRECTORY` on Windows). The creation code moves to
      `authority/create.rs` and its tests to `authority/create/tests.rs` and
      `authority/create/refusal_tests.rs` to stay within the file budget. The
      Linux regressions `create_dir_all_refuses_a_dangling_link_as_the_baseline`
      and `create_dir_all_matches_baseline_refusals_for_non_directories`
      compare the kind, raw code and message of every refusal with the
      `std::fs` baseline. The stale risk and surprise statements above now
      describe the handle-bound creation walk and the relative-link
      `link_target` resolution.
- [x] 2026-12-30: round-23 assessment (`rstest-bdd-946-plan-23`) found one
      remaining error-compatibility defect: a link target spelled `file/` or
      `file/.` was refused by `link_target` with a synthetic
      `io::ErrorKind::NotADirectory` carrying no raw code, while the baseline
      reports the platform's `ENOTDIR` (raw code 20 on Linux). `link_target`
      now returns `authority::not_a_directory`, the same platform error the
      creation walk uses, and `create_dir_all_matches_baseline_refusals_for_non_directories`
      gained the intermediate link-target cases `file/` and `file/.`, comparing
      kind, raw code and message with `std::fs::create_dir_all`.
- [x] 2026-12-30: round-24 assessment (`rstest-bdd-946-plan-24`) found one
      remaining error-compatibility defect: an outward stamp link that names a
      directory was refused by `stamp/file.rs` with a synthetic
      `io::ErrorKind::IsADirectory` carrying no raw code, while the baseline
      `std::fs::read_to_string` reports the platform's `EISDIR` (raw code 21 on
      Linux), and the difference changed the `Admission::Unreadable` text and
      the gate diagnostic. `stamp/file.rs` now returns
      `authority::is_a_directory`, and the Linux regressions
      `an_outward_stamp_link_to_a_directory_matches_the_baseline_refusal` and
      `an_outward_stamp_link_to_a_directory_keeps_the_baseline_diagnostic`
      compare the read error, admission text and gate refusal with
      `std::fs::read_to_string`.
- [x] 2026-12-30: round-25 assessment (`rstest-bdd-946-plan-25`) found one
      remaining compatibility defect: returning `is_a_directory` whenever the
      resolved target was a directory ignored the permission refusal. Linux
      opens a directory capability with `O_PATH`, which needs only search
      permission on the parent, so an unreadable directory resolved to a handle
      and reported `EISDIR` where `std::fs::read_to_string` reports `EACCES`.
      `read_link_target` now reads `.` through the directory handle the
      resolver opened, so the operating-system refusal matches the baseline;
      the Linux regressions
      `an_outward_stamp_link_to_an_unreadable_directory_matches_the_baseline_refusal`
      and `an_outward_stamp_link_to_a_directory_keeps_the_baseline_diagnostic`
      cover an unreadable target whose mode is verified to deny read, and
      `authority::is_a_directory` was removed.
- [x] 2026-12-30: round-26 assessment (`rstest-bdd-946-plan-26`) found one
      remaining compatibility defect: reading `.` through the directory handle
      needs search permission, so a readable but non-searchable directory
      (`0444`) reported `EACCES` where `std::fs::read_to_string` opens the
      directory for reading and reports `EISDIR`. `link_target::resolve_named`
      now returns a directory as its name below the open parent instead of
      opening it as a search-only capability, and `stamp/file.rs` reads that
      name so the open matches the baseline for readable, non-searchable and
      unreadable directories. The Linux regressions in `stamp/dir_tests.rs`
      cover all three modes, each proving the permission mode is enforced
      before comparing, and
      `an_outward_stamp_link_to_a_directory_keeps_the_baseline_diagnostic` now
      uses the non-searchable mode so the public diagnostic pins the `EISDIR`
      case.
- [x] 2026-12-30: round-27 assessment (`rstest-bdd-946-plan-27`,
      `rstest-bdd-946-issue-27`) found one remaining compatibility defect and
      one test gap, both repaired. A link target ending in a `.` component
      requires search permission on the directory it follows, so a readable
      but non-searchable directory spelled `stamp/.` is `EACCES` while `stamp`
      is `EISDIR`; `link_target` now records the final `.` before
      `Path::components` drops it and, for a named read, asks the directory
      handle for its `.` metadata to enforce search without reopening a
      replaceable logical path. A rooted named target ending in `.` walks from
      its volume root through the same handle-bound walk so a link chain keeps
      the check. The policy decisions move to `link_target/policy.rs` and
      `resolve_from_root` to `link_target/parts.rs` to stay within the file
      budget. The Linux regression
      `a_stamp_link_to_a_directory_matches_the_baseline_refusal` now
      parameterizes the five directory cases (`readable_directory`,
      `unreadable_directory`, `non_searchable_directory`, relative
      `../shared/stamp/.` as `relative_dot`, and its absolute spelling as
      `absolute_dot`) to avoid the duplicated test bodies CodeScene flagged;
      both dot cases expect `EACCES` at mode `0444` against
      `std::fs::read_to_string`, and the three separate baseline tests from
      round 26 are folded into this regression.
      `an_outward_stamp_link_ending_in_dot_keeps_the_baseline_diagnostic`
      checks the `Admission::Unreadable` text and gate refusal. Both diagnostic
      tests now prove mode `0444` is enforced by matching `PermissionDenied`
      on a missing name beneath the directory instead of treating any probe
      failure as denial. The targeted `dir_tests` and `unreadable` cases pass.
- [x] 2026-12-30: round-28 assessment (`rstest-bdd-946-plan-28`,
      `rstest-bdd-946-issue-28`) found one remaining correctness defect: the
      final-dot check ran through the opened directory handle but returned the
      directory's name below its parent, which `stamp/file.rs` read separately,
      so a process replacing the checked directory with a regular file between
      the two could have its contents accepted as a stamp; the baseline path
      ending in `/.` requires a directory and cannot read that file.
      `link_target::finish_directory` now answers a named target ending in `.`
      with the opened directory handle, so the read of `.` comes from the
      directory that was checked; the Linux regression
      `a_directory_stamp_target_stays_bound_to_its_directory_through_the_read`
      replaces the directory with a regular file holding a stamp after the
      check and confirms the opened handle still refuses it while the baseline
      refuses the replacement file too. The targeted `dir_tests`, `unreadable`
      and new replacement cases pass. (Round-29 corrected the first version of
      that regression: replacing the target before calling the reader meant
      the previous implementation also refused it, so the test did not reach
      the race.)
- [x] 2026-12-30: round-29 assessment (`rstest-bdd-946-plan-29`,
      `rstest-bdd-946-issue-29`) found one remaining correctness defect and a
      regression gap. A target ending in a trailing separator was still
      returned as a name below its parent and read separately, so a regular
      file replacing the directory between the check and the read could be
      accepted as a stamp; the baseline `stamp/` path requires a directory.
      `link_target::Target::Entry` now records whether the spelling required a
      directory, and `stamp/file.rs` opens such a name with the separator still
      attached, so a replacement file is refused with `ENOTDIR` while the
      baseline's `EISDIR`/`EACCES` permission distinction is kept. The
      parameterized baseline regression gained `readable_directory_separator`,
      `relative_separator`, `absolute_separator` and
      `relative_unreadable_separator`; both race regressions in `stamp/tests.rs`
      now use `matching_stamp_within_after_resolve` so the directory is
      replaced between resolution and the read, and both were confirmed to
      fail against the previous implementation. The targeted cases pass.
- [x] 2026-12-31: round-30 assessment (`rstest-bdd-946-plan-30`,
      `rstest-bdd-946-issue-30`) found the Windows absolute-target path dropped
      the directory requirement: `resolve_rooted` canonicalized the target and
      `named_rooted` returned `requires_directory: false`. The authority
      resolver now has `canonical_path_requiring_directory`, which reports
      whether the path or its final link target ended in a separator, and
      `named_rooted` carries it into the named entry so the Windows read keeps
      the requirement. The doc comments in `stamp/file.rs` and
      `link_target.rs` now state that a readable directory whose mode denies
      search fails with `EISDIR`, while an unreadable one fails with `EACCES`.
      The Windows regression
      `a_directory_stamp_target_retains_its_requirement_through_the_windows_read`
      verifies the stored absolute link target retains its trailing separator,
      replaces the resolved directory with a regular file between resolution
      and the read, and confirms both the capability and
      `std::fs::read_to_string` refuse the replacement.
      `matching_stamp_within_after_resolve` is now compiled for all test
      targets so the Windows case can use it, while `matching_stamp_within`
      stays Unix-only.
- [x] 2026-12-31: rebase onto `4ba7d0610` (`#1060` added ADR 0042 for public
      API documentation examples and changed `docs/contents.md` and
      `docs/developers-guide.md`). The branch's capability ADR is renumbered to
      ADR 0043, `docs/adrs/adr-0043-capability-scoped-preparation-filesystem-access.md`;
      current references in `docs/contents.md`, the developers' guide, the
      harness doc comments and this plan's current sections were updated, and
      the historical renumber entries and rebase records in this plan keep the
      base-relative numbering they describe. The pre-renumber adoption
      commits now carry the ADR under its original temporary path
      `adr-0039-…` and the renumber commit moves it directly to 0043, so the
      file is created once after the merge and never collides with main's
      ADR 0042. `docs/contents.md` keeps main's ADR 0042 entry next to the
      capability entry; `docs/developers-guide.md` merged cleanly with main's
      additions. `git diff --check` is clean, `make check-fmt` and
      `make markdownlint` pass, and `scripts/check_doc_examples.py` passes on
      the rebased tree.
- [x] 2026-12-31: rounds 31–35 assessments. `canonical_path_requiring_directory`
      now reads the `wants_directory` flag after the whole link chain has been
      walked (`Resolver::resolve_with_requirement`), because following a final
      link target that ends in a separator sets it; the Unix regression
      `a_trailing_separator_on_a_final_link_target_is_reported` failed against
      the previous implementation. The Windows comparisons in
      `stamp/windows_dir_tests.rs` were repaired to read the link that stores
      the directory spelling for the separator's raw text (appended by text,
      since `join("\\")` on Windows replaces the path after the drive prefix),
      to assert the stored target names its fixture entry, to record that the
      replacement hook ran and left a regular file, and to cover three cases:
      a direct absolute stamp target, a chain through `alias` to `stamp-link`
      storing `stamp\`, and a stamp link storing `alias\` behind one absolute
      hop with the intermediate links plain. Hosted CI run 52937397464 passed
      on head `6bb47bcda`, and its Windows default-features job log lists all
      three `windows_dir_tests` cases as `... ok`; locally, the accepted
      `cargo nextest run -p rstest-bdd-harness --lib --all-features --profile
      local` passed 428 tests, `make check-fmt`, the Windows cross-target check
      and `cs delta 4ba7d0610 9b44bcc98` were clean.
- [x] 2026-12-31: round 38 (CodeRabbit review of head `a56da3846`, eight
      inline comments). `authority::read_to_string` now reads a path that
      canonicalizes to a filesystem root (a Cargo configuration link to `/`)
      through the root's own capability, keeping the operating system's error
      kind, raw code and message; `authority::root_tests` pins both the root
      and the link-to-root refusal. `link_target` records a final `.` for
      every directory target, opened or named, and enforces it by searching
      the opened handle, so a record link to a non-searchable `locked/.` is
      excluded as `Path::is_dir` excluded it while `../locked` stays a record
      directory (`layout::record_link_tests`). Fresh raw-link resolutions
      (`link_target::resolve`, `resolve_named`) start their traversal budget
      at one (`authority::link_traversed`), counting the link the caller
      already read: a stamp link followed by 39 further links resolves and 40
      report the loop, matching `std::fs::canonicalize`
      (`input_hash::link_tests::a_link_chain_counts_the_stamp_link_itself_against_the_bound`,
      `authority::resolver::requirement_tests::a_chain_past_the_bound_reports_the_operating_system_loop`);
      the 40-link control in `authority::tests` was corrected to 40 links, as
      Linux resolves 40 links and reports `ELOOP` at 41. The Windows
      normalized-spelling test queries a mixed-case directory with its case
      flipped on a case-insensitive volume and first proves the verbatim
      fallback differs from `std::fs::canonicalize`; the Windows stamp fixture
      propagates its UTF-8 path-conversion error instead of panicking.
      ADR 0043 records the macOS canonical-spelling limitation (the walk
      returns the supplied component spelling where `realpath` reports the
      stored case; not reproduced, as macOS is not a CI lane and the query
      would be unverified) and its Windows counterpart, plus the four
      boundary behaviours. `dylint.toml` now states that the harness
      exclusion is for the whole crate and names the staging code as the
      reason, and the 2026-12-13 plan entry no longer uses first-person
      wording. Locally `cargo check` and `cargo test -p rstest-bdd-harness
      --lib --all-features` passed 433 tests.
- [x] 2026-12-31: round 39 (assessment of head `5126a6956`). The final-`.`
  search check now asks the opened handle for its own metadata
  (`directory.metadata(".")`) instead of listing the directory, because a
  listing needs read permission as well as search and would have excluded a
  searchable but unlistable `0111` directory that `Path::is_dir` accepted. On
  Unix every rooted target now walks from its volume root through the same
  handle-bound walk as a relative target, so an absolute `locked/.` on a
  non-searchable `0444` directory keeps the search check for opened and named
  targets alike; the non-Unix branch keeps the authority canonicalizer with
  `opened_rooted` and `named_rooted`, and `canonical_path_requiring_directory`
  is compiled for Windows and tests only. `layout::record_link_tests` now
  probes the permission mode before restoring it and compares the resolver with
  `Path::is_dir` for relative and absolute targets at modes `0444` (search
  denied: the dotted link is excluded) and `0111` (searchable, unlistable: the
  dotted link stays a record directory). The 40-link positive control in
  `input_hash::link_tests::a_link_chain_counts_the_stamp_link_itself_against_the_bound`
  now also asserts `input_hash` succeeds on the stamp link, so the refusal at
  41 links is proved to come from the bound rather than the fixture. Locally
  `cargo test -p rstest-bdd-harness --lib --all-features` passed 436 tests and
  `cargo clippy -p rstest-bdd-harness --all-targets --all-features -- -D warnings`
  was clean.
- [x] 2026-12-31: round 40 (assessment of head `d24c6ccbc`). The traversal
  bound now follows the platform's `MAXSYMLINKS`: 40 links on Linux and 32 on
  macOS (XNU's `MAXSYMLINKS`; the macOS value comes from the XNU source because
  this repository has no macOS host or CI lane). The walk resolves link by
  link, so a single fixed bound would have accepted a chain of 33–40 links that
  the baseline `std::fs::canonicalize` refuses on macOS.
  `input_hash::link_tests::a_link_chain_counts_the_stamp_link_itself_against_the_bound`
  derives its control from `authority::MAX_SYMLINK_TRAVERSALS` (one fewer
  further links resolve, that many loop) and compares both sides with the
  baseline; `authority::resolver::requirement_tests` already uses the constant,
  and its doc names the macOS value. The resolver comments and ADR 0043 name
  the platform bound and record that the macOS boundary is unverified on a
  macOS host. Locally `cargo test -p rstest-bdd-harness --lib --all-features`
  passed 436 tests.

- [x] 2026-12-31: round 41 (assessment of head `c35b9d8a7`). Both replies
  corrected the round-40 reading: XNU's path lookup follows
  `MAX_SYMLINK_TRAVERSALS` links (Linux 40, macOS 32), but Apple's `realpath`,
  which Rust's `std::fs::canonicalize` calls, checks `symlinks++ > MAXSYMLINKS`
  and so resolves 33 links on macOS; one fixed bound could not match both
  baselines. `authority::limits` now names both bounds
  (`MAX_SYMLINK_TRAVERSALS` 40/32 and `MAX_CANONICALIZE_TRAVERSALS` 40/33).
  `authority::lookup_path` resolves with the kernel bound for the baselines
  that looked the path up directly (`authority::metadata`,
  `authority::read_to_string`, the input walk's `open_entry`), while
  `authority::canonical_path` keeps the `realpath` bound for its callers that
  replaced `std::fs::canonicalize` (`profiles`, `input_hash::config`,
  `link_target/parts`). `Resolver` carries the limit as a field, and the
  inlined Windows helpers moved to `authority/resolver/windows.rs` to keep
  `resolver.rs` within the line budget.
  `authority::resolver::requirement_tests` pins both bounds against their own
  baselines (`a_chain_past_the_bound_reports_the_operating_system_loop` with
  `std::fs::canonicalize`,
  `a_lookup_chain_past_the_bound_reports_the_operating_system_loop` with
  `std::fs::metadata`); `input_hash::link_tests` compares the stamp chain with
  `std::fs::metadata`;
  `authority::tests::a_chain_at_the_canonicalize_bound_resolves` uses the
  `canonicalize` bound. ADR 0043 and the developers' guide name both bounds and
  the macOS sources they come from; the macOS values remain unverified on a
  macOS host. Locally `cargo test -p rstest-bdd-harness --lib --all-features`
  passed 437 tests and
  `cargo clippy -p rstest-bdd-harness --all-targets --all-features -- -D warnings`
  was clean.

- [x] 2026-12-31: round 42 (assessment of head `e60e08cfd`, replies
  `8258336389` and `8258446589`). The input walk reset the kernel link budget
  at a named root's final name: it opened the parent separately and resolved
  the entry with a fresh budget, so on Linux a parent path with 40 links plus a
  link entry hashed when the baseline `std::fs::metadata` refuses the combined
  41 with `ELOOP`. `authority::lookup_path_counting` now reports the links an
  ancestor lookup consumed; `Entry::traversals` and `Walk::traversals` (rebound
  by `hash_directory` through `Walk::within`) carry the count, and
  `hash_symlink` adds the entry link and continues with
  `link_target::resolve_counting`, returning the operating system's loop error
  past `MAX_SYMLINK_TRAVERSALS`; the entry is still read through the resolved
  parent handle, never a reopened logical path. Moving the count into `Walk`
  state also satisfied CodeScene's four-argument limit for `hash_names` and
  `hash_named`. Opening moved to `input_hash/walk/open.rs` and the lookup
  wrappers to `authority.rs` to stay within the 400-line budget. The new
  `input_hash::link_tests::a_named_entry_continues_the_ancestor_paths_lookup_budget`
  compares within and beyond the bound against `std::fs::metadata` (at the
  bound, `MAX_SYMLINK_TRAVERSALS - 1` ancestor links plus the entry link; one
  more ancestor link gives the baseline's `ELOOP`). A mutation resetting the
  carried count to 1 made the new test fail, confirming it is not vacuous. The
  positive controls in `authority::resolver::requirement_tests` now also compare
  `canonical_path` and `lookup_path` on the boundary chain with
  `std::fs::canonicalize`. ADR 0043 records the whole-path budget; the macOS
  bounds remain unverified on a macOS host. Locally
  `cargo test -p rstest-bdd-harness --lib --all-features` passed 438 tests.

- [x] 2026-12-31: round 43 (assessment of head `b2ab133a2`, replies
  `8260032799` and `8260091656`). Both assessments confirmed the round-42
  whole-path budget fix and raised one finding: `open_named_entry` counted
  links while resolving the parent and then reopened the resolved spelling with
  `open_dir`, so a replacement at that spelling could detach the count from the
  opened tree. The resolver now returns the capability from the same walk:
  `authority::resolver::resolved` provides `resolve_parent_counting`
  (`ResolvedParent { directory, name }`) for the input walk's named root and
  `resolve_dir_counting` for the directory-spelled root, which opens the final
  directory through the handle the walk reached. `Resolver::ascend` resolves
  `..` from the open handle through `authority::open_parent_dir` rather than
  reopening the canonical spelling. The resolver's steps moved to
  `authority/resolver/steps.rs` and the resolved helpers to
  `authority/resolver/resolved.rs` to stay within the line budget. New
  `input_hash::parent_tests` cases replace the parent's spelling after taking
  the count and confirm the returned capability still reads the original tree
  rather than the replacement, including a replaced spelling holding a link
  chain; each case also asserts that reopening the replaced spelling reaches
  the replacement, so a path-returning resolver would fail it. Locally
  `cargo test -p rstest-bdd-harness --lib --all-features` passed 440 tests.

- [x] 2026-12-31: round 44 (assessment of head `8c7b0da3f`, replies
  `8262328038` and `8262397201`). Both assessments confirmed the round-43
  capability binding and raised two findings. First, `Resolver::descend`
  classified a component with `symlink_metadata` and then opened it with
  `Dir::open_dir`, which follows a link: a directory replaced by a link in that
  window was followed without charging the walk's traversal count, so a Linux
  replacement chain of 40 links plus an entry link could hash a file the
  baseline refuses with `ELOOP`. The resolver now opens every directory
  component with `cap_fs_ext::DirExt::open_dir_nofollow` (new workspace
  dependency cap-fs-ext 4.0.3, matching cap-std 4.0.3). A replaced link is
  refused by the open and then followed through `Resolver::follow`, charging
  the walk's budget, including an absolute replacement target. New
  `authority::resolver::open_tests` cases use a test-only `before_open` hook
  (compiled out of library builds) to replace the component between
  classification and opening and check the count and the past-budget loop; a
  mutation replacing the no-follow open with `Dir::open_dir` made both fail.
  The input walk's directory entries have the same race, so
  `input_hash/walk/entry.rs` now opens each classified directory through
  `authority::open_dir_nofollow` and hashes a link discovered by the refused
  open as a link; `input_hash/walk_open_tests.rs` replaces a directory in the
  open window through the test-only `before_directory_open` hook and checks the
  steady-link digest and the past-budget loop error. The cap-fs-ext edge was
  added to the standalone fixture lockfiles as well. Second, on Windows the
  requested final directory opened by `resolve_dir_counting` had its
  `NotADirectory` converted to `NotFound`; that conversion now applies only to
  interior components, where `std::fs::canonicalize` reports a missing
  descendant of a file as absence, while the requested directory keeps
  `NotADirectory` as the baseline `file/` lookup does. New
  `authority::resolver::windows_tests::a_directory_spelled_file_keeps_not_a_directory`
  covers both kinds; it was not run locally because Windows is not available
  here. ADR 0043 and the developers' guide record the round-44 decisions. The
  macOS bounds remain unverified on a macOS host. Locally
  `cargo test -p rstest-bdd-harness --lib --all-features` passed 444 tests.

- [x] 2026-12-31: round 45 (assessment of head `91be94e60`, replies
  `8264614770` and `8264663338`). The round-44 follow-ups were accepted, with
  two further link-count races and one missing regression. First, the
  link-target resolver classified a component with `symlink_metadata` and then
  opened it with `Dir::open_dir` in `open_child` and in the final-directory
  path; both now use `authority::open_dir_nofollow`, and a link discovered by
  the refused open is followed through `RelativeWalk::follow` (or
  `follow_final_link`) with the shared traversal count. `RelativeWalk` and the
  final classification moved to `link_target/walk.rs` to stay within the line
  budget; `link_target/open_tests.rs` drives the open window through a
  test-only hook and checks an intermediate component, a final directory and
  the past-budget loop error; a mutation to `Dir::open_dir` failed all three.
  Second, the input walk's classified regular-file branch read through
  `Dir::read`, which follows a replacement link without charging it; the file
  is now opened through `authority::open_nofollow` (`OpenOptionsFollowExt` with
  `FollowSymlinks::No`), a discovered link is reclassified as a link, and
  `walk_open_tests.rs` adds a file-replacement case (a mutation to plain read
  failed it). Stamp-directory creation's intermediate open uses the no-follow
  open for the same reason. Third, `authority::resolver::open_tests` gained an
  absolute replacement-link case and the helper comment was corrected to say
  absolute targets are followed by re-anchoring. ADR 0043 and the developers'
  guide record the changes. The macOS bounds remain unverified on a macOS host.
  Locally `cargo test -p rstest-bdd-harness --lib --all-features` passed 449
  tests.

- [x] 2026-12-31: round 46 (assessment of head `31088fe61`, replies
  `8266738376` and `8266781454`). The round-45 follow-ups were accepted, with
  three further link-count paths and one hosted CodeScene finding. First,
  `link_target/walk.rs::follow_final_link` always resolved the replacement
  target from the current handle, dropping the root marker of an absolute link;
  it now starts a walk with no pending components and uses `follow`, so a
  rooted target re-anchors at its own volume root and is charged the same way.
  `link_target/open_tests.rs` adds an absolute final-replacement case. Second,
  the input walk's `Target::Entry` branch read the resolved file with
  `parent.metadata` and `parent.read`, which follow a replacement link without
  charging it; `hash_resolved_entry` now classifies with `symlink_metadata`,
  reads through `authority::open_nofollow` (directories through
  `open_dir_nofollow`), and re-resolves a discovered link through the counted
  walk, using a `Resolved` group to stay within the argument and complexity
  limits. `walk_open_tests.rs` adds a final link-target replacement past the
  budget. Third, `authority/create.rs` opened and reopened missing components
  with `Dir::open_dir`; both opens now use `open_dir_nofollow` and follow a
  discovered link through `Creation::follow`. New
  `authority/create/open_tests.rs` installs a link in the open window and the
  creation window through test-only hooks and checks the count, the target and
  the past-budget loop for an intermediate component. The hosted CodeScene
  check flagged the five-argument `resolve_relative_testing`; it was renamed to
  `resolve_testing`, which derives the opened-directory policy internally, and
  the five-argument `finish` became a `RelativeWalk` method. The macOS bounds
  remain unverified on a macOS host. Locally
  `cargo test -p rstest-bdd-harness --lib --all-features` passed 454 tests.

- [x] 2027-01-01: round 47 (assessment of head `866cdab20`, replies
  `8268397486` and `8268425755`). The round-46 repairs were accepted in source,
  with one finding: the new resolved-file replacement regression in
  `input_hash/walk_open_tests.rs` was vacuous. Its chain sat outside the open
  capability, so the replacement link resolved to a missing path, and the test
  accepted matching `NotFound` errors; the hook also ran before the entry was
  classified. The hook call in `input_hash/walk/entry.rs::hash_resolved_entry`
  now runs after `symlink_metadata` and before the no-follow open, and the test
  places the `MAX_SYMLINK_TRAVERSALS - 1` chain inside the resolved target
  directory, asserts the platform loop error on both the walk and the
  `std::fs::metadata` baseline, and checks the no-replacement control. A
  mutation replacing `authority::open_nofollow` with a plain open made the test
  fail. ADR 0043 and the developers' guide now record the round-46 creation
  opens and the final re-anchoring. On the published head `b5017c50f`, the
  round-48 assessment (`8269062212`) confirmed the regression repaired and
  raised only this progress record; hosted CI run 53062137921 was in progress
  there. Locally `cargo test -p rstest-bdd-harness --lib --all-features` passed
  454 tests.

- [x] 2027-01-01: round 48 (assessment of head `b5017c50f`, replies
  `8269062212` and `8269099334`). Both assessments confirmed the round-47
  regression repair and found no further in-scope production defect; the only
  raised item was the plan progress record above. This commit adds it. Locally
  `cargo test -p rstest-bdd-harness --lib --all-features` passed 454 tests.

- [x] 2027-01-01: round 49 (assessments of head `3c3432487`, replies
  `8269246226` and `8269225905`). Both assessments confirmed the plan records
  and found no further in-scope production defect. Hosted CI run 53063209660
  then failed both Windows lanes with `-D warnings` on two test-only helpers
  that only Unix tests call: `Creation::starting` in `authority/create.rs` and
  `Walk::set_before_entry_open` in `input_hash/walk.rs`. Both and the creation
  test hooks are now gated `#[cfg(all(test, unix))]`; the Windows cross-target
  check with `RUSTFLAGS=-D warnings` passes without warnings. Locally
  `cargo nextest run --profile local --offline -p rstest-bdd-harness
  --lib --all-features`
  passed 454 tests on `3c3432487`. The macOS canonical-spelling limitation
  remains tracked in issue #1169.

- [ ] Milestone 5: draft PR, review to equilibrium, merge.

## Surprises & discoveries

- `cap_std::fs::Dir::canonicalize` is sandboxed: an absolute symlink target and
  any `..` above the capability root are `escape_attempt` errors. It therefore
  cannot replace `fs::canonicalize` directly.
- `cap_std::fs::MetadataExt` exposes no file identity on stable Windows
  (`volume_serial_number` / `file_index` are nightly-gated), so cycle detection
  cannot key on it portably. The earlier entries here and in the design that
  treated a canonical path as the cycle identity were superseded on 2026-12-17:
  `GetFileInformationByHandle` on the `Dir`'s raw handle returns the same
  volume serial and file index on stable Windows, and Linux/Unix capabilities
  expose `dev`/`ino` through `dir_metadata`, so the identity is taken from the
  handle everywhere it exists. Only platforms with neither fall back to the
  canonical path.
- cap-primitives 4.0.3 opens ambient and child directories with `O_PATH` only
  where `target_o_path` is set; on macOS it opens them for reading, so an
  execute-only parent fails there. Linux preserves the baseline search-only
  access. macOS is not a CI lane here, so the limitation is documented rather
  than patched with untestable platform code.
- `Dir::open_ambient_dir` enforces a directory on both Unix (`O_DIRECTORY`) and
  Windows (`ERROR_DIRECTORY`), so it maps a regular file to
  `ErrorKind::NotADirectory`, which `artefacts::state::inspect` needs.
- `crates/rstest-bdd-harness/Cargo.toml` already carried `cap-std` and `camino`,
  but only as dev-dependencies.
- `Dir::entries` and `DirEntry::file_type` do not follow symbolic links, which
  is exactly what `std::fs::read_dir` and `DirEntry::file_type` gave the
  discovery walk. `record_directories` needs the opposite (`Path::is_dir`
  followed), so it stats the name through the capability instead.
- `toolchain.rs` and `lifecycle/staged.rs` were first left asking
  `Path::is_file` / `Path::is_dir` about the compiler and the working directory
  as discovery outside the prepared tree; later rounds routed those probes
  through `authority::is_dir` and `authority::is_file`. After #961, the
  beside-Cargo probe lives in `toolchain/selection.rs`, and its configuration
  read in `toolchain/selection/config.rs` goes through the authority boundary
  too.
- A `cap_std::fs::Dir` refuses to follow a symbolic link whose target escapes
  the capability, so `hash_symlink` cannot ask the linking directory for the
  target's metadata or contents. A relative target is resolved from the listing
  handle by the shared `preparation::link_target` walk, which climbs `..` with
  `authority::open_parent_dir` and enters named components below the handle
  reached, so the answer stays bound to the tree that was listed; only a rooted
  or absolute target — whose position is its own — goes through
  `authority::canonical_path`, and the resolved target's parent (for a file) or
  the target itself (for a directory) is then opened. The first draft used the
  linking capability and would have turned a fixture tree's outward link into
  an escape error.
- `io::ErrorKind::FilesystemLoop` is still unstable (`io_error_more`) on the
  pinned stable toolchain, so the traversal bound reports the platform's own
  loop error through `authority::loop_error` (`ELOOP` from
  `rustix::io::Errno::LOOP` on Unix, `ERROR_CANT_RESOLVE_FILENAME` on Windows),
  preserving the raw operating-system code and message. Round 21 found the
  earlier synthetic `io::Error::other` lost the Linux `ELOOP` code; the loop
  regressions now compare `raw_os_error` and kind with the baseline.
  `NotADirectory` and `NotFound` are stable and are what the callers
  distinguish.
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
  and resolves a relative target from that same handle
  (`preparation::link_target`, shared with record inspection since round 18),
  so a renamed-and-replaced directory cannot mix trees; rooted or absolute
  targets keep using `authority::canonical_path`, because their position is
  their own, and a Windows root-relative target is anchored at the handle's
  volume root. The cycle identity is likewise handle-based
  (`authority::directory_identity`), replacing the earlier canonical-path
  identity recorded above.
- Main's #951 rewrote the `artefacts` module while this branch converted
  `artefacts/state.rs`; the two changes met at the module boundary but not in
  the same lines, so the rebase kept both. Main's #959 added the
  `renamed_rstest` fixture after the seven lockfiles this branch updated, so
  its lockfile needed the same `cap-std` edge before `cargo fetch --locked`
  accepted it.
- Both main and this branch claimed ADR number 0031. The rebase renumbered
  this branch's record to ADR 0032 and updated the contents index and the
  plan's reference; main's attribute-path ADR keeps 0031.
- Main's #1088 made `cargo_metadata` optional and gated the hidden
  test-support modules and `cargo_config_inputs_from_with` behind the
  `test-support` feature, pruning `cargo_metadata`, `cargo-platform` and their
  lockfile chain from the fixture lockfiles. The rebase kept that pruned
  baseline and re-added this branch's `cap-std` and `windows-sys` edges, and
  kept `cargo_config_inputs_from_with` gated while
  `effective_cargo_configs_from_with` stays unconditional for toolchain
  selection.

## Decision log

- The capability root for the stamp is `Preparation::directory`. Reading,
  writing and removal open one `Dir` on it (or on its parent, for creation) and
  operate on the stamp's file name below it. Creation enters or creates each
  component through the handle reached so far, ascends `..` through its parent,
  and follows a link from that handle with `preparation::link_target`. The
  link's traversal counts against one bound carried across every component and
  into each link's target, matching the single `ELOOP` bound the operating
  system applies to the whole path. The stamp read resolves an outward link
  from the opened stamp-directory handle with the same resolver, so renaming
  and replacing the logical path after opening cannot redirect creation or
  substitute another tree's stamp.
- The capability root for discovery is each caller-named artefact profile.
  The walk descends with `Dir::open_dir` on entries; `Layout` keeps logical
  (absolute) paths so the recorded names and the existing tests are unchanged.
- `input_hash` keeps a capability per directory it walks. A symbolic link's
  relative target is resolved from that listing capability by the shared
  `preparation::link_target` resolver, climbing through
  `authority::open_parent_dir`; a rooted or absolute target is opened through
  the OS at the authority boundary (its position is its own), which is the
  single deliberate authority expansion. A Windows root-relative target is
  anchored at the volume root read from the open directory handle by
  `authority::volume_root`, including inside a link chain. Fingerprint record
  inspection uses the same resolver, so relative outward record links are
  followed from the store handle rather than skipped.
- Directory identity for cycle detection is the operating system's identity
  for the open directory handle, from `authority::directory_identity`: device
  and inode on Unix, volume serial number and file index on Windows, and a
  canonical path only where neither exists. The ancestor stack is a
  `Vec<DirectoryIdentity>`. The earlier decision used
  `authority::canonical_path` against the logical path; the 2026-12-17
  assessment showed that a directory renamed and replaced after its handle was
  opened could be misidentified, so the handle identity replaced it.
- `cargo_config_inputs`' existence probe opens the containing directory as a
  capability and stats the name through it; `profiles::resolved_stem` uses
  `authority::canonical_path`.

## Outcomes & retrospective

The preparation module now reaches prepared trees only through
`cap_std::fs::Dir` handles. The stamp is read, written and removed relative to
`Preparation::directory`, with creation and outward stamp links bound to the
opened handle; discovery descends from one capability per profile; the input
hash keeps one capability per directory. The `preparation/authority` module
(the boundary file and its `resolver` child) is the only ambient boundary, and
it re-anchors deliberately for the two operations the operating system defines:
canonical resolution and following a link out of its directory. Public APIs,
the stamp grammar and the fingerprint digest are unchanged. The admission and
eviction decisions are unchanged; the earlier relative-outward record-link
exception was removed once the shared handle-bound resolver could serve record
inspection as well as input hashing.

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
