# Provenance of the imported OrthoConfig v0.12.0 guides

This document records where the imported OrthoConfig guides came from. It
exists so that a reader can confirm the imported text has not drifted from the
upstream release without having to trust the commit that added it.

The imported files are verbatim copies. Their text is not edited locally, not
reformatted, and not corrected. Anything this repository needs to say about
OrthoConfig beyond the upstream text belongs in the design document, in an
architectural decision record (ADR), or in the users' guide, not in the
imported files.

## Source revision

The guides were taken from the `leynos/ortho-config` repository at the
`v0.12.0` release tag.

_Table 1: The resolved source revision._

| Item           | Value                                      |
| -------------- | ------------------------------------------ |
| Repository     | <https://github.com/leynos/ortho-config>   |
| Tag            | `v0.12.0`                                  |
| Tag object     | `33317381aeab22b4639aa1733658b1c23e2baa2a` |
| Commit         | `00d273c3bf3fa0b8009195c67be354df907c4a41` |
| Commit subject | `Prepare OrthoConfig v0.12.0 (#778)`       |

The tag is annotated: its object identifier differs from the commit it peels
to. Both identifiers were resolved independently of the issue text by reading
`refs/tags/v0.12.0` through the GitHub API and then reading the commit it
names. The resolved pair matches the pair named in issue #1003 exactly, so
there is no differing tag resolution to report.

The import was made from the commit, not from the tag name and not from a
branch or a latest-documentation URL, so re-tagging the repository upstream
cannot silently change what this repository records.

## Imported files

_Table 2: Source paths, destination paths, and checksums._

| Upstream path                     | Repository path                                               | SHA-256                                                            |
| --------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`             | `docs/ortho-config-users-guide.md`                            | `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf` |
| `docs/v0-11-0-migration-guide.md` | `docs/ortho-config-v0-11-0-migration-guide.md`                | `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da` |
| `docs/v0-12-0-migration-guide.md` | `docs/ortho-config-v0-12-0-migration-guide.md`                | `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1` |
| `docs/users-guide.md`             | `vendor/ortho-config-v0-12-0/docs/users-guide.md`             | `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf` |
| `docs/v0-11-0-migration-guide.md` | `vendor/ortho-config-v0-12-0/docs/v0-11-0-migration-guide.md` | `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da` |
| `docs/v0-12-0-migration-guide.md` | `vendor/ortho-config-v0-12-0/docs/v0-12-0-migration-guide.md` | `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1` |

The checksums were taken from the upstream files at commit `00d273c3` and
re-taken from both the requested flat imports and the link-preserving copies;
all six checksums match. To check a copy, run `sha256sum` on the repository
path and compare it with Table 2.

The imported guides contain relative links to one another using their upstream
filenames (`users-guide.md`, `v0-11-0-migration-guide.md` and
`v0-12-0-migration-guide.md`). The repository's project guide already owns
`docs/users-guide.md`, so those names cannot be restored beside the requested
flat imports without changing its meaning. Exact copies with upstream filenames
therefore live at `vendor/ortho-config-v0-12-0/docs/`. The documentation index
points to these copies, whose relative links resolve within the pinned upstream
layout.

The requested flat imports under `docs/` retain their upstream-relative links
unchanged. In this repository, those links can resolve to unrelated project
files or to paths that are absent. The flat imports are retained as the exact
source copies and are not linked from `docs/contents.md`; follow links from the
vendor copies, which are the indexed, link-safe versions.

The historical v0.10.0 flat guide
(`docs/ortho-config-v0-10-0-migration-guide.md`) is retained unchanged. Its
provenance record (`docs/ortho-config-v0-10-0-provenance.md`) gains a dated
note recording that the flat `docs/ortho-config-users-guide.md` path now
carries v0.12.0, while the v0.10.0 users' guide remains available byte-for-byte
in its link-preserving mirror at
`vendor/ortho-config-v0-10-0/docs/users-guide.md`. Replacing the flat users'
guide changes the current guide only; it does not rewrite the historical text.

## Link-preserving mirror

The mirror also contains byte-for-byte copies of the relative-link targets
outside the three imported guides. Each target is the file or directory README
at the immutable source commit, so a link from an imported guide resolves
without contacting the network.

_Table 3: Relative-link targets mirrored beside the guides._

| Upstream path                                                               | Mirror path                                                                                             |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `CHANGELOG.md`                                                              | `vendor/ortho-config-v0-12-0/CHANGELOG.md`                                                              |
| `README.md`                                                                 | `vendor/ortho-config-v0-12-0/README.md`                                                                 |
| `docs/developers-guide.md`                                                  | `vendor/ortho-config-v0-12-0/docs/developers-guide.md`                                                  |
| `docs/cargo-orthohelp-api-guide.md`                                         | `vendor/ortho-config-v0-12-0/docs/cargo-orthohelp-api-guide.md`                                         |
| `docs/cargo-orthohelp-design.md`                                            | `vendor/ortho-config-v0-12-0/docs/cargo-orthohelp-design.md`                                            |
| `docs/v0-9-0-migration-guide.md`                                            | `vendor/ortho-config-v0-12-0/docs/v0-9-0-migration-guide.md`                                            |
| `docs/v0-10-0-migration-guide.md`                                           | `vendor/ortho-config-v0-12-0/docs/v0-10-0-migration-guide.md`                                           |
| `docs/adrs/adr-0004-cargo-external-subcommand-entry-point.md`               | `vendor/ortho-config-v0-12-0/docs/adrs/adr-0004-cargo-external-subcommand-entry-point.md`               |
| `docs/adrs/adr-0016-dual-renderer-metadata-surface.md`                      | `vendor/ortho-config-v0-12-0/docs/adrs/adr-0016-dual-renderer-metadata-surface.md`                      |
| `docs/adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md` | `vendor/ortho-config-v0-12-0/docs/adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md` |
| `examples/hello_world/README.md`                                            | `vendor/ortho-config-v0-12-0/examples/hello_world/README.md`                                            |
| `ortho_l10n/README.md`                                                      | `vendor/ortho-config-v0-12-0/ortho_l10n/README.md`                                                      |

These pointer copies were taken at the same commit as the guides. Their
checksums are recorded below so the mirror itself can be audited.

_Table 4: Checksums of the mirrored relative-link targets._

| Mirror path                                                                 | SHA-256                                                            |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| `CHANGELOG.md`                                                              | `e900c3409a2533af6abe1e2082bd863e3b88b10d7e34c64213de13bfb3e9e591` |
| `README.md`                                                                 | `62817f9f7d094439e490dcf7d266114c514f76e08ac5b7bc476bd16e28677f3a` |
| `docs/developers-guide.md`                                                  | `882df149828e85e77d6026c241c835086cf052312abe27536ff6ba03077ae0a0` |
| `docs/cargo-orthohelp-api-guide.md`                                         | `59ea64b14382df3b3eca1f1d741ff1d8de74f116a0f16300617cd7a72554a97f` |
| `docs/cargo-orthohelp-design.md`                                            | `3db1be69290324ab57c4432e7fc907ff6f30f1eb4adbe4def6478f7769bd6a2e` |
| `docs/v0-9-0-migration-guide.md`                                            | `c174c424f91c055201d6a8ec644b0a3b2c7aa681ffbd052d9d6152d78eb2f49d` |
| `docs/v0-10-0-migration-guide.md`                                           | `b5331aa6cfcc07b3dcd188c620db98d0a1a1f13b0c8ef96d88913d701bca25bf` |
| `docs/adrs/adr-0004-cargo-external-subcommand-entry-point.md`               | `8ce6f257c0444bb9246f76a3fb6a448423a89e084d9b0184477d9fcc2ebb9a07` |
| `docs/adrs/adr-0016-dual-renderer-metadata-surface.md`                      | `9c1bb967122263055cd144ffe51debeeac3557dfb592cbd4d004fac39ba5038b` |
| `docs/adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md` | `cecff9cb187ef9d06b660e672b7851f1cfe060279f821362c7a84f4c023f8d9e` |
| `examples/hello_world/README.md`                                            | `72fc4514afc322e3ebbe3c5094596df782209da2cc125e8c7e0757ea86fb94d9` |
| `ortho_l10n/README.md`                                                      | `9807ced6bbcd496cda3d008c57bdbb8c5ab464af49468054ca4239e545588535` |

### Bounded mirror scope

The mirror is one hop deep. It contains the three imported guides themselves
(Table 2) and their direct relative-link targets (Table 3), but not the
transitive closure of those targets. A link inside a mirrored target to one of
the three guides, such as the developers' guide's `users-guide.md` links,
therefore resolves locally. A link to a file outside that set does not.
Examples include
`docs/adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md` and
`docs/agent-native-cli-design.md`, which the API and design guides cite as the
canonical field-ownership and compatibility references.

Read such a target at the immutable source commit, for example:

<https://github.com/leynos/ortho-config/blob/00d273c3bf3fa0b8009195c67be354df907c4a41/docs/agent-native-cli-design.md>

Mirroring the whole upstream documentation tree would duplicate 117 maintained
files (about 4.9 MB at this commit) in this repository. The bounded set is
deliberate: it makes the imported guides' own links resolve while keeping the
import small enough to audit.

## Corrections recorded outside the imported text

The imported files are not edited. Where an upstream cross-reference points at
the wrong section, the correction is recorded here instead.

### Profile-name instructions in the v0.12.0 migration guide

The imported v0.12.0 migration guide links the "profile metadata example" to
`users-guide.md#keep-profile-values-out-of-generated-documentation`. That
section describes field redaction, not how to attach a public list of profile
names. The `with_available_names` builder is documented in
`vendor/ortho-config-v0-12-0/docs/developers-guide.md` under "Agent context".
Read the vendored developers' guide for that step; the upstream text remains
unchanged.

### Example source for `hello_world`

The mirror contains the upstream example README only. The example's source is
not part of this workspace, so `cargo run -p hello_world` cannot run in this
checkout. `vendor/ortho-config-v0-12-0/examples/hello_world/SOURCE.md` records
the pinned upstream location; the README itself is unedited.

## Version boundary

The imported guides describe OrthoConfig v0.12.0 and nothing later. Statements
in the imported text that a capability is not yet available, or is planned, are
accurate for v0.12.0 and must not be read as describing a later release. The
guides are not updated in step with upstream `main`.

Two consequences constrain the integration. First, OrthoConfig v0.12.0 declares
Rust 1.89.0, which `crates/cargo-bdd` already requires, so the workspace's Rust
1.88 library floor is unaffected. Second, the dependency is taken with its
default features (`serde_json` and `toml`), because this application discovers
TOML files only and the repository has no need for the `json5`, `yaml` or
`metrics` features.
