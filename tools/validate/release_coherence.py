#!/usr/bin/env python3
"""Coherencia de versión de repo, changelog, README y workflows.

Uso:
  python3 tools/validate/release_coherence.py [--root DIR] [--release-gate]
Exit 0 si cumple; 1 si hay fallos.
--release-gate exige sección de changelog para package.json (job de publicación).
"""

from __future__ import annotations

import itertools
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(sys.argv[sys.argv.index("--root") + 1]) if "--root" in sys.argv else Path(__file__).resolve().parents[2]
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z][0-9A-Za-z.-]*)?$")
STABLE_RE = re.compile(r"^\d+\.\d+\.\d+$")
PEP440_PRE_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)(?:(a|b|rc)(\d+))?$")
README_VERSION_RE = re.compile(r"Versión \*\*(\d+\.\d+\.\d+(?:-[0-9A-Za-z][0-9A-Za-z.-]*)?)\*\*")
CHANGELOG_H2 = re.compile(r"^## \[([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z][0-9A-Za-z.-]*)?)\] - (\d{4}-\d{2}-\d{2})(.*)$")
USES_RE = re.compile(r"^\s*(?:-\s+)?uses:\s+(\S+)", re.M)
SHA_RE = re.compile(r"^[0-9a-f]{40}$")
ERRORS: list[str] = []


def err(msg: str) -> None:
    ERRORS.append(msg)


def canonical_version(ver: str) -> str | None:
    """Semver, con prerelease, o la forma PEP 440 `7.0.0a0` equivalente a `7.0.0-alpha.0`."""
    if SEMVER_RE.match(ver):
        return ver
    match = PEP440_PRE_RE.match(ver)
    if not match or not match.group(4):
        return None
    kind = {"a": "alpha", "b": "beta", "rc": "rc"}[match.group(4)]
    return f"{match.group(1)}.{match.group(2)}.{match.group(3)}-{kind}.{match.group(5)}"


def versions_equal(left: str, right: str) -> bool:
    a = canonical_version(left)
    b = canonical_version(right)
    return a is not None and a == b


def _json_object(path: Path, name: str) -> dict[str, Any] | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except ValueError as exc:
        err(f"{name} no es JSON válido: {exc}")
        return None
    if not isinstance(data, dict):
        err(f"{name} no es un objeto JSON")
        return None
    return data


def package_version(root: Path) -> str | None:
    path = root / "package.json"
    if not path.is_file():
        err("falta package.json")
        return None
    data = _json_object(path, "package.json")
    if data is None:
        return None
    ver = str(data.get("version", ""))
    if not SEMVER_RE.match(ver):
        err(f"package.json version no semver: {ver!r}")
        return None
    return ver


def check_readme_version(root: Path, version: str | None) -> None:
    path = root / "README.md"
    if not path.is_file():
        err("falta README.md")
        return
    found = README_VERSION_RE.findall(path.read_text(encoding="utf-8"))
    if not found:
        err("README.md sin línea 'Versión **X.Y.Z**'")
        return
    if version is None:
        return
    for value in found:
        if value != version:
            err(f"README.md declara Versión **{value}** y package.json.version es {version}")


def _project_file(root: Path, name: str) -> Path:
    nested = root / "tools" / name
    if nested.is_file():
        return nested
    return root / name


def pyproject_version(root: Path) -> str | None:
    path = _project_file(root, "pyproject.toml")
    if not path.is_file():
        err("falta tools/pyproject.toml")
        return None
    text = path.read_text(encoding="utf-8")
    # Solo el bloque [project]; no inventar parsers TOML completos.
    in_project = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            in_project = stripped == "[project]"
            continue
        if in_project and stripped.startswith("version"):
            m = re.match(r'version\s*=\s*"([^"]+)"', stripped)
            if not m or canonical_version(m.group(1)) is None:
                err(f"pyproject.toml version no semver: {stripped!r}")
                return None
            return m.group(1)
    err("pyproject.toml sin version en [project]")
    return None


def check_pyproject_version(root: Path, version: str | None) -> None:
    py_ver = pyproject_version(root)
    if version is None or py_ver is None:
        return
    if not versions_equal(py_ver, version):
        err(f"pyproject.toml version {py_ver} != package.json.version {version}")


def cargo_version(root: Path) -> str | None:
    path = root / "runtime" / "Cargo.toml"
    if not path.is_file():
        return None
    in_package = False
    for line in path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            in_package = stripped == "[package]"
            continue
        if in_package and stripped.startswith("version"):
            m = re.match(r'version\s*=\s*"([^"]+)"', stripped)
            if not m or canonical_version(m.group(1)) is None:
                err(f"runtime/Cargo.toml version no semver: {stripped!r}")
                return None
            return m.group(1)
    err("runtime/Cargo.toml sin version en [package]")
    return None


def check_cargo_version(root: Path, version: str | None) -> None:
    cargo_ver = cargo_version(root)
    if version is None or cargo_ver is None:
        return
    if not versions_equal(cargo_ver, version):
        err(f"runtime/Cargo.toml version {cargo_ver} != package.json.version {version}")


def cargo_lock_version(root: Path) -> str | None:
    path = root / "runtime" / "Cargo.lock"
    if not path.is_file():
        return None
    in_package = False
    for line in path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped == "[[package]]":
            in_package = False
            continue
        if stripped == 'name = "machineroom-runtime"':
            in_package = True
            continue
        if in_package and stripped.startswith("version"):
            m = re.match(r'version\s*=\s*"([^"]+)"', stripped)
            if not m:
                err("runtime/Cargo.lock: version de machineroom-runtime ilegible")
                return None
            return m.group(1)
    err("runtime/Cargo.lock sin paquete machineroom-runtime")
    return None


def check_cargo_lock_version(root: Path, version: str | None) -> None:
    lock_ver = cargo_lock_version(root)
    if version is None or lock_ver is None:
        return
    if not versions_equal(lock_ver, version):
        err(f"runtime/Cargo.lock machineroom-runtime {lock_ver} != package.json.version {version}")


def check_package_lock_version(root: Path, version: str | None) -> None:
    path = root / "package-lock.json"
    if not path.is_file():
        err("falta package-lock.json")
        return
    if version is None:
        return
    data = _json_object(path, "package-lock.json")
    if data is None:
        return
    top = str(data.get("version", ""))
    pkg = data.get("packages", {}).get("", {})
    nested = str(pkg.get("version", "")) if isinstance(pkg, dict) else ""
    if top != version:
        err(f"package-lock.json version {top} != package.json.version {version}")
    if nested != version:
        err(f"package-lock.json packages[''].version {nested} != package.json.version {version}")


def check_uv_lock_version(root: Path, version: str | None) -> None:
    path = _project_file(root, "uv.lock")
    if not path.is_file():
        err("falta tools/uv.lock")
        return
    if version is None:
        return
    lines = path.read_text(encoding="utf-8").splitlines()
    for i, line in enumerate(lines):
        if line.strip() == 'name = "machineroom"':
            if i + 1 >= len(lines):
                err("uv.lock: machineroom sin version")
                return
            m = re.match(r'version\s*=\s*"([^"]+)"', lines[i + 1].strip())
            if not m:
                err("uv.lock: version de machineroom ilegible")
                return
            if not versions_equal(m.group(1), version):
                err(f"uv.lock machineroom version {m.group(1)} != package.json.version {version}")
            return
    err("uv.lock sin paquete machineroom")


def changelog_sections(text: str) -> dict[str, dict[str, object]]:
    sections: dict[str, dict[str, object]] = {}
    current = None
    buf: list[str] = []
    yanked = False
    for line in text.splitlines():
        found = CHANGELOG_H2.match(line)
        if line.startswith("## [") and not found and not line.startswith("## [Unreleased]"):
            err(f"encabezado de changelog inválido: {line}")
            continue
        if found or line.startswith("## [Unreleased]"):
            if current is not None:
                sections[current] = {
                    "yanked": yanked,
                    "body": "\n".join(buf).strip(),
                }
            buf = []
            if found:
                current = found.group(1)
                yanked = "YANKED" in found.group(3)
            else:
                current = "Unreleased"
                yanked = False
            continue
        if current is not None:
            buf.append(line)
    if current is not None:
        sections[current] = {"yanked": yanked, "body": "\n".join(buf).strip()}
    return sections


def semver_key(ver: str) -> tuple[object, ...]:
    """SemVer 2.0.0 precedence: a prerelease sorts below its release."""
    core, _, pre = ver.partition("-")
    numbers = tuple(int(part) for part in core.split("."))
    if not pre:
        return (*numbers, (1,))
    idents = tuple((0, int(tok), "") if tok.isdigit() else (1, 0, tok) for tok in pre.split("."))
    return (*numbers, (0, *idents))


def check_changelog_order(text: str, version: str | None) -> None:
    """M14/N2: `[Unreleased]` first, released sections in strictly descending SemVer."""
    headings: list[str] = []
    for line in text.splitlines():
        found = CHANGELOG_H2.match(line)
        if found:
            headings.append(found.group(1))
        elif line.startswith("## [Unreleased]"):
            if headings:
                err("CHANGELOG.md: [Unreleased] debe ser la primera sección")
            headings.append("Unreleased")
    released = [name for name in headings if name != "Unreleased"]
    for newer, older in itertools.pairwise(released):
        if semver_key(newer) <= semver_key(older):
            err(f"CHANGELOG.md desordenado: [{newer}] aparece antes que [{older}]")
    if version and SEMVER_RE.match(version) and released and semver_key(released[0]) > semver_key(version):
        err(f"CHANGELOG.md documenta [{released[0]}], posterior a la versión de los manifiestos {version}")


def check_changelog(root: Path, version: str | None, release_gate: bool) -> None:
    path = root / "CHANGELOG.md"
    if not path.is_file():
        err("falta CHANGELOG.md")
        return
    text = path.read_text(encoding="utf-8")
    check_changelog_order(text, version)
    sections = changelog_sections(text)
    if version is None:
        return
    if release_gate and not STABLE_RE.match(version):
        err(f"release-gate exige versión estable, no prerelease: {version}")
        return
    if version in sections:
        info = sections[version]
        if info["yanked"]:
            err(f"{version} está YANKED")
        if not info["body"]:
            err(f"notas vacías para {version}")
        return
    if "Unreleased" not in sections:
        err("CHANGELOG.md sin [Unreleased] ni sección de la versión del manifiesto")
    err(f"CHANGELOG.md no tiene sección [{version}] para la versión de los manifiestos")


def _load_workflow(path: Path, rel: str, yaml: Any) -> dict[str, Any] | None:
    text = path.read_text(encoding="utf-8")
    try:
        data = yaml.safe_load(text)
    except yaml.YAMLError as e:
        err(f"{rel}: YAML inválido: {e}")
        return None
    if not isinstance(data, dict):
        err(f"{rel}: workflow no es un mapping")
        return None
    if "permissions" not in data:
        err(f"{rel}: falta permissions de workflow")
    return data


def _check_job_timeouts(rel: str, data: dict[str, Any]) -> None:
    jobs = data.get("jobs") or {}
    if not isinstance(jobs, dict):
        err(f"{rel}: jobs inválidos")
        return
    for name, job in jobs.items():
        if not isinstance(job, dict):
            continue
        # P11 T0: jobs llamadores de reusable (jobs.<id>.uses) no admiten
        # timeout-minutes en Actions (solo name/uses/with/secrets/needs/if/
        # permissions/concurrency/strategy). Los jobs con steps: y los de
        # reusable-*.yml siguen exigiendo timeout-minutes.
        if "uses" in job and "steps" not in job:
            continue
        if "timeout-minutes" not in job:
            err(f"{rel}: job '{name}' sin timeout-minutes")


def _check_action_pins(rel: str, text: str) -> None:
    for match in USES_RE.findall(text):
        action = match.strip().strip("'\"")
        if action.startswith("./") or action.startswith("docker://"):
            continue
        if "@" not in action:
            err(f"{rel}: uses sin ref: {action}")
            continue
        _repo, ref = action.rsplit("@", 1)
        if not SHA_RE.match(ref):
            err(f"{rel}: uses sin SHA de 40 hex: {action}")


def release_asset_errors(
    root: Path,
) -> list[str]:  # ordered release asset gate
    """Require archive → checksum → attestation → sign → sbom → license → upload in release.yml."""
    path = root / ".github" / "workflows" / "release.yml"
    if not path.is_file():
        return []
    import yaml  # noqa: PLC0415

    data = yaml.safe_load(path.read_text(encoding="utf-8"))
    provenance = data.get("jobs", {}).get("provenance", {})
    steps = provenance.get("steps") or []
    errors: list[str] = []
    if (provenance.get("permissions") or {}).get("contents") != "write":
        errors.append("release provenance needs contents: write for asset upload")

    def _run(step: object) -> str:
        return str(step.get("run", "")) if isinstance(step, dict) else ""

    def _uses(step: object) -> str:
        return str(step.get("uses", "")) if isinstance(step, dict) else ""

    # Indices are over the full provenance steps list so order compares across uses/run.
    archive = next((i for i, step in enumerate(steps) if "git archive" in _run(step)), None)
    checksum = next(
        (i for i, step in enumerate(steps) if "sha256sum" in _run(step) and re.search(r">\s*SHA256SUMS", _run(step))),
        None,
    )
    attest = next(
        (i for i, step in enumerate(steps) if "actions/attest-build-provenance@" in _uses(step)),
        None,
    )
    sign = next(
        (i for i, step in enumerate(steps) if "cosign" in _run(step) and "sign-blob" in _run(step)),
        None,
    )
    sbom = next(
        (
            i
            for i, step in enumerate(steps)
            if "gh release upload" not in _run(step)
            and "license_gate.py" not in _run(step)
            and ("syft" in _run(step) or ".cdx.json" in _run(step))
        ),
        None,
    )
    license_step = next(
        (i for i, step in enumerate(steps) if "license_gate.py" in _run(step) and "syft" not in _run(step)),
        None,
    )
    upload = next((i for i, step in enumerate(steps) if "gh release upload" in _run(step)), None)
    if archive is not None and "^{tree}" not in _run(steps[archive]):
        # A commit archive starts with a pax_global_header (the commit id) and `mr install`
        # refuses any entry that is not a file or directory.
        errors.append('release archive must come from the tree: git archive ... "HEAD^{tree}"')
    positions = {
        "archive": archive,
        "checksum": checksum,
        "attestation": attest,
        "sign": sign,
        "sbom": sbom,
        "license": license_step,
        "upload": upload,
    }
    for name, position in positions.items():
        if position is None:
            errors.append(f"release provenance missing {name} step")
    ordered_keys = ("archive", "checksum", "attestation", "sign", "sbom", "license", "upload")
    ordered_ints: list[int] = []
    order_complete = True
    for name in ordered_keys:
        pos = positions[name]
        if pos is None:
            order_complete = False
            break
        ordered_ints.append(pos)
    if order_complete and ordered_ints != sorted(ordered_ints):
        errors.append(
            "release asset steps must be ordered archive → checksum → attestation → sign → sbom → license → upload"
        )
    if upload is not None:
        upload_step = steps[upload]
        upload_run = _run(upload_step)
        if "SHA256SUMS" not in upload_run or "${ARCHIVE}" not in upload_run:
            errors.append("release upload must include archive and SHA256SUMS")
        if "sigstore" not in upload_run and ".sig" not in upload_run:
            errors.append("release upload must include signature bundles")
        if ".cdx.json" not in upload_run and "sbom" not in upload_run.lower():
            errors.append("release upload must include SBOM (cdx/sbom) artifact")
        if "--clobber" in upload_run:
            errors.append("release upload must not clobber existing assets")
        if "GH_TOKEN" not in str(upload_step.get("env", {}) if isinstance(upload_step, dict) else {}):
            errors.append("release upload requires GH_TOKEN")
        # Guard the historical v7.1.0 failure mode: upload resolving VERSION from branch name.
        compact = "".join(upload_run.split()).replace('"', "").replace("'", "")
        if "VERSION=${VERSION:-${GITHUB_REF_NAME#v}}" in compact:
            errors.append("release upload must not fall back VERSION to GITHUB_REF_NAME alone")
        workflow_text = path.read_text(encoding="utf-8")
        if "needs.publish.outputs.version" not in workflow_text:
            errors.append("release provenance must consume needs.publish.outputs.version")
        if "gh release view" not in upload_run:
            errors.append("release upload must verify the release exists before uploading assets")
    jobs = data.get("jobs") or {}
    smoke = jobs.get("post-release-smoke")
    if not isinstance(smoke, dict):
        errors.append("release workflow missing post-release-smoke job")
    else:
        smoke_runs = [str(step.get("run", "")) for step in (smoke.get("steps") or []) if isinstance(step, dict)]
        smoke_text = "\n".join(smoke_runs)
        if "gh release download" not in smoke_text:
            errors.append("post-release-smoke must download public release assets")
        if "sha256sum -c" not in smoke_text:
            errors.append("post-release-smoke must verify SHA256SUMS")
        if "gh attestation verify" not in smoke_text:
            errors.append("post-release-smoke must verify attestation")
        if "cosign verify-blob" not in smoke_text:
            errors.append("post-release-smoke must verify cosign signatures with verify-blob")
        if ".cdx.json" not in smoke_text and "sbom" not in smoke_text.lower():
            errors.append("post-release-smoke must verify SBOM asset presence")
        if "scripts/tests/install_snippet.sh" not in smoke_text:
            errors.append("post-release-smoke must run the documented install block without models")
        if "--signer-workflow" not in smoke_text:
            errors.append("post-release-smoke must pin the attestation signer workflow")
        smoke_compact = "".join(smoke_text.split()).replace('"', "").replace("'", "")
        if "VERSION=${VERSION:-${GITHUB_REF_NAME#v}}" in smoke_compact:
            errors.append("post-release-smoke must not fall back VERSION to GITHUB_REF_NAME alone")
    return errors


def check_workflows(root: Path) -> None:
    wf_dir = root / ".github" / "workflows"
    if not wf_dir.is_dir():
        err("falta .github/workflows")
        return
    try:
        import yaml  # noqa: PLC0415  # import opcional: PyYAML puede faltar
    except ImportError:
        err("PyYAML requerido para inspeccionar workflows")
        return
    for path in sorted(wf_dir.glob("*.yml")) + sorted(wf_dir.glob("*.yaml")):
        rel = str(path.relative_to(root))
        data = _load_workflow(path, rel, yaml)
        if data is None:
            continue
        _check_job_timeouts(rel, data)
        _check_action_pins(rel, path.read_text(encoding="utf-8"))
        if rel == ".github/workflows/release.yml":
            for error in release_asset_errors(root):
                err(error)


def check_installer_contract(root: Path) -> None:
    """The installer surface must expose exactly the three supported harnesses."""
    if not (root / "tools" / "harness" / "installer.py").is_file():
        return
    tools = str(root / "tools")
    if tools not in sys.path:
        sys.path.insert(0, tools)
    try:
        from harness.installer import (  # noqa: PLC0415
            HARNESS_SPECS,
            RUNTIME_PAYLOAD_DIRS,
            RUNTIME_PAYLOAD_FILES,
        )
    except Exception as exc:  # pragma: no cover - import of the product module
        err(f"no se pudo importar harness.installer: {exc}")
        return
    expected = {"grok-build", "codex", "opencode"}
    actual = {spec.harness.value for spec in HARNESS_SPECS.values()}
    if actual != expected:
        err(f"installer harnesses {sorted(actual)} != {sorted(expected)}")
    for relative in (*RUNTIME_PAYLOAD_DIRS, *RUNTIME_PAYLOAD_FILES):
        if not (root / relative).exists():
            err(f"runtime payload path missing: {relative}")
    if (root / "scripts" / "install-pi.sh").exists():
        err("installer surface must not ship scripts/install-pi.sh")


def _tracked_files(root: Path) -> set[str]:
    """Ficheros rastreados si hay git; si no, todos menos residuos habituales."""
    try:
        r = subprocess.run(
            ["git", "ls-files", "-z"],
            cwd=root,
            capture_output=True,
            check=False,
            timeout=60,
        )
    except (OSError, subprocess.TimeoutExpired):
        r = None
    if r is not None and r.returncode == 0:
        return {p for p in r.stdout.decode("utf-8", errors="replace").split("\0") if p}
    skip = {".git", "node_modules", ".venv", "venv", "__pycache__", "target"}
    files: set[str] = set()
    for path in root.rglob("*"):
        if path.is_file() and not any(part in skip for part in path.relative_to(root).parts):
            files.add(path.relative_to(root).as_posix())
    return files


def check_template_sync(root: Path) -> None:
    """La plantilla declara qué ficheros comparte con la raíz y cómo.

    Evita la deriva silenciosa de ``templates/product/``: todo fichero con el
    mismo path en ambos árboles debe estar en ``literal`` (idéntico) o
    ``divergent`` (distinto a propósito).
    """
    template = root / "templates" / "product"
    manifest = template / ".template-sync.json"
    if not template.is_dir() or not manifest.is_file():
        return
    data = _json_object(manifest, "templates/product/.template-sync.json")
    if data is None:
        return
    literal = {str(p) for p in data.get("literal", [])}
    divergent = {str(p) for p in data.get("divergent", [])}
    overlap = literal & divergent
    if overlap:
        err(f"template-sync: ficheros en literal y divergent a la vez: {sorted(overlap)}")

    tracked = _tracked_files(root)
    template_files = {path.relative_to(template).as_posix() for path in template.rglob("*") if path.is_file()}
    shared = (tracked & template_files) - {".template-sync.json"}
    declared = literal | divergent
    for rel in sorted(shared - declared):
        err(f"template-sync: fichero compartido sin declarar en .template-sync.json: {rel}")
    for rel in sorted(declared - shared):
        err(f"template-sync: declarado pero no compartido (revisa el manifiesto): {rel}")
    for rel in sorted(literal & shared):
        left = root / rel
        right = template / rel
        if left.read_bytes() != right.read_bytes():
            err(f"template-sync: literal diverge de templates/product: {rel}")


def run_coherence(root: Path, *, release_gate: bool = False) -> int:
    """API de prueba: no modifica archivos; limpia estado entre invocaciones."""
    ERRORS.clear()
    version = package_version(root)
    check_readme_version(root, version)
    check_pyproject_version(root, version)
    check_cargo_version(root, version)
    check_cargo_lock_version(root, version)
    check_package_lock_version(root, version)
    check_uv_lock_version(root, version)
    check_changelog(root, version, release_gate)
    check_workflows(root)
    check_template_sync(root)
    check_installer_contract(root)
    print(f"errores: {len(ERRORS)}")
    for e in ERRORS:
        print("FAIL", e)
    print("RELEASE:", "OK" if not ERRORS else "CON-FALLOS")
    return 1 if ERRORS else 0


def main() -> int:
    release_gate = "--release-gate" in sys.argv
    return run_coherence(ROOT, release_gate=release_gate)


if __name__ == "__main__":
    sys.exit(main())
