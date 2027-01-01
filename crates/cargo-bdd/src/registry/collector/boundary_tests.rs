//! Boundary tests that drive the whole collection loop with fake programs.
//!
//! Metadata, builds, and dumps exercise the real supervisor and the real
//! decode/classify/admit path without compiling anything. The fake programs are
//! local shell scripts; see the `boundary` module's support helpers.
#![cfg(unix)]

use std::{io, path::Path, time::Duration};

use serde_json::json;

use super::{
    boundary::support::{
        FakeProject,
        SHORT_TIMEOUT,
        TIMEOUT,
        build_arm,
        build_body,
        compiler_message_line,
        dump_with_step,
        limits,
        metadata_json,
        print_dump,
        write_script,
    },
    collect_registry_using,
};

/// Collect from a project, mapping the eyre error into an `io::Error`.
fn collect(
    cargo: &impl super::CargoCommands,
    bounds: super::super::limits::RegistryLimits,
    timeout: Duration,
) -> io::Result<super::super::RegistryDump> {
    collect_registry_using(cargo, bounds, timeout).map_err(io::Error::other)
}

#[test]
fn dumps_merge_in_sorted_binary_path_order() -> io::Result<()> {
    let project = FakeProject::new()?;
    let bin_a = project.binary("bin-a", &print_dump(&dump_with_step("first")))?;
    let bin_b = project.binary("bin-b", &print_dump(&dump_with_step("second")))?;
    // The build lists the binaries in reverse sorted order; selection sorts.
    let arms = build_body(&[
        build_arm("one", &[compiler_message_line("one", &bin_b)]),
        build_arm("two", &[compiler_message_line("two", &bin_a)]),
    ]);
    let cargo = project.cargo(&metadata_json(project.root(), &["one", "two"]), &arms)?;

    let registry = collect(&cargo, limits(), TIMEOUT)?;
    let patterns: Vec<_> = registry.steps.iter().map(|s| s.pattern.as_str()).collect();
    assert_eq!(
        patterns,
        vec!["first", "second"],
        "bin-a resolves before bin-b, so its dump must come first",
    );
    Ok(())
}

#[test]
fn full_pipes_are_drained_without_deadlock() -> io::Result<()> {
    let project = FakeProject::new()?;
    // A dump well over a 64 KiB pipe buffer: 256 steps of ~400 bytes each.
    let pattern = "p".repeat(350);
    let steps: Vec<_> = (0..256)
        .map(|_| {
            json!({
                "keyword": "Given",
                "pattern": pattern,
                "file": "f.feature",
                "line": 1,
                "used": false,
            })
        })
        .collect();
    let dump = json!({"steps": steps, "scenarios": [], "bypassed_steps": []}).to_string();
    let binary = project.binary("bin-a", &print_dump(&dump))?;
    // The build writes >128 KiB to stdout and >128 KiB to stderr before the
    // Build message line: both pipes need concurrent draining, or the child
    // blocks.
    let noisy = format!(
        concat!(
            "    i=0\n",
            "    while [ $i -lt 200 ]; do\n",
            "      printf '%s\\n' '{{\"reason\":\"future-kind\",\"padding\":\"{pad}\"'\n",
            "      printf '%s\\n' 'warning padding {pad}' >&2\n",
            "      i=$((i + 1))\n",
            "    done\n",
            "    printf '%s\\n' '{compiler_message}'\n",
        ),
        pad = "x".repeat(700),
        compiler_message = compiler_message_line("only", &binary),
    );
    let arms = format!("  case \"$1\" in\n  build)\n{noisy}    ;;\n  esac\n");
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), &arms)?;

    let registry = collect(&cargo, limits(), TIMEOUT)?;
    assert_eq!(
        registry.steps.len(),
        256,
        "a dump larger than a pipe buffer must be drained completely",
    );
    assert!(
        registry.steps.iter().all(|s| s.pattern == pattern),
        "every drained entry keeps its content",
    );
    Ok(())
}

#[test]
fn malformed_build_message_aborts_before_running_binaries() -> io::Result<()> {
    let project = FakeProject::new()?;
    let binary = project.binary("bin-a", "echo should-not-run >&2; exit 1")?;
    let arms = build_body(&[build_arm(
        "only",
        &[
            compiler_message_line("only", &binary),
            r#"{"reason": "compiler-artifact", "target": "not-an-object"}"#.to_owned(),
        ],
    )]);
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), &arms)?;

    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("a malformed build message must abort collection");
    let message = error.to_string();
    assert!(
        message.contains("failed to parse cargo message")
            && message.contains("target only in package fake-pkg")
            && message.contains("line 2"),
        "the error names the phase, target, package, and line: {message}",
    );
    Ok(())
}

#[test]
fn an_oversized_dump_is_refused_even_when_its_prefix_is_valid_json() -> io::Result<()> {
    // The document is padded past the metadata JSON so only the dump trips the
    // shared stream cap.
    let document = dump_with_step(&"p".repeat(2048));
    let project = FakeProject::new()?;
    let binary = project.binary("bin-a", &format!("printf '%sX' '{document}'"))?;
    let arms = build_body(&[build_arm("only", &[compiler_message_line("only", &binary)])]);
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), &arms)?;
    let mut bounds = limits();
    bounds.stream_bytes = document.len();

    let error = collect_registry_using(&cargo, bounds, TIMEOUT)
        .expect_err("a capped stream must not be accepted");
    let message = format!("{error:#}");
    assert!(
        message.contains("test binary") && message.contains("incomplete"),
        "the error names the binary and the incomplete stream: {message}",
    );
    assert!(
        message.contains(&format!("{}", document.len())),
        "the diagnostic names the stream limit: {message}",
    );
    Ok(())
}

#[test]
fn unsupported_dump_steps_skips_only_a_complete_invocation() -> io::Result<()> {
    let project = FakeProject::new()?;
    let unsupported = project.binary(
        "bin-a",
        "echo \"error: Unrecognized option: 'dump-steps'\" >&2; exit 1",
    )?;
    let supported = project.binary("bin-b", &print_dump(&dump_with_step("kept")))?;
    let arms = build_body(&[
        build_arm("a", &[compiler_message_line("a", &unsupported)]),
        build_arm("b", &[compiler_message_line("b", &supported)]),
    ]);
    let cargo = project.cargo(&metadata_json(project.root(), &["a", "b"]), &arms)?;

    let registry = collect(&cargo, limits(), TIMEOUT)?;
    let patterns: Vec<_> = registry.steps.iter().map(|s| s.pattern.as_str()).collect();
    assert_eq!(
        patterns,
        vec!["kept"],
        "an unsupported flag skips its binary and leaves the others' entries",
    );
    Ok(())
}

#[test]
fn an_unsupported_flag_on_a_truncated_stderr_does_not_skip() -> io::Result<()> {
    let project = FakeProject::new()?;
    // The diagnostic matches, but a descendant holds stderr past the grace
    // deadline, so the retained prefix is not proven complete.
    let unsupported = project.binary(
        "bin-a",
        concat!(
            "echo \"error: Unrecognized option: 'dump-steps'\" >&2\n",
            "sleep 3 &\n",
            "exit 1",
        ),
    )?;
    let arms = build_body(&[build_arm(
        "only",
        &[compiler_message_line("only", &unsupported)],
    )]);
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), &arms)?;

    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("a truncated diagnostic must not authorize a skip");
    let message = format!("{error:#}");
    assert!(
        message.contains("incomplete stderr"),
        "the refusal names the incomplete stderr: {message}",
    );
    Ok(())
}

#[test]
fn a_descendant_held_pipe_refuses_a_complete_looking_dump() -> io::Result<()> {
    let project = FakeProject::new()?;
    let binary = project.binary(
        "bin-a",
        &format!(
            "printf '%s' '{}'\nsleep 3 &\nexit 0",
            dump_with_step("looks-complete")
        ),
    )?;
    let arms = build_body(&[build_arm("only", &[compiler_message_line("only", &binary)])]);
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), &arms)?;

    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("a descendant-held pipe must not pass as complete");
    let message = format!("{error:#}");
    assert!(
        message.contains("test binary") && message.contains("incomplete"),
        "the error names the binary and its incomplete stream: {message}",
    );
    Ok(())
}

#[test]
fn a_descendant_held_build_pipe_refuses_complete_looking_build_messages() -> io::Result<()> {
    let project = FakeProject::new()?;
    let binary = project.binary("bin-a", &print_dump(&dump_with_step("p")))?;
    let arm = format!(
        "only)\n    printf '%s\\n' '{}'\n    sleep 3 &\n    ;;\n",
        compiler_message_line("only", &binary)
    );
    let arms = format!("  target=\"only\"\n  case \"$target\" in\n{arm}  esac\n");
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), &arms)?;

    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("a descendant-held build pipe must not pass as complete");
    let message = error.to_string();
    assert!(
        message.contains("target only in package fake-pkg") && message.contains("incomplete"),
        "the error names the build target and the incomplete stream: {message}",
    );
    Ok(())
}

#[test]
fn a_failed_target_build_warns_and_is_skipped() -> io::Result<()> {
    let project = FakeProject::new()?;
    let good = project.binary("bin-b", &print_dump(&dump_with_step("survived")))?;
    let bad = build_arm("bad", &[]).replace(
        "    ;;\n",
        "    echo \"compile error\" >&2\n    exit 101\n    ;;\n",
    );
    let arms = build_body(&[
        bad,
        build_arm("good", &[compiler_message_line("good", &good)]),
    ]);
    let cargo = project.cargo(&metadata_json(project.root(), &["bad", "good"]), &arms)?;

    let registry = collect(&cargo, limits(), TIMEOUT)?;
    let patterns: Vec<_> = registry.steps.iter().map(|s| s.pattern.as_str()).collect();
    assert_eq!(
        patterns,
        vec!["survived"],
        "an ordinary failed build is skipped and the rest is collected",
    );
    Ok(())
}

#[test]
fn aggregate_budget_refusal_aborts_the_whole_listing() -> io::Result<()> {
    let project = FakeProject::new()?;
    let dump = dump_with_step("p");
    let bin_a = project.binary("bin-a", &print_dump(&dump))?;
    let bin_b = project.binary("bin-b", &print_dump(&dump))?;
    let arms = build_body(&[
        build_arm("a", &[compiler_message_line("a", &bin_a)]),
        build_arm("b", &[compiler_message_line("b", &bin_b)]),
    ]);
    let cargo = project.cargo(&metadata_json(project.root(), &["a", "b"]), &arms)?;

    // One dump fits; two exceed the byte budget.
    let mut bounds = limits();
    bounds.registry_bytes = dump.len() + 8;
    let error = collect_registry_using(&cargo, bounds, TIMEOUT)
        .expect_err("the second dump must exceed the aggregate budget");
    let message = error.to_string();
    assert!(
        message.contains("exceeds its wire bytes budget"),
        "the refusal names the aggregate category and bound: {message}",
    );

    // The exact total admits both dumps.
    bounds.registry_bytes = dump.len() * 2 + 2;
    let registry = collect(&cargo, bounds, TIMEOUT)?;
    assert_eq!(
        registry.steps.len(),
        2,
        "a total exactly at the budget is accepted",
    );
    Ok(())
}

#[test]
fn metadata_failure_modes_are_distinguishable() -> io::Result<()> {
    let project = FakeProject::new()?;
    let cargo = project.cargo("unused", "  :\n")?;
    write_script(
        project.dir(),
        Path::new("fake-cargo"),
        "echo 'metadata exploded' >&2\nexit 3",
    )?;
    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("a failing metadata call must abort");
    let message = format!("{error:#}");
    assert!(
        message.contains("cargo metadata") && message.contains("metadata exploded"),
        "a non-zero metadata exit carries its stderr: {message}",
    );

    write_script(
        project.dir(),
        Path::new("fake-cargo"),
        "printf '%s\\n' '{\"packages\": ['",
    )?;
    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("malformed metadata JSON must abort");
    let message = format!("{error:#}");
    assert!(
        message.contains("failed to parse `cargo metadata`"),
        "a malformed metadata body is a parse error: {message}",
    );

    let oversized = metadata_json(project.root(), &["only"]);
    write_script(
        project.dir(),
        Path::new("fake-cargo"),
        &format!("printf '%s\\n' '{oversized}'"),
    )?;
    let mut bounds = limits();
    bounds.stream_bytes = oversized.len() - 1;
    let error = collect_registry_using(&cargo, bounds, TIMEOUT)
        .expect_err("an oversized metadata stream must abort");
    let message = format!("{error:#}");
    assert!(
        message.contains("cargo metadata") && message.contains("incomplete"),
        "the metadata stream is bounded before parsing: {message}",
    );
    Ok(())
}

#[test]
fn metadata_line_exactly_at_the_limit_is_accepted() {
    let metadata = metadata_json(Path::new("/fake"), &["only"]);
    let details = super::parse_metadata(metadata.as_bytes(), metadata.len())
        .expect("a metadata line exactly at its limit is accepted");
    assert_eq!(
        details.workspace_members.len(),
        1,
        "the parsed document keeps the workspace member",
    );

    let error = super::parse_metadata(metadata.as_bytes(), metadata.len() - 1)
        .expect_err("a metadata line one byte over its limit must be refused");
    let message = format!("{error:#}");
    assert!(
        message.contains("stream limit"),
        "the refusal names the limit it exceeded: {message}",
    );
}

#[test]
fn a_build_that_outlives_its_timeout_is_reported_as_timed_out() -> io::Result<()> {
    let project = FakeProject::new()?;
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), "  sleep 30\n")?;

    let error = collect_registry_using(&cargo, limits(), SHORT_TIMEOUT)
        .expect_err("a hung build must be terminated at its bound");
    let message = format!("{error:#}");
    assert!(
        message.contains("wall-clock bound"),
        "the harness timeout is distinguishable from parse failures: {message}",
    );
    Ok(())
}
