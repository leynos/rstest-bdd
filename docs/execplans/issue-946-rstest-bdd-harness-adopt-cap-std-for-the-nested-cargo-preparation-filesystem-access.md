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
- [x] 2026-12-08: ExecPlan written.
- [ ] Milestone 1: add `preparation/authority.rs`; convert stamp read, stamp
      write and invalidation. Commit.
- [ ] Milestone 2: convert `layout` (with `layout/walk.rs`) and
      `artefacts::state`. Commit.
- [ ] Milestone 3: convert `input_hash`, `input_hash/config.rs` and
      `profiles.rs`; move `cap-std` to a normal dependency. Commit.
- [ ] Milestone 4: docs in `developers-guide.md`, full gates, CodeRabbit.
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
- `crates/rstest-bdd-harness/Cargo.toml` already carries `cap-std` and `camino`,
  but only as dev-dependencies.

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

Pending.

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
   (`grep -rn 'std::fs\\|\\bfs::'`).
5. Confirm `git diff` leaves the stamp grammar and recorded-name ordering
   untouched.
