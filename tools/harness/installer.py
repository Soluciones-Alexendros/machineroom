"""Unified installer for the three supported harnesses.

The machine keeps one catalog at ``$HOME/.machineroom`` and every harness
consumes it through symlinks. Supported harnesses:

* ``grok-build`` — Grok Build (successor of Cursor); Cursor-compatible layout.
* ``codex`` — Codex CLI; skills-only.
* ``opencode`` — OpenCode CLI; skills-only.

The module covers the whole lifecycle: verified runtime install/update,
harness link install/uninstall, diagnosis against GitHub, repair and
post-install verification. It deliberately has no Pi code path.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
from collections.abc import Sequence
from dataclasses import dataclass, field
from enum import StrEnum
from pathlib import Path
from typing import Any

from harness import naming
from harness.activation import Activation
from harness.base import Check
from harness.bootstrap import safe_extract, verify_release_lock
from harness.cursor_install import install_full, uninstall_full
from harness.runtime import (
    InstallFailure,
    make_relative_symlink,
    managed_runtime_alias,
    read_runtime_manifest,
    runtime_current,
)

SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+(?:[.-][0-9A-Za-z.-]+)?$")
STABLE_TAG_RE = re.compile(r"^v(\d+\.\d+\.\d+)$")
MANIFEST_NAME = ".runtime-manifest.json"
INSTALL_MANIFEST = ".machineroom-install-manifest.json"
INSTALL_JOURNAL = ".machineroom-install-journal.json"
REPOSITORY = naming.REPO
MAX_ARCHIVE_FILES = 10_000
MAX_ARCHIVE_BYTES = 100 * 1024 * 1024

# Payload copied from a verified release into ``$HOME/.machineroom``.
RUNTIME_PAYLOAD_DIRS = ("skills", ".cursor/agents", ".cursor/hooks", ".cursor/rules")
RUST_PAYLOAD_FILES = ("bin/mr", "bin/mr-mcp")
RUNTIME_PAYLOAD_FILES = (
    "package.json",
    ".cursor/hooks.json",
    ".cursor/rules/machineroom.mdc",
    "extensions/machineroom/deny-list.json",
    "tools/execution/__init__.py",
    "tools/execution/deny_list.py",
    "tools/structured_failure.py",
)


class Harness(StrEnum):
    """Harnesses the installer is allowed to touch."""

    GROK_BUILD = "grok-build"
    CODEX = "codex"
    OPENCODE = "opencode"


class Scope(StrEnum):
    PROJECT = "project"
    USER = "user"


@dataclass(frozen=True)
class HarnessSpec:
    """On-disk contract for one harness.

    ``project_root`` / ``user_root`` are relative directory names. The user
    root is resolved against ``$HOME`` unless ``xdg_config`` is set, in which
    case it resolves against ``${XDG_CONFIG_HOME:-$HOME/.config}``.
    """

    harness: Harness
    project_root: str
    user_root: str
    xdg_config: bool
    full_components: bool
    payload_dirs: tuple[str, ...]
    payload_files: tuple[str, ...]
    # Harness binary used by doctor/diagnose to confirm the CLI is present.
    binary: str


HARNESS_SPECS: dict[Harness, HarnessSpec] = {
    Harness.GROK_BUILD: HarnessSpec(
        harness=Harness.GROK_BUILD,
        project_root=".cursor",
        user_root=".cursor",
        xdg_config=False,
        full_components=True,
        payload_dirs=("skills", ".cursor/agents", ".cursor/hooks", ".cursor/rules"),
        payload_files=("package.json", ".cursor/hooks.json"),
        binary="grok",
    ),
    Harness.CODEX: HarnessSpec(
        harness=Harness.CODEX,
        project_root=".agents",
        user_root=".agents",
        xdg_config=False,
        full_components=False,
        payload_dirs=("skills",),
        payload_files=("package.json",),
        binary="codex",
    ),
    Harness.OPENCODE: HarnessSpec(
        harness=Harness.OPENCODE,
        project_root=".opencode",
        user_root="opencode",
        xdg_config=True,
        full_components=False,
        payload_dirs=("skills",),
        payload_files=("package.json",),
        binary="opencode",
    ),
}


def spec_for(harness: Harness | str) -> HarnessSpec:
    return HARNESS_SPECS[Harness(harness)]


def project_target(spec: HarnessSpec, repo: Path) -> Path:
    return repo.resolve() / spec.project_root


def user_target(spec: HarnessSpec, home: Path | None = None) -> Path:
    home = (home or Path.home()).resolve()
    base = Path(os.environ.get("XDG_CONFIG_HOME") or home / ".config") if spec.xdg_config else home
    return base / spec.user_root


def catalog_skills(runtime: Path) -> dict[str, Path]:
    """Return ``{name: skill_dir}`` for the runtime skill catalog."""
    root = runtime / "skills"
    if not root.is_dir():
        return {}
    return {
        path.name: path.resolve() for path in sorted(root.iterdir()) if path.is_dir() and (path / "SKILL.md").is_file()
    }


def json_version(path: Path) -> str | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    value = data.get("version")
    return str(value) if value is not None else None


def _semver_key(version: str | None) -> tuple[int, int, int] | None:
    if not version:
        return None
    match = re.match(r"^(\d+)\.(\d+)\.(\d+)", version)
    if match is None:
        return None
    return int(match.group(1)), int(match.group(2)), int(match.group(3))


def _is_newer(candidate: str | None, current: str | None) -> bool:
    left, right = _semver_key(candidate), _semver_key(current)
    return bool(left is not None and right is not None and left > right)


def _digest_payload(root: Path) -> str:
    """SHA-256 of the payload tree, excluding the manifest that records it."""
    hasher = hashlib.sha256()
    for path in sorted(root.rglob("*")):
        if path.is_dir() or path.is_symlink():
            continue
        relative = path.relative_to(root).as_posix()
        if relative == MANIFEST_NAME:
            continue
        hasher.update(relative.encode("utf-8"))
        hasher.update(b"\0")
        hasher.update(path.read_bytes())
        hasher.update(b"\0")
    return hasher.hexdigest()


@dataclass
class RuntimeManager:
    """Read and verify the machine runtime at ``$HOME/.machineroom``."""

    home: Path = field(default_factory=Path.home)
    override: Path | None = None

    @property
    def root(self) -> Path:
        if self.override is not None:
            return self.override.resolve()
        return (self.home / naming.RUNTIME_DIRNAME).resolve()

    @property
    def manifest_path(self) -> Path:
        return self.root / MANIFEST_NAME

    def exists(self) -> bool:
        return self.root.is_dir() and not self.root.is_symlink() and (self.root / "skills").is_dir()

    def manifest(self) -> dict[str, Any] | None:
        if not self.exists():
            return None
        return read_runtime_manifest(self.root)

    def version(self) -> str | None:
        manifest = self.manifest()
        if manifest and isinstance(manifest.get("version"), str):
            return str(manifest["version"])
        if not self.exists():
            return None
        return json_version(self.root / "package.json")

    def missing_payload(self) -> list[str]:
        if not self.exists():
            return ["runtime"]
        missing: list[str] = []
        for relative in RUNTIME_PAYLOAD_DIRS:
            if not (self.root / relative).is_dir():
                missing.append(relative)
        for relative in RUNTIME_PAYLOAD_FILES:
            if not (self.root / relative).is_file():
                missing.append(relative)
        return missing

    def digest(self) -> str | None:
        if not self.exists():
            return None
        return _digest_payload(self.root)

    def digest_matches_manifest(self) -> bool:
        manifest = self.manifest()
        if not manifest:
            return False
        recorded = manifest.get("digest")
        return isinstance(recorded, str) and recorded == self.digest()

    def verify(self) -> dict[str, Any]:
        missing = self.missing_payload()
        version = self.version()
        manifest = self.manifest()
        return {
            "status": "ok" if not missing and version and manifest else "fail",
            "path": str(self.root),
            "version": version,
            "origin": None if manifest is None else manifest.get("origin"),
            "missing": missing,
            "digest_matches": self.digest_matches_manifest() if not missing else False,
        }

    def rollback(self) -> dict[str, Any]:
        if self.override is None:
            alias = self.home / naming.RUNTIME_DIRNAME
            if alias.is_symlink() and not managed_runtime_alias(self.home):
                raise InstallFailure("runtime", "rollback", f"unmanaged runtime alias: {alias}")
        activation = Activation(self.root)
        with activation.locked():
            previous = activation.previous()
            if previous is None:
                raise InstallFailure("runtime", "rollback", "no previous runtime release to restore")
            _verify_runtime_candidate(previous)
            activation.activate(previous, _verify_runtime_candidate)
            return self.verify()


@dataclass
class ReleaseFetcher:
    """Resolve and download verified releases from GitHub (via ``gh``)."""

    repository: str = field(
        default_factory=lambda: os.environ.get(
            "MR_BOOTSTRAP_REPOSITORY",
            os.environ.get("AW_BOOTSTRAP_REPOSITORY", REPOSITORY),
        )
    )
    work_dir: Path = field(default_factory=lambda: Path(tempfile.mkdtemp(prefix="mr-release-")))
    gh: str = "gh"

    def _run(self, args: Sequence[str], *, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
        try:
            return subprocess.run(
                [self.gh, *args],
                cwd=str(cwd) if cwd is not None else None,
                capture_output=True,
                text=True,
                check=True,
            )
        except subprocess.CalledProcessError as exc:
            action = "_".join(args[:2])
            raise InstallFailure("release", action, f"gh {' '.join(args[:2])} exited {exc.returncode}") from exc

    def latest_version(self) -> str:
        result = self._run(
            [
                "release",
                "list",
                "--repo",
                self.repository,
                "--limit",
                "50",
                "--json",
                "tagName,isPrerelease,isDraft",
                "--jq",
                "[.[] | select(.isPrerelease|not) | select(.isDraft|not) | .tagName] | .[]",
            ]
        )
        for tag in result.stdout.splitlines():
            match = STABLE_TAG_RE.match(tag.strip())
            if match:
                return match.group(1)
        raise InstallFailure("release", "latest_version", "no stable SemVer release found")

    def fetch(self, version: str) -> Path:
        if not SEMVER_RE.match(version):
            raise InstallFailure("release", "fetch", f"version is not SemVer: {version}")
        archive = self.work_dir / f"machineroom-{version}.tar.gz"
        self.work_dir.mkdir(parents=True, exist_ok=True)
        self._run(
            [
                "release",
                "download",
                f"v{version}",
                "--repo",
                self.repository,
                "--pattern",
                f"machineroom-{version}.tar.gz",
                "--pattern",
                "SHA256SUMS",
                "--dir",
                str(self.work_dir),
            ]
        )
        self._verify_checksum(archive)
        self._verify_attestation(archive)
        extract_root = self.work_dir / f"extract-{version}"
        if extract_root.exists():
            shutil.rmtree(extract_root)
        safe_extract(archive, extract_root, max_files=MAX_ARCHIVE_FILES, max_total_bytes=MAX_ARCHIVE_BYTES)
        package = extract_root / f"machineroom-{version}"
        if not package.is_dir() or package.is_symlink():
            raise InstallFailure("release", "fetch", f"package directory missing: {package}")
        packaged = json_version(package / "package.json")
        if packaged != version:
            raise InstallFailure(
                "package.json",
                "fetch",
                f"release version {version} does not match package.json {packaged}",
            )
        verify_release_lock(package)
        return package.resolve()

    def _verify_checksum(self, archive: Path) -> None:
        sums = self.work_dir / "SHA256SUMS"
        if not archive.is_file() or not sums.is_file():
            raise InstallFailure("release", "verify_checksum", "archive or SHA256SUMS missing")
        expected: str | None = None
        for line in sums.read_text(encoding="utf-8").splitlines():
            fields = line.split()
            if len(fields) == 2 and fields[1].lstrip("*") == archive.name:
                expected = fields[0]
                break
        if expected is None:
            raise InstallFailure("release", "verify_checksum", f"{archive.name} not listed in SHA256SUMS")
        actual = hashlib.sha256(archive.read_bytes()).hexdigest()
        if actual != expected:
            raise InstallFailure("release", "verify_checksum", f"checksum mismatch for {archive.name}")

    def _verify_attestation(self, archive: Path) -> None:
        self._run(["attestation", "verify", str(archive), "-R", self.repository])


def _require_payload(source: Path, *, function: str, origin: str) -> None:
    for relative in RUNTIME_PAYLOAD_DIRS:
        if not (source / relative).is_dir():
            raise InstallFailure(relative, function, f"payload missing directory: {relative} ({origin})")
    for relative in RUNTIME_PAYLOAD_FILES:
        if not (source / relative).is_file():
            raise InstallFailure(relative, function, f"payload missing file: {relative} ({origin})")


def _copy_tree(source: Path, destination: Path) -> None:
    if destination.exists():
        shutil.rmtree(destination)
    shutil.copytree(source, destination, symlinks=False)


def absolute_hook_commands(runtime: Path, *, final: Path | None = None) -> None:
    """Rewrite the runtime hooks to absolute paths so project and user links agree.

    The runtime is the single knowledge source: hook commands must not depend on
    the caller's working directory or on a checkout that may not exist.
    ``final`` is the path the runtime will have after an atomic staging rename.
    """
    path = runtime / ".cursor" / "hooks.json"
    root = (final or runtime).resolve()
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return
    prefix = f"python3 {shlex.quote(str(root / '.cursor'))}"
    for entries in data.get("hooks", {}).values():
        for entry in entries:
            command = str(entry.get("command", ""))
            if command.startswith("python3 .cursor/"):
                entry["command"] = command.replace("python3 .cursor/", f"{prefix}/", 1)
            elif command.startswith("python3 hooks/"):
                entry["command"] = command.replace("python3 hooks/", f"{prefix}/hooks/", 1)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def _verify_runtime_candidate(root: Path) -> None:
    report = RuntimeManager(override=root).verify()
    if report["status"] != "ok" or not report["digest_matches"]:
        raise InstallFailure("runtime", "activate", f"runtime health check failed: {root}: {report}")


def sync_runtime(  # noqa: C901, PLR0912  # validation and staging branches
    source: Path,
    destination: Path,
    *,
    origin: str,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Materialise the runtime payload atomically.

    ``origin`` is ``release:<version>`` for real installs and ``sync`` for
    tests or local development destinations outside the operator home.
    """
    source = source.resolve()
    if not (source / "skills").is_dir():
        raise InstallFailure("runtime", "sync_runtime", f"source is not a machineroom catalog: {source}")
    if destination.is_symlink():
        raise InstallFailure("runtime", "sync_runtime", f"runtime destination is a symlink: {destination}")
    resolved = destination.resolve() if destination.exists() else destination.absolute()
    try:
        resolved.relative_to(source)
    except ValueError:
        pass
    else:
        raise InstallFailure("runtime", "sync_runtime", f"runtime destination is inside source: {resolved}")
    for privileged in (Path("/"), Path("/etc"), Path("/usr"), Path("/var"), Path("/root")):
        if resolved == privileged:
            raise InstallFailure("runtime", "sync_runtime", f"privileged runtime rejected: {resolved}")

    home_runtime = (Path.home() / naming.RUNTIME_DIRNAME).resolve()
    is_home = resolved in {home_runtime, runtime_current(Path.home())}
    if is_home:
        if not origin.startswith("release:"):
            raise InstallFailure(
                "runtime",
                "sync_runtime",
                "home runtime only accepts a verified release (origin release:<version>)",
            )
        version = origin.split(":", 1)[1]
        if (source / ".git").exists() or (source / ".git").is_symlink():
            raise InstallFailure(
                "runtime",
                "sync_runtime",
                f"development checkout refused for home runtime: {source}",
            )
        if json_version(source / "package.json") != version:
            raise InstallFailure(
                "package.json",
                "sync_runtime",
                f"release version {version} does not match package.json {json_version(source / 'package.json')}",
            )

    _require_payload(source, function="sync_runtime", origin=origin)
    binaries: tuple[str, ...] = ()
    if (source / "bin").exists():
        if any(
            not (source / binary).is_file() or not os.access(source / binary, os.X_OK) for binary in RUST_PAYLOAD_FILES
        ):
            raise InstallFailure("runtime", "sync_runtime", "release has an incomplete Rust binary set")
        binaries = RUST_PAYLOAD_FILES
    if dry_run:
        return {
            "status": "simulated",
            "version": json_version(source / "package.json"),
            "origin": origin,
            "destination": str(resolved),
        }

    activation = Activation(resolved)
    with activation.locked():
        staging = activation.new_slot()
        staging.mkdir()
        for relative in RUNTIME_PAYLOAD_DIRS:
            _copy_tree(source / relative, staging / relative)
        for relative in (*RUNTIME_PAYLOAD_FILES, *binaries):
            target = staging / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source / relative, target)
        absolute_hook_commands(staging, final=resolved)
        _require_payload(staging, function="sync_runtime", origin=origin)
        staged_version = json_version(staging / "package.json")
        digest = _digest_payload(staging)
        manifest = {
            "schema_version": 1,
            "version": staged_version,
            "digest": digest,
            "origin": origin,
            "source": origin if origin.startswith("release:") else str(source),
        }
        (staging / MANIFEST_NAME).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        runtime = RuntimeManager(override=resolved)
        if runtime.manifest() == manifest and runtime.digest_matches_manifest():
            shutil.rmtree(staging)
            return {"status": "ok", **manifest, "destination": str(resolved)}
        activation.activate(staging, _verify_runtime_candidate)
        return {"status": "ok", **manifest, "destination": str(resolved)}


def _import_home_runtime(legacy: Path, current: Path) -> bool:
    """Make a verified copy first so migration also works across filesystems."""
    activation = Activation(current)
    with activation.locked():
        try:
            _verify_runtime_candidate(legacy)
        except InstallFailure:
            return False  # Preserve the damaged directory as a backup when publishing the replacement.
        if current.is_symlink():
            raise InstallFailure("runtime", "migrate", f"XDG current must be a real directory: {current}")
        if current.exists():
            _verify_runtime_candidate(current)
            if read_runtime_manifest(legacy) != read_runtime_manifest(current):
                raise InstallFailure("runtime", "migrate", f"existing XDG runtime differs from {legacy}: {current}")
            return True
        staging = activation.new_slot()
        shutil.copytree(legacy, staging, symlinks=True)
        activation.activate(staging, _verify_runtime_candidate)
        return True


@dataclass
class RuntimeSyncer:
    runtime: RuntimeManager
    fetcher: ReleaseFetcher
    dry_run: bool = False

    def install(self, version: str, *, source: Path | None = None) -> dict[str, Any]:
        package = source.resolve() if source is not None else self.fetcher.fetch(version)
        origin = f"release:{version}"
        if self.runtime.override is not None:
            return sync_runtime(package, self.runtime.root, origin=origin, dry_run=self.dry_run)
        current = runtime_current(self.runtime.home)
        if self.dry_run:
            return sync_runtime(package, current, origin=origin, dry_run=True)
        alias = self.runtime.home / naming.RUNTIME_DIRNAME
        if current.is_relative_to(alias) or alias.is_relative_to(current):
            raise InstallFailure("runtime", "migrate", f"XDG runtime overlaps the legacy runtime: {current}")
        legacy = Activation(alias)
        with legacy.locked():
            if alias.is_symlink() and not managed_runtime_alias(self.runtime.home):
                raise InstallFailure("runtime", "migrate", f"unmanaged runtime alias: {alias}")
            if alias.is_dir() and not alias.is_symlink() and _import_home_runtime(alias, current):
                legacy.publish_alias(current)
            result = sync_runtime(package, current, origin=origin)
            if not alias.is_symlink():
                legacy.publish_alias(current)
            return result

    def update(self, version: str | None = None, *, allow_downgrade: bool = False) -> dict[str, Any]:
        target = version or self.fetcher.latest_version()
        current = self.runtime.version()
        if version is None and not allow_downgrade and current is not None and _is_newer(current, target):
            raise InstallFailure(
                "runtime",
                "update",
                f"local runtime {current} is newer than latest release {target}; "
                "pass --version X.Y.Z or --allow-downgrade to overwrite",
            )
        return self.install(target)


@dataclass
class HarnessInstaller:
    """Install a harness from the runtime catalog."""

    runtime: RuntimeManager
    harness: Harness
    repo: Path = field(default_factory=Path.cwd)
    scope: Scope = Scope.PROJECT
    dry_run: bool = False
    home: Path | None = None

    @property
    def spec(self) -> HarnessSpec:
        return spec_for(self.harness)

    def target(self) -> Path:
        if self.scope is Scope.USER:
            return user_target(self.spec, self.home)
        return project_target(self.spec, self.repo)

    def _require_runtime(self) -> None:
        if not self.runtime.exists():
            raise InstallFailure(
                "runtime",
                "harness_install",
                f"runtime missing: {self.runtime.root}",
            )
        for relative in self.spec.payload_dirs:
            if not (self.runtime.root / relative).is_dir():
                raise InstallFailure(
                    "runtime",
                    "harness_install",
                    f"runtime missing payload directory for {self.harness.value}: {relative}",
                )

    def install(self) -> dict[str, Any]:
        self._require_runtime()
        target = self.target()
        if self.spec.full_components:
            result = install_full(self.runtime.root, target, dry_run=self.dry_run, user_scope=self.scope is Scope.USER)
            result["harness"] = self.harness.value
            return result
        return self._install_skills_only(target)

    def uninstall(self) -> dict[str, Any]:
        target = self.target()
        if self.spec.full_components:
            result = uninstall_full(self.runtime.root, target)
            result["harness"] = self.harness.value
            return result
        if self.harness is Harness.CODEX and not (target / INSTALL_MANIFEST).is_file():
            target = target.with_name(".codex")
        if self.harness is Harness.CODEX and (target.is_symlink() or self._skills_dir(target).is_symlink()):
            raise InstallFailure("runtime", "harness_uninstall", f"symlinked Codex target: {target}")
        return self._uninstall_skills_only(target)

    def _skills_dir(self, target: Path) -> Path:
        return target / "skills"

    def _planned(self, target: Path) -> dict[str, int]:
        skills = catalog_skills(self.runtime.root)
        changed = skipped = 0
        for name, source in skills.items():
            destination = self._skills_dir(target) / name
            if destination.is_symlink() and destination.resolve() == source:
                skipped += 1
            else:
                changed += 1
        return {"installed": len(skills), "changed": changed, "skipped": skipped}

    def _previous_manifest(self, target: Path) -> dict[str, Any] | None:
        manifest_path = target / INSTALL_MANIFEST
        if not manifest_path.is_file():
            return None
        try:
            data = json.loads(manifest_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return None
        return data if isinstance(data, dict) else None

    def _owned_link(self, destination: Path, previous: dict[str, Any] | None, name: str) -> bool:
        resources = previous.get("resources") if previous else None
        if not destination.exists():
            return isinstance(resources, list) and name in resources
        target = destination.resolve()
        roots = [self.runtime.root]
        if previous and isinstance(previous.get("source_root"), str):
            roots.append(Path(previous["source_root"]).resolve())
        for root in roots:
            try:
                target.relative_to(root)
                return True
            except ValueError:
                continue
        return False

    def _legacy_codex_links(self, target: Path, catalog: dict[str, Path]) -> list[Path]:
        if self.harness is not Harness.CODEX:
            return []
        legacy = target.with_name(".codex")
        previous = self._previous_manifest(legacy)
        owned = previous.get("resources", []) if previous and previous.get("harness") == "codex" else []
        links = []
        for name, source in catalog.items():
            link = legacy / "skills" / name
            if not (link.exists() or link.is_symlink()):
                continue
            if not (
                isinstance(owned, list)
                and name in owned
                and link.is_symlink()
                and link.resolve() == source
                and not legacy.is_symlink()
                and not link.parent.is_symlink()
            ):
                raise InstallFailure("codex", "harness_install", f"foreign skill collision in legacy directory: {link}")
            links.append(link)
        return links

    def _install_skills_only(self, target: Path) -> dict[str, Any]:  # noqa: C901
        skills = catalog_skills(self.runtime.root)
        if not skills:
            raise InstallFailure("runtime", "harness_install", f"empty catalog at {self.runtime.root / 'skills'}")
        skills_dir = self._skills_dir(target)
        if self.harness is Harness.CODEX and (target.is_symlink() or skills_dir.is_symlink()):
            raise InstallFailure("runtime", "harness_install", f"symlinked harness target: {skills_dir}")
        legacy_links = self._legacy_codex_links(target, skills)
        counts = self._planned(target)
        result: dict[str, Any] = {
            "harness": self.harness.value,
            "scope": self.scope.value,
            "target": str(target),
            "source_root": str(self.runtime.root),
            **counts,
            "dry_run": self.dry_run,
            "status": "ok",
            "version": self.runtime.version(),
            "migrated": len(legacy_links),
        }
        if self.dry_run:
            return result

        previous_manifest = self._previous_manifest(target)
        skills_dir.mkdir(parents=True, exist_ok=True)
        journal: dict[str, Any] = {"schema_version": 1, "entries": []}
        journal_path = target / INSTALL_JOURNAL
        try:
            for name, source in skills.items():
                destination = skills_dir / name
                previous: dict[str, str]
                if destination.is_symlink():
                    previous = {"type": "symlink", "target": os.readlink(destination)}
                    if destination.resolve() == source:
                        continue
                    if not self._owned_link(destination, previous_manifest, name):
                        raise InstallFailure(
                            name,
                            "harness_install",
                            f"foreign symlink conflict: {destination} -> {destination.resolve()}",
                        )
                elif destination.exists():
                    raise InstallFailure(
                        name,
                        "harness_install",
                        f"real file/dir conflict: {destination}",
                    )
                else:
                    previous = {"type": "absent"}
                entry = {
                    "name": name,
                    "dest": str(destination),
                    "previous": previous,
                    "applied": False,
                }
                journal["entries"].append(entry)
                _write_json(journal_path, journal)
                if destination.is_symlink():
                    destination.unlink()
                if self.scope is Scope.USER:
                    make_relative_symlink(source, destination)
                else:
                    os.symlink(str(source), destination)
                entry["applied"] = True
                _write_json(journal_path, journal)
            for link in legacy_links:
                # Save the old link text before removing the managed duplicate.
                entry = {
                    "name": link.name,
                    "dest": str(link),
                    "previous": {"type": "symlink", "target": os.readlink(link)},
                    "applied": True,
                }
                journal["entries"].append(entry)
                _write_json(journal_path, journal)
                link.unlink()
            manifest = {
                "schema_version": 2,
                "installer": "machineroom-install",
                "harness": self.harness.value,
                "scope": self.scope.value,
                "source_root": str(self.runtime.root),
                "resources": sorted(skills),
                "version": self.runtime.version(),
            }
            _write_json(target / INSTALL_MANIFEST, manifest)
            journal_path.unlink(missing_ok=True)
        except Exception:
            _rollback(journal_path)
            raise
        return result

    def _uninstall_skills_only(self, target: Path) -> dict[str, Any]:
        manifest_path = target / INSTALL_MANIFEST
        if not manifest_path.is_file():
            raise InstallFailure("manifest", "harness_uninstall", f"manifest missing: {manifest_path}")
        data = json.loads(manifest_path.read_text(encoding="utf-8"))
        removed: list[str] = []
        retained: list[str] = []
        source_root = Path(str(data.get("source_root", ""))).resolve()
        for name in data.get("resources", []):
            if not isinstance(name, str):
                continue
            destination = self._skills_dir(target) / name
            if not destination.is_symlink():
                if destination.exists():
                    retained.append(name)
                continue
            try:
                destination.resolve().relative_to(source_root)
            except ValueError:
                retained.append(name)
                continue
            destination.unlink()
            removed.append(name)
        manifest_path.unlink(missing_ok=True)
        return {
            "harness": self.harness.value,
            "scope": self.scope.value,
            "target": str(target),
            "removed": removed,
            "retained": retained,
            "status": "ok",
        }


def _write_json(path: Path, data: dict[str, Any]) -> None:
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    os.replace(temporary, path)


def _rollback(journal_path: Path) -> None:
    if not journal_path.is_file():
        return
    journal = json.loads(journal_path.read_text(encoding="utf-8"))
    for entry in reversed(journal.get("entries", [])):
        if not entry.get("applied"):
            continue
        destination = Path(str(entry["dest"]))
        if destination.is_symlink() or destination.is_file():
            destination.unlink()
        previous = entry.get("previous") or {}
        if previous.get("type") == "symlink":
            os.symlink(str(previous["target"]), destination)
    journal_path.unlink(missing_ok=True)


def _link_status(target: Path, runtime: Path) -> dict[str, Any]:
    skills = catalog_skills(runtime)
    skills_dir = target / "skills"
    expected = set(skills)
    found: set[str] = set()
    broken: list[str] = []
    foreign: list[str] = []
    if skills_dir.is_dir():
        for entry in skills_dir.iterdir():
            if entry.name not in expected:
                continue
            if entry.is_symlink():
                if entry.resolve().exists():
                    found.add(entry.name)
                else:
                    broken.append(entry.name)
            elif entry.is_dir() and (entry / "SKILL.md").is_file():
                foreign.append(entry.name)
    missing = sorted(expected - found)
    return {
        "status": "ok" if not missing and not broken and not foreign else "degraded",
        "target": str(target),
        "expected": len(expected),
        "found": len(found),
        "missing": missing,
        "broken": broken,
        "foreign": foreign,
    }


@dataclass
class Diagnostician:
    runtime: RuntimeManager
    fetcher: ReleaseFetcher
    repo: Path | None = None
    harness: Harness | None = None
    offline: bool = False
    home: Path | None = None

    def diagnose(self) -> dict[str, Any]:
        latest: str | None = None
        if not self.offline:
            try:
                latest = self.fetcher.latest_version()
            except (InstallFailure, subprocess.SubprocessError, OSError):
                latest = None
        runtime_report = self.runtime.verify()
        local_version = runtime_report.get("version")
        runtime_report["latest_version"] = latest
        runtime_report["update_available"] = _is_newer(latest, local_version)
        runtime_report["ahead_of_latest"] = _is_newer(local_version, latest)
        harnesses = {}
        for harness in [self.harness] if self.harness else list(Harness):
            harnesses[harness.value] = self._diagnose_harness(harness)
        report: dict[str, Any] = {
            "schema_version": 1,
            "repository": self.fetcher.repository,
            "runtime": runtime_report,
            "harnesses": harnesses,
        }
        deviations = _deviations(report)
        report["deviations"] = deviations
        report["status"] = "ok" if not deviations else "degraded"
        return report

    def _diagnose_harness(self, harness: Harness) -> dict[str, Any]:
        spec = spec_for(harness)
        report: dict[str, Any] = {"scopes": {}}
        scopes: list[Scope] = [Scope.PROJECT, Scope.USER]
        for scope in scopes:
            if scope is Scope.PROJECT and self.repo is None:
                report["scopes"][scope.value] = {"status": "not_checked"}
                continue
            target = (
                user_target(spec, self.home) if scope is Scope.USER else project_target(spec, self.repo or Path.cwd())
            )
            if not target.exists():
                report["scopes"][scope.value] = {"status": "not_installed", "target": str(target)}
                continue
            links = _link_status(target, self.runtime.root)
            if spec.full_components:
                links["full_components"] = _full_components_status(target, scope)
            report["scopes"][scope.value] = links
        report["binary"] = shutil.which(spec.binary)
        return report


def _full_components_status(target: Path, scope: Scope) -> dict[str, Any]:
    config = target
    required = ["hooks.json", "agents/mr-verifier.md", "hooks/shell_gate.py"]
    if scope is Scope.PROJECT:
        required.append("rules/machineroom.mdc")
    missing = [relative for relative in required if not (config / relative).exists()]
    return {"status": "ok" if not missing else "degraded", "missing": missing}


def _deviations(report: dict[str, Any]) -> list[str]:
    deviations: list[str] = []
    runtime = report.get("runtime") or {}
    if runtime.get("status") != "ok":
        deviations.append(f"runtime:{runtime.get('status')}")
    if runtime.get("version") and runtime.get("latest_version") and runtime.get("update_available"):
        deviations.append(f"runtime-version:{runtime['version']}->{runtime['latest_version']}")
    if runtime.get("digest_matches") is False:
        deviations.append("runtime-digest:mismatch")
    for name, harness in (report.get("harnesses") or {}).items():
        for scope, data in (harness.get("scopes") or {}).items():
            if data.get("status") in {"degraded", "fail"}:
                deviations.append(f"{name}:{scope}")
            if data.get("status") == "ok" and data.get("full_components", {}).get("status") == "degraded":
                deviations.append(f"{name}:{scope}:full-components")
    return deviations


@dataclass
class Repairer:
    runtime: RuntimeManager
    fetcher: ReleaseFetcher
    repo: Path | None = None
    dry_run: bool = False
    home: Path | None = None

    def repair_runtime(
        self,
        version: str | None = None,
        source: Path | None = None,
        *,
        allow_downgrade: bool = False,
    ) -> dict[str, Any]:
        if source is not None:
            resolved = source.resolve()
            target_version = version or json_version(resolved / "package.json")
            if target_version is None:
                raise InstallFailure("package.json", "repair_runtime", f"no version in {resolved / 'package.json'}")
            return RuntimeSyncer(self.runtime, self.fetcher, dry_run=self.dry_run).install(
                target_version, source=resolved
            )
        if version is not None:
            return RuntimeSyncer(self.runtime, self.fetcher, dry_run=self.dry_run).install(version)
        return RuntimeSyncer(self.runtime, self.fetcher, dry_run=self.dry_run).update(allow_downgrade=allow_downgrade)

    def repair_harness(self, harness: Harness, scope: Scope | None = None) -> dict[str, Any]:
        scopes = [scope] if scope is not None else [Scope.PROJECT, Scope.USER]
        results: dict[str, Any] = {}
        for current in scopes:
            if current is Scope.PROJECT and self.repo is None:
                results[current.value] = {"status": "skipped", "detail": "missing --repo"}
                continue
            installer = HarnessInstaller(
                runtime=self.runtime,
                harness=harness,
                repo=self.repo or Path.cwd(),
                scope=current,
                dry_run=self.dry_run,
                home=self.home,
            )
            results[current.value] = installer.install()
        return {"harness": harness.value, "scopes": results}

    def repair(
        self,
        harness: Harness | None = None,
        source: Path | None = None,
        *,
        allow_downgrade: bool = False,
    ) -> dict[str, Any]:
        runtime_result = self.repair_runtime(source=source, allow_downgrade=allow_downgrade)
        harness_results = {}
        for current in [harness] if harness else list(Harness):
            harness_results[current.value] = self.repair_harness(current)
        return {"runtime": runtime_result, "harnesses": harness_results}


@dataclass
class Verifier:
    runtime: RuntimeManager
    repo: Path | None = None
    home: Path | None = None

    def verify(self, harness: Harness | None = None) -> dict[str, Any]:
        runtime_report = self.runtime.verify()
        checks: list[Check] = [
            Check(
                "runtime",
                "A",
                "pass" if runtime_report["status"] == "ok" else "fail",
                f"version={runtime_report.get('version')} missing={runtime_report.get('missing')}",
            ),
            Check(
                "runtime-digest",
                "A",
                "pass" if runtime_report["digest_matches"] else "fail",
                "manifest digest matches payload" if runtime_report["digest_matches"] else "digest mismatch",
            ),
        ]
        harness_reports = {}
        for current in [harness] if harness else list(Harness):
            harness_reports[current.value] = self._verify_harness(current, checks)
        outcome = "pass" if all(check.outcome == "pass" for check in checks) else "fail"
        return {
            "schema_version": 1,
            "runtime": runtime_report,
            "harnesses": harness_reports,
            "checks": [check.as_dict() for check in checks],
            "outcome": outcome,
        }

    def _verify_harness(self, harness: Harness, checks: list[Check]) -> dict[str, Any]:
        spec = spec_for(harness)
        scopes: dict[str, Any] = {}
        for scope in (Scope.PROJECT, Scope.USER):
            if scope is Scope.PROJECT and self.repo is None:
                continue
            target = (
                user_target(spec, self.home) if scope is Scope.USER else project_target(spec, self.repo or Path.cwd())
            )
            if not target.exists():
                scopes[scope.value] = {"status": "not_installed", "target": str(target)}
                continue
            links = _link_status(target, self.runtime.root)
            scopes[scope.value] = links
            checks.append(
                Check(
                    f"{harness.value}-{scope.value}",
                    "A",
                    "pass" if links["status"] == "ok" else "fail",
                    f"{links['found']}/{links['expected']} links; missing={links['missing'][:3]}",
                )
            )
            if spec.full_components:
                components = _full_components_status(target, scope)
                scopes[scope.value]["full_components"] = components
                checks.append(
                    Check(
                        f"{harness.value}-{scope.value}-full",
                        "A",
                        "pass" if components["status"] == "ok" else "fail",
                        f"missing={components['missing']}",
                    )
                )
        return {"binary": shutil.which(spec.binary), "scopes": scopes}
