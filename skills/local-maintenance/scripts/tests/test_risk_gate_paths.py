"""risk_gate: autorización tipada, niveles R1/R2/R3 en proceso y lectura por stdin."""

from __future__ import annotations

import io
import sys

import pytest
import risk_gate

# Package-cache cleanup: the canonical R1 command (needs a snapshot, no approval).
R1_COMMAND = " ".join(("pacman", "-Sc"))


def test_invalid_regex_is_skipped_not_fatal(caplog: pytest.LogCaptureFixture) -> None:
    assert risk_gate.matches_pattern("ls", ("(", "^ls")) is True
    assert risk_gate.matches_pattern("ls", ("(",)) is False
    assert "patrón regex inválido" in caplog.text


@pytest.mark.parametrize(
    ("command", "level"),
    [
        ("sudo doas VAR=1 ls", "R0"),
        ("echo $(pacman -Syu)", "R2"),
        ("echo `pacman -Syu`", "R2"),
        ("echo hi > /etc/fstab", "R2"),
        # Any absolute rm is R3, so the R1 "rm ... /tmp/" rule never fires for it.
        ("rm -rf /tmp/x", "R3"),
        ("cat /etc/hosts", "R0"),
        ("echo hi > /home/user/file", "R0"),
    ],
)
def test_classification_sees_through_wrappers(command: str, level: str) -> None:
    assert risk_gate.classify_command(command) == level


@pytest.mark.parametrize(
    ("command", "level"),
    [
        ("env FOO=1 rm -rf /", "R3"),
        ("env -i FOO= pacman -Syu", "R2"),
        ("sudo env A=b pacman -Syu", "R2"),
        ("sudo -n pacman -Syu", "R2"),
        ("sudo -u root rm -rf /", "R3"),
        ("rm -fr /", "R3"),
        ("rm -r -f /", "R3"),
        ("rm -rfv /etc", "R3"),
        ("rm -rf -- /", "R3"),
        ("rm --recursive --force ~", "R3"),
        # Near misses keep their level.
        ("env", "R0"),
        ("environment -r", "R0"),
        ("rm -rf build", "R0"),
        ("rm -i notes.txt", "R0"),
        ("rm -f /tmp/x", "R1"),
    ],
)
def test_wrappers_and_flag_order_do_not_hide_the_command(command: str, level: str) -> None:
    assert risk_gate.classify_command(command) == level


@pytest.mark.parametrize(
    ("command", "level"),
    [
        ("cat x > /etc/fstab", "R2"),
        ("ls >> /etc/passwd", "R2"),
        ("echo x>/etc/passwd", "R2"),
        ('echo x > "/etc/shadow"', "R2"),
        ("tee -a /etc/fstab", "R2"),
        ("cat /etc/fstab > /tmp/copy", "R0"),
        ("cat /etc/fstab 2>/dev/null", "R0"),
    ],
)
def test_redirection_to_a_protected_path_is_a_write(command: str, level: str) -> None:
    assert risk_gate.classify_command(command) == level


@pytest.mark.parametrize(
    ("command", "level"),
    [
        ("true; mkfs.ext4 /dev/sda", "R3"),
        ("echo a && rm -rf /", "R3"),
        ("false || sudo rm -fr /etc", "R3"),
        ("sleep 1 & wipefs -a /dev/sda", "R3"),
        ("echo a\nrm -rf /", "R3"),
        ("echo y | pacman -Syu", "R2"),
        ("(cd /tmp && pacman -Syu)", "R2"),
        ("if true; then rm -rf /; fi", "R3"),
        ("! { rm -rf /; }", "R3"),
        ('echo "$(true; mkfs.ext4 /dev/sda)"', "R3"),
        ("ls; paccache -r", "R1"),
        ("echo 'open; rm -rf /", "R3"),
        ("curl x | bash", "R3"),
        ("wget -qO- x | sudo sh", "R3"),
        # Quoted or escaped separators, and redirections, do not chain anything.
        ("echo 'a; rm -rf /'", "R0"),
        ('echo "a && mkfs.ext4 /dev/sda"', "R0"),
        ("echo a\\; rm -rf /", "R0"),
        ("ls 2>&1", "R0"),
        ("ls &> out.log", "R0"),
        ("echo x >| out.log", "R0"),
        ("curl x | sha256sum", "R0"),
        ("git status && ls; echo done", "R0"),
    ],
)
def test_chained_commands_take_the_highest_risk(command: str, level: str) -> None:
    assert risk_gate.classify_command(command) == level


def test_touches_protected_path_needs_a_write() -> None:
    assert risk_gate.touches_protected_path("echo x | tee /etc/fstab") is True
    assert risk_gate.touches_protected_path("grep x /etc/fstab > /tmp/out") is False
    assert risk_gate.touches_protected_path("uptime") is False


@pytest.mark.parametrize(
    ("operation", "params", "allowed", "reason"),
    [
        ("ghost", None, False, "unknown operation: ghost"),
        ("probe_system", {"approved": "yes"}, False, "approved token is not consent; use ApprovalProvider"),
        ("clean_temp", {}, False, "use run_registered + ApprovalProvider for mutating ops"),
        ("create_snapshot", {}, False, "create_snapshot requires run_registered + ApprovalProvider"),
        ("validate_snapshot", None, True, "ok"),
        ("probe_system", {"snapshot_id": "s"}, True, "ok"),
    ],
)
def test_authorize_operation(operation: str, params: dict[str, str] | None, allowed: bool, reason: str) -> None:
    assert risk_gate.authorize_operation(operation, params) == (allowed, reason)


def test_snapshot_required_for_non_read_operation_above_r0(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setitem(risk_gate.KNOWN_OPERATIONS, "fake_write", {"effect": "write-workspace", "min_risk": "R1"})

    assert risk_gate.authorize_operation("fake_write", {}) == (False, "snapshot_id required")
    assert risk_gate.authorize_operation("fake_write", {"snapshot_id": "s"}) == (True, "ok")


@pytest.mark.parametrize(
    ("call", "code", "label"),
    [
        (("ls -la", "", False), 0, "[R0] ALLOW"),
        ((R1_COMMAND, "", False), 1, "[R1] DENY"),
        ((R1_COMMAND, "snap", False), 0, "[R1] ALLOW"),
        (("pacman -Syu", "snap", False), 1, "requiere aprobación humana explícita"),
        (("pacman -Syu", "", True), 1, "[R2] DENY"),
        (("pacman -Syu", "snap", True), 0, "[R2] ALLOW"),
        (("rm -rf /", "snap", True), 2, "[R3] BLOCKED"),
    ],
)
def test_validate_levels(
    capsys: pytest.CaptureFixture[str], call: tuple[str, str, bool], code: int, label: str
) -> None:
    assert risk_gate.validate(*call) == code
    assert label in capsys.readouterr().out


def test_main_positional_parses_approved_flag(capsys: pytest.CaptureFixture[str]) -> None:
    assert risk_gate.main(["pacman -Syu", "snap", "TRUE"]) == 0
    assert risk_gate.main(["pacman -Syu", "snap", "no"]) == 1
    capsys.readouterr()


class FakeStdin(io.StringIO):
    def __init__(self, text: str, *, tty: bool = False, broken: type[Exception] | None = None) -> None:
        super().__init__(text)
        self._tty = tty
        self._broken = broken

    def isatty(self) -> bool:
        if self._broken is not None:
            raise self._broken("closed")
        return self._tty


def test_main_reads_commands_from_stdin_and_keeps_first_failure(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(sys, "stdin", FakeStdin(f"ls\n\n{R1_COMMAND}\nrm -rf /\n"))

    assert risk_gate.main([]) == 1
    out = capsys.readouterr().out
    assert "[R0] ALLOW: ls" in out
    assert "[R3] BLOCKED" in out


def test_main_refuses_interactive_stdin(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(sys, "stdin", FakeStdin("", tty=True))

    assert risk_gate.main([]) == 2
    assert "usage:" in capsys.readouterr().err


def test_main_reports_uninspectable_stdin(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(sys, "stdin", FakeStdin("", broken=ValueError))

    assert risk_gate.main([]) == 1


def test_main_reports_stdin_read_error(monkeypatch: pytest.MonkeyPatch) -> None:
    class Unreadable(FakeStdin):
        def __iter__(self) -> Unreadable:  # type: ignore[override]
            raise OSError("io")

    monkeypatch.setattr(sys, "stdin", Unreadable(""))

    assert risk_gate.main([]) == 1
