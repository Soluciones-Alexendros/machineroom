"""Tests probe_system.py: --help, inválidos, error distro -> 1, doradas."""

import builtins
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import probe_system
import pytest

EXIT_USAGE = 2

SCRIPT = "probe_system.py"


def _run(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, SCRIPT, *args],
        capture_output=True,
        text=True,
        check=False,
        cwd=".",
    )


def test_help_exit0() -> None:
    r = _run("--help")
    assert r.returncode == 0


def test_invalid_args_exit2() -> None:
    r = _run("--opcion-invalida-xyz")
    assert r.returncode == EXIT_USAGE


def test_error_detect_distro_exit1(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    def _boom() -> None:
        raise OSError("os-release simulado")

    monkeypatch.setattr(probe_system, "detect_distro", _boom)
    assert probe_system.main([str(tmp_path / "out.json")]) == 1


def test_error_write_exit1(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Fuerza fallo de escritura sin tocar el sistema: open siempre falla.
    real_open = builtins.open

    def _boom_open(*a: str, **k: Any) -> None:
        raise OSError("solo-lectura simulada")

    monkeypatch.setattr("builtins.open", _boom_open)
    try:
        assert probe_system.main([str(tmp_path / "out.json")]) == 1
    finally:
        monkeypatch.setattr("builtins.open", real_open)


def test_kernel_info_keys_golden() -> None:
    info = probe_system.get_kernel_info()
    assert set(info) >= {"release", "version", "arch", "cmdline"}


def test_journal_info_keys_golden() -> None:
    info = probe_system.get_journal_info()
    assert set(info) >= {"disk_usage", "errors_24h", "coredumps"}


def test_probe_tmp_output_golden(tmp_path: Path) -> None:
    out = tmp_path / "profile.json"
    rc = probe_system.main([str(out)])
    assert rc == 0
    data = json.loads(out.read_text(encoding="utf-8"))
    assert set(data) >= {"metadata", "distro", "kernel", "hardware"}


# --- cada sección con órdenes simuladas ---


def _fake_run(monkeypatch: pytest.MonkeyPatch, responses: dict[str, str]) -> None:
    monkeypatch.setattr(
        probe_system,
        "run",
        lambda cmd, timeout=10: next((out for key, out in responses.items() if key in cmd), ""),
    )


def test_hardware_solo_cuenta_discos(monkeypatch: pytest.MonkeyPatch) -> None:
    devices = {"blockdevices": [{"name": "sda", "type": "disk"}, {"name": "sr0", "type": "rom"}]}
    _fake_run(monkeypatch, {"lsblk": json.dumps(devices), "nproc": "8\n"})
    info = probe_system.get_hardware_info()
    assert [disk["name"] for disk in info["disks"]] == ["sda"]
    assert (info["cpu_model"], info["cpu_cores"]) == ("unknown", 8)
    _fake_run(monkeypatch, {"lsblk": "{roto"})
    assert probe_system.get_hardware_info()["disks"] == []


def test_disco_admite_puntos_de_montaje_con_espacios(monkeypatch: pytest.MonkeyPatch) -> None:
    _fake_run(monkeypatch, {"df -h": "/dev/a ext4 1G 1M 1G 1% /mi disco\ncorta\n"})
    assert [m["mountpoint"] for m in probe_system.get_disk_usage()["mounts"]] == ["/mi disco"]


def test_systemd_nombra_las_unidades(monkeypatch: pytest.MonkeyPatch) -> None:
    _fake_run(monkeypatch, {"--failed": "a.service loaded failed\n", "blame": "1s b.service\n\n"})
    info = probe_system.get_systemd_info()
    assert (info["failed_services"], info["top_blame"]) == (["a.service"], ["1s b.service"])


def test_red_puertos_interfaces_y_cortafuegos(monkeypatch: pytest.MonkeyPatch) -> None:
    ports = "tcp LISTEN 0 1 0.0.0.0:443 *:*\nudp UNCONN 0 0 [::]:53 *:*\ntcp LISTEN 0 1 *:443 *:*\nx\n"
    interfaces = [{"ifname": "lo", "addr_info": [{"family": "inet", "local": "127.0.0.1"}, {"family": "link"}]}]
    _fake_run(monkeypatch, {"ss -tuln": ports, "ip -j": json.dumps(interfaces)})
    monkeypatch.setattr(probe_system, "service_active", lambda unit: unit == "nftables")
    info = probe_system.get_network_info()
    assert info["listening_ports"] == ["53", "443"]
    assert info["interfaces"] == [{"name": "lo", "addr": ["127.0.0.1"]}]
    assert (info["firewall_active"], info["firewall_type"]) == (True, "nftables")
    _fake_run(monkeypatch, {"ip -j": "{roto"})
    assert probe_system.get_network_info()["interfaces"] == []


@pytest.mark.parametrize("manager", ["pacman", "apt", "dnf"])
def test_paquetes_por_gestor(monkeypatch: pytest.MonkeyPatch, manager: str) -> None:
    _fake_run(monkeypatch, {"": "7\n"})
    monkeypatch.setattr(probe_system, "apt_foreign_packages", lambda: ["x"] * 7)
    assert set(probe_system.get_package_info(manager).values()) == {7}
    assert set(probe_system.get_package_info("otro").values()) == {0}


def test_firmware_sin_y_con_fwupd(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(probe_system, "which", lambda cmd: None)
    assert probe_system.get_firmware_info()["devices"] == 0
    counts = {"get-updates": None, "get-devices": 3}
    monkeypatch.setattr(probe_system, "which", lambda cmd: cmd)
    monkeypatch.setattr(probe_system, "firmware_device_count", counts.__getitem__)
    assert probe_system.get_firmware_info() == {"fwupd_available": True, "updates_available": 0, "devices": 3}


def test_stack_moderno(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(probe_system, "which", lambda cmd: cmd)
    monkeypatch.setattr(probe_system, "service_active", lambda unit: unit == "tuned")
    _fake_run(
        monkeypatch,
        {
            "homectl": "ana x\n",
            "snapper": "root /\n",
            "list-timers": "timeshift.timer",
            "powerprofilesctl": "balanced\n",
        },
    )
    stack = probe_system.get_modern_stack()
    assert stack["identity"]["homectl_users"] == ["ana"]
    assert stack["snapshots"]["snapper_configs"] == ["root"]
    assert stack["snapshots"]["timeshift_auto_timer"]
    assert (stack["power"]["tuned"], stack["power"]["power_profile"]) == (True, "balanced")
