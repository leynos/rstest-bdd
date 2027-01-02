//! Shared fake-Cargo fixtures for the boundary tests.
//!
//! A local shell script stands in for `cargo` and for each test binary, so
//! metadata, builds, and dumps exercise the real supervisor and the real
//! decode/classify/admit path without compiling anything. Unix-only: creating
//! executable script fixtures needs Unix permissions.

use std::{
    fmt::Write as _,
    io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use cap_std::{
    ambient_authority,
    fs::{Dir, Permissions, PermissionsExt as _},
};
use rstest_bdd_harness::nested_cargo::NestedCargoEnv;
use serde_json::json;

use super::super::{super::limits::RegistryLimits, CargoCommands};

/// A generous default limit set; individual cases tighten one bound.
pub(crate) fn limits() -> RegistryLimits {
    RegistryLimits {
        stream_bytes: 1024 * 1024,
        record_bytes: 512 * 1024,
        registry_bytes: 1024 * 1024,
        registry_entries: 4096,
    }
}

/// A short invocation timeout for cases with deliberate sleeps.
pub(crate) const SHORT_TIMEOUT: Duration = Duration::from_millis(400);

/// A generous invocation timeout for cases expected to finish promptly.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(10);

/// Write an executable shell script inside `directory`, creating parents.
pub(crate) fn write_script(
    directory: &Dir,
    relative: &Path,
    body: impl AsRef<str>,
) -> io::Result<()> {
    let body = body.as_ref();
    if let Some(parent) = relative.parent() {
        directory.create_dir_all(parent)?;
    }
    directory.write(relative, format!("#!/bin/sh\n{body}\n"))?;
    directory.set_permissions(relative, Permissions::from_mode(0o755))
}

/// One scratch directory holding the fake cargo and test binaries.
pub(crate) struct FakeProject {
    directory: tempfile::TempDir,
    root: Dir,
}

impl FakeProject {
    /// Create an empty scratch project with `bin/` and `target/`.
    pub(crate) fn new() -> io::Result<Self> {
        let directory = tempfile::tempdir()?;
        let root = Dir::open_ambient_dir(directory.path(), ambient_authority())?;
        root.create_dir_all("target")?;
        root.create_dir_all("bin")?;
        Ok(Self { directory, root })
    }

    pub(crate) fn root(&self) -> &Path { self.directory.path() }

    /// The capability over the scratch project directory.
    pub(crate) fn dir(&self) -> &Dir { &self.root }

    /// The path of the fake `cargo` script this project writes.
    pub(crate) fn cargo_script(&self) -> PathBuf { self.root().join("fake-cargo") }

    /// Write a test-binary script under `bin` and return its absolute path.
    pub(crate) fn binary(&self, name: &str, body: impl AsRef<str>) -> io::Result<PathBuf> {
        let body = body.as_ref();
        let relative = Path::new("bin").join(name);
        write_script(&self.root, &relative, body)?;
        Ok(self.root().join(relative))
    }

    /// Write the fake `cargo` script and return the command source that runs it.
    pub(crate) fn cargo(
        &self,
        metadata: &str,
        build_body: impl AsRef<str>,
    ) -> io::Result<FakeCargo> {
        let build_body = build_body.as_ref();
        let script = self.cargo_script();
        let body = format!(
            concat!(
                "case \"$1\" in\n",
                "metadata) printf '%s\\n' '{metadata}' ;;\n",
                "build)\n",
                "{build_body}\n",
                "  ;;\n",
                "*) echo \"unexpected fake cargo call: $1\" >&2; exit 64 ;;\n",
                "esac\n",
            ),
            metadata = metadata,
            build_body = build_body,
        );
        write_script(&self.root, Path::new("fake-cargo"), &body)?;
        Ok(FakeCargo { script })
    }
}

/// The fake command source handed to `collect_registry_using`.
pub(crate) struct FakeCargo {
    pub(crate) script: PathBuf,
}

impl CargoCommands for FakeCargo {
    fn metadata_command(&self) -> Command {
        let mut command = Command::new(&self.script);
        command.arg("metadata");
        command
    }

    fn build_command(&self, _env: &NestedCargoEnv, _cwd: &Path) -> Command {
        let mut command = Command::new(&self.script);
        command.arg("build");
        command
    }
}

/// The metadata JSON a fake `cargo metadata` prints for `targets`.
pub(crate) fn metadata_json(root: &Path, targets: &[&str]) -> String {
    let targets: Vec<_> = targets
        .iter()
        .map(|name| {
            json!({
                "name": name,
                "kind": ["test"],
                "src_path": format!("{}/tests/{name}.rs", root.display()),
            })
        })
        .collect();
    json!({
        "packages": [{
            "name": "fake-pkg",
            "version": "0.1.0",
            "id": "path+file:///fake#fake-pkg@0.1.0",
            "dependencies": [],
            "targets": targets,
            "features": {},
            "manifest_path": format!("{}/Cargo.toml", root.display()),
        }],
        "workspace_members": ["path+file:///fake#fake-pkg@0.1.0"],
        "resolve": null,
        "target_directory": format!("{}/target", root.display()),
        "workspace_root": root.display().to_string(),
        "version": 1,
    })
    .to_string()
}

/// One `compiler-artifact` line naming `executable` for target `name`.
pub(crate) fn compiler_message_line(name: &str, executable: &Path) -> String {
    json!({
        "reason": "compiler-artifact",
        "package_id": "path+file:///fake#fake-pkg@0.1.0",
        "target": {
            "name": name,
            "kind": ["test"],
            "src_path": format!("/fake/tests/{name}.rs"),
        },
        "profile": {
            "opt_level": "0",
            "debug_assertions": true,
            "overflow_checks": true,
            "test": true,
        },
        "features": [],
        "filenames": [executable.display().to_string()],
        "executable": executable.display().to_string(),
        "fresh": false,
    })
    .to_string()
}

/// A shell `case` arm for build target `name` printing `lines` to stdout.
pub(crate) fn build_arm(name: &str, lines: &[String]) -> String {
    let mut arm = format!("{name})\n");
    for line in lines {
        // Writing into a String is infallible, so the result needs no error arm.
        let _ = writeln!(arm, "    printf '%s\\n' '{line}'");
    }
    arm.push_str("    ;;\n");
    arm
}

/// A build body that selects the `--test` argument and dispatches on it.
pub(crate) fn build_body(arms: &[String]) -> String {
    format!(
        concat!(
            "  target=\"\"\n",
            "  previous=\"\"\n",
            "  for argument in \"$@\"; do\n",
            "    if [ \"$previous\" = \"--test\" ]; then target=\"$argument\"; fi\n",
            "    previous=\"$argument\"\n",
            "  done\n",
            "  case \"$target\" in\n",
            "{arms}",
            "  *) echo \"unknown fake target: $target\" >&2; exit 64 ;;\n",
            "  esac\n",
        ),
        arms = arms.concat(),
    )
}

/// A dump document with one step named `pattern`.
pub(crate) fn dump_with_step(pattern: &str) -> String {
    json!({
        "steps": [{
            "keyword": "Given",
            "pattern": pattern,
            "file": "f.feature",
            "line": 1,
            "used": false,
        }],
        "scenarios": [],
        "bypassed_steps": [],
    })
    .to_string()
}

/// A dump body printing `dump` on stdout.
pub(crate) fn print_dump(dump: impl AsRef<str>) -> String {
    let dump = dump.as_ref();
    format!("printf '%s\\n' '{dump}'")
}
