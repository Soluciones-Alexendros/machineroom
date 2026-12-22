"""Recolectores de local-security con órdenes simuladas: qué piden y qué concluyen."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace

import apparmor_lifecycle
import forense_collector as forense
import harden_plan
import pytest
import scan_orchestrator as scan
import vulns_check as vulns

RC_USAGE = 2
RC_BLOCKED = 3
LIMIT = 50
Reply = tuple[int, str]


def _capture(monkeypatch: pytest.MonkeyPatch, responses: dict[str, str]) -> list[str]:
    seen: list[str] = []

    def run_cmd(cmd: str, timeout: int = 120) -> str:
        seen.append(cmd)
        return next((out for key, out in responses.items() if key in cmd), "")

    monkeypatch.setattr(forense, "run_cmd", run_cmd)
    monkeypatch.setattr(forense, "which", lambda cmd: f"/usr/bin/{cmd}")
    return seen


# --- forense_collector ---


def test_auth_lee_tambien_sshd_session(monkeypatch: pytest.MonkeyPatch) -> None:
    journal = (
        "2026-12-22T10:00:00+0100 h sshd-session[1]: Failed password for root\n"
        "2026-12-22T09:00:00+0100 h sshd[1]: Server listening\n"
    )
    seen = _capture(monkeypatch, {"journalctl": journal, "last ": "ana pts/0\n\n"})
    events = forense.collect_auth("24 hours ago")
    assert "_COMM=sshd-session" in seen[0]
    assert [(e["ts"], e["source"]) for e in events] == [
        ("2026-12-22T10:00:00+0100", "journalctl:sshd"),
        ("", "last:wtmp"),
    ]


def test_el_recorte_conserva_lo_reciente_y_se_declara(monkeypatch: pytest.MonkeyPatch) -> None:
    lines = "".join(f"t{n} sudo: COMMAND={n}\n" for n in range(LIMIT + 3))
    _capture(monkeypatch, {"_COMM=sudo": lines})
    events = forense.collect_sudo("today")
    assert events[0]["ts"] == "t3"
    assert events[-1]["summary"] == "recortado: 3 lineas anteriores"


@pytest.mark.parametrize("hostile", ['x"; touch /tmp/p; "', "$(id)", "a b"])
def test_los_parametros_no_llegan_como_ordenes(monkeypatch: pytest.MonkeyPatch, hostile: str) -> None:
    seen = _capture(monkeypatch, {})
    monkeypatch.setattr(forense, "which", lambda cmd: "/usr/bin/x")
    forense.collect_sudo(hostile)
    forense.collect_watch_key(hostile, "today")
    assert all(f"'{hostile}'" in cmd for cmd in seen)


def test_ausearch_rechaza_ventanas_que_no_entiende(monkeypatch: pytest.MonkeyPatch) -> None:
    seen = _capture(monkeypatch, {"ausearch": 'type=AVC apparmor="DENIED"\ntype=AVC otra\n'})
    assert len(forense.collect_apparmor("12/22/26 10:00")) == 1
    assert "no admite la ventana" in forense.collect_apparmor("24 hours ago")[0]["summary"]
    assert len(seen) == 1


def test_sin_herramientas_se_dice(monkeypatch: pytest.MonkeyPatch) -> None:
    seen = _capture(monkeypatch, {})
    monkeypatch.setattr(forense, "which", lambda cmd: None)
    assert forense.collect_sudo("today") == []
    for events in (forense.collect_apparmor("today"), forense.collect_watch_key("k", "today")):
        assert events[0]["summary"] == "ausearch no disponible"
    assert seen == []


def test_receta_pid(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    _capture(monkeypatch, {"ausearch -p 7": "type=EXECVE\n", "_PID=7": "2026 h x[7]: hola\n"})
    out = tmp_path / "f.json"
    assert forense.main(["pid", "--pid", "7", "--json", str(out)]) == 0
    sources = {e["source"] for e in json.loads(out.read_text(encoding="utf-8"))["events"]}
    assert sources == {"ausearch:pid:7", "journalctl:pid:7"}


@pytest.mark.parametrize("pid", ["", "0", "7;id", "-1"])
def test_pid_invalido(monkeypatch: pytest.MonkeyPatch, pid: str) -> None:
    seen = _capture(monkeypatch, {})
    assert forense.main(["pid", f"--pid={pid}"]) == RC_USAGE
    assert not any("PID=" in cmd for cmd in seen)


@pytest.mark.parametrize("recipe", ["auth", "sudo", "apparmor", "watch-key", "timeline"])
def test_cada_receta_termina_y_un_destino_imposible_falla(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, recipe: str
) -> None:
    _capture(monkeypatch, {})
    assert forense.main([recipe]) == 0
    assert forense.main([recipe, "--json", str(tmp_path / "no" / "f.json")]) == 1


# --- harden_plan ---

HARDENED = {
    "SSH-01": "no",
    "SSH-02": "no",
    "SSH-05": "3",
    "kernel.randomize_va_space": "2",
    "kernel.kptr_restrict": "2",
    "kernel.dmesg_restrict": "1",
    "net.ipv4.tcp_syncookies": "1",
    "fs.suid_dumpable": "0",
    "fs.protected_hardlinks": "1",
    "fs.protected_symlinks": "1",
    "svc:nftables": "active",
}


def test_un_equipo_endurecido_no_tiene_gaps() -> None:
    assert harden_plan.build_plan(1, [], HARDENED) == []


@pytest.mark.parametrize("unit", harden_plan.FIREWALLS)
def test_basta_un_firewall_activo(unit: str) -> None:
    state = {key: value for key, value in HARDENED.items() if key != "svc:nftables"}
    assert harden_plan.build_plan(1, ["FW-01"], {**state, f"svc:{unit}": "active"}) == []
    gap = harden_plan.build_plan(1, ["FW-01"], {**state, f"svc:{unit}": "inactive"})
    assert [(item["control"], item["severity"], item["in_baseline"]) for item in gap] == [("FW-01", "P0", True)]


def test_lo_que_no_se_pudo_leer_se_marca() -> None:
    plan = harden_plan.build_plan(1, [], {**HARDENED, "SSH-01": "?", "SSH-05": "6"})
    assert [item["diff"] for item in plan] == ["sin verificar -> no", "6 -> <=4"]
    assert plan[0]["rollback"] == harden_plan.ROLLBACK["SSH"]


def test_las_claves_sysctl_del_baseline_constan_como_tales() -> None:
    names = harden_plan.parse_control_names(harden_plan.DEFAULT_BASELINE)
    assert "kernel.kptr_restrict" in names
    plan = harden_plan.build_plan(1, names, {**HARDENED, "kernel.kptr_restrict": "0"})
    assert plan[0]["in_baseline"]
    assert harden_plan.parse_control_names("/no/existe") == []


def test_plan_en_markdown(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(harden_plan, "probe_current", lambda: {**HARDENED, "SSH-02": "yes"})
    out = tmp_path / "plan.md"
    assert harden_plan.main(["--level", "2", "--md", str(out)]) == 0
    text = out.read_text(encoding="utf-8")
    assert "## SSH-02 (P2, R2)" in text
    assert "Controles con gap: 5" in text
    for flag in ("--md", "--json"):
        assert harden_plan.main([flag, str(tmp_path / "no" / "x")]) == 1


# --- apparmor_lifecycle ---


@pytest.mark.parametrize(
    ("output", "parseable"),
    [
        ("", True),
        ("skipping unparseable profile /etc/apparmor.d/otro\n", True),
        ("skipping unparseable profile /etc/apparmor.d/mio2\n", True),
        ("Skipping unparseable profile /etc/apparmor.d/mio\n", False),
    ],
)
def test_solo_bloquea_el_perfil_ilegible(monkeypatch: pytest.MonkeyPatch, output: str, parseable: bool) -> None:
    calls: list[list[str]] = []

    def run(argv: list[str], **kwargs: object) -> SimpleNamespace:
        calls.append(argv)
        return SimpleNamespace(stdout="", stderr=output)

    monkeypatch.setattr(apparmor_lifecycle, "which", lambda cmd: cmd)
    monkeypatch.setattr("apparmor_lifecycle.subprocess.run", run)
    assert apparmor_lifecycle.validate_logprof_parseable("mio") is parseable
    assert calls == [["aa-logprof"]]


def test_logprof_que_no_responde_no_valida(monkeypatch: pytest.MonkeyPatch) -> None:
    def run(argv: list[str], **kwargs: object) -> None:
        raise subprocess.TimeoutExpired(argv, 30)

    monkeypatch.setattr(apparmor_lifecycle, "which", lambda cmd: cmd)
    monkeypatch.setattr("apparmor_lifecycle.subprocess.run", run)
    assert not apparmor_lifecycle.validate_logprof_parseable("mio")


@pytest.mark.parametrize("name", ["../passwd", "a;id", "$(id)", "", "-x"])
def test_nombre_de_perfil_invalido(tmp_path: Path, name: str) -> None:
    state = tmp_path / "s.json"
    assert apparmor_lifecycle.main(["complain", f"--profile={name}", "--state", str(state)]) == RC_USAGE
    assert not state.exists()


def test_ciclo_completo(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    state = str(tmp_path / "s.json")
    monkeypatch.setattr(apparmor_lifecycle, "validate_logprof_parseable", lambda profile: True)
    assert apparmor_lifecycle.main(["genprof", "--profile", "mio", "--binary", "/opt/a b", "--state", state]) == 0
    assert "aa-genprof '/opt/a b'" in capsys.readouterr().out
    for stage in ("complain", "soak", "logprof"):
        assert apparmor_lifecycle.main([stage, "--profile", "mio", "--state", state]) == 0
    assert apparmor_lifecycle.main(["enforce", "--profile", "mio", "--execute", "--state", state]) == RC_BLOCKED
    assert apparmor_lifecycle.load_state(state)["profiles"]["mio"]["stage"] == "logprof"
    assert apparmor_lifecycle.main(["enforce", "--profile", "mio", "--state", state]) == 0
    capsys.readouterr()
    assert apparmor_lifecycle.main(["status", "--state", state]) == 0
    assert "mio: etapa=enforce" in capsys.readouterr().out


# --- scan_orchestrator y vulns_check ---


def _reply(monkeypatch: pytest.MonkeyPatch, module: object, reply: Reply) -> list[str]:
    seen: list[str] = []

    def run_cmd(cmd: str, timeout: int = 300) -> Reply:
        seen.append(cmd)
        return reply

    monkeypatch.setattr(module, "run_cmd", run_cmd)
    monkeypatch.setattr(module, "which", lambda cmd: f"/usr/bin/{cmd}")
    return seen


@pytest.mark.parametrize(
    ("scanner", "reply", "expected"),
    [
        (scan.scan_rkhunter, (0, ""), {"status": "ok", "warnings": 0}),
        (scan.scan_rkhunter, (1, "Warning: x\n"), {"status": "warnings", "warnings": 1}),
        (scan.scan_rkhunter, (1, ""), {"status": "error"}),
        (scan.scan_aide, (0, "AIDE found NO differences"), {"status": "ok", "changed_entries": False}),
        (scan.scan_aide, (5, "f"), {"status": "ok", "changed_entries": True}),
        (scan.scan_aide, (17, ""), {"status": "error"}),
        (scan.scan_debsums, (0, ""), {"status": "ok", "mismatches": 0}),
        (scan.scan_debsums, (3, "/usr/bin/x\n"), {"status": "ok", "mismatches": 1}),
        (scan.scan_debsums, (255, ""), {"status": "error"}),
        (scan.scan_lynis, (0, "a\nb\n"), {"status": "ok", "tail": ["a", "b"]}),
        (scan.scan_lynis, (1, ""), {"status": "error"}),
        (scan.scan_clamav, (0, "ClamAV 1.4/27000\n"), {"status": "ok", "signatures": "ClamAV 1.4/27000"}),
    ],
)
def test_resultado_de_cada_escaner(
    monkeypatch: pytest.MonkeyPatch, scanner: Callable[[], dict[str, object]], reply: Reply, expected: dict[str, object]
) -> None:
    seen = _reply(monkeypatch, scan, reply)
    assert expected.items() <= scanner().items()
    assert not any("freshclam" in cmd for cmd in seen)


def test_un_escaner_fallido_impide_descartar() -> None:
    verdict = scan.cross_validate({"rkhunter": {"status": "ok"}, "aide": {"status": "error"}})
    assert verdict["descartados"] == []
    assert verdict["indeterminados"] == ["aide: no completo el escaneo"]


@pytest.mark.parametrize("source", [vulns.check_apt, vulns.check_snap, vulns.check_flatpak])
def test_una_fuente_que_falla_no_cuenta_como_al_dia(
    monkeypatch: pytest.MonkeyPatch, source: Callable[[], dict[str, object]]
) -> None:
    _reply(monkeypatch, vulns, (1, ""))
    assert source()["status"] == "error"


def test_el_nombre_del_paquete_no_lo_hace_de_seguridad(monkeypatch: pytest.MonkeyPatch) -> None:
    _reply(monkeypatch, vulns, (0, "libsecurity-x/noble 1\ncurl/noble-updates,noble-security 2\n"))
    assert vulns.check_apt()["security"] == 1


def test_sin_fuentes_comprobadas_se_avisa(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(vulns, "which", lambda cmd: None)
    monkeypatch.setattr(vulns, "has_network", lambda: True)
    out = tmp_path / "v.json"
    assert vulns.main(["--json", str(out)]) == 0
    assert "ninguna fuente comprobada" in capsys.readouterr().out
    assert json.loads(out.read_text(encoding="utf-8"))["summary"]["checked"] == []
