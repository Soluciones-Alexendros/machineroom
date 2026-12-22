"""Controles de mantenimiento con órdenes simuladas: sano, con aviso y sin poder comprobar."""

from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path

import common
import pytest

MISSING = 127
CATEGORY_TOTAL = 3
FOREIGN = "ajeno"
Runner = Callable[..., str]


def fake(responses: dict[str, tuple[int, str]]) -> Runner:
    """Runner que responde por fragmento de la orden; lo no previsto «no existe»."""

    def run(cmd: str, timeout: int = 10) -> str:
        rc, out = next((value for key, value in responses.items() if key in cmd), (MISSING, ""))
        return f"{out}{common._RC_MARK}{rc}\n" if common._RC_MARK in cmd else out

    return run


def statuses(check: Callable[..., object], *args: str, runner: Runner) -> list[str]:
    collector = common.FindingCollector()
    check(collector, *args, runner=runner)
    return [finding["status"] for finding in collector.findings]


CASES = [
    # PKG-01
    (common.check_pkg_01, ("pacman",), {"checkupdates": (0, "linux 6.1 -> 6.2\n")}, "WARN"),
    (common.check_pkg_01, ("pacman",), {"checkupdates": (2, "")}, "PASS"),
    (common.check_pkg_01, ("pacman",), {"checkupdates": (1, "")}, "SKIP"),
    (common.check_pkg_01, ("pacman",), {}, "SKIP"),
    (common.check_pkg_01, ("apt",), {"apt list": (0, "Listing...\n")}, "PASS"),
    (common.check_pkg_01, ("apt",), {"apt list": (0, "Listing...\ncurl/noble 8 amd64 [x]\n")}, "FAIL"),
    (common.check_pkg_01, ("apt",), {"apt list": (100, "")}, "SKIP"),
    (common.check_pkg_01, ("dnf",), {"check-update": (0, "")}, "PASS"),
    (common.check_pkg_01, ("dnf",), {"check-update": (100, "\ncurl.x86_64  8.1  updates\n")}, "FAIL"),
    (common.check_pkg_01, ("dnf",), {"check-update": (1, "")}, "SKIP"),
    (common.check_pkg_01, ("zypper",), {}, "SKIP"),
    # PKG-03
    (common.check_pkg_03, ("pacman",), {"uname": (0, "6.1-omarchy")}, "SKIP"),
    (common.check_pkg_03, ("apt",), {"uname": (0, "6.8.0-1"), "dpkg -l": (0, "6.8.0-1")}, "PASS"),
    (common.check_pkg_03, ("apt",), {"uname": (0, "6.8.0-1"), "dpkg -l": (0, "6.8.0-2")}, "FAIL"),
    (common.check_pkg_03, ("apt",), {"uname": (0, "6.8.0-1")}, "SKIP"),
    (common.check_pkg_03, ("dnf",), {"uname": (0, "6.8"), "rpm -q kernel": (0, "6.8")}, "PASS"),
    (common.check_pkg_03, ("dnf",), {"uname": (0, "6.8")}, "SKIP"),
    (common.check_pkg_03, ("zypper",), {"uname": (0, "6.8")}, "SKIP"),
    # PKG-05
    (common.check_pkg_05, ("pacman",), {"-Qtdq": (1, "")}, "PASS"),
    (common.check_pkg_05, ("pacman",), {"-Qtdq": (0, "a\nb\n")}, "WARN"),
    (common.check_pkg_05, ("pacman",), {}, "SKIP"),
    (common.check_pkg_05, ("apt",), {"autoremove": (0, "Reading...\nRemv viejo [1]\n")}, "WARN"),
    (common.check_pkg_05, ("apt",), {"autoremove": (0, "Reading...\n")}, "PASS"),
    (common.check_pkg_05, ("apt",), {"autoremove": (100, "")}, "SKIP"),
    (common.check_pkg_05, ("dnf",), {"--unneeded": (0, "a\n")}, "WARN"),
    (common.check_pkg_05, ("dnf",), {}, "SKIP"),
    (common.check_pkg_05, ("zypper",), {}, "SKIP"),
    # PKG-06
    (common.check_pkg_06, ("pacman",), {"-Qmq": (1, "")}, "PASS"),
    (common.check_pkg_06, ("pacman",), {"-Qmq": (0, "a\n" * 21)}, "WARN"),
    (common.check_pkg_06, ("pacman",), {}, "SKIP"),
    (common.check_pkg_06, ("apt",), {"dpkg-query": (0, "a\n" * 60)}, "SKIP"),
    (common.check_pkg_06, ("dnf",), {"--extras": (0, "Extra Packages\n" + "a\n" * 51)}, "WARN"),
    (common.check_pkg_06, ("dnf",), {"--extras": (1, "Error: No matching Packages to list\n")}, "PASS"),
    (common.check_pkg_06, ("dnf",), {"--extras": (1, "Error: sin red\n")}, "SKIP"),
    # PKG-07
    (common.check_pkg_07, ("pacman",), {"*.pacnew": (0, "/etc/pacman.conf.pacnew\n")}, "FAIL"),
    (common.check_pkg_07, ("apt",), {"*.dpkg-new": (0, "/etc/a.dpkg-new\n")}, "FAIL"),
    (common.check_pkg_07, ("dnf",), {"*.rpmnew": (0, "")}, "PASS"),
    (common.check_pkg_07, ("zypper",), {}, "SKIP"),
    # PKG-09
    (common.check_pkg_09, ("pacman",), {"du -sm": (0, "2001\n")}, "WARN"),
    (common.check_pkg_09, ("apt",), {"du -sm": (0, "1000\n")}, "PASS"),
    (common.check_pkg_09, ("dnf",), {"du -sm": (0, "")}, "SKIP"),
    (common.check_pkg_09, ("zypper",), {}, "SKIP"),
    # ARC-07
    (common.check_arc_07, ("apt",), {}, "SKIP"),
    (common.check_arc_07, ("pacman",), {"pacman.log": (1, "")}, "PASS"),
    (common.check_arc_07, ("pacman",), {"pacman.log": (2, "")}, "SKIP"),
    (common.check_arc_07, ("pacman",), {"pacman.log": (0, "[PACMAN] Running 'pacman -Sy foo'\n")}, "WARN"),
    (
        common.check_arc_07,
        ("pacman",),
        {"pacman.log": (0, "[PACMAN] Running 'pacman -Sy'\n[PACMAN] starting full system upgrade\n")},
        "PASS",
    ),
    # FS-09, LOG, SRV
    (common.check_fs_09, (), {"-xtype l": (0, "/etc/roto\n")}, "WARN"),
    (common.check_fs_09, (), {"-xtype l": (0, "")}, "PASS"),
    (common.check_log_06, (), {"journalctl": (0, "error\n" * 51)}, "WARN"),
    (common.check_log_06, (), {"journalctl": (0, "error\n")}, "PASS"),
    (common.check_log_06, (), {"journalctl": (0, "")}, "PASS"),
    (common.check_log_06, (), {}, "SKIP"),
    (common.check_log_08, (), {"journalctl": (0, "error\n" * 21)}, "WARN"),
    (common.check_log_08, (), {"journalctl": (0, "error\n")}, "PASS"),
    (common.check_log_08, (), {"journalctl": (0, "")}, "PASS"),
    (common.check_log_08, (), {}, "SKIP"),
    (common.check_srv_02, (), {"systemctl": (0, "a.service loaded failed\n")}, "FAIL"),
    (common.check_srv_02, (), {"systemctl": (0, "")}, "PASS"),
    (common.check_srv_02, (), {"systemctl": (1, "")}, "SKIP"),
    # NET-04
    (common.check_net_04, (), {"ss -tln": (0, "LISTEN 0 128 0.0.0.0:22 0.0.0.0:*\n")}, "WARN"),
    (common.check_net_04, (), {"ss -tln": (0, "LISTEN 0 128 [::]:22 [::]:*\n")}, "WARN"),
    (common.check_net_04, (), {"ss -tln": (0, "LISTEN 0 128 *:22 *:*\n")}, "WARN"),
    (common.check_net_04, (), {"ss -tln": (0, "LISTEN 0 128 127.0.0.1:22 0.0.0.0:*\n")}, "PASS"),
    (common.check_net_04, (), {"ss -tln": (0, "LISTEN 0 128 0.0.0.0:2222 0.0.0.0:*\n")}, "PASS"),
    (common.check_net_04, (), {}, "SKIP"),
]


@pytest.mark.parametrize(("check", "args", "responses", "expected"), CASES)
def test_estado_del_control(
    check: Callable[..., object], args: tuple[str, ...], responses: dict[str, tuple[int, str]], expected: str
) -> None:
    assert statuses(check, *args, runner=fake(responses)) == [expected]


def test_probe_real_conserva_el_codigo_y_habla_ingles(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("LC_ALL", "es_ES.UTF-8")
    result = common._probe(None, "printf '%s\\n' \"$LC_ALL\"; (exit 3)")
    assert (result.rc, result.out) == (3, "C.UTF-8\n")
    assert not result.ran()
    assert result.ran(0, 3)


def test_probe_sin_codigo_no_demuestra_salud() -> None:
    assert not common._probe(lambda cmd, timeout=10: "", "x").ran()
    assert common._probe(lambda cmd, timeout=10: "dato\n", "x").ran()


def test_run_no_falla_con_bytes_que_no_son_utf8() -> None:
    assert common.run("printf 'a\\377b'") == "a\ufffdb"
    assert common.run_capture("printf 'a\\377b'") == (0, "a\ufffdb")


@pytest.mark.parametrize(
    ("result", "expected"),
    [
        ((0, json.dumps({"Devices": [{}, {}]})), "WARN"),
        ((0, json.dumps({"Devices": []})), "PASS"),
        ((2, ""), "PASS"),
        ((1, ""), "SKIP"),
        ((0, "no es json"), "SKIP"),
        ((0, "[]"), "SKIP"),
    ],
)
def test_firmware(monkeypatch: pytest.MonkeyPatch, result: tuple[int, str], expected: str) -> None:
    monkeypatch.setattr(common, "which", lambda cmd: "/usr/bin/fwupdmgr")
    assert statuses(common.check_pkg_04, runner=fake({"get-updates": result})) == [expected]


def test_firmware_sin_fwupd(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(common, "which", lambda cmd: None)
    assert statuses(common.check_pkg_04, runner=fake({})) == ["SKIP"]


@pytest.mark.parametrize(("active", "expected"), [(True, ["PASS"]), (False, ["WARN"])])
def test_unattended_upgrades(monkeypatch: pytest.MonkeyPatch, active: bool, expected: list[str]) -> None:
    monkeypatch.setattr(common, "service_active", lambda unit: active)
    assert statuses(common.check_deb_04, "apt", runner=fake({})) == expected
    assert statuses(common.check_deb_04, "pacman", runner=fake({})) == []


def test_disco_por_umbral_sin_repetir_origen_y_con_espacios() -> None:
    out = "/dev/a / 95%\n/dev/a /home 95%\n/dev/b /mi disco 85%\n/dev/c /datos 10%\n/dev/d /x -\ncorta\n"
    collector = common.FindingCollector()
    common.check_fs_10_disk(collector, runner=fake({"df -h": (0, out)}))
    assert [(f["status"], f["title"]) for f in collector.findings] == [
        ("FAIL", "Disco / al 95%"),
        ("WARN", "Disco /mi disco al 85%"),
        ("PASS", "Disco /datos al 10%"),
    ]


def test_inodos_por_umbral_sin_repetir_punto_de_montaje() -> None:
    row = "/dev/a 100 1 99 {pct} {mount}\n"
    out = "".join(
        row.format(pct=pct, mount=mount)
        for pct, mount in [("95%", "/"), ("95%", "/"), ("85%", "/var"), ("1%", "/home"), ("-", "/boot")]
    )
    assert statuses(common.check_fs_11_inodes, runner=fake({"df -i": (0, out + "corta\n")})) == [
        "FAIL",
        "WARN",
        "PASS",
    ]


def test_paquetes_apt_fuera_de_repos() -> None:
    runner = fake({"dumpavail": (0, "curl\nlibc6\n"), "dpkg-query": (0, f"curl\nlibc6:amd64\n{FOREIGN}\n")})
    assert common.apt_foreign_packages(runner) == [FOREIGN]


@pytest.mark.parametrize(
    ("distro", "installed", "expected"),
    [
        ("arch", {"pacman", "apt"}, "pacman"),
        ("fedora", {"apt", "dnf"}, "dnf"),
        ("debian", {"dnf"}, "dnf"),
        ("desconocida", {"apt", "dnf"}, "apt"),
        ("arch", set(), ""),
    ],
)
def test_manda_el_gestor_de_la_distro(
    monkeypatch: pytest.MonkeyPatch, distro: str, installed: set[str], expected: str
) -> None:
    monkeypatch.setattr(common, "read_os_release", lambda: {"ID": distro})
    assert common.pick_pkg_mgr(lambda cmd: f"/usr/bin/{cmd}" if cmd in installed else None) == expected


@pytest.mark.parametrize("content", ["{roto", "[]", '{"distro": []}'])
def test_perfil_ilegible_vuelve_a_detectar(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, content: str) -> None:
    profile = tmp_path / "p.json"
    profile.write_text(content, encoding="utf-8")
    monkeypatch.setattr(common, "read_os_release", lambda: {"ID": "arch"})
    assert common.load_profile_family(str(profile))[:3] == ("arch", "pacman", "arch")


def test_controles_sin_verificar_no_dan_nota() -> None:
    collector = common.FindingCollector()
    common.check_srv_02(collector, runner=fake({}))
    common.check_net_04(collector, runner=fake({}))
    common.check_log_06(collector, runner=fake({}))
    assert collector.skipped == CATEGORY_TOTAL
    assert collector.health_score()["overall"] is None
