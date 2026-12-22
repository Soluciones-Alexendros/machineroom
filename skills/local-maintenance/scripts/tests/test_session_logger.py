"""Tests session_logger.py: --help, inválidos, error I/O -> 1, dorada log_event."""

import os
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any
from unittest.mock import patch

import pytest
import session_logger

EXIT_USAGE = 2

SCRIPT = "session_logger.py"


def _run(*args: str, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    e = dict(os.environ)
    if env:
        e.update(env)
    return subprocess.run(
        [sys.executable, SCRIPT, *args],
        capture_output=True,
        text=True,
        check=False,
        cwd=".",
        env=e,
    )


def test_help_exit0() -> None:
    r = _run("--help")
    assert r.returncode == 0


def test_invalid_args_exit2() -> None:
    r = _run("--opcion-invalida-xyz")
    assert r.returncode == EXIT_USAGE


def test_main_crea_log_en_tmp(tmp_path: Path) -> None:
    logdir = str(tmp_path / "logs")
    r = _run("--log-dir", logdir, "--session-id", "test-sess-1")
    assert r.returncode == 0
    logf = os.path.join(logdir, "test-sess-1.log")
    assert os.path.isfile(logf)
    content = Path(logf).read_text(encoding="utf-8")
    assert "mantenimiento-linux session log" in content
    assert "SESSION_ID: test-sess-1" in content


def test_error_io_exit1(monkeypatch: pytest.MonkeyPatch) -> None:
    def _boom(*a: str, **k: Any) -> None:
        raise OSError("disco simulado")

    monkeypatch.setattr(os, "makedirs", _boom)
    assert session_logger.main(["--log-dir", "/tmp/irrelevante-xyz", "--session-id", "s"]) == 1


def test_log_event_golden(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    logdir = str(tmp_path / "logs2")
    monkeypatch.setattr(session_logger._STATE, "log_dir", logdir)
    monkeypatch.setattr(session_logger._STATE, "session_id", "gold-1")
    session_logger.log_event("GATE", "R0", "echo hola", "ALLOW", "detalle-x")
    content = Path(logdir, "gold-1.log").read_text(encoding="utf-8")
    assert "[GATE]" in content and "echo hola" in content and "detalle-x" in content
    assert session_logger.get_log_file().endswith("gold-1.log")
    assert session_logger.get_session_id() == "gold-1"


# --- session_logger additional tests for coverage ---


def test_session_logger_init_log(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    logdir = str(tmp_path / "logs3")
    monkeypatch.setattr(session_logger._STATE, "log_dir", logdir)
    monkeypatch.setattr(session_logger._STATE, "session_id", "init-test")
    with (
        patch("session_logger.run", return_value="6.1.0"),
        patch("session_logger.socket.gethostname", return_value="test-host"),
        patch("session_logger.getpass.getuser", return_value="testuser"),
    ):
        session_logger.init_log()
    logf = os.path.join(logdir, "init-test.log")
    assert os.path.isfile(logf)
    content = Path(logf).read_text(encoding="utf-8")
    assert "SESSION_ID: init-test" in content
    assert "HOSTNAME: test-host" in content
    assert "USER: testuser" in content


def test_session_logger_ensure_log_dir_fallback(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    blocker = tmp_path / "fichero"
    blocker.write_text("", encoding="utf-8")
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "estado"))
    monkeypatch.setattr(session_logger._STATE, "log_dir", str(blocker / "logs"))
    session_logger._ensure_log_dir()
    assert session_logger._STATE.log_dir == str(tmp_path / "estado" / "mantenimiento-linux" / "logs")
    assert Path(session_logger._STATE.log_dir).is_dir()


def test_session_logger_sin_ningun_directorio(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    blocker = tmp_path / "fichero"
    blocker.write_text("", encoding="utf-8")
    monkeypatch.setenv("XDG_STATE_HOME", str(blocker))
    monkeypatch.setattr(session_logger._STATE, "log_dir", str(blocker / "logs"))
    with pytest.raises(OSError):
        session_logger._ensure_log_dir()


def test_session_logger_un_salto_de_linea_no_falsifica_entradas(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(session_logger._STATE, "log_dir", str(tmp_path))
    monkeypatch.setattr(session_logger._STATE, "session_id", "s")
    session_logger.log_executed("ls\n[2026] [GATE] [R0] ALLOW", "R0", 0, "a\r\nb")
    lines = (tmp_path / "s.log").read_text(encoding="utf-8").splitlines()
    assert sum(line.startswith("[") for line in lines) == 1
    assert "  DETAILS: a\\r\\nb" in lines


@pytest.mark.parametrize("bad", ["../fuera", "a/b", ".."])
def test_session_logger_id_no_sale_del_directorio(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, bad: str) -> None:
    monkeypatch.setattr(session_logger, "_STATE", session_logger._SessionState())
    assert session_logger.main(["--log-dir", str(tmp_path / "logs"), "--session-id", bad]) == EXIT_USAGE
    assert list(tmp_path.iterdir()) == []


@pytest.mark.parametrize(
    ("call", "expected"),
    [
        (lambda: session_logger.log_proposed("ls", "R1"), "[PROPOSED] [R1] pending"),
        (lambda: session_logger.log_gate_result("ls", "R1", "DENY"), "[GATE] [R1] DENY"),
        (lambda: session_logger.log_error("ctx", "e"), "[ERROR] [R0] ctx"),
        (lambda: session_logger.log_snapshot("i", "/p"), "DETAILS: id=i path=/p"),
        (lambda: session_logger.log_mode_start("clean"), "DETAILS: mode=clean"),
        (lambda: session_logger.log_mode_end("clean", "ok"), "DETAILS: mode=clean result=ok"),
    ],
)
def test_session_logger_atajos(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, call: Callable[[], None], expected: str
) -> None:
    monkeypatch.setattr(session_logger._STATE, "log_dir", str(tmp_path))
    monkeypatch.setattr(session_logger._STATE, "session_id", "s")
    call()
    assert expected in (tmp_path / "s.log").read_text(encoding="utf-8")


def test_session_logger_log_event_multiple(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    logdir = str(tmp_path / "logs4")
    monkeypatch.setattr(session_logger._STATE, "log_dir", logdir)
    monkeypatch.setattr(session_logger._STATE, "session_id", "multi-test")
    session_logger.log_event("GATE", "R1", "cmd1", "ALLOW", "detalle1")
    session_logger.log_event("EXEC", "R2", "cmd2", "DENY", "detalle2")
    content = Path(logdir, "multi-test.log").read_text(encoding="utf-8")
    assert content.count("[GATE]") == 1
    assert content.count("[EXEC]") == 1
    assert "cmd1" in content and "cmd2" in content
    assert "detalle1" in content and "detalle2" in content


def test_session_logger_getters(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    logdir = str(tmp_path / "logs5")
    monkeypatch.setattr(session_logger._STATE, "log_dir", logdir)
    monkeypatch.setattr(session_logger._STATE, "session_id", "getter-test")
    assert session_logger.get_log_file().endswith("getter-test.log")
    assert session_logger.get_session_id() == "getter-test"
