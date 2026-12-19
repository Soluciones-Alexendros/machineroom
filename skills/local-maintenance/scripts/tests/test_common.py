"""Tests common.py: --help, args inválidos, self-check, doradas puras."""

import json
import subprocess
import sys
from pathlib import Path

import common
import pytest

EXIT_USAGE = 2
EXPECTED_NONEMPTY = 3
INT_VALUE = 42
SMALL_INT = 7
WEIGHT_SECURITY = 50
FULL_SCORE = 100
EXPECTED_CHECKS = 3
EXPECTED_PASSED = 2
WEIGHT_STABILITY = 40

SCRIPT = "common.py"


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
    assert "usage" in (r.stdout + r.stderr).lower()


def test_invalid_args_exit2() -> None:
    r = _run("--opcion-invalida-xyz")
    assert r.returncode == EXIT_USAGE


def test_self_check_exit0() -> None:
    r = _run("--self-check")
    assert r.returncode == 0
    assert "self-check OK" in r.stdout


def test_self_check_failure_exit1(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(common, "to_int", lambda *a, **k: 9999)
    assert common.main(["--self-check"]) == 1


def test_count_nonempty_golden() -> None:
    assert common.count_nonempty("a\n\nb\n  \nc\n") == EXPECTED_NONEMPTY
    assert common.count_nonempty("") == 0
    assert common.count_nonempty("\n\n") == 0


def test_to_int_golden() -> None:
    assert common.to_int("42") == INT_VALUE
    assert common.to_int("  7  ") == SMALL_INT
    assert common.to_int("x") == 0
    assert common.to_int("x", default=7) == SMALL_INT
    assert common.to_int("") == 0
    assert common.to_int(None) == 0  # type: ignore[arg-type]


def test_finding_collector_health_score_golden() -> None:
    c = common.FindingCollector()
    c.add("S1", "security", "P0", "t", "d", "c", "PASS", "e", "", "R0")
    c.add("S2", "security", "P0", "t", "d", "c", "FAIL", "e", "", "R2")
    c.add("U1", "updates", "P1", "t", "d", "c", "PASS", "e", "", "R0")
    hs = c.health_score()
    assert hs["security"] == WEIGHT_SECURITY
    assert hs["updates"] == FULL_SCORE
    # Unchecked categories are None (not silent 100)
    assert hs["hygiene"] is None
    assert hs["resources"] is None
    assert hs["stability"] is None
    covered = 50 * common.CATEGORY_WEIGHTS["security"] + 100 * common.CATEGORY_WEIGHTS["updates"]
    weight = common.CATEGORY_WEIGHTS["security"] + common.CATEGORY_WEIGHTS["updates"]
    assert hs["overall"] == covered // weight
    s = c.summary()
    assert s["total_checks"] == EXPECTED_CHECKS
    assert s["passed"] == EXPECTED_PASSED
    assert s["failed"] == 1
    assert s["check_coverage"] == EXPECTED_CHECKS


def test_health_score_skip_no_penaliza() -> None:
    c = common.FindingCollector()
    c.add("A1", "updates", "P1", "t", "d", "c", "PASS", "e", "", "R0")
    c.add("A2", "updates", "P4", "t", "d", "c", "SKIP", "no aplica", "", "R0")
    assert c.health_score()["updates"] == FULL_SCORE


def test_health_score_pondera_por_severidad() -> None:
    c = common.FindingCollector()
    c.add("S1", "security", "P0", "t", "d", "c", "FAIL", "e", "", "R2")
    c.add("P1", "security", "P4", "t", "d", "c", "FAIL", "e", "", "R2")
    c.add("W1", "stability", "P2", "t", "d", "c", "WARN", "e", "", "R0")
    hs = c.health_score()
    # security: solo puntua el fallo P0 -> 0; stability: WARN P2 -> 40
    assert hs["security"] == 0
    assert hs["stability"] == WEIGHT_STABILITY


def test_health_score_error_no_penaliza() -> None:
    c = common.FindingCollector()
    c.add("S1", "security", "P0", "t", "d", "c", "PASS", "e", "", "R0")
    c.add("S2", "security", "P0", "t", "d", "c", "ERROR", "e", "", "R0")
    assert c.health_score()["security"] == FULL_SCORE


def test_category_weights_sum_100() -> None:
    assert sum(common.CATEGORY_WEIGHTS.values()) == FULL_SCORE
    assert set(common.CATEGORY_WEIGHTS) == set(common.CATEGORIES)
    assert common.SEVERITY_WEIGHTS["P0"] > common.SEVERITY_WEIGHTS["P4"]


def test_check_pkg_06_apt_cuenta_solo_fuera_de_repo() -> None:
    c = common.FindingCollector()
    installed = ["pkg-repo", "libfoo:amd64", "installed-local"]

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd.startswith("apt-cache dumpavail"):
            return "pkg-repo\nlibfoo\notro\n"
        if cmd.startswith("dpkg-query"):
            return "\n".join(installed) + "\n"
        return ""

    common.check_pkg_06(c, "apt", runner=runner)
    finding = c.findings[0]
    assert finding["status"] == "PASS"
    assert finding["title"] == "1 paquetes foraneos"
    assert "installed-local" in finding["evidence"]


def test_check_pkg_06_apt_muchos_manuales_no_son_foraneos() -> None:
    c = common.FindingCollector()
    installed = [f"pkg-{i}" for i in range(60)]

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd.startswith("apt-cache dumpavail"):
            return "".join(f"pkg-{i}\n" for i in range(60))
        if cmd.startswith("dpkg-query"):
            return "\n".join(installed) + "\n"
        return ""

    common.check_pkg_06(c, "apt", runner=runner)
    assert c.findings[0]["status"] == "PASS"
    assert c.findings[0]["title"] == "0 paquetes foraneos"


def test_check_pkg_06_apt_warn_si_supera_umbral() -> None:
    c = common.FindingCollector()

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd.startswith("apt-cache dumpavail"):
            return "conocido\n"
        if cmd.startswith("dpkg-query"):
            return "conocible\n" + "".join(f"local-{i}\n" for i in range(51))
        return ""

    common.check_pkg_06(c, "apt", runner=runner)
    assert c.findings[0]["status"] == "WARN"


def test_check_pkg_06_si_gestor_desconocido_skip() -> None:
    c = common.FindingCollector()
    common.check_pkg_06(c, "zypper", runner=lambda cmd, timeout=10: "")
    assert c.findings[0]["status"] == "SKIP"
    # SKIP-only category is not_checked — never silent 100
    assert c.health_score()["hygiene"] is None


def test_load_profile_family_tmp(tmp_path: Path) -> None:
    prof = {
        "distro": {
            "family": "debian",
            "package_manager": "apt",
            "distro_id": "ubuntu",
            "version_id": "22.04",
            "version_codename": "jammy",
        }
    }
    p = tmp_path / "profile.json"
    p.write_text(json.dumps(prof), encoding="utf-8")
    fam, mgr, did, vid, cod = common.load_profile_family(str(p))
    assert (fam, mgr, did, vid, cod) == ("debian", "apt", "ubuntu", "22.04", "jammy")


def test_load_profile_family_corrupt_fallback(tmp_path: Path) -> None:
    p = tmp_path / "bad.json"
    p.write_text("{no-json", encoding="utf-8")
    fam, mgr, _did, _vid, _cod = common.load_profile_family(str(p))
    assert isinstance(fam, str) and isinstance(mgr, str)


# --- PKG-03: kernel running vs installed (pacman) ---


def test_check_pkg_03_pacman_linux_estandar_coincide() -> None:
    c = common.FindingCollector()

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd == "uname -r":
            return "6.12.1-arch1-1\n"
        if cmd.startswith("pacman -Qo"):
            return "/usr/lib/modules/6.12.1-arch1-1/vmlinuz is owned by linux 6.12.1.arch1-1\n"
        return ""

    common.check_pkg_03(c, "pacman", runner=runner)
    assert c.findings[0]["status"] == "PASS"


def test_check_pkg_03_pacman_linux_estandar_mismatch() -> None:
    c = common.FindingCollector()

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd == "uname -r":
            return "6.12.1-arch1-1\n"
        if cmd.startswith("pacman -Qo"):
            return ""  # módulos del kernel viejo ya eliminados
        if cmd.startswith("pacman -Q linux "):
            return "6.12.2.arch1-1\n"
        return ""

    common.check_pkg_03(c, "pacman", runner=runner)
    assert c.findings[0]["status"] == "FAIL"


def test_check_pkg_03_pacman_omarchy_no_es_falso_positivo() -> None:
    """Regresión: linux-omarchy no está en la lista hardcodeada; debe PASS vía pacman -Qo."""
    c = common.FindingCollector()

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd == "uname -r":
            return "7.2.15-1-omarchy\n"
        if cmd.startswith("pacman -Qo"):
            return "/usr/lib/modules/7.2.15-1-omarchy/vmlinuz is owned by linux-omarchy 7.2.15-1\n"
        return ""

    common.check_pkg_03(c, "pacman", runner=runner)
    assert c.findings[0]["status"] == "PASS"
    assert "unknown" not in c.findings[0]["evidence"]


def test_check_pkg_03_pacman_epoch_no_es_falso_positivo() -> None:
    """Regresión: el epoch de pacman ("1:7.3.6-17") no forma parte de uname -r."""
    c = common.FindingCollector()

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd == "uname -r":
            return "7.3.6-17-omarchy\n"
        if cmd.startswith("pacman -Qo"):
            return "/usr/lib/modules/7.3.6-17-omarchy/vmlinuz is owned by linux-omarchy 1:7.3.6-17\n"
        return ""

    common.check_pkg_03(c, "pacman", runner=runner)
    assert c.findings[0]["status"] == "PASS"


def test_check_pkg_03_pacman_omarchy_reboot_pendiente_real() -> None:
    """Kernel omarchy actualizado sin reiniciar: módulos viejos fuera, fallback detecta mismatch."""
    c = common.FindingCollector()

    def runner(cmd: str, timeout: int = 10) -> str:
        if cmd == "uname -r":
            return "7.2.8-9-omarchy\n"
        if cmd.startswith("pacman -Qo"):
            return ""  # /usr/lib/modules/7.2.8-9-omarchy ya no existe
        if cmd.startswith("pacman -Q linux-omarchy"):
            return "7.2.15-1\n"
        return ""

    common.check_pkg_03(c, "pacman", runner=runner)
    assert c.findings[0]["status"] == "FAIL"
    assert "7.2.15-1" in c.findings[0]["evidence"]


def test_report_informes_dir_respects_xdg_state_home(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    state = tmp_path / "state"
    monkeypatch.setenv("XDG_STATE_HOME", str(state))
    path = common.report_informes_dir()
    assert path == state / "mantenimiento-linux" / "informes"
    assert path.is_dir()


def test_default_report_json_path_under_informes(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    p = common.default_report_json_path("clean-routine")
    assert p.parent.name == "informes"
    assert p.name.startswith("clean-routine-")
    assert p.name.endswith(".json")


def test_default_system_profile_path_under_informes(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    p = common.default_system_profile_path()
    assert p.name == "system-profile.json"
    assert "informes" in p.parts
