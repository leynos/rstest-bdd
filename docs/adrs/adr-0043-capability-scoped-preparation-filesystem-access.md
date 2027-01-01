# Architectural decision record (ADR) 0043: Capability-scoped filesystem access in the nested-Cargo preparation

## Status

Accepted (2026-12-08): every filesystem operation on a prepared tree in
`nested_cargo::preparation` goes through a `cap_std::fs::Dir` rooted at a
caller-named directory, and one private module is the only place that opens
such a capability from an ambient path or resolves a path with the operating
system's rules.

## Date

2026-12-08.

## Context and problem statement

`AGENTS.md` asks for `cap_std` / `cap_std::fs_utf8` / `camino` "in place of
`std::fs` and `std::path` for enhanced cross-platform support and capabilities
oriented filesystem access". The preparation module reached the filesystem
through `std::fs` on ambient paths in six places: the stamp read and write, the
stamp removal, the discovery walk, the input hash, and the structural artefact
checks. A review finding on an earlier change observed that converting the
stamp read alone would leave the write, the removal and the three walks on
ambient paths, which is the second ambient-access path the finding warned
against.

The question is where the capability is established, how a walk descends
without re-naming ambient paths, and how the two operations the operating
system defines — canonical identity and following a link out of its directory —
are kept without giving every caller ambient access.

## Decision drivers

- A prepared tree is accessed below one caller-named root, not by arbitrary
  absolute paths threaded through the module.
- Public APIs, the stamp version and grammar, the fingerprint digest, and the
  admission and eviction outcomes stay unchanged.
- Cycle detection in the input walk and outward symbolic links keep working.
- Windows is a supported CI platform, so the solution must not rely on Unix-only
  file identity.
- There must be one auditable place where ambient authority is used.

## Decision outcome

- The capability root for the stamp is `Preparation::directory`. Reading,
  writing and removal open one `Dir` on it and name the stamp below it. The
  write walks the path's components beneath the volume capability, holding a
  capability on the directory reached so far: each existing component is
  entered through that handle, each missing one is created through it, and `.`
  and `..` are applied in order so `missing/../stamp` creates `missing` before
  `..` opens the parent through the handle, exactly as
  `std::fs::create_dir_all` does. A symlinked component is read through the
  held handle and resolved from that handle by the shared
  `preparation::link_target` resolver; a following `..` opens the parent of the
  directory the link's target names. Creation also carries the symbolic-link
  traversal count across components and into each link's target, so a path
  resolved one component at a time keeps the single `ELOOP` bound the operating
  system applies to the whole path. Renaming or replacing the logical path
  therefore cannot redirect creation. No ambient `create_dir_all` names the
  full path. Refusals keep the baseline's raw codes: a non-directory with a
  path continuing after it is `NotADirectory`, a non-directory at the end of
  the path is `AlreadyExists`, and a dangling symbolic link is `AlreadyExists`
  in either position (the link entry exists, as the baseline `mkdir` reports),
  with `AlreadyExists` also covering a final link that does not resolve to an
  existing directory, matching the baseline's `mkdir` followed by `is_dir`.
- The stamp read also binds an outward link to the opened directory. When the
  capability on the stamp directory refuses to follow the stamp link, the read
  obtains the target text through that handle and resolves it with
  `preparation::link_target`; a directory renamed and replaced after opening
  cannot substitute another tree's stamp. An entry that is not a link keeps its
  original permission refusal, and a link whose target is a directory is
  resolved to the directory's name below its open parent rather than opened as
  a search-only capability. The read then opens that name the way
  `std::fs::read_to_string` did, so the operating system gives the same refusal
  (`EISDIR` for a readable directory, even one that denies search, and `EACCES`
  for one whose mode denies read on Unix) rather than a synthetic error,
  keeping the `Admission::Unreadable` text and gate diagnostic unchanged.
- Discovery opens one capability per artefact profile and descends with
  `Dir::open_dir` on each entry. `Layout` keeps the logical paths it records,
  so the recorded names and the existing tests are unchanged. The profile
  capability travels with the layout into recording: the listings that compute
  the recorded names reopen each discovered directory relative to that same
  handle, so a replaced profile is seen either fully old or fully new.
- The input hash keeps one capability per directory it walks. The entry's name
  and the logical path travel together; reads and listings use the capability.
- Cycle identity is the operating system's identity for the open directory
  handle, read by `authority::directory_identity`: device and inode from
  `Dir::dir_metadata` on Unix, volume serial number and file index from
  `GetFileInformationByHandle` on Windows (the handle cap-std already holds,
  queried through `windows-sys` under the same item-level `expect` and SAFETY
  discipline as the normalized-path query), and a canonical path only on
  platforms with neither. The identity is compared, never hashed, so the digest
  still depends only on the checkout, and it belongs to the tree the handle
  reaches rather than to a logical path a replacement could occupy.
- A symbolic link's contents are read through the capability that listed it.
  The shared `preparation::link_target` module resolves the target for both the
  input hash and fingerprint-record inspection. A **relative** target is
  resolved from that same capability: `.` is skipped, `..` ascends with
  `Dir::open_parent_dir` through the capability boundary, a normal component is
  examined and entered below the handle reached so far, and a link component is
  followed within the same traversal bound as `canonical_path`. The target
  therefore stays bound to the listed tree when the directory's path is renamed
  or replaced, and a target that cannot be bound fails rather than falling back
  to the logical path. A **rooted or absolute** target has a position of its
  own and is resolved with `authority::canonical_path` and opened at the
  resolved target (a directory) or through its parent (a file), as the baseline
  resolved it. On Windows a **root-relative** target (`\data\file`, which has a
  root but no drive prefix) is anchored at the root of the volume containing
  the link; that root is read from the open directory handle by
  `authority::volume_root` and never from a logical path, including when a link
  chain reaches such a target inside the shared resolver.
- The `preparation/authority` module is the only one that opens a capability
  from an ambient path. Everything else names work below a handle it was given.
  The component resolver lives in its `resolver` child and the handle-identity
  query in its `identity` child, split out when the boundary file outgrew the
  line budget; the files remain one auditable boundary, and `authority.rs`
  exposes `open_parent_dir` alongside the re-exported `canonical_path`,
  `requires_directory`, `directory_identity`, `loop_error` and, on Windows,
  `volume_root` for callers. Component spelling helpers live in
  `authority/resolver/paths.rs` so the resolver files stay within the line
  budget. The shared `preparation::link_target` resolver keeps its small
  handle-relative helpers in `link_target/parts.rs` for the same reason.

## Known risks and limitations

- `canonical_path` is a small realpath implementation. It is specified by the
  authority module's tests: relative and absolute link targets, chains below
  the traversal bound, loops, missing paths and empty paths.
- `Dir::read_link` refuses a target with a root, so the resolver reads the raw
  contents with `Dir::read_link_contents` and re-anchors deliberately. Both
  `read_link` and `canonicalize` are safe by refusal; the resolver is the one
  place that chooses to follow instead.
- The input walk reads a symbolic link through the capability that listed it
  and resolves a relative target from that same handle, so enumeration, link
  contents and relative targets all belong to the listed tree even if the
  directory's path is renamed or replaced mid-walk. A relative target that
  climbs uses `Dir::open_parent_dir`, which leaves the directory's subtree at
  the capability boundary: Linux opens the parent relative to the handle, while
  Windows has no handle-relative parent open so cap-std derives the parent from
  the open handle's path (its directory handles withhold delete sharing, so the
  directory cannot be renamed underneath the query). A target that climbs above
  the volume root stops there, as the operating system does. A rooted or
  absolute target is resolved at the authority boundary and can name another
  tree, exactly as an absolute link always could. Platforms with neither
  device/inode nor volume/file-index identity fall back to the canonical path
  for the cycle check and retain the old replacement exposure in their identity
  comparison only.
- **macOS execute-only parent limitation.** cap-primitives 4.0.3 opens ambient
  and child directories with `O_PATH` only on platforms whose `target_o_path`
  is set (Linux, FreeBSD and others); on macOS it opens them for reading
  (`O_RDONLY | O_DIRECTORY`), because rustix exposes no `O_SEARCH` flag for
  Apple targets. Opening a named root's parent therefore needs read permission
  on that parent on macOS, where the `std::fs` baseline needed only search
  permission (`--x`). A searchable but unreadable parent thus fails with
  `PermissionDenied` on macOS even when the named file itself is readable.
  Linux preserves the baseline behaviour through `O_PATH`, pinned by
  `input_hash::link_tests`'s
  `a_named_file_in_an_execute_only_parent_still_hashes`, and Windows opens
  directories through handles with `FILE_FLAG_BACKUP_SEMANTICS`. Preserving the
  macOS behaviour would require a macOS-only raw `open` with
  `O_SEARCH`/`O_EXEC` outside cap-std, which needs unsafe platform flags this
  Linux host cannot compile or test. This record reconciles the compatibility
  requirement by accepting and documenting the macOS narrowing instead of
  shipping unverified platform code. macOS is not a CI lane for this repository
  and the case has not been verified on a macOS host; it should be verified
  under an unprivileged account if macOS support is added to CI.
- `Dir::symlink` refuses an absolute target, while the Unix-only
  `Dir::symlink_contents` permits one. The provenance test uses the latter so
  its two links keep the same absolute target and differ only in the directory
  holding them, as the behaviour under test requires.
- `Dir::metadata` follows a link only while it stays inside the capability.
  `authority::metadata` resolves the path first, so the Cargo-configuration
  presence probe and the record-directory scan still read a link to another
  tree, as `std::fs::metadata` and `Path::is_dir` did.
- The discovery walk holds one open directory handle per level, bounded by its
  depth limit, rather than one per listed entry. A profile whose `build/` tree
  is thousands of directories wide therefore cannot exhaust the process's
  descriptors.
- `canonical_path` records a trailing separator or a final `.` on the path or
  on a link's target and requires the final component to be a directory, because
  `Path::components` normalizes both away and Unix does not. Windows cancels a
  final `.` lexically before the filesystem sees it, so there the resolver does
  not impose the requirement; both answers are pinned against
  `std::fs::canonicalize`. `link_target` records a final `.` for every
  directory target, opened and named alike, and enforces it by asking the
  opened directory handle for its own metadata (a `.` lookup, which requires
  search permission but not a directory listing). On Unix every rooted target
  walks from its volume root through the same handle walk, so an absolute
  target keeps the check too. An unprivileged Linux caller's record link to
  `../locked/.` or the absolute `locked/.` on a non-searchable `locked` (mode
  `0444`) is excluded as `Path::is_dir` excluded it, while `../locked` and a
  searchable but unlistable `locked` (mode `0111`) stay record directories
  (`layout::record_link_tests::a_dot_spelled_record_target_requires_search_permission`).
- Fresh raw-link resolutions share one traversal budget that counts the link
  holding the target: callers read that link through their listing capability
  before resolving their target, so `authority::link_traversed` starts the
  budget at one and one fewer than the platform's link limit further links
  resolve while that many report the loop, matching the baseline on the link.
  The limit follows the baseline the caller replaced, because the two
  operating-system baselines differ on macOS (`authority::limits` names both):
  a direct lookup such as `std::fs::metadata` or `std::fs::read_to_string` goes
  through the kernel, which follows 40 links on Linux and 32 on macOS (XNU's
  `MAXSYMLINKS`), and that is `MAX_SYMLINK_TRAVERSALS`; `std::fs::canonicalize`
  calls `realpath`, whose Apple source checks `symlinks++ > MAXSYMLINKS` and so
  resolves 33 links on macOS, and that is `MAX_CANONICALIZE_TRAVERSALS` (40 on
  Linux for both). `authority::lookup_path` uses the first bound for `metadata`,
  `read_to_string` and the input walk's root entry;
  `authority::canonical_path` uses the second for its callers, which replaced
  `std::fs::canonicalize`. The macOS values come from the XNU and Apple
  `realpath` sources, as no macOS host is available here. The caller-owned
  `link_target::resolve_counting` that stamp-directory creation uses keeps its
  behaviour and its count, so creation does not double-count. The controls are
  `input_hash::link_tests::
  a_link_chain_counts_the_stamp_link_itself_against_the_bound`
  (compared with `std::fs::metadata`),
  `authority::resolver::requirement_tests::
  a_chain_past_the_bound_reports_the_operating_system_loop`
  (compared with `std::fs::canonicalize`) and, in the same module,
  `a_lookup_chain_past_the_bound_reports_the_operating_system_loop` (compared
  with `std::fs::metadata`), each parameterized by its own bound constant.
- `authority::read_to_string` handles a path that canonicalizes to a
  filesystem root, such as a Cargo configuration link to `/`: a canonical path
  with no final component is read through the root's own capability, so the
  refusal keeps the operating system's error kind, raw code and message that
  `std::fs::read_to_string` reported, rather than the synthetic `InvalidInput`
  from splitting the path (`authority::root_tests`).
- **macOS canonical spelling.** On a case-insensitive macOS volume,
  `/usr/bin/realpath` reports the stored case of every component (its
  `FTS_CWDFD` walk re-opens each directory and reads back the entry's name),
  while `canonical_path` on Unix returns the spelling the walk was given;
  resolving `mixedcase` for a stored `MixedCase` directory therefore can differ
  from the `std::fs::canonicalize` the previous `search_root` called. Matching
  `realpath` would need a macOS-only directory-entry query outside this Linux
  host's reach, so the difference is recorded and not shipped unverified, as
  with the execute-only parent limitation above. macOS is not a CI lane for
  this repository, and the case has not been verified on a macOS host. Windows
  asks `GetFinalPathNameByHandleW` for the on-disk spelling; its test queries a
  mixed-case directory with the case flipped on a case-insensitive volume,
  after proving the verbatim fallback differs from `std::fs::canonicalize`.
- A named symlink root does *not* record the directory holding it. Only an
  ordinary named file contributes path provenance, exactly as before the
  conversion: adding it to links changed the digest for the same tree, and the
  fingerprint is required to stay byte-for-byte compatible. Relocating a link
  to one file therefore hashes the same as before; the safeguard applies to
  plain files only.
- On Windows `canonical_path` asks the operating system for the resolved
  handle's normalized final path (`GetFinalPathNameByHandleW`), which reports
  the on-disk case and the long form of an 8.3 name that component arithmetic
  cannot reproduce. The handle is the capability the resolver already holds on
  the target's parent, so no path is reopened ambiently, and the call adds no
  authority. The same API supplies `volume_root`: a normalized DOS spelling is
  tried first, then an opened DOS spelling, then GUID volume spellings for a
  volume without a drive letter or share. Unlike the normalized spelling, a
  volume-root query failure is propagated, because a root-relative target
  cannot be resolved without it. `windows-sys` is a Windows-only dependency;
  the unsafe calls are scoped by one item-level `expect` with its reason and
  SAFETY comments. If the normalized spelling declines, the component spelling
  is prefixed with the verbatim marker so a readable tree is still hashed. The
  Windows-only cases compare the handle's answer with `std::fs::canonicalize`
  for a real directory, pin the volume-root query and the drive and UNC forms
  of the fallback, and compare root-relative link chains and a `file/.` root
  against the pre-capability baseline digest.
- A root spelled `file/` keeps the operating system's refusal on both Unix and
  Windows, and so does `file/.` on Unix: the walk resolves such a root as a
  whole instead of splitting off a final name, which would have hashed the
  file. On Windows a final `.` is cancelled lexically before the filesystem
  sees it, so `file/.` is accepted and hashed as the baseline's
  `std::fs::symlink_metadata` hashed it. A directory spelled either way hashes
  the same as its plain spelling.
- The stamp read resolves an outward link from the capability on the stamp
  directory rather than reopening the logical path: it reads the link target
  through that handle and resolves it with `preparation::link_target`, so a
  directory renamed and replaced after opening cannot substitute another tree's
  stamp. The previous `std::fs::read_to_string` followed such a link, and
  admission keeps the same answer; a genuine permission fault on an ordinary
  entry returns the original refusal rather than becoming a missing stamp. A
  link to a directory keeps the platform's refusal with the baseline's raw code
  and message, because `link_target::resolve_named` returns the directory's
  name below its open parent and the read opens that name: a readable
  directory, including one whose mode allows reading but denies search, fails
  on the read with `EISDIR`, while one whose mode denies read fails the open
  with `EACCES`. Linux opens a directory capability with `O_PATH`, which needs
  only search permission on the parent, so the target still resolves to a name
  below its parent for an unreadable directory. Opening `.` through the
  directory handle instead would need search permission and report `EACCES`
  where the baseline reports `EISDIR`. A link target that ends in a `.`
  component keeps the operating system's search check: resolving `.` requires
  search permission on the directory it follows, so a readable but
  non-searchable directory spelled `stamp/.` is `EACCES` while `stamp` alone is
  `EISDIR`. `link_target` records a final `.` before component decomposition
  drops it and returns the opened directory handle so the read of `.` comes
  from the directory that was checked, as the baseline's single path resolution
  does; reading the name below the parent instead would let a replacement file
  be read as the stamp between the check and the read. A target ending in a
  trailing separator keeps the directory requirement through the read instead:
  the resolver marks the named entry as required to be a directory and
  `stamp/file.rs` opens that name with the separator still attached, so a
  regular file that replaced the directory is refused with `ENOTDIR` while a
  readable directory still opens with `EISDIR` (including one whose mode denies
  search) and an unreadable one with `EACCES`, matching the baseline. On
  Windows an absolute named target is canonicalized at the authority boundary,
  which reports whether the path or its final link target ended in a separator
  (`canonical_path_requiring_directory`); `named_rooted` carries that flag into
  the named entry, so the Windows read preserves the same requirement. The
  Windows regression
  `a_directory_stamp_target_retains_its_requirement_through_the_windows_read`
  verifies the stored link target retains its trailing separator, replaces the
  resolved directory with a regular file between resolution and the read, and
  confirms both the capability and `std::fs::read_to_string` refuse the
  replacement. A rooted target ending in `.` walks from its volume root through
  the same resolver so a link chain cannot lose the check. The Linux regression
  `a_stamp_link_to_a_directory_matches_the_baseline_refusal` parameterizes the
  directory cases `readable_directory`, `readable_directory_separator`,
  `unreadable_directory`, `non_searchable_directory`, `relative_dot`,
  `absolute_dot`, `relative_separator`, `absolute_separator` and
  `relative_unreadable_separator` (each proving the process's permission mode
  is enforced before comparing);
  `an_outward_stamp_link_to_a_directory_keeps_the_baseline_diagnostic` and
  `an_outward_stamp_link_ending_in_dot_keeps_the_baseline_diagnostic` compare
  the `Admission::Unreadable` text and gate refusal with the baseline. The
  tests prove mode `0444` is enforced by requiring `PermissionDenied` on a
  missing name beneath the directory, rather than treating any failure as
  denial. The Unix regression
  `a_directory_stamp_target_stays_bound_to_its_directory_through_the_read`
  parameterizes the `/.` and trailing-separator spellings, replaces the
  resolved directory with a regular file holding a matching stamp between
  resolution and the read, and checks the replacement is refused; the Unix
  regression `an_outward_stamp_link_is_resolved_from_the_opened_directory`
  moves and replaces the preparation directory after opening its handle and
  checks the listed stamp is the one read.
  `creation_follows_a_relative_link_from_the_opened_directory` and
  `creation_ascends_from_the_opened_directory` pin the same binding for
  stamp-directory creation. The Linux regression
  `creation_preserves_the_baseline_link_traversal_limit` compares
  `std::fs::create_dir_all` and capability creation for 40 and 41 `link -> .`
  components and for 13 and 14 three-hop link chains, confirming the baseline
  and capability outcomes agree on both sides of the bound.
- `authority::metadata` answers for a filesystem root, which has no final
  component, by opening the root and asking it for `.`. The record-directory
  scan previously accepted such a path through `Path::is_dir`.
- A record directory that is a symbolic link is probed through the store
  capability that listed it, so the answer belongs to the tree that was listed;
  only a target outside the store falls back to the shared `link_target`
  resolver. An outward link's target text is read with
  `Dir::read_link_contents` through the same capability before it is resolved,
  so a replaced profile cannot substitute a different link. A **relative**
  target is resolved from the store handle that listed it: climbing `..` through
  `authority::open_parent_dir` and entering named components below the handle
  reached keeps the answer bound to the listed tree without reopening a
  replaceable logical path, so the records are recorded as the baseline
  recorded them. An **absolute** target is opened at the authority boundary:
  its position is its own, so it stays bound to the listed tree. Every
  non-directory probe outcome — a missing target, a regular file, an unreadable
  link, a symlink loop — answers "not a directory", exactly as `Path::is_dir`
  answered. A record directory at the profile root is listed through the
  profile handle itself. The compiler-probe checks in `toolchain.rs` and its
  `selection.rs` child, and the staged working-directory check in
  `lifecycle/staged.rs`, ask `authority::is_dir` and `authority::is_file`,
  which use capability metadata and answer `false` for any error, exactly as
  `Path::is_dir`/`Path::is_file` did. Cargo configuration files are read through
  `authority::read_to_string`, which resolves a link to another tree before
  reading it.
- `io::ErrorKind::FilesystemLoop` is still unstable on the pinned toolchain, so
  the traversal bound cannot name its kind directly. It instead reports the
  platform's own loop error through `authority::loop_error`: on Unix
  `rustix::io::Errno::LOOP` yields `ELOOP` with the operating system's raw code
  and message, and on Windows `ERROR_CANT_RESOLVE_FILENAME` is the code `std`
  classifies as the loop kind. Callers that inspect `raw_os_error` or render
  the error therefore see what `std::fs` reports for the same refusal. The
  stable kinds the preparation distinguishes are `NotFound` and `NotADirectory`.

## Architectural rationale

A capability separates the policy — which directories a preparation vouches
for, what a stamp records, when a tree is evicted — from the path resolution
that reaches them. The policy stays in its modules; resolution and the two
operating-system-defined operations sit behind one boundary. That makes the
remaining ambient authority countable, and it lets the walk keep the exact
digest and the exact refusal that the previous implementation produced.

## References

- [Issue 946](https://github.com/leynos/rstest-bdd/issues/946).
- [ADR 0025](adr-0025-nested-cargo-preparation-gate-query-boundary.md), the
  gate's query and build boundaries.
- [Developers' guide: nested Cargo in tests](../developers-guide.md).
- [Execution plan: adopt `cap_std` for the preparation][plan].

[plan]: ../execplans/issue-946-rstest-bdd-harness-adopt-cap-std-for-the-nested-cargo-preparation-filesystem-access.md

## Amendments

### 2026-12-31: boundary hardening for final `.`, link budgets, root reads and spelling

Review of the capability conversion found four cases where the boundary's
answer could differ from the baseline:

- A directory target spelled with a final `.` must search the directory it
  follows whether it is opened or named, so `link_target` records the final `.`
  for every directory target and enforces it through the opened handle; an
  unprivileged Linux caller's record link to `../locked/.` on a non-searchable
  `locked` is excluded again, while `../locked` stays a record directory. The
  check asks the opened handle for its own metadata
  (`directory.metadata(".")`), never for a listing: a directory listing needs
  read permission as well as search, which would wrongly exclude a searchable
  but unlistable `0111` directory that `Path::is_dir` accepted. Every Unix
  rooted target walks from its volume root through the same handle walk, so an
  absolute `locked/.` on a `0444` directory is excluded as the baseline
  excluded it.
- A fresh raw-link resolution counts the link the caller already read as the
  first traversal, so one fewer than the platform's link limit further links
  resolve and that many report the loop as the baseline does on the link;
  stamp-directory creation keeps its caller-owned count. The positive control
  asserts `input_hash` succeeds as well as the baseline, so the refusal one
  link later is proved to come from the bound. The bounds are per platform and
  per baseline: the kernel lookup follows 40 links on Linux and 32 on macOS
  (XNU's `MAXSYMLINKS`) and is used by `authority::lookup_path`, while
  `std::fs::canonicalize`'s `realpath` baseline resolves 33 on macOS and 40 on
  Linux and is used by `authority::canonical_path`. The macOS values were found
  by plan assessment (rstest-bdd-946-plan-39 and -40) and are taken from the
  XNU and Apple `realpath` sources, so they are unverified on a macOS host;
  each bound test compares both sides against its own baseline on the running
  platform.
- `authority::read_to_string` reads a path that canonicalizes to a filesystem
  root through the root's own capability, keeping the operating system's
  refusal for a configuration link to `/`.
- macOS `realpath` reports the stored case of every component on a
  case-insensitive volume, while `canonical_path` returns the supplied
  spelling; matching it would need an unverified macOS-only query, so the
  difference is recorded as a limitation alongside the execute-only parent
  limitation above. The Windows normalized-spelling test now requires the
  handle query by flipping the case of a mixed-case directory.

The final-`.` check, the rooted Unix targets and the permission-mode witness
were corrected after assessment of the first implementation: the check no
longer lists the directory, rooted Unix targets use the handle walk instead of
the authority canonicalizer (which skipped the check for opened absolute
targets), and the permission-mode tests probe under the active mode for both
`0444` and `0111`.

### 2026-12-31: whole-path link budget for the input walk

A named root is looked up as one complete path by the baseline
`std::fs::metadata`, so symbolic links in its ancestor path, the entry's own
link and the links in its target share one kernel lookup budget. Opening the
entry's parent through the resolver and then resolving the entry itself reset
that budget at the final name: on Linux a parent path with 40 links opened
while a link entry below it still hashed, although the baseline refuses the
combined 41 with `ELOOP`. `authority::lookup_path_counting` now reports the
links an ancestor lookup consumed, and the input walk carries that count in
`Entry::traversals` and in `Walk::traversals`, which `hash_directory` rebinds
through `Walk::within` for the entries below it. The entry's own link is added
in `hash_symlink` before `link_target::resolve_counting` continues from the
same count, and the walk refuses a combined chain past `MAX_SYMLINK_TRAVERSALS`
with the operating system's loop error. `input_hash`'s entry opening moved to
the child module `input_hash/walk/open.rs`, and the lookup wrappers moved to
`authority.rs`, so every file stays within the line budget. The controls are
`input_hash::link_tests::a_named_entry_continues_the_ancestor_paths_lookup_budget`
(comparing both sides with `std::fs::metadata`) and the positive spellings in
`authority::resolver::requirement_tests`, which now also compare
`canonical_path(within_outer)` and `lookup_path(within_outer)` with
`std::fs::canonicalize(within_outer)`.

### 2026-12-31: counted parent capability bound to the resolver's handle

The input walk kept the link count and the opened parent associated only by
spelling: `open_named_entry` resolved the ancestor path with
`lookup_path_counting` and then opened the returned canonical path with
`open_dir`. A replacement at that spelling between the count and the open could
still give the count and the opened tree different identities. The resolver now
returns the capability it reached while it counted the links:
`authority::resolver::resolved` holds `resolve_parent_counting` (the handle on
the containing directory, with the final component's name) and
`resolve_dir_counting` (the handle on a resolved directory, opened by the
walk's own final step). The walk reads the entry through that handle, so no
logical path is reopened after a count. `Resolver::ascend` now resolves `..`
from the open directory handle through `authority::open_parent_dir` instead of
reopening the canonical spelling, and the resolver's step methods moved to the
child module `authority/resolver/steps.rs` to stay within the line budget.
`input_hash::parent_tests` replaces the resolved parent's spelling after the
count and checks the returned capability still reads the original tree, not the
replacement.

### 2026-12-31: no-follow directory opens and the directory-spelling error kind

A component the resolver opens was classified with `symlink_metadata` and then
opened with `Dir::open_dir`, which follows a symbolic link. A directory
replaced by a link between those two calls was followed without being charged
to the walk's traversal count: on Linux a replacement chain of 40 links
followed by an entry link could hash a file the baseline lookup refuses with
`ELOOP`. The resolver now opens each directory component with
`cap_fs_ext::DirExt::open_dir_nofollow` (cap-fs-ext 4.0.3, matching cap-std),
so a link replacing a classified directory is refused by the open and then
followed through `Resolver::follow`, which charges the walk's own count. A
replacement link is followed as the baseline lookup would, including an
absolute target, which the walk re-anchors through its accepted authority path.
The same no-follow open now guards the input walk's directory entries:
`input_hash/walk/entry.rs` opens each classified directory through
`authority::open_dir_nofollow` and, when the refused open discovers a link,
hashes the entry as a link so `hash_symlink` charges it to the walk's traversal
count. A classified regular file is opened through `authority::open_nofollow`
(`cap_fs_ext::OpenOptionsFollowExt` with `FollowSymlinks::No`), so a link that
replaces the file before the read is reclassified as a link and charged the
same way. The input-walk cases in `input_hash/walk_open_tests.rs` replace a
directory in the open window through the test-only `before_entry_open` hook
(one matching a steady link tree, one whose replacement chain is refused with
the loop error) and replace a file in the read window. The link-target
resolver's directory opens bind to the count too:
`link_target/parts.rs::open_child` uses `authority::open_dir_nofollow` and
returns a discovered link to `RelativeWalk` (or the final-directory path) for
following and counting, so a link that replaces a target component cannot be
followed for free; `link_target/open_tests.rs` replaces both an intermediate
component and a final directory in the open window. Stamp-directory creation's
intermediate-component open uses the same no-follow open. On Windows, opening
the requested final directory through `resolve_dir_counting` previously
converted its `NotADirectory` to `NotFound`; the conversion remains for
interior components, where `std::fs::canonicalize` reports a missing descendant
of a file as absence, and the requested directory keeps the operating system's
`NotADirectory`, matching the baseline `file/` refusal.
`authority::resolver::windows_tests::a_directory_spelled_file_keeps_not_a_directory`
covers both kinds (not run locally, as Windows is not available here).
`authority::resolver::open_tests` installs the resolver's `before_open` hook to
replace the component in the classification-to-open window and checks the
relative replacement, an absolute replacement (followed by re-anchoring, not
refused by the sandbox) and past-budget links report the loop.

The same window was closed on the remaining paths. In the link-target resolver,
`follow_final_link` now starts a `RelativeWalk` with no pending components and
calls `RelativeWalk::follow`, so a rooted final replacement link re-anchors at
its own volume root instead of being read as a relative target from the current
handle; `link_target/open_tests.rs` adds an absolute final-replacement case.
The input walk's resolved non-directory target, previously read with
`Dir::metadata` and `Dir::read` that follow a replacement link, is classified
with `symlink_metadata` and read through `authority::open_nofollow`
(directories through `authority::open_dir_nofollow`); a link discovered there
is re-resolved through the counted walk, and `input_hash/walk_open_tests.rs`
adds a final link-target replacement whose chain exceeds the lookup bound.
`authority/create.rs` now opens and reopens a missing component with the
no-follow open and follows a discovered link through `Creation::follow` with
the shared count; `authority/create/open_tests.rs` installs a link in the open
window and the creation window through test-only hooks and checks the count,
the target and the past-budget loop for an intermediate component.
