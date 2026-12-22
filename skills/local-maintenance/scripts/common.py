#!/usr/bin/env python3

"""Utilidades compartidas para mantenimiento-linux (port Python nativo).

Reemplaza las funciones comunes de los scripts bash (run_cmd/run_check,
detección de distro/gestor de paquetes, logging con color, recolección de
hallazgos y cálculo del Health Score) sin depender de jq ni de subprocesos
bash. Todo el parsing se hace con la librería estándar.
"""

from __future__ import annotations

import argparse
import glob
import json
import logging
import os
import re
import shutil
import socket
import subprocess
import sys
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

MIN_SHELL_ARGV = 2
MIN_SSHD_FIELDS = 2
MIN_DF_FIELDS = 3
MIN_DF_INODE_FIELDS = 6
DNF_UPDATE_FIELDS = 3
PCT_CRITICAL = 90
PCT_WARNING = 80
MAX_JOURNAL_ERRORS = 50
MAX_BOOT_FAILURES = 20
SELF_CHECK_NONEMPTY = 2
SELF_CHECK_INT = 42
SELF_CHECK_DEFAULT = 7

logger = logging.getLogger("mantenimiento.common")


def _setup_logging(verbose: bool = False) -> None:
    level = logging.DEBUG if verbose else logging.WARNING
    if not logging.getLogger().handlers:
        logging.basicConfig(level=level, format="%(levelname)s: %(message)s", stream=sys.stderr)
    else:
        logging.getLogger().setLevel(level)


COMPONENT_VERSION = "2.1.0"


def _frontmatter_version(text: str) -> str | None:
    """Devuelve metadata.version del frontmatter de SKILL.md, o None."""
    if not text.startswith("---"):
        return None
    end = text.find("\n---", 4)
    if end == -1:
        return None
    try:
        import yaml  # noqa: PLC0415  # import opcional: PyYAML puede faltar

        fm = yaml.safe_load(text[4:end])
    except Exception:
        return None
    if not isinstance(fm, dict):
        return None
    meta = fm.get("metadata") or {}
    version = meta.get("version") if isinstance(meta, dict) else None
    if isinstance(version, str) and version.strip():
        return version.strip()
    return None


def skill_version_from_manifest() -> str:
    """Read metadata.version from the skill SKILL.md (canonical skill version)."""
    skill_md = Path(__file__).resolve().parents[1] / "SKILL.md"
    try:
        text = skill_md.read_text(encoding="utf-8")
    except OSError:
        return COMPONENT_VERSION
    return _frontmatter_version(text) or COMPONENT_VERSION


SKILL_VERSION = skill_version_from_manifest()  # skill manifest version; not component_version

# --- Colores ANSI (desactivados si no hay TTY o está NO_COLOR) ---
_USE_COLOR = sys.stdout.isatty() and not os.environ.get("NO_COLOR")

RED = "\033[0;31m"
GREEN = "\033[0;32m"
YELLOW = "\033[1;33m"
BLUE = "\033[0;34m"
NC = "\033[0m"

CATEGORIES = ("security", "updates", "hygiene", "resources", "stability")
SEVERITIES = ("P0", "P1", "P2", "P3", "P4")
STATUSES = ("PASS", "FAIL", "WARN", "SKIP", "ERROR")

# Peso de cada categoría en el Health Score (suma 100).
CATEGORY_WEIGHTS = {
    "security": 35,
    "updates": 25,
    "hygiene": 20,
    "resources": 10,
    "stability": 10,
}

# Puntuación por estado: SKIP/ERROR no puntúan (no ensucian el denominador).
STATUS_VALUES = {"PASS": 100, "WARN": 40, "FAIL": 0}

# Peso por severidad: un fallo P0 pesa más que uno P4.
SEVERITY_WEIGHTS = {"P0": 8, "P1": 4, "P2": 2, "P3": 1, "P4": 1}


def color(text: str, code: str) -> str:
    return f"{code}{text}{NC}" if _USE_COLOR else text


def log_info(msg: str) -> None:
    print(color(f"[INFO] {msg}", GREEN))


def log_pass(msg: str) -> None:
    print(color(f"[PASS] {msg}", GREEN))


def log_fail(msg: str) -> None:
    print(color(f"[FAIL] {msg}", RED))


def log_warn(msg: str) -> None:
    print(color(f"[WARN] {msg}", YELLOW))


def log_error(msg: str) -> None:
    logger.error("%s", msg)
    print(color(f"[ERROR] {msg}", RED))


def log_debug(msg: str) -> None:
    print(color(f"[DEBUG] {msg}", BLUE))


def utcnow_iso() -> str:
    return datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def hostname() -> str:
    return socket.gethostname()


def mantenimiento_state_root() -> Path:
    """Directorio de estado del usuario para informes (XDG_STATE_HOME)."""
    custom = os.environ.get("XDG_STATE_HOME", "").strip()
    base = Path(custom) if custom else Path.home() / ".local" / "state"
    return base / "mantenimiento-linux"


def report_informes_dir() -> Path:
    """Crea y devuelve el directorio de informes JSON fuera del árbol de fuentes."""
    path = mantenimiento_state_root() / "informes"
    path.mkdir(parents=True, exist_ok=True)
    return path


def default_report_json_path(prefix: str) -> Path:
    """Ruta por defecto para un informe JSON con marca temporal."""
    stamp = datetime.now(UTC).strftime("%Y%m%d-%H%M%S")
    return report_informes_dir() / f"{prefix}-{stamp}.json"


def default_system_profile_path() -> Path:
    """Perfil de fingerprint compartido entre probe_system y las auditorías."""
    return report_informes_dir() / "system-profile.json"


def which(cmd: str) -> str | None:
    return shutil.which(cmd)


@dataclass
class RunResult:
    """Structured subprocess outcome. Empty stdout alone is not 'healthy'."""

    returncode: int
    stdout: str
    stderr: str = ""
    timed_out: bool = False
    error: str = ""
    argv: list[str] | None = None


def run_result(
    argv: list[str],
    *,
    timeout: int = 10,
    cwd: str | None = None,
    env: dict[str, str] | None = None,
) -> RunResult:
    """Typed argv runner (shell=False). Rejects shell-interpreter escapes."""
    if not argv:
        return RunResult(returncode=2, stdout="", error="empty argv")
    binary = os.path.basename(argv[0])
    if binary in {"bash", "sh", "dash", "zsh"} and len(argv) >= MIN_SHELL_ARGV and argv[1] in {"-c", "-lc"}:
        return RunResult(returncode=2, stdout="", error="shell -c escape rejected", argv=list(argv))
    try:
        proc = subprocess.run(
            argv,
            shell=False,
            capture_output=True,
            timeout=timeout,
            text=True,
            check=False,
            cwd=cwd,
            env=env,
        )
        return RunResult(
            returncode=proc.returncode,
            stdout=proc.stdout or "",
            stderr=proc.stderr or "",
            argv=list(argv),
        )
    except subprocess.TimeoutExpired as exc:
        return RunResult(
            returncode=124,
            stdout=(exc.stdout or "") if isinstance(exc.stdout, str) else "",
            stderr=(exc.stderr or "") if isinstance(exc.stderr, str) else "",
            timed_out=True,
            error="timeout",
            argv=list(argv),
        )
    except OSError as exc:
        return RunResult(returncode=127, stdout="", error=str(exc), argv=list(argv))


def _parse_env() -> dict[str, str]:
    """Entorno con mensajes en inglés: los controles leen texto que cada orden traduce."""
    return {**os.environ, "LC_ALL": "C.UTF-8"}


def run(cmd: str, timeout: int = 10) -> str:
    """Legacy shell runner. Prefer run_result/run_capture for new code.

    Returns stdout only. Callers must not treat '' as proof of health — use
    run_capture or run_result to preserve return codes and timeouts.
    """
    try:
        proc = subprocess.run(
            ["bash", "-lc", cmd],
            capture_output=True,
            timeout=timeout,
            text=True,
            errors="replace",
            check=False,
            env=_parse_env(),
        )
        if proc.returncode != 0:
            logger.debug(
                "run rc=%s stderr=%s cmd=%r",
                proc.returncode,
                (proc.stderr or "")[:200],
                cmd,
            )
        return proc.stdout or ""
    except subprocess.TimeoutExpired:
        logger.warning("run timeout cmd=%r", cmd)
        return ""
    except OSError as exc:
        logger.warning("run OSError %s cmd=%r", exc, cmd)
        return ""


def run_capture(cmd: str, timeout: int = 10) -> tuple[int, str]:
    """Legacy shell runner returning (returncode, stdout). Prefer run_result."""
    try:
        proc = subprocess.run(
            ["bash", "-lc", cmd],
            capture_output=True,
            timeout=timeout,
            text=True,
            errors="replace",
            check=False,
            env=_parse_env(),
        )
        return proc.returncode, proc.stdout or ""
    except subprocess.TimeoutExpired:
        return 124, ""
    except OSError:
        return 127, ""


def count_nonempty(text: str) -> int:
    """Cuenta líneas no vacías (equivale a `grep -c .`, sin el bug de 0)."""
    return sum(1 for line in text.splitlines() if line.strip())


def to_int(value: str, default: int = 0) -> int:
    value = (value or "").strip()
    try:
        return int(value)
    except (ValueError, TypeError):
        return default


def sysctl_get(key: str) -> str:
    return run(f"sysctl -n {key} 2>/dev/null", timeout=5).strip()


def service_active(unit: str) -> bool:
    """Verifica si un servicio systemd está activo leyendo su estado real."""
    _rc, out = run_capture(f"systemctl is-active {unit} 2>/dev/null", timeout=10)
    return out.strip() == "active"


def read_os_release() -> dict[str, str]:
    values: dict[str, str] = {}
    try:
        with open("/etc/os-release", encoding="utf-8") as fh:
            for raw in fh:
                line = raw.strip()
                if not line or "=" not in line:
                    continue
                key, _, val = line.partition("=")
                values[key] = val.strip().strip('"').strip("'")
    except OSError:
        pass
    return values


# --- Detección de distro y gestor de paquetes ---

_ARCH_IDS = {"arch", "endeavouros", "cachyos", "manjaro", "garuda", "artix"}
_DEBIAN_IDS = {
    "debian",
    "ubuntu",
    "linuxmint",
    "pop",
    "elementary",
    "kali",
    "parrot",
    "zorin",
}
_RHEL_IDS = {
    "fedora",
    "rhel",
    "centos",
    "almalinux",
    "rocky",
    "ol",
    "scientific",
}
_SUSE_IDS = {"opensuse", "opensuse-leap", "opensuse-tumbleweed", "sles"}

_IDENTITY_TABLE = (
    (_ARCH_IDS, "arch", "pacman"),
    (_DEBIAN_IDS, "debian", "apt"),
    (_RHEL_IDS, "rhel", "dnf"),
    (_SUSE_IDS, "suse", "zypper"),
)
_BINARY_FAMILY = {"pacman": "arch", "apt": "debian", "dnf": "rhel", "zypper": "suse"}


def _family_from_id(distro_id: str) -> tuple[str, str]:
    for ids, family, pkg_mgr in _IDENTITY_TABLE:
        if distro_id in ids:
            return family, pkg_mgr
    if distro_id == "sles" or distro_id.startswith("opensuse"):
        return "suse", "zypper"
    return "unknown", "unknown"


def _family_from_binaries() -> tuple[str, str]:
    for binary in ("pacman", "apt", "dnf", "zypper"):
        if which(binary):
            return _BINARY_FAMILY[binary], binary
    return "unknown", "unknown"


def _aur_helper() -> str:
    helper = ""
    if which("yay"):
        helper = "yay"
    if which("paru"):
        helper = "paru"
    return helper


def detect_distro() -> dict[str, str]:
    release = read_os_release()
    distro_id = release.get("ID", "unknown")
    family, pkg_mgr = _family_from_id(distro_id)
    if family == "unknown":
        family, pkg_mgr = _family_from_binaries()
    return {
        "distro_id": distro_id,
        "distro_like": release.get("ID_LIKE", ""),
        "version_id": release.get("VERSION_ID", ""),
        "version_codename": release.get("VERSION_CODENAME", ""),
        "family": family,
        "package_manager": pkg_mgr,
        "aur_helper": _aur_helper() if family == "arch" else "",
    }


def detect_pkg_mgr() -> tuple[str, str]:
    """Devuelve (family, package_manager)."""
    distro = detect_distro()
    return distro["family"], distro["package_manager"]


def pick_pkg_mgr(find: Callable[[str], str | None], supported: tuple[str, ...] = ("pacman", "apt", "dnf")) -> str:
    """Gestor que administra la distro; '' si no hay ninguno soportado.

    Manda /etc/os-release: tener `apt` instalado en Arch no lo convierte en su gestor.
    """
    native = _family_from_id(read_os_release().get("ID", "unknown"))[1]
    order = (native, *supported) if native in supported else supported
    return next((name for name in order if find(name)), "")


def load_profile_family(profile_file: str) -> tuple[str, str, str, str, str]:
    """Carga family, package_manager, distro_id, version_id, version_codename de un system-profile.json si existe."""
    if os.path.isfile(profile_file):
        try:
            with open(profile_file, encoding="utf-8") as fh:
                profile = json.load(fh)
            family = profile.get("distro", {}).get("family", "unknown")
            pkg_mgr = profile.get("distro", {}).get("package_manager", "unknown")
            distro_id = profile.get("distro", {}).get("distro_id", "unknown")
            version_id = profile.get("distro", {}).get("version_id", "")
            version_codename = profile.get("distro", {}).get("version_codename", "")
            if family and pkg_mgr:
                return family, pkg_mgr, distro_id, version_id, version_codename
        except (OSError, ValueError, AttributeError) as exc:
            logger.warning("perfil ilegible %r: %s", profile_file, exc)
    distro = detect_distro()
    return (
        distro["family"],
        distro["package_manager"],
        distro["distro_id"],
        distro["version_id"],
        distro["version_codename"],
    )


# --- Recolección de hallazgos y Health Score (compartido audit_quick/full) ---


class FindingCollector:
    """Recolecta hallazgos y calcula el Health Score con la fórmula del skill."""

    def __init__(self) -> None:
        self.findings: list[dict[str, str]] = []
        self._counters: dict[str, int] = {status: 0 for status in STATUSES}

    def add(  # noqa: PLR0913, PLR0917  # API de hallazgos: espejo del schema de salida
        self,
        id: str,
        category: str,
        severity: str,
        title: str,
        description: str,
        control: str,
        status: str,
        evidence: str,
        remediation: str,
        risk_level: str,
    ) -> None:
        self.findings.append(
            {
                "id": id,
                "category": category,
                "severity": severity,
                "title": title,
                "description": description,
                "control": control,
                "status": status,
                "evidence": evidence,
                "remediation": remediation,
                "risk_level": risk_level,
            }
        )
        self._counters[status] = self._counters.get(status, 0) + 1

    @property
    def total(self) -> int:
        return len(self.findings)

    @property
    def passed(self) -> int:
        return self._counters.get("PASS", 0)

    @property
    def failed(self) -> int:
        return self._counters.get("FAIL", 0)

    @property
    def warned(self) -> int:
        return self._counters.get("WARN", 0)

    @property
    def skipped(self) -> int:
        return self._counters.get("SKIP", 0)

    @property
    def errors(self) -> int:
        return self._counters.get("ERROR", 0)

    def category_coverage(self, category: str) -> dict[str, int]:
        """How many findings exist and how many are scorable (PASS/WARN/FAIL)."""
        total = 0
        scorable = 0
        unscored = 0
        for finding in self.findings:
            if finding["category"] != category:
                continue
            total += 1
            if finding["status"] in STATUS_VALUES:
                scorable += 1
            else:
                unscored += 1
        return {"total": total, "scorable": scorable, "unscored": unscored}

    def _category_score(self, category: str) -> int | None:
        """Weighted mean of PASS/WARN/FAIL. None when nothing was scorable.

        SKIP/ERROR are not treated as perfect health. A category with only
        SKIP/ERROR or with no findings returns None (not_checked), never 100.
        """
        weight = 0
        weighted = 0
        for finding in self.findings:
            if finding["category"] != category:
                continue
            value = STATUS_VALUES.get(finding["status"])
            if value is None:
                continue
            severity_weight = SEVERITY_WEIGHTS.get(finding["severity"], 1)
            weight += severity_weight
            weighted += severity_weight * value
        if weight == 0:
            return None
        return weighted // weight

    def health_score(self) -> dict[str, Any]:
        scores: dict[str, Any] = {}
        covered_weight = 0
        covered_sum = 0
        for category in CATEGORIES:
            score = self._category_score(category)
            scores[category] = score
            if score is not None:
                w = CATEGORY_WEIGHTS[category]
                covered_weight += w
                covered_sum += score * w
        overall = (covered_sum // covered_weight) if covered_weight else None
        return {
            "overall": overall,
            "check_coverage": self.total,
            "categories_scored": covered_weight,
            **scores,
        }

    def summary(self) -> dict[str, object]:
        by_severity = {sev: sum(1 for f in self.findings if f["severity"] == sev) for sev in SEVERITIES}
        coverage = {cat: self.category_coverage(cat) for cat in CATEGORIES}
        return {
            "total_checks": self.total,
            "passed": self.passed,
            "failed": self.failed,
            "warned": self.warned,
            "skipped": self.skipped,
            "errors": self.errors,
            "check_coverage": self.total,
            "category_coverage": coverage,
            "by_severity": by_severity,
        }

    def build_output(  # noqa: PLR0913, PLR0917  # API de salida: espejo del schema
        self,
        mode: str,
        distro: str,
        family: str,
        kernel: str,
        duration_seconds: int,
        version_id: str = "",
        version_codename: str = "",
        skill_version: str = SKILL_VERSION,
    ) -> dict[str, Any]:
        return {
            "metadata": {
                "timestamp": utcnow_iso(),
                "mode": mode,
                "hostname": hostname(),
                "distro": distro,
                "family": family,
                "version_id": version_id,
                "version_codename": version_codename,
                "kernel": kernel,
                "duration_seconds": duration_seconds,
                "skill_version": skill_version,
            },
            "health_score": self.health_score(),
            "findings": self.findings,
            "summary": self.summary(),
        }


# --- Utilidades de sshd (audit_full) ---

_SSHD_KEYS = (
    "permitrootlogin",
    "passwordauthentication",
    "permitemptypasswords",
    "maxauthtries",
    "clientaliveinterval",
    "clientalivecountmax",
    "allowusers",
    "allowgroups",
)


def sshd_effective() -> str:
    """Devuelve la config efectiva de sshd como líneas 'clave valor' (minúsculas).

    Intenta `sshd -T` (requiere root); si devuelve vacío, parsea los ficheros
    de configuración. Corrige la recursión infinita del bash original.
    """
    output = run("sshd -T 2>/dev/null", timeout=10)
    if output.strip():
        return output

    files = ["/etc/ssh/sshd_config"]
    files += sorted(f for f in glob_sorted("/etc/ssh/sshd_config.d/*.conf"))
    lines: list[str] = []
    for path in files:
        try:
            with open(path, encoding="utf-8", errors="replace") as fh:
                for line in fh:
                    stripped = line.strip().lower()
                    if not stripped or stripped.startswith("#"):
                        continue
                    for key in _SSHD_KEYS:
                        if stripped.startswith(key + " "):
                            parts = stripped.split()
                            if len(parts) >= MIN_SSHD_FIELDS:
                                lines.append(f"{parts[0]} {parts[1]}")
                            break
        except OSError:
            continue
    return "\n".join(lines) + ("\n" if lines else "")


def glob_sorted(pattern: str) -> list[str]:
    return sorted(glob.glob(pattern))


def _sshd_get(key: str) -> str:
    for line in sshd_effective().splitlines():
        parts = line.split()
        if parts and parts[0].lower() == key and len(parts) >= MIN_SSHD_FIELDS:
            return parts[1]
    return ""


# --- Checks compartidos de higiene/updates (audit_quick + audit_full) ---
# Subconjunto de mantenimiento: PKG-*, FS-09/10/11, LOG-06/08, SRV-02, NET-04
# (+ ARC-07/DEB-04 como adaptadores de distro). El hardening puro
# (SSH/KR/FS-05-08/AU/UA/CR) vive en local-security y NO se verifica aqui.
# Cada check acepta `runner` (firma run(cmd, timeout)) para tests.


def _run_with(runner: Callable[..., Any] | None, cmd: str, timeout: int = 10) -> str:
    fn = runner if runner is not None else run
    try:
        return fn(cmd, timeout=timeout)
    except TypeError:
        return fn(cmd)


_RC_MARK = "__mr_rc="
RC_DNF_UPDATES = 100
RC_FWUPD_NOTHING = 2


@dataclass(frozen=True)
class _Probe:
    """Salida y código de una orden de solo lectura.

    `rc` es None si la orden no llegó a informar de su código (tiempo agotado).
    """

    rc: int | None
    out: str

    def ran(self, *accepted: int) -> bool:
        """True si hay resultado que leer; vacío y sin código no demuestra nada."""
        if self.rc is None:
            return bool(self.out.strip())
        return self.rc in (accepted or (0,))


def _probe(runner: Callable[..., Any] | None, cmd: str, timeout: int = 10) -> _Probe:
    """Ejecuta `cmd` conservando el código de salida aunque el runner solo devuelva texto."""
    text = str(_run_with(runner, f'{cmd}; echo "{_RC_MARK}$?"', timeout) or "")
    head, mark, code = text.rpartition(_RC_MARK)
    if mark and code.strip().isdigit():
        return _Probe(int(code), head)
    return _Probe(None, text)


def _add_skip(collector: FindingCollector, control: str, category: str, severity: str, reason: str) -> None:
    """Registra que un control no se pudo comprobar: nunca cuenta como sano."""
    collector.add(
        control,
        category,
        severity,
        f"{control} sin verificar",
        "No se pudo verificar",
        control,
        "SKIP",
        reason,
        "",
        "R0",
    )


def _pkg01_pacman(runner: Callable[..., Any] | None) -> int | None:
    """Actualizaciones pendientes; None si `checkupdates` falta o falla (2 = ninguna)."""
    result = _probe(runner, "checkupdates 2>/dev/null", 60)
    return count_nonempty(result.out) if result.ran(0, 2) else None


def _pkg01_apt(runner: Callable[..., Any] | None) -> int | None:
    result = _probe(runner, "apt list --upgradable 2>/dev/null", 60)
    if not result.ran():
        return None
    # Cada paquete es "nombre/origen versión …"; la cabecera no lleva barra.
    return sum(1 for line in result.out.splitlines() if "/" in line.split(" ", 1)[0])


def _pkg01_dnf(runner: Callable[..., Any] | None) -> int | None:
    result = _probe(runner, "dnf -q check-update --security 2>/dev/null", 60)
    if not result.ran(0, RC_DNF_UPDATES):
        return None
    pending = result.out.split("Obsoleting", 1)[0]
    return sum(1 for line in pending.splitlines() if len(line.split()) == DNF_UPDATE_FIELDS)


@dataclass(frozen=True)
class _Pkg01Texts:
    """Textos de PKG-01 por gestor de paquetes."""

    prefix: str
    fail_desc: str
    fail_action: str
    pass_desc: str
    pass_evidence: str
    security: bool = True
    pending_status: str = "FAIL"


_PKG01_PACMAN = _Pkg01Texts(
    prefix="checkupdates",
    fail_desc="Actualizaciones disponibles (Arch no separa las de seguridad)",
    fail_action="Ejecutar pacman -Syu tras leer https://archlinux.org/news/",
    pass_desc="Sistema actualizado",
    pass_evidence="0 actualizaciones",
    security=False,
    pending_status="WARN",
)
_PKG01_APT = _Pkg01Texts(
    prefix="apt list --upgradable",
    fail_desc="Actualizaciones disponibles",
    fail_action="Ejecutar apt full-upgrade",
    pass_desc="Sistema actualizado",
    pass_evidence="0 actualizaciones",
    security=False,
)
_PKG01_DNF = _Pkg01Texts(
    prefix="dnf check-update --security",
    fail_desc="Paquetes con actualizaciones de seguridad disponibles",
    fail_action="Ejecutar dnf upgrade --security",
    pass_desc="Sistema actualizado en seguridad",
    pass_evidence="0 actualizaciones de seguridad",
)


def _emit_pkg01(collector: FindingCollector, count: int | None, texts: _Pkg01Texts) -> None:
    if count is None:
        _add_skip(collector, "PKG-01", "updates", "P1", f"{texts.prefix}: no disponible o con error")
        return
    label = "de seguridad " if texts.security else ""
    if count > 0:
        collector.add(
            "PKG-01",
            "updates",
            "P1",
            f"{count} actualizaciones {label}pendientes",
            texts.fail_desc,
            "PKG-01",
            texts.pending_status,
            f"{texts.prefix} -> {count}",
            texts.fail_action,
            "R2",
        )
        return
    collector.add(
        "PKG-01",
        "updates",
        "P1",
        f"Sin actualizaciones {label}pendientes",
        texts.pass_desc,
        "PKG-01",
        "PASS",
        texts.pass_evidence,
        "",
        "R0",
    )


def check_pkg_01(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """PKG-01: actualizaciones de seguridad pendientes."""
    if pkg_mgr == "pacman":
        _emit_pkg01(collector, _pkg01_pacman(runner), _PKG01_PACMAN)
    elif pkg_mgr == "apt":
        _emit_pkg01(collector, _pkg01_apt(runner), _PKG01_APT)
    elif pkg_mgr == "dnf":
        _emit_pkg01(collector, _pkg01_dnf(runner), _PKG01_DNF)
    else:
        collector.add(
            "PKG-01",
            "updates",
            "P1",
            "Gestor de paquetes desconocido",
            "No se pudo verificar",
            "PKG-01",
            "SKIP",
            f"pkg_mgr={pkg_mgr}",
            "",
            "R0",
        )


def check_pkg_03(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> str:
    """PKG-03: kernel running vs installed. Devuelve running_kernel."""
    running_kernel = _run_with(runner, "uname -r", 5).strip()
    installed_kernel = ""
    if pkg_mgr == "pacman":
        # Primario generico: dueño del vmlinuz del kernel en ejecucion.
        # Funciona con cualquier nombre de paquete (linux-omarchy, linux-cachyos...).
        owner = _run_with(runner, f"pacman -Qo /usr/lib/modules/{running_kernel}/vmlinuz 2>/dev/null").strip()
        m = re.search(r"is owned by \S+ (\S+)$", owner)
        if m:
            installed_kernel = m.group(1)
        else:
            # Fallback: el directorio de modulos del kernel en ejecucion ya no
            # existe (kernel actualizado sin reiniciar) -> lista de candidatos.
            for kernel_pkg in (
                "linux",
                "linux-lts",
                "linux-zen",
                "linux-hardened",
                "linux-omarchy",
                "linux-cachyos",
            ):
                kv = _run_with(runner, f"pacman -Q {kernel_pkg} 2>/dev/null | awk '{{print $2}}'").strip()
                if kv:
                    installed_kernel = kv
                    break
        # Compara por tokens (separadores '.' y '-'): el pkgver de Arch usa
        # '.' donde uname usa '-' ("6.12.1.arch1-1" vs "6.12.1-arch1-1") y
        # los sabores añaden sufijo ("7.2.15-1" vs "7.2.15-1-omarchy").
        # El epoch de pacman ("1:7.3.6-17") no aparece en uname -r.
        tok_run = re.split(r"[.-]", running_kernel)
        tok_ins = re.split(r"[.-]", re.sub(r"^\d+:", "", installed_kernel))
        mismatch = tok_run[: len(tok_ins)] != tok_ins
    elif pkg_mgr == "apt":
        installed_kernel = _run_with(
            runner,
            "dpkg -l 'linux-image-*' 2>/dev/null | grep '^ii' | awk '{print $2}' "
            "| grep -E '^linux-image-[0-9]' | sed 's/linux-image-//' | sort -Vr | head -1",
        ).strip()
        mismatch = bool(installed_kernel) and running_kernel != installed_kernel
    elif pkg_mgr == "dnf":
        installed_kernel = _run_with(
            runner, "rpm -q kernel 2>/dev/null | grep '^kernel-' | tail -1 | sed 's/kernel-//'"
        ).strip()
        mismatch = bool(installed_kernel) and running_kernel != installed_kernel
    else:
        collector.add(
            "PKG-03",
            "updates",
            "P1",
            "Gestor de paquetes desconocido",
            "No se pudo verificar",
            "PKG-03",
            "SKIP",
            f"pkg_mgr={pkg_mgr}",
            "",
            "R0",
        )
        return running_kernel
    if not running_kernel or not installed_kernel:
        _add_skip(
            collector,
            "PKG-03",
            "updates",
            "P1",
            f"running: {running_kernel or '?'}, installed: {installed_kernel or '?'}",
        )
        return running_kernel
    if mismatch:
        collector.add(
            "PKG-03",
            "updates",
            "P1",
            f"Kernel running ({running_kernel}) != installed ({installed_kernel})",
            "Reinicio pendiente para cargar nuevo kernel",
            "PKG-03",
            "FAIL",
            f"uname -r: {running_kernel}, instalado: {installed_kernel}",
            "Reiniciar sistema",
            "R2",
        )
    else:
        collector.add(
            "PKG-03",
            "updates",
            "P1",
            "Kernel running coincide con instalado",
            "No hay reinicio pendiente de kernel",
            "PKG-03",
            "PASS",
            f"running: {running_kernel}, installed: {installed_kernel}",
            "",
            "R0",
        )
    return running_kernel


def check_pkg_05(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """PKG-05: paquetes huerfanos."""
    if pkg_mgr == "pacman":
        orphans = _probe(runner, "pacman -Qtdq 2>/dev/null", 60)
        verified = orphans.ran(0, 1)  # 1 = sin huerfanos
        orphan_count = count_nonempty(orphans.out)
        detail, fix = (
            f"pacman -Qtdq -> {orphan_count} paquetes",
            "Revisar y eliminar con pacman -Rns $(pacman -Qtdq)",
        )
    elif pkg_mgr == "apt":
        orphans = _probe(runner, "apt-get autoremove --dry-run 2>/dev/null", 120)
        verified = orphans.ran()
        orphan_count = sum(1 for line in orphans.out.splitlines() if line.startswith("Remv"))
        detail, fix = (
            f"apt autoremove --dry-run -> {orphan_count}",
            "Ejecutar apt autoremove --purge",
        )
    elif pkg_mgr == "dnf":
        orphans = _probe(runner, "dnf -q repoquery --unneeded 2>/dev/null", 60)
        verified = orphans.ran()
        orphan_count = count_nonempty(orphans.out)
        detail, fix = (
            f"dnf repoquery --unneeded -> {orphan_count}",
            "Ejecutar dnf autoremove",
        )
    else:
        collector.add(
            "PKG-05",
            "hygiene",
            "P3",
            "Gestor desconocido",
            "No se pudo verificar",
            "PKG-05",
            "SKIP",
            f"pkg_mgr={pkg_mgr}",
            "",
            "R0",
        )
        return
    if not verified:
        _add_skip(collector, "PKG-05", "hygiene", "P3", f"{pkg_mgr}: consulta de huerfanos con error")
        return
    if orphan_count > 0:
        collector.add(
            "PKG-05",
            "hygiene",
            "P3",
            f"{orphan_count} paquetes huerfanos detectados",
            "Paquetes sin dependientes que pueden limpiarse",
            "PKG-05",
            "WARN",
            detail,
            fix,
            "R1",
        )
    else:
        collector.add(
            "PKG-05",
            "hygiene",
            "P3",
            "Sin paquetes huerfanos",
            "Limpio",
            "PKG-05",
            "PASS",
            "0 huerfanos",
            "",
            "R0",
        )


def check_pkg_07(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """PKG-07: archivos de configuracion pendientes (.pacnew/pacdiff/ucf)."""
    if pkg_mgr == "pacman":
        pending = _run_with(runner, "find /etc -name '*.pacnew' -o -name '*.pacsave' 2>/dev/null", 30)
        fix = "Ejecutar pacdiff y fusionar cambios"
    elif pkg_mgr == "apt":
        pending = _run_with(
            runner,
            "find /etc -name '*.dpkg-new' -o -name '*.dpkg-old' -o -name '*.ucf-new' -o -name '*.ucf-old' 2>/dev/null",
            30,
        )
        fix = "Revisar con ucf o dpkg-reconfigure"
    elif pkg_mgr == "dnf":
        pending = _run_with(runner, "find /etc -name '*.rpmnew' -o -name '*.rpmsave' 2>/dev/null", 30)
        fix = "Revisar con rpmconf"
    else:
        collector.add(
            "PKG-07",
            "hygiene",
            "P2",
            "Gestor desconocido",
            "No se pudo verificar",
            "PKG-07",
            "SKIP",
            f"pkg_mgr={pkg_mgr}",
            "",
            "R0",
        )
        return
    pending_count = count_nonempty(pending)
    if pending_count > 0:
        collector.add(
            "PKG-07",
            "hygiene",
            "P2",
            f"{pending_count} archivos de configuracion pendientes",
            "Configuraciones nuevas de paquetes no fusionadas",
            "PKG-07",
            "FAIL",
            f"find /etc -> {pending_count}",
            fix,
            "R2",
        )
    else:
        collector.add(
            "PKG-07",
            "hygiene",
            "P2",
            "Sin archivos de configuracion pendientes",
            "Configuraciones al dia",
            "PKG-07",
            "PASS",
            "0 pendientes",
            "",
            "R0",
        )


def apt_foreign_packages(runner: Callable[..., Any] | None = None) -> list[str] | None:
    """Paquetes instalados que no estan en ningun repo de apt; None si no se pudo leer.

    "manual-installed" NO equivale a "fuera de repos": cuenta también los
    paquetes marcados a mano que sí existen en los repos (falso positivo
    masivo verificado: 343 contados vs 8 reales). Se comparan los nombres
    instalados contra los disponibles en el archive de apt.
    """
    avail = _run_with(
        runner,
        "apt-cache dumpavail 2>/dev/null | awk '/^Package: /{print $2}' | sort -u",
        120,
    )
    avail_names = {line.strip() for line in avail.splitlines() if line.strip()}
    installed = _run_with(runner, "dpkg-query -W -f='${binary:Package}\\n' 2>/dev/null", 60)
    names = [line.strip() for line in installed.splitlines() if line.strip()]
    if not avail_names or not names:
        return None
    return [base for name in names if (base := name.split(":", 1)[0]) not in avail_names and name not in avail_names]


def check_pkg_06(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """PKG-06: paquetes foraneos (AUR/manuales). Solo audit_full."""
    if pkg_mgr == "pacman":
        listing = _probe(runner, "pacman -Qmq 2>/dev/null", 60)
        verified = listing.ran(0, 1)  # 1 = sin paquetes foraneos
        foreign_count = count_nonempty(listing.out)
        detail = f"pacman -Qmq -> {foreign_count}"
    elif pkg_mgr == "apt":
        foreign_names = apt_foreign_packages(runner)
        verified = foreign_names is not None
        foreign = foreign_names or []
        foreign_count = len(foreign)
        detail = f"dpkg-query vs apt-cache dumpavail -> {foreign_count}"
        if foreign:
            detail += ": " + ", ".join(sorted(set(foreign))[:10])
    elif pkg_mgr == "dnf":
        listing = _probe(runner, "dnf -q list --extras 2>&1", 60)
        nothing = "No matching" in listing.out
        verified = nothing or listing.ran()
        foreign_count = 0 if nothing else count_nonempty(listing.out.partition("\n")[2])
        detail = f"dnf list --extras -> {foreign_count}"
    else:
        collector.add(
            "PKG-06",
            "hygiene",
            "P3",
            "Gestor desconocido",
            "No se pudo verificar",
            "PKG-06",
            "SKIP",
            f"pkg_mgr={pkg_mgr}",
            "",
            "R0",
        )
        return
    if not verified:
        _add_skip(collector, "PKG-06", "hygiene", "P3", f"{pkg_mgr}: no se pudo listar los paquetes")
        return
    threshold = 20 if pkg_mgr == "pacman" else 50
    if foreign_count > threshold:
        collector.add(
            "PKG-06",
            "hygiene",
            "P3",
            f"{foreign_count} paquetes foraneos (fuera de repos oficiales)",
            "Muchos paquetes fuera de repositorios oficiales",
            "PKG-06",
            "WARN",
            detail,
            "Revisar y limitar paquetes foraneos/manuales",
            "R1",
        )
    else:
        collector.add(
            "PKG-06",
            "hygiene",
            "P3",
            f"{foreign_count} paquetes foraneos",
            "Cantidad dentro de rango aceptable",
            "PKG-06",
            "PASS",
            detail,
            "",
            "R0",
        )


def check_pkg_09(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """PKG-09: tamano de cache de paquetes. Solo audit_full."""
    if pkg_mgr == "pacman":
        cache_size = to_int(_run_with(runner, "du -sm /var/cache/pacman/pkg 2>/dev/null | cut -f1", 30), default=-1)
        limit, fix = 2000, "Limpiar cache: paccache -r -k 3"
    elif pkg_mgr == "apt":
        cache_size = to_int(_run_with(runner, "du -sm /var/cache/apt/archives 2>/dev/null | cut -f1", 30), default=-1)
        limit, fix = 1000, "Limpiar cache: apt autoclean"
    elif pkg_mgr == "dnf":
        cache_size = to_int(_run_with(runner, "du -sm /var/cache/dnf 2>/dev/null | cut -f1", 30), default=-1)
        limit, fix = 1000, "Limpiar cache: dnf clean packages"
    else:
        collector.add(
            "PKG-09",
            "hygiene",
            "P4",
            "Gestor desconocido",
            "No se pudo verificar",
            "PKG-09",
            "SKIP",
            f"pkg_mgr={pkg_mgr}",
            "",
            "R0",
        )
        return
    if cache_size < 0:
        _add_skip(collector, "PKG-09", "hygiene", "P4", f"{pkg_mgr}: cache no legible")
        return
    if cache_size > limit:
        collector.add(
            "PKG-09",
            "hygiene",
            "P4",
            f"Cache de paquetes: {cache_size}MB (> {limit}MB)",
            "Cache de paquetes muy grande",
            "PKG-09",
            "WARN",
            f"du -sm -> {cache_size}MB",
            fix,
            "R1",
        )
    else:
        collector.add(
            "PKG-09",
            "hygiene",
            "P4",
            f"Cache de paquetes: {cache_size}MB",
            "Tamano de cache aceptable",
            "PKG-09",
            "PASS",
            f"du -sm -> {cache_size}MB",
            "",
            "R0",
        )


def firmware_device_count(action: str, runner: Callable[..., Any] | None = None) -> int | None:
    """Dispositivos que devuelve `fwupdmgr <action> --json`; None si no se pudo leer.

    fwupdmgr sale con 2 cuando no hay nada que hacer.
    """
    result = _probe(runner, f"fwupdmgr {action} --json 2>/dev/null", 60)
    if result.rc == RC_FWUPD_NOTHING:
        return 0
    if not result.ran():
        return None
    try:
        devices = json.loads(result.out).get("Devices", [])
        return len(devices)
    except (json.JSONDecodeError, AttributeError, TypeError):
        return None


def check_pkg_04(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """PKG-04: firmware actualizable (fwupd). Solo audit_full."""
    if which("fwupdmgr") is None:
        collector.add(
            "PKG-04",
            "updates",
            "P2",
            "fwupd no instalado",
            "No se puede verificar firmware",
            "PKG-04",
            "SKIP",
            "fwupdmgr no encontrado",
            "Instalar fwupd para verificar firmware",
            "R0",
        )
        return
    fw_updates = firmware_device_count("get-updates", runner)
    if fw_updates is None:
        _add_skip(collector, "PKG-04", "updates", "P2", "fwupdmgr get-updates: con error o ilegible")
        return
    if fw_updates > 0:
        collector.add(
            "PKG-04",
            "updates",
            "P2",
            f"{fw_updates} actualizaciones de firmware disponibles",
            "Dispositivos con firmware actualizable",
            "PKG-04",
            "WARN",
            f"fwupdmgr get-updates -> {fw_updates} dispositivos",
            "Ejecutar: fwupdmgr update",
            "R2",
        )
    else:
        collector.add(
            "PKG-04",
            "updates",
            "P2",
            "Sin actualizaciones de firmware",
            "Firmware al dia",
            "PKG-04",
            "PASS",
            "0 actualizaciones",
            "",
            "R0",
        )


def check_arc_07(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """ARC-07: actualizaciones parciales peligrosas (Arch). Solo audit_full."""
    if pkg_mgr != "pacman":
        collector.add(
            "ARC-07",
            "updates",
            "P4",
            "Verificacion de actualizaciones parciales N/A",
            "Solo aplicable a Arch Linux",
            "ARC-07",
            "SKIP",
            f"PKG_MGR={pkg_mgr}",
            "",
            "R0",
        )
        return
    log = _probe(
        runner,
        "grep -E \"starting full system upgrade|Running 'pacman -Sy+[ ']\" /var/log/pacman.log 2>/dev/null",
        30,
    )
    if not log.ran(0, 1):  # 1 = sin coincidencias
        _add_skip(collector, "ARC-07", "updates", "P1", "/var/log/pacman.log no legible")
        return
    # Una actualizacion completa posterior corrige la parcial.
    partial_count = 0
    for line in log.out.splitlines():
        partial_count = 0 if "starting full system upgrade" in line else partial_count + 1
    if partial_count > 0:
        collector.add(
            "ARC-07",
            "updates",
            "P1",
            "Actualizaciones parciales detectadas en log",
            "Se detecto 'pacman -Sy' sin '-u' (actualizacion parcial peligrosa)",
            "ARC-07",
            "WARN",
            f"/var/log/pacman.log -> {partial_count} desde la ultima actualizacion completa",
            "Usar siempre 'pacman -Syu' para actualizaciones completas",
            "R2",
        )
    else:
        collector.add(
            "ARC-07",
            "updates",
            "P1",
            "Sin actualizaciones parciales detectadas",
            "Correcto",
            "ARC-07",
            "PASS",
            "0 actualizaciones parciales",
            "",
            "R0",
        )


def check_deb_04(collector: FindingCollector, pkg_mgr: str, runner: Callable[..., Any] | None = None) -> None:
    """DEB-04: unattended-upgrades activo. Solo audit_full en apt."""
    if pkg_mgr != "apt":
        return
    if service_active("unattended-upgrades"):
        collector.add(
            "DEB-04",
            "updates",
            "P2",
            "unattended-upgrades activo",
            "Actualizaciones automaticas de seguridad habilitadas",
            "DEB-04",
            "PASS",
            "systemctl is-active unattended-upgrades -> active",
            "",
            "R0",
        )
    else:
        collector.add(
            "DEB-04",
            "updates",
            "P2",
            "unattended-upgrades INACTIVO",
            "Sin actualizaciones automaticas de seguridad",
            "DEB-04",
            "WARN",
            "systemctl is-active unattended-upgrades -> inactive",
            "Activar: systemctl enable --now unattended-upgrades",
            "R2",
        )


def check_fs_09(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """FS-09: symlinks rotos en /etc, /usr, /boot."""
    broken = _run_with(runner, "find /etc /usr /boot -xtype l 2>/dev/null | head -20", 120)
    symlink_count = count_nonempty(broken)
    if symlink_count > 0:
        collector.add(
            "FS-09",
            "hygiene",
            "P3",
            f"{symlink_count} symlinks rotos en /etc, /usr, /boot",
            "Enlaces simbolicos que apuntan a archivos inexistentes",
            "FS-09",
            "WARN",
            f"find /etc /usr /boot -xtype l -> {symlink_count}",
            "Investigar y eliminar symlinks rotos (no borrar ciegamente)",
            "R1",
        )
    else:
        collector.add(
            "FS-09",
            "hygiene",
            "P3",
            "Sin symlinks rotos",
            "Correcto",
            "FS-09",
            "PASS",
            "0 symlinks rotos",
            "",
            "R0",
        )


def check_fs_10_disk(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """FS-10: uso de disco critico (higiene)."""
    df_out = _run_with(
        runner,
        "df -h -x tmpfs -x devtmpfs -x squashfs --output=source,target,pcent 2>/dev/null | tail -n +2",
        15,
    )
    seen = set()
    for line in df_out.splitlines():
        parts = line.split()
        if len(parts) < MIN_DF_FIELDS:
            continue
        source = parts[0]
        if source in seen:
            continue
        seen.add(source)
        mountpoint = " ".join(parts[1:-1])
        use_pcent = parts[-1].rstrip("%")
        if not use_pcent.isdigit():
            continue
        use_pcent_i = int(use_pcent)
        if use_pcent_i >= PCT_CRITICAL:
            collector.add(
                "FS-10",
                "resources",
                "P1",
                f"Disco {mountpoint} al {use_pcent_i}%",
                "Espacio critico, riesgo de fallo",
                "FS-10",
                "FAIL",
                f"df -h {mountpoint} -> {use_pcent_i}%",
                "Limpiar espacio o expandir particion",
                "R2",
            )
        elif use_pcent_i >= PCT_WARNING:
            collector.add(
                "FS-10",
                "resources",
                "P2",
                f"Disco {mountpoint} al {use_pcent_i}%",
                "Espacio bajo, planificar limpieza",
                "FS-10",
                "WARN",
                f"df -h {mountpoint} -> {use_pcent_i}%",
                "Ejecutar rutina de limpieza",
                "R1",
            )
        else:
            collector.add(
                "FS-10",
                "resources",
                "P4",
                f"Disco {mountpoint} al {use_pcent_i}%",
                "Espacio adecuado",
                "FS-10",
                "PASS",
                f"df -h {mountpoint} -> {use_pcent_i}%",
                "",
                "R0",
            )


def check_fs_11_inodes(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """FS-11: uso de inodos. Solo audit_full."""
    inode_out = _run_with(runner, "df -i / /boot /var /home 2>/dev/null | tail -n +2", 15)
    seen: set[str] = set()
    for line in inode_out.splitlines():
        parts = line.split()
        if len(parts) < MIN_DF_INODE_FIELDS:
            continue
        mountpoint = parts[5]
        # df repite la fila por cada ruta que vive en el mismo sistema de ficheros.
        if mountpoint in seen:
            continue
        seen.add(mountpoint)
        inode_pcent = parts[4].rstrip("%")
        if not inode_pcent.isdigit():
            continue
        inode_pcent_i = int(inode_pcent)
        if inode_pcent_i >= PCT_CRITICAL:
            collector.add(
                "FS-11",
                "resources",
                "P2",
                f"Inodos {mountpoint} al {inode_pcent_i}%",
                "Inodos casi agotados",
                "FS-11",
                "FAIL",
                f"df -i {mountpoint} -> {inode_pcent_i}%",
                "Eliminar archivos pequenos innecesarios",
                "R2",
            )
        elif inode_pcent_i >= PCT_WARNING:
            collector.add(
                "FS-11",
                "resources",
                "P3",
                f"Inodos {mountpoint} al {inode_pcent_i}%",
                "Uso de inodos elevado",
                "FS-11",
                "WARN",
                f"df -i {mountpoint} -> {inode_pcent_i}%",
                "Monitorear uso de inodos",
                "R1",
            )
        else:
            collector.add(
                "FS-11",
                "resources",
                "P4",
                f"Inodos {mountpoint} al {inode_pcent_i}%",
                "Uso de inodos adecuado",
                "FS-11",
                "PASS",
                f"df -i {mountpoint} -> {inode_pcent_i}%",
                "",
                "R0",
            )


def check_log_06(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """LOG-06: errores en journal ultimas 24h."""
    # `-p err` ya incluye crit, alert y emerg; `-q` quita "-- No entries --".
    journal = _probe(runner, "journalctl -q -p err --since '24 hours ago' --no-pager 2>/dev/null", 60)
    if not journal.ran():
        _add_skip(collector, "LOG-06", "stability", "P2", "journalctl no disponible o con error")
        return
    journal_errors = count_nonempty(journal.out)
    if journal_errors > MAX_JOURNAL_ERRORS:
        collector.add(
            "LOG-06",
            "stability",
            "P2",
            f"{journal_errors} errores (prioridad 0-3) en ultimas 24h",
            "Alto volumen de errores en logs",
            "LOG-06",
            "WARN",
            f"journalctl -p 0..3 --since '24h' -> {journal_errors} lineas",
            "Investigar errores recurrentes",
            "R0",
        )
    elif journal_errors > 0:
        collector.add(
            "LOG-06",
            "stability",
            "P3",
            f"{journal_errors} errores (prioridad 0-3) en ultimas 24h",
            "Algunos errores en logs",
            "LOG-06",
            "PASS",
            f"journalctl -p 0..3 --since '24h' -> {journal_errors} lineas",
            "Monitorear",
            "R0",
        )
    else:
        collector.add(
            "LOG-06",
            "stability",
            "P4",
            "Sin errores criticos en journal 24h",
            "Logs limpios",
            "LOG-06",
            "PASS",
            "0 errores",
            "",
            "R0",
        )


def check_log_08(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """LOG-08: fallos de arranque. Solo audit_full."""
    journal = _probe(runner, "journalctl -q -b -p err --no-pager 2>/dev/null", 60)
    if not journal.ran():
        _add_skip(collector, "LOG-08", "stability", "P2", "journalctl no disponible o con error")
        return
    boot_failures = count_nonempty(journal.out)
    if boot_failures > MAX_BOOT_FAILURES:
        collector.add(
            "LOG-08",
            "stability",
            "P2",
            f"{boot_failures} errores en arranque actual",
            "Muchos errores durante el arranque",
            "LOG-08",
            "WARN",
            f"journalctl -b -p 0..3 -> {boot_failures} lineas",
            "Investigar errores de arranque con journalctl -b",
            "R0",
        )
    elif boot_failures > 0:
        collector.add(
            "LOG-08",
            "stability",
            "P3",
            f"{boot_failures} errores en arranque actual",
            "Algunos errores durante el arranque",
            "LOG-08",
            "PASS",
            f"journalctl -b -p 0..3 -> {boot_failures} lineas",
            "Monitorear",
            "R0",
        )
    else:
        collector.add(
            "LOG-08",
            "stability",
            "P4",
            "Sin errores en arranque actual",
            "Arranque limpio",
            "LOG-08",
            "PASS",
            "0 errores",
            "",
            "R0",
        )


def check_srv_02(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """SRV-02: servicios systemd fallidos."""
    failed_svcs = _probe(runner, "systemctl --failed --no-legend --no-pager 2>/dev/null", 15)
    if not failed_svcs.ran():
        _add_skip(collector, "SRV-02", "resources", "P1", "systemctl no disponible o con error")
        return
    failed_count = count_nonempty(failed_svcs.out)
    if failed_count > 0:
        collector.add(
            "SRV-02",
            "resources",
            "P1",
            f"{failed_count} servicios systemd fallidos",
            "Servicios que no iniciaron correctamente — riesgo de disponibilidad",
            "SRV-02",
            "FAIL",
            f"systemctl --failed -> {failed_count}",
            "Investigar con systemctl status <servicio> y journalctl -u <servicio>",
            "R2",
        )
    else:
        collector.add(
            "SRV-02",
            "resources",
            "P1",
            "Sin servicios fallidos",
            "Todos los servicios activos",
            "SRV-02",
            "PASS",
            "0 fallidos",
            "",
            "R0",
        )


def check_net_04(collector: FindingCollector, runner: Callable[..., Any] | None = None) -> None:
    """NET-04: SSH expuesto a Internet."""
    sockets = _probe(runner, "ss -tln 2>/dev/null", 10)
    if not sockets.ran():
        _add_skip(collector, "NET-04", "security", "P0", "ss no disponible o con error")
        return
    # ss escribe las escuchas globales como 0.0.0.0:22, [::]:22 o *:22.
    listening = [tok for line in sockets.out.splitlines() for tok in line.split() if tok.endswith(":22")]
    if listening:
        hosts = {tok[: -len(":22")].strip("[]") for tok in listening}
        ssh_listening = ", ".join(listening)
        if hosts & {"0.0.0.0", "*", "::", ""}:
            collector.add(
                "NET-04",
                "security",
                "P0",
                "SSH escuchando en todas las interfaces (0.0.0.0/::)",
                "SSH expuesto a Internet potencialmente",
                "NET-04",
                "WARN",
                f"ss -tln :22 -> {ssh_listening}",
                "Restringir SSH a interfaces internas o usar firewall",
                "R2",
            )
        else:
            collector.add(
                "NET-04",
                "security",
                "P0",
                "SSH escuchando en interfaz especifica",
                "No expuesto a todas las interfaces",
                "NET-04",
                "PASS",
                f"ss -tln :22 -> {ssh_listening}",
                "",
                "R0",
            )
    else:
        collector.add(
            "NET-04",
            "security",
            "P0",
            "SSH no esta escuchando en puerto 22",
            "Puerto SSH no estandar o servicio detenido",
            "NET-04",
            "PASS",
            "ss -tln :22 -> (none)",
            "",
            "R0",
        )


def main(argv: list[str] | None = None) -> int:
    """Entry point librería común (no ejecuta auditoría; solo --help/self-check)."""

    parser = argparse.ArgumentParser(
        description="Utilidades compartidas mantenimiento-linux (librería, sin acción por defecto)."
    )
    parser.add_argument("--verbose", action="store_true", help="Logging verboso a stderr")
    parser.add_argument(
        "--self-check",
        action="store_true",
        help="Verifica imports y funciones puras básicas (no toca el sistema)",
    )
    args = parser.parse_args(argv)
    _setup_logging(args.verbose)
    if args.self_check:
        try:
            assert count_nonempty("a\n\nb\n") == SELF_CHECK_NONEMPTY
            assert to_int("42") == SELF_CHECK_INT and to_int("x", default=7) == SELF_CHECK_DEFAULT
            c = FindingCollector()
            c.add("T-01", "security", "P0", "t", "d", "c", "PASS", "e", "", "R0")
            assert c.passed == 1 and c.total == 1
        except AssertionError as exc:
            logger.error("self-check fallido: %s", exc)
            return 1
        print("common self-check OK")
        return 0
    parser.print_usage(sys.stdout)
    print("common.py es una librería; impórtala desde los demás scripts.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
