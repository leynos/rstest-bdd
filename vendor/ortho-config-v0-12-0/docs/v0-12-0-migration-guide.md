# Migration guide from v0.11.0 to v0.12.0

Start by updating the OrthoConfig dependencies. An application that derives its
configuration and handles load errors generically can usually stop there. If it
uses nested environment variables, long inheritance chains, custom CLI
attributes, Windows paths, or generated documentation, check the relevant row
before upgrading.

| If the application…                                              | Review this change                                                                           |
| ---------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| Uses nested environment variables                                | [Check nested environment keys](#check-nested-environment-keys)                              |
| Relies on CLI defaults or uses renamed configuration fields      | [Review CLI and key precedence](#review-cli-and-key-precedence)                              |
| Matches a deserialization error to detect missing settings       | [Handle missing required values](#handle-missing-required-values)                            |
| Wraps a typed subcommand loader in a generic helper              | [Update subcommand bounds](#update-subcommand-bounds)                                        |
| Selects a configuration file explicitly                          | [Check explicit configuration selectors](#check-explicit-configuration-selectors)            |
| Pins a working directory or supplies Windows paths               | [Review Windows path shapes](#4-review-windows-path-shapes-on-an-injected-working-directory) |
| Loads a deeply nested chain of configuration files               | [Check the inheritance limit](#5-optionally-check-very-deep-extends-chains)                  |
| Declares options inside the nested `cli(...)` group              | [Correct nested CLI keys](#6-correct-nested-cli-keys-and-review-cli-spellings)               |
| Builds documentation or agent metadata with Rust struct literals | [Update metadata construction](#update-metadata-construction)                                |
| Calls the roff escaping helpers directly                         | [Update roff helper calls](#update-roff-helper-calls)                                        |
| Generates command documentation or snapshots agent context       | [Review generated documentation](#review-generated-documentation)                            |
| Wants more precise metadata or different localized output        | [Adopt new capabilities](#adopt-new-capabilities)                                            |

_Table 1: Upgrade checks by application behaviour._

## Update dependencies

Update the requirement for `ortho_config` in `Cargo.toml`. The same version
applies to any direct dependencies on `ortho_l10n`, `ortho_config_macros`, or
`ortho_config_test_helpers`, and to `cargo-orthohelp` if used as a library.
Update the installed `cargo-orthohelp` tool when generating documentation for
the upgraded application.

A v0.11.0 application starts with:

<!-- tested-example: migration-v0-12-dependencies-before -->
```toml
[dependencies]
ortho_config = { version = "0.11.0", features = ["yaml"] }
```

Change the version and keep any features the application already uses:

<!-- tested-example: migration-v0-12-dependencies-after -->
```toml
[dependencies]
ortho_config = { version = "0.12.0", features = ["yaml"] }
```

Run the application's tests and regenerate its published help and agent context
if it ships those artefacts.

## Check nested environment keys

`CsvEnv` now merges siblings such as `APP_DATABASE__URL` and
`APP_DATABASE__POOL_SIZE` under the same `database` object. This applies at any
depth, including CSV values at nested leaves.

A key set both as a scalar and as an object now returns a configuration error.
For example, if `APP_DATABASE` and `APP_DATABASE__URL` are both set, remove the
unintended variable or rename one of them so the paths no longer overlap. See
[merge nested environment variables](users-guide.md#merge-nested-environment-variables)
for the tested example and diagnostic.

## Review CLI and key precedence

An explicit CLI option takes precedence even when its value equals the
configured default. Leave the option out to allow an environment, profile or
file value to take effect.

For a renamed root field with Serde aliases, a higher layer can supply a
different accepted spelling. For a scalar, its value replaces the lower layer's
value. Collections follow their configured merge strategy. When both layers
supply items to an append vector, lower-layer items come first. A `null` in a
higher layer clears the accumulated vector. Ordinary fields still reject
duplicate spellings within a single layer. The
[configuration precedence guide](users-guide.md#build-the-first-layered-cli)
explains the rules for collections, nested fields and flattened children.

## Handle missing required values

When a derived loader finishes merging and finds required keys absent, it can
now return `OrthoError::MissingRequiredValues`. Use that variant when matching
absence explicitly. The report lists the missing paths in declaration order and
gives the available flags, environment variables and file keys. Update
exact-message assertions for this case. Localized Clap diagnostics now exclude
hidden commands from the fallback subcommand list. Suggestions supplied by Clap
still take precedence.

A present value, including an empty collection or `null`, counts as supplied at
this stage. Serde can still reject an invalid value, and requirements that the
derive cannot determine from the type still surface through deserialization.
The raw subcommand helpers that accept arbitrary `DeserializeOwned` types
retain their existing extraction behaviour.

See
[recover from missing required values](users-guide.md#recover-from-missing-required-values)
for a worked report, and
[nested types](users-guide.md#report-requirements-inside-nested-types) to
include a child's required fields.

## Update subcommand bounds

Typed `load_and_merge_subcommand_for*` helpers and the methods on
`SubcmdConfigMerge` now require `RequiredConfigSchema` in addition to their
existing bounds. This includes the matches-aware and injected-environment
forms. Add the bound to any generic wrapper that forwards to these loaders. On
a type that implements `OrthoConfig` by hand, derive or implement
`RequiredConfigSchema` if that type uses the typed loaders. Deriving
`OrthoConfig` already provides the schema.

The [subcommand guide](users-guide.md#give-each-subcommand-its-own-settings)
shows a derived type using the typed loaders.
[Source-injected subcommands](users-guide.md#inject-sources-into-a-subcommand)
show the same pattern for tests and embedding.

## Check explicit configuration selectors

With `ConfigDiscoveryBuilder::env_var`, a non-empty selector now requires the
selected file to load. A missing, unreadable or invalid file, a disabled
format, a broken `extends` chain, or a relative selector that cannot be
anchored produces an error even if an automatic candidate loads. An empty
environment selector selects nothing. An empty path passed to
`add_required_path` produces a required error.

Remove a stale selector from the environment to use automatic discovery, or
point it to a readable file in an enabled format. Update tests that expected
fallback after an invalid explicit selection. See
[the discovery outcomes](users-guide.md#handle-every-load_first-outcome) for
how applications can handle the result.

## 4. Review Windows path shapes on an injected working directory

An injected `EnvSource` can pin a working directory, and a path the environment
names — a config-path selector, `XDG_CONFIG_HOME`, `HOME`, `USERPROFILE`,
`APPDATA`, or `LOCALAPPDATA` — resolves against it unless the path is already
complete. v0.12.0 defines _complete_ as `Path::is_absolute()` and nothing
weaker, which changes two Windows shapes. Unix-likes are unaffected: `/x` is
absolute there.

### Drive-less rooted paths

A value such as `\config.toml` or `/users/x` has a root but no drive. It names
a location on whichever drive the process has current, not on the injected
directory's drive.

Before: derived discovery kept the value as written, so the candidate landed on
the process's drive.

After: it is joined to the injected directory, and the join keeps that
directory's drive, UNC share, or verbatim prefix. Pin a fully qualified
directory such as `C:\workspace` with `MapEnv::with_current_dir`. A value of
`\config.toml` in `DEMO_CONFIG_PATH` then resolves to `C:\config.toml`. The
`OrthoConfig` derive supplies that selector name for the prefix `DEMO_`. When
building `ConfigDiscovery` directly, set the selector explicitly with
`.env_var("DEMO_CONFIG_PATH")`. On a UNC (`\\server\share\workspace`) or
verbatim (`\\?\C:\workspace`) directory it resolves under that same prefix. See
[the tested discovery example](users-guide.md#test-discovery-without-changing-the-process-environment)
for the injected environment setup.

### Drive-relative paths

A value such as `C:config.toml` has a drive but no root. Windows resolves it
against that drive's own current directory, which is process state no injected
value can name, and `Path::join` replaces the base with it rather than
anchoring it.

Before: derived discovery passed it to `Path::join`, which discarded the
injected directory.

After: it contributes no candidate, and a home or base directory naming one is
simply dropped. A **configuration-path selector** naming one is different:
because a non-empty selector is an explicit choice, discovery records a
required error and the load fails. The selector event still reports
`state = "dropped"`, but that is telemetry, not the outcome. There is no way to
anchor the value against the injected directory, so the alternatives are
reading process state or failing the load; for an explicit selector, only the
latter keeps the choice from being silently ignored.

Derived discovery does not retry its home choice: a drive-relative `HOME`
leaves the home rung empty even when a fully qualified `USERPROFILE` is also
set. That matches the rule it already applied to a relative `HOME`, which was
resolved before anchoring and not revisited. Subcommand path discovery does
retry, because it tests each named value for usability before choosing.

### Subcommand path discovery

Subcommand path discovery has no working directory to anchor against, so it
requires `Path::is_absolute()` for a named `HOME` or `USERPROFILE` and for a
source's home or platform fallback. Both shapes are now unusable, exactly as a
plain relative value already was, and the ladder moves on to its next rung:

- `HOME` → `USERPROFILE` → `home_fallback()` keeps its order, and the first
  complete value wins. An incomplete `HOME` no longer blocks a complete
  `USERPROFILE`.
- `config_dir_fallback()` is still evaluated independently.

This applies only to the named and fallback values. On Unix-likes nothing
changes.

### What is not changed

- `ConfigPathSelector` values keep their meaning, including their spelling: the
  selector is resolved by the caller's chosen policy, which loads the path it
  supplies as written. Unlike the environment rungs, a policy selector does not
  pass through the anchoring step, so give it a fully qualified path if it must
  name a location on a particular Windows drive.
- Explicit and required explicit paths keep their spelling. They are supplied
  by the caller, who decides what they mean.
- Project roots are not reinterpreted.
- `XDG_CONFIG_DIRS` default selection is unchanged.
- In derived discovery on the process source, `current_dir()` is the process's
  own directory, so a drive-less rooted value resolves to the same location as
  before. Subcommand path discovery is different: it has no working directory,
  so a drive-less rooted `HOME` is now unusable even on the process source and
  the ladder advances to `USERPROFILE` or the fallback.

### Testing the change

A test that injects a working directory on Windows should pin a fully qualified
path. The shared injected-discovery fixture reports `C:\workspace` there; a bare
`\workspace` would leave the drive to the runner, and a relative directory
such as `workspace` would leave every anchored path relative too. A drive-less
rooted expectation is the fixture value joined to that directory, which is what
`ortho_config/tests/support/discovery_expect.rs::anchored` states.

See
[ADR-0029](adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md)
for the decision and its rejected alternatives, and "Use one environment and
inject the working directory" in the
[user's guide](users-guide.md#use-one-environment-and-inject-the-working-directory)
for the interface.

## 5. Optionally check very deep `extends` chains

`ortho_config::MAX_EXTENDS_DEPTH` documents the largest number of files a single
`extends` chain may name, counting the file that starts the chain. The limit
is 64.

A chain within the limit that parses and resolves successfully loads exactly as
before. A chain that would name more than the limit now returns
`OrthoError::ExtendsDepthExceeded`, whose payload names the limit and the chain
resolved so far, before the file that would exceed the limit is read, unless
parsing, path resolution, or cycle detection stops the walk first. The loader
walks chains iteratively, so a long chain no longer risks the process stack.

A repeat among admitted files is still reported as `OrthoError::CyclicExtends`,
including at the limit. A loop whose closing edge would only be reachable
beyond the limit is reported as the depth error instead, because the extra file
is rejected before its `extends` value is read. Ancestor-first layer ordering
is unchanged.

Most applications need no action. If you maintain a generated or unusually deep
configuration chain, confirm it stays within the limit, or flatten it so that
no single chain names more than 64 files.

## 6. Correct nested `cli(...)` keys and review CLI spellings

The nested `cli(...)` group now validates its keys. It accepts `long`, `short`,
`value_name`, and `hide_in_help`, and any other key is a compile error naming
that set. Previously an unknown key was accepted and discarded, so a near miss
such as `cli(no_short)` compiled while the derived flag was still emitted.
Remove or correct every unknown key; the top-level `#[ortho_config(...)]`
namespace still discards unknown keys for forwards compatibility.

Two spelling opt-outs are new. `cli_long = false` and `cli_short = false`
withhold a derived flag, in the flat keys and in the nested `cli(long = false)`
and `cli(short = false)` forms, so the generated parser and the documentation
metadata describe only the flags that exist. Giving either key the value `true`
is rejected: omit the key to derive the spelling.

Disabling both spellings makes a field configuration-only, like `skip_cli`. The
exception is a root `config_path` field, which must keep at least one spelling
because discovery reads the parsed argument unconditionally.

## Common errors and fixes

### `ExtendsDepthExceeded`

A chain that names more than `MAX_EXTENDS_DEPTH` files fails with a message
beginning `extends chain exceeds the maximum depth of 64 files:`.

The prefix is followed by the admitted chain, rendered as absolute paths joined
by ` -> `, ending at the file the loader refused to admit.

**Fix:** flatten the chain so that no single chain names more than 64 files. If
the files form a loop rather than a long chain, break the loop; a repeat among
admitted files is reported as `CyclicExtends` instead.

## Update metadata construction

Rust code that builds metadata directly has these source changes:

- Set `output: None` or supply a declaration in
  `ortho_config::docs::DocMetadata`, `cargo_orthohelp::schema::DocMetadata`,
  localized documentation metadata and `AgentCommand` literals. Keep the
  existing `renderer` value.
- Set `profile_field: None` or supply a `ProfileFieldExposure` in
  documentation `FieldMetadata` literals.
- Use `ProfilesDeclaration::unsupported()` or
  `ProfilesDeclaration::supported(selection)` in place of a
  `ProfilesDeclaration` literal. For code that set it explicitly, the public
  `list_command` field remains available on the constructed value.

The [cargo-orthohelp API guide](cargo-orthohelp-api-guide.md) shows how to
build agent context and run the structured-output rule. The
[profile metadata example](users-guide.md#keep-profile-values-out-of-generated-documentation)
shows how to attach a public list of profile names.

## Update roff helper calls

In `cargo_orthohelp::roff::escape`, rename `escape_macro_arg` calls to
`escape_quoted_arg`. Use `escape_unquoted_arg` for a bare token in a macro
argument list. The encoders, `bold` and `italic` now accept
`impl Into<RawText<'_>>`. Existing `&str` and `&String` callers can pass the
same values. Call `.as_ref()` to pass a string slice from a `Box<str>`,
`Arc<str>` or `Cow<'_, str>` whose reference previously coerced to `&str`.

## Review generated documentation

- Regenerate man pages if the application snapshots them. The generator
  escapes metadata according to whether it appears in body text, a quoted
  argument, or a bare token.

- Use a public, plain Rust type path such as `crate::config::Config` in
  `--root-type` or `package.metadata.ortho_config.root_type`. If the root
  configuration needs a generic specialization, give that specialization a
  public type alias and point the generator at the alias.
- Review agent-context snapshot changes when the package ships localized
  summaries. The generator now respects the first parseable requested locale,
  or the package's locale preference when no locale is requested, and can fall
  back to a same-language catalogue. The
  [locale selection rules](users-guide.md#choose-locales) explain resource
  requirements and fallback order.
- Readers accepting the versioned JSON schemas can continue to read
  existing documents. Documentation IR stays at 2.0 and agent context stays at
  1. If a consumer enforces a fixed set of keys, allow the optional new fields
  under command `output`, field `profile_field` and `profiles.redaction` or
  `profiles.available_names`. An omitted agent `output` block denotes an
  undeclared capability. In a declared block, `supports_json: false` explicitly
  declines that capability.

## Adopt new capabilities

- [Give one environment field its own value parser](users-guide.md#give-one-environment-field-its-own-value-parser)
  when composing a `CsvEnv` provider manually. A registered parser receives the
  raw value for its path and supplies the value stored in the layer.
- [Declare structured output and exit classes](users-guide.md#declare-structured-output-and-exit-classes)
  when an automation client needs to know which results may be machine
  readable. The declaration describes the CLI's output, while the application
  implements the behaviour.
- [Protect profile field values in generated documentation](users-guide.md#keep-profile-values-out-of-generated-documentation)
  to retain a field's public description while withholding its default,
  examples and possible values from generated artefacts. Keep protected values
  out of help prose as well.
- [Validate skill manifests against commands](users-guide.md#validate-skill-manifests-against-commands)
  to check that declared paths and long flags exist in the effective command
  surface. Feed the validator the command surface the application exposes.
- [Use the Cargo subcommand template](users-guide.md#derive-based-template)
  when publishing a `cargo <name>` tool that uses a derive-based Clap parser.

### Choose whether Fluent adds Unicode isolation marks

Fluent normally surrounds eligible interpolations with invisible Unicode
isolation marks. These help preserve the order of mixed-direction text. Some
terminals render the marks as boxes, and snapshots can detect them even when
the terminal does not display them.

Pass `with_use_isolating(false)` on `FluentLocalizerBuilder` to disable the
marks Fluent adds when formatting embedded and consumer messages, including
built-in Clap diagnostics. Leaving the option unset preserves each bundle's
setting. If the application supplies a prebuilt bundle, an explicit `true` or
`false` overrides that bundle's choice. The last setting wins, and the builder
applies it when it constructs the localizer.

See
[the tested localization example](users-guide.md#remove-unicode-isolation-marks-from-localized-output)
for the setup and resulting output.
