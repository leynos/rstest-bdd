"""Unit tests for starting a Windows child inside a job, on every platform.

These cases cover the suspended spawn, assignment, resume, and the cleanup
that must end an already-started child when the assignment cannot complete.
Substituting the kernel spy and scripted child keeps them runnable on the
Linux coverage lane as well as on Windows.
"""

import typing as typ
from unittest import mock

import public_api_win32_types as win32_types
import public_api_windows as windows
import pytest
from public_api_windows_support import (
    KernelSpy,
    ScriptedProcess,
    make_bounds,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_spawn_suspended_passes_the_creation_flags(
    tmp_path: Path,
) -> None:
    """The spawner uses a suspended creation flag and captured text pipes."""
    sentinel = object()
    popen = mock.Mock(return_value=sentinel)
    with mock.patch.object(windows.subprocess, "Popen", popen):
        result = windows._spawn_suspended(
            ["cargo", "public-api"], cwd=tmp_path, env={"A": "B"}
        )
    assert result is sentinel, "the spawned process must be returned"
    call = popen.call_args
    assert call.args[0] == ("cargo", "public-api"), "the argv must be a tuple"
    kwargs = call.kwargs
    assert kwargs["cwd"] == tmp_path, "the working directory must be passed"
    assert kwargs["env"] == {"A": "B"}, "the environment must be copied"
    assert kwargs["creationflags"] == win32_types.CREATE_SUSPENDED, (
        "the child must start suspended"
    )
    assert kwargs["text"], "the captured streams must be text"
    assert kwargs["encoding"] == "utf-8", "the streams must be UTF-8 decoded"
    assert kwargs["errors"] == "replace", "decoding must tolerate bad bytes"


def test_start_process_owns_the_child_in_a_job(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Starting a child creates the job, spawns suspended, assigns, and resumes."""
    spy = KernelSpy()
    process = ScriptedProcess(pid=321)
    spawn = mock.Mock(return_value=process)
    monkeypatch.setattr(windows, "Kernel32", lambda: spy)
    monkeypatch.setattr(windows, "_spawn_suspended", spawn)
    started, job = windows.start_process(
        ["cargo"], cwd=tmp_path, env={}, bounds=make_bounds()
    )
    assert started is process, "the started child must be returned"
    assert job._handle == 55, "the job must own the created handle"
    assert spy.assigned == [(55, 321)], "the suspended child must join the job"
    assert spy.resumed == [321], "the assigned child must be resumed"
    assert spawn.call_args.args[0] == ["cargo"], "the argv must be forwarded"
    job.close()


def test_start_process_closes_the_job_when_spawning_fails(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A spawn failure closes the job and propagates the spawn error."""
    spy = KernelSpy()
    failure = OSError("spawn refused")

    def fail_spawn(*_args: object, **_kwargs: object) -> ScriptedProcess:
        """Raise the spawn failure."""
        raise failure

    monkeypatch.setattr(windows, "Kernel32", lambda: spy)
    monkeypatch.setattr(windows, "_spawn_suspended", fail_spawn)
    with pytest.raises(OSError, match="spawn refused") as raised:
        windows.start_process([], cwd=tmp_path, env={}, bounds=make_bounds())
    assert raised.value is failure, "the original spawn failure must propagate"
    assert spy.closed == [55], "the job handle must be closed"
    assert not spy.assigned, "no assignment is attempted without a child"


def test_start_process_cleans_up_a_failed_assignment(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An assignment failure discards the child and reports the original error."""
    spy = KernelSpy()
    spy.resume_error = windows.Win32Error("ResumeThread", 5)
    spy.pid_lists = [[]]
    spy.active_counts = [0]
    process = ScriptedProcess(pid=321)
    monkeypatch.setattr(windows, "Kernel32", lambda: spy)
    monkeypatch.setattr(windows, "_spawn_suspended", mock.Mock(return_value=process))
    with pytest.raises(windows.Win32Error) as raised:
        windows.start_process([], cwd=tmp_path, env={}, bounds=make_bounds())
    assert raised.value.operation == "ResumeThread", (
        "the failed assignment call must propagate"
    )
    assert spy.closed == [55], "the job handle must be closed after cleanup"
    assert process.killed, "the suspended child must be ended after cleanup"
    assert process.stdout.closed, "standard output must be closed after cleanup"
    assert process.stderr.closed, "standard error must be closed after cleanup"


def test_start_process_reports_a_cleanup_failure_with_the_original(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A cleanup failure is raised as a job error naming both causes."""
    spy = KernelSpy()
    spy.assign_error = windows.Win32Error("AssignProcessToJobObject", 5)
    process = ScriptedProcess(pid=321)
    cleanup = mock.Mock(return_value="child survived cleanup")

    def fail_spawn(*_args: object, **_kwargs: object) -> ScriptedProcess:
        """Return the scripted child."""
        return process

    monkeypatch.setattr(windows, "Kernel32", lambda: spy)
    monkeypatch.setattr(windows, "_spawn_suspended", fail_spawn)
    monkeypatch.setattr(windows, "_discard_suspended", cleanup)
    with pytest.raises(windows.WindowsJobError) as raised:
        windows.start_process([], cwd=tmp_path, env={}, bounds=make_bounds())
    message = str(raised.value)
    assert "AssignProcessToJobObject" in message, "the original error must be named"
    assert "child survived cleanup" in message, "the cleanup failure must be named"
    assert cleanup.call_args.args[0] is process, "the scripted child must be cleaned"
