# OrthoConfig

*One Rust struct keeps every configuration source on the straight and narrow.*

[![Ask DeepWiki][dw]][deepwiki] [![Crates.io Version][crates]][package]

> **TL;DR:** Derive `OrthoConfig`, call `load()`, and let your users choose
> defaults, configuration files, environment variables, or command-line
> options. OrthoConfig handles the naming, discovery, and precedence.

______________________________________________________________________

## Why OrthoConfig?

Configuration plumbing starts small, then quietly takes over the kitchen. Every
new setting needs a CLI flag, an environment variable, a file key, merge rules,
and useful errors when something goes wrong.

OrthoConfig lets you describe that setting once, in the Rust struct your
application already needs. From there it gives you:

- **less glue:** derive the interface instead of hand-wiring `clap`, Serde, and
  file discovery;
- **familiar choices:** users can reach for a flag, an environment variable, or
  a configuration file;
- **unsurprising overrides:** command-line values beat environment values,
  which beat files and defaults; and
- **one source of truth:** the same metadata can generate human help, agent
  context, man pages, and Windows PowerShell help.

You get to spend more time on what your application does—and less time teaching
four configuration systems to agree.

______________________________________________________________________

## Quick start

Start in a Rust binary project. If you need one, run `cargo new hello-config`
and open the new directory. The published crate supports Rust 1.89 and later.

### Installation

Add OrthoConfig and Serde to `Cargo.toml`:

<!-- tested-example: readme-install -->
```toml
[dependencies]
ortho_config = "0.12.0"
serde = { version = "1.0", features = ["derive"] }
```

OrthoConfig re-exports its derive macros and the parsing crates the generated
code needs, so these two dependencies are enough to start.

### Basic usage

Replace `src/main.rs` with this small example:

<!-- tested-example: readme-main -->
```rust
use ortho_config::{OrthoConfig, OrthoResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "HELLO_")]
struct Config {
    #[ortho_config(default = String::from("127.0.0.1"))]
    host: String,

    #[ortho_config(default = 8080)]
    port: u16,
}

fn main() -> OrthoResult<()> {
    let config = Config::load()?;
    println!("Listening on {}:{}", config.host, config.port);
    Ok(())
}
```

The same fields are now available as CLI options and `HELLO_HOST` or
`HELLO_PORT` environment variables. Command-line values take precedence:

<!-- tested-example: readme-run -->
```console
$ cargo run -- --host 0.0.0.0 --port 3000
Listening on 0.0.0.0:3000
```

The program prints the merged settings. The same values can also come from a
TOML file when you are ready to share settings between runs.

### Where to go next

The [user's guide][users-guide] picks up exactly where this example stops and
adds one practical task at a time. Jump straight to the part you need:

- [read settings from a file and the environment][guide-surface];
- [switch a configured boolean off for one run][guide-boolean];
- [give each subcommand its own settings][guide-subcommands];
- [switch between named profiles such as `staging`][guide-profiles];
- [test configuration loading without touching the process
  environment][guide-testing]; or
- [generate man pages, PowerShell help, and agent context][guide-docs].

### Install the documentation generator

`cargo-orthohelp` turns the same metadata into man pages, Windows PowerShell
help, and compact agent context. It ships prebuilt binaries for Linux, macOS,
and Windows on x86-64, and for Linux and macOS on aarch64. Install one without
compiling:

<!-- tested-example: readme-binstall -->
```console
cargo binstall --disable-strategies compile cargo-orthohelp
```

Each release archive is published with a `.sha256` sidecar, so a download can
be verified with `sha256sum --check`.

Prebuilt archives start at `cargo-orthohelp` 0.9.1; 0.9.0 and earlier carry
none, so pin at least 0.9.1 when disabling the compile strategy.
`cargo install cargo-orthohelp` remains available where a source build is
preferred.

______________________________________________________________________

## Features

- **Layered configuration:** combine typed defaults, configuration files,
  environment variables, and command-line arguments predictably.
- **Convention without confinement:** get idiomatic names such as
  `--log-level`, `APP_LOG_LEVEL`, and `log_level`, then customize the public
  names that matter.
- **Practical file support:** discover configuration across platforms, extend
  base files, stack system, user, and project files, and choose how collections
  merge.
- **Named profiles:** opt into `[profile.<name>]` overlays selected with
  `--profile` or an environment variable, with structured errors for unknown
  names.
- **CLI-shaped configuration:** support subcommands, explicit `--flag=false`
  overrides, localized help, and rich source-aware errors without building a
  second settings model.
- **Hermetic testing:** inject environment variables and discovery inputs
  through `MapEnv`, so tests never mutate the process environment.
- **Cargo external subcommands:** use a [hand-built or derive-based
  parser][cargo-external-subcommands] with Cargo’s injected subcommand token.
- **Documentation from code:** generate man pages, Windows PowerShell help,
  human documentation, and compact agent context with `cargo-orthohelp`.
- **Agent-native contracts:** declare whether a command prompts or mutates
  state, and check the result with an opt-in policy report.
- **Production-friendly instrumentation:** opt into structured tracing and
  low-cardinality metrics while keeping global setup in the application.

______________________________________________________________________

## Cargo subcommands

Cargo runs `cargo <name> [OPTIONS]` by finding a `cargo-<name>` executable and
passing `<name>` as the first argument after the executable path. A parser that
models only `cargo-demo [OPTIONS]` rejects that token.

Name the installed binary `cargo-demo` and add the derive wrapper:

<!-- tested-example: readme-cargo-derive-dependencies -->
```toml
[package]
name = "cargo-demo"
version = "0.1.0"
edition = "2024"

[dependencies]
ortho_config = "0.12.0"
clap = { version = "4.5", features = ["derive"] }
serde = { version = "1.0", features = ["derive"] }
tracing = "0.1"
tracing-subscriber = "0.3"
```

<!-- tested-example: readme-cargo-derive-subcommand -->
```rust
use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "cargo", bin_name = "cargo-demo")]
struct Cli {
    #[command(subcommand)]
    command: CargoSubcommand,
}

#[derive(Subcommand)]
enum CargoSubcommand {
    Demo(DemoArgs),
}

#[derive(Args)]
struct DemoArgs {
    /// Print additional diagnostics.
    #[arg(long)]
    verbose: bool,
}

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .without_time()
        .with_ansi(false)
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    match cli.command {
        CargoSubcommand::Demo(args) => {
            tracing::debug!(verbose = args.verbose, "Cargo subcommand accepted");
            // Hand `args` to the rest of the application.
        }
    }
}
```

`name = "cargo"` describes the synthetic parent, and `bin_name = "cargo-demo"`
names the installed binary, so help renders `Usage: cargo-demo <COMMAND>` and
`Usage: cargo-demo demo [OPTIONS]`. The wrapper accepts both
`cargo demo --verbose` and `cargo-demo demo --verbose`; a flat
`cargo-demo --verbose` fails because the subcommand is required. Matching
`Cli.command` yields `DemoArgs`, which the rest of the application consumes.

Install the example with `cargo install --path .`. Cargo installs binaries into
the `bin` directory of its install root, which is `~/.cargo/bin` by default and
`$CARGO_INSTALL_ROOT/bin` when that variable is set. That directory must be on
`PATH` for `cargo demo` to find `cargo-demo`. The package name, `bin_name`, and
the `Demo` variant must agree: `cargo demo` looks for `cargo-demo` and passes
`demo` as `argv[1]`.

This is entry-point structure only: it does not change `OrthoConfig`'s merge
precedence or add a second configuration-loading pathway. To load and merge
configuration for the selected command, extend the options struct with `Parser`,
`Deserialize`, `Serialize`, `Default`, and `OrthoConfig` derives, then call
`load_and_merge_with_matches` on the parsed value with the inner `ArgMatches`;
[Load configuration for the selected command][guide-cargo-merge] shows the
complete adaptation. The [user's guide][cargo-external-subcommands] explains
the help strings, tracing, and the hand-built `clap::Command` helper.

______________________________________________________________________

## What’s new in v0.12.0

Derived loaders can report several missing settings together and show where to
supply each one. Nested environment variables can set sibling keys under the
same configuration object. If you publish command documentation, you can
describe structured output, protect profile field values in generated
artefacts, and validate a skill manifest against your commands. Agent-context
summaries now follow the requested locale when a matching catalogue is
available.

[Upgrading from v0.11.0][migration-guide-v0-12]? Check the migration guide for
changes that affect environment keys, error handling, and generated
documentation.

______________________________________________________________________

## Learn more

- [User's guide][users-guide] — build a real CLI one practical task at a time,
  with worked examples.
- [v0.12.0 migration guide][migration-guide-v0-12] — check compatibility and
  adopt new capabilities when you upgrade from v0.11.0.
- [v0.11.0 migration guide][migration-guide-v0-11] — upgrade from v0.10.0,
  including renderer metadata and test changes.
- [v0.10.0 migration guide][migration-guide-v0-10] — upgrade from v0.9.0; most
  applications need no code changes, and the guide says which ones do.
- [v0.9.0 migration guide][migration-guide] — upgrade from v0.8.0, separating
  required migrations from improvements that can be adopted when useful.
- [Hello World application][hello-world] — explore a complete,
  multi-module example with localization and generated help.
- [API documentation](https://docs.rs/ortho_config) — look up individual
  traits, attributes, and types.
- [Developer's guide][developers-guide] — build, test, and contribute to
  OrthoConfig.
- [Changelog][changelog] — review released features, fixes, and compatibility
  notes.
- [Design document][design] — understand the architecture and guiding
  decisions.
- [Roadmap][roadmap] — see what has landed and what comes next.

______________________________________________________________________

## Licence

OrthoConfig is distributed under the [ISC licence][licence].

______________________________________________________________________

## Contributing

Found a rough edge, a missing example, or an idea that would make configuration
less of a chore? Contributions are welcome. Start with the
[developer's guide][developers-guide] and the repository's
[contributor guidance][contributor-guidance].

[cargo-external-subcommands]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#cargo-external-subcommand-entry-points
[changelog]: https://github.com/leynos/ortho-config/blob/main/CHANGELOG.md
[contributor-guidance]: https://github.com/leynos/ortho-config/blob/main/AGENTS.md
[crates]: https://img.shields.io/crates/v/ortho_config "crates.io package"
[deepwiki]: https://deepwiki.com/leynos/ortho-config
[design]: https://github.com/leynos/ortho-config/blob/main/docs/design.md
[developers-guide]: https://github.com/leynos/ortho-config/blob/main/docs/developers-guide.md
[dw]: https://deepwiki.com/badge.svg
[guide-boolean]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#switch-a-boolean-off-from-the-command-line
[guide-docs]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#generate-help-from-the-same-metadata
[guide-profiles]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#switch-between-named-profiles
[guide-subcommands]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#give-each-subcommand-its-own-settings
[guide-surface]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#see-the-configuration-surface
[guide-testing]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#test-discovery-without-changing-the-process-environment
[hello-world]: https://github.com/leynos/ortho-config/tree/main/examples/hello_world
[licence]: https://github.com/leynos/ortho-config/blob/main/LICENSE
[migration-guide]: https://github.com/leynos/ortho-config/blob/main/docs/v0-9-0-migration-guide.md
[migration-guide-v0-10]: https://github.com/leynos/ortho-config/blob/main/docs/v0-10-0-migration-guide.md
[migration-guide-v0-12]: https://github.com/leynos/ortho-config/blob/main/docs/v0-12-0-migration-guide.md
[migration-guide-v0-11]: https://github.com/leynos/ortho-config/blob/main/docs/v0-11-0-migration-guide.md
[package]: https://crates.io/crates/ortho_config
[roadmap]: https://github.com/leynos/ortho-config/blob/main/docs/roadmap.md
[users-guide]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md
[guide-cargo-merge]: https://github.com/leynos/ortho-config/blob/main/docs/users-guide.md#load-configuration-for-the-selected-command
