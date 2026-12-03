"""Machine runtime under ``$HOME/.machineroom`` (shared Cursor/Pi catalog).

The operator home accepts only a verified release (``release:<version>``).
The development checkout stays in the working tree. Any other destination
may still receive an ``origin="sync"`` payload, which is how tests fill a
temporary runtime.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shlex
import shutil
from pathlib import Path
from typing import Any

from structured_failure import StructuredFailure

from harness import naming

RUNTIME_DIRNAME = naming.RUNTIME_DIRNAME
LEGACY_RUNTIME_DIRNAME = naming.LEGACY_RUNTIME_DIRNAME
MANIFEST_NAME = ".runtime-manifest.json"
PAYLOAD_DIRS = ("skills",)
PAYLOAD_CURSOR = (".cursor/agents", ".cursor/hooks", ".cursor/rules")
PAYLOAD_FILES = (
    "package.json",
    ".cursor/hooks.json",
    ".cursor/rules/machineroom.mdc",
    # Shared shell-gate policy (not a Pi extension).
    "extensions/machineroom/deny-list.json",
    # User hooks resolve into this runtime, which has no checkout. The shell
    # gate imports this module, so the engine has to travel with the payload.
    "tools/execution/__init__.py",
    "tools/execution/deny_list.py",
    "tools/structured_failure.py",
)
# Payload members present from v9.0.2 onward (doctor uses this when versions diverge).
STABLE_PAYLOAD_DIRS = PAYLOAD_DIRS + PAYLOAD_CURSOR
STABLE_PAYLOAD_FILES = (
    "package.json",
    ".cursor/hooks.json",
    "tools/execution/__init__.py",
    "tools/execution/deny_list.py",
)
_SEMVER = re.compile(r"\d+\.\d+\.\d+(?:[.-][0-9A-Za-z.-]+)?")
_RELEASE_ORIGIN = re.compile(rf"^release:({_SEMVER.pattern})$")


class InstallFailure(StructuredFailure):  # noqa: N818  # plan contract name (component/function/detail)
    """Structured install/update failure: component + function + detail."""


def format_failure(component: str, function: str, detail: str) -> str:
    return f"FAIL {component} {function}: {detail}"


def runtime_root(home: Path | None = None) -> Path:
    """Return the machine runtime path (``$HOME/.machineroom``)."""
    return (home or Path.home()) / RUNTIME_DIRNAME


def runtime_current(home: Path) -> Path:
    data = Path(os.environ.get("XDG_DATA_HOME") or home / ".local/share")
    if not data.is_absolute():
        data = home / ".local/share"
    return (data / naming.BRAND).resolve() / "current"


def managed_runtime_alias(home: Path) -> bool:
    root = runtime_root(home)
    if not root.is_symlink():
        return False
    current = runtime_current(home)
    return current.is_dir() and not current.is_symlink() and root.resolve() == current


def legacy_runtime_root(home: Path | None = None) -> Path:
    """Return the pre-8.0 runtime path (``$HOME/.autoworkspace``), read-only."""
    return (home or Path.home()) / LEGACY_RUNTIME_DIRNAME


def migrate_legacy_runtime(home: Path | None = None) -> dict[str, Any]:
    """Move ``~/.autoworkspace`` to ``~/.machineroom`` once, without leaving two runtimes.

    Failure modes (``InstallFailure`` with component ``runtime``):
    - The legacy path is a symlink: symlinks are never runtime roots.
    - Both paths exist: the operator must remove one; nothing is moved.
    - The move fails: the legacy directory is restored in place before raising.
    """
    target = runtime_root(home)
    legacy = legacy_runtime_root(home)
    if target.exists() or target.is_symlink():
        if legacy.exists() or legacy.is_symlink():
            raise InstallFailure(
                "runtime",
                "migrate_legacy_runtime",
                f"two runtimes present: {legacy} and {target}; remove one before migrating",
            )
        return {
            "migrated": False,
            "from": str(legacy),
            "to": str(target),
            "detail": "already migrated",
        }
    if not legacy.exists() and not legacy.is_symlink():
        return {
            "migrated": False,
            "from": str(legacy),
            "to": str(target),
            "detail": "no legacy runtime",
        }
    if legacy.is_symlink():
        raise InstallFailure(
            "runtime",
            "migrate_legacy_runtime",
            f"legacy runtime must be a real directory, not a symlink: {legacy}",
        )
    try:
        legacy.rename(target)
    except OSError as exc:
        if legacy.exists() and not target.exists():
            raise InstallFailure(
                "runtime",
                "migrate_legacy_runtime",
                f"cannot move {legacy} to {target}: {exc}",
            ) from exc
        raise InstallFailure(
            "runtime",
            "migrate_legacy_runtime",
            f"move left both paths inconsistent ({legacy} -> {target}): {exc}",
        ) from exc
    return {
        "migrated": True,
        "from": str(legacy),
        "to": str(target),
        "detail": "migrated legacy runtime",
    }


def require_runtime(home: Path | None = None) -> Path:
    home = home or Path.home()
    root = runtime_root(home)
    if root.is_symlink() and not managed_runtime_alias(home):
        raise InstallFailure(
            "runtime",
            "require_runtime",
            f"runtime must be a real directory, not a symlink: {root}",
        )
    if not root.is_dir():
        raise InstallFailure(
            "runtime",
            "require_runtime",
            f"runtime missing: {root} (run scripts/runtime-sync.sh install --version X.Y.Z)",
        )
    if not (root / "skills").is_dir() or not (root / "package.json").is_file():
        raise InstallFailure("runtime", "require_runtime", f"runtime incomplete: {root}")
    return root.resolve()


def relative_link_text(source: Path, destination: Path) -> str:
    """Return a relative symlink text from destination to source (both may not exist yet)."""
    return os.path.relpath(str(source.resolve()), start=str(destination.parent.resolve()))


def make_relative_symlink(source: Path, destination: Path) -> None:
    if destination.is_symlink() or destination.is_file():
        destination.unlink()
    elif destination.exists():
        raise InstallFailure(
            destination.name,
            "make_relative_symlink",
            f"cannot replace non-symlink path: {destination}",
        )
    destination.parent.mkdir(parents=True, exist_ok=True)
    os.symlink(relative_link_text(source, destination), destination)


def _copy_tree(src: Path, dest: Path) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(src, dest, symlinks=False)


def _digest_tree(root: Path) -> str:
    hasher = hashlib.sha256()
    for path in sorted(root.rglob("*")):
        if path.is_dir() or path.is_symlink():
            continue
        rel = path.relative_to(root).as_posix()
        hasher.update(rel.encode("utf-8"))
        hasher.update(b"\0")
        hasher.update(path.read_bytes())
        hasher.update(b"\0")
    return hasher.hexdigest()


def _origin_label(origin: str) -> str:
    match = _RELEASE_ORIGIN.fullmatch(origin)
    if match is not None:
        return f"release {match.group(1)}"
    return origin


def require_payload_present(
    root: Path,
    *,
    function: str = "sync_payload",
    origin: str = "sync",
    dirs: tuple[str, ...] | None = None,
    files: tuple[str, ...] | None = None,
) -> None:
    """Raise ``InstallFailure`` naming the relative path (and release) before any copy."""
    label = _origin_label(origin)
    for relative in dirs if dirs is not None else PAYLOAD_DIRS + PAYLOAD_CURSOR:
        path = root / relative
        if not path.is_dir():
            raise InstallFailure(
                relative,
                function,
                f"payload missing directory: {relative} ({label})",
            )
    for relative in files if files is not None else PAYLOAD_FILES:
        path = root / relative
        if not path.is_file():
            raise InstallFailure(
                relative,
                function,
                f"payload missing file: {relative} ({label})",
            )


def _verify_payload_tree(root: Path, *, function: str, origin: str = "sync") -> None:
    require_payload_present(root, function=function, origin=origin)


def payload_tree_digest(root: Path) -> str:
    """SHA-256 of a payload tree (relative paths + file bytes)."""
    return _digest_tree(root)


def read_runtime_manifest(runtime: Path) -> dict[str, Any] | None:
    """Return the runtime manifest object, or ``None`` when absent/unreadable."""
    path = runtime / MANIFEST_NAME
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    return data if isinstance(data, dict) else None


def _is_home_runtime(destination: Path) -> bool:
    """True when ``destination`` is the operator home runtime, even if it does not exist yet."""
    home_runtime = Path.home() / RUNTIME_DIRNAME
    dest = destination.resolve() if destination.exists() else destination.absolute()
    expected = home_runtime.resolve() if home_runtime.exists() else home_runtime.absolute()
    return dest == expected


def _require_home_release(source: Path, origin: str) -> str:
    """Return the stable release id, or refuse before any copy into the home runtime."""
    match = _RELEASE_ORIGIN.fullmatch(origin)
    if match is None:
        raise InstallFailure(
            "runtime",
            "sync_payload",
            "home runtime only accepts a verified release "
            "(bash scripts/runtime-sync.sh install --version X.Y.Z); "
            "the development checkout stays in the working tree",
        )
    version = match.group(1)
    git_marker = source / ".git"
    if git_marker.exists() or git_marker.is_symlink():
        raise InstallFailure(
            "runtime",
            "sync_payload",
            f"development checkout refused: {source}; home runtime accepts only a verified release",
        )
    package_path = source / "package.json"
    try:
        document = json.loads(package_path.read_text(encoding="utf-8"))
    except OSError as exc:
        raise InstallFailure("package.json", "sync_payload", f"unreadable package.json: {exc}") from exc
    except json.JSONDecodeError as exc:
        raise InstallFailure("package.json", "sync_payload", f"invalid package.json: {exc}") from exc
    if not isinstance(document, dict):
        raise InstallFailure("package.json", "sync_payload", "package.json must be an object")
    packaged = document.get("version")
    if not isinstance(packaged, str) or packaged != version:
        raise InstallFailure(
            "package.json",
            "sync_payload",
            f"release version {version} does not match package.json version {packaged}",
        )
    return origin


def install_verified_runtime(source: Path, destination: Path, version: str) -> dict[str, Any]:
    """Install one verified release extract. A home install rewrites user hooks before the swap."""
    if _SEMVER.fullmatch(version) is None:
        raise InstallFailure(
            "runtime",
            "install_verified_runtime",
            f"version is not an exact SemVer release: {version}",
        )
    return sync_payload(source, destination, origin=f"release:{version}")


def sync_payload(  # noqa: C901, PLR0912, PLR0915  # staging/backup/verify branches for atomic sync
    source: Path,
    destination: Path,
    *,
    origin: str,
) -> dict[str, Any]:
    """Copy the harness payload into a real runtime directory.

    When ``destination`` is ``$HOME/.machineroom``, ``origin`` must be
    ``release:<version>``, the source must not be a development checkout, and
    ``package.json`` must carry that same version. The recorded source is the
    release id, not a temporary extract path.
    """
    source = source.resolve()
    if destination.is_symlink():
        raise InstallFailure(
            "runtime",
            "sync_payload",
            f"runtime destination is a symlink: {destination}",
        )
    destination = destination.resolve() if destination.exists() else destination.absolute()
    try:
        destination.relative_to(source)
    except ValueError:
        pass
    else:
        raise InstallFailure(
            "runtime",
            "sync_payload",
            f"runtime destination is inside source: {destination}",
        )
    for privileged in ("/", "/etc", "/usr", "/var", "/root"):
        if destination == Path(privileged):
            raise InstallFailure("runtime", "sync_payload", f"privileged runtime rejected: {destination}")
    stable_source: str | None = None
    if _is_home_runtime(destination):
        stable_source = _require_home_release(source, origin)

    require_payload_present(source, function="sync_payload", origin=origin)

    staging = destination.parent / f"{RUNTIME_DIRNAME}-staging-{os.getpid()}"
    if staging.exists():
        shutil.rmtree(staging)
    staging.mkdir(parents=True)
    backup: Path | None = None

    try:
        for relative in PAYLOAD_DIRS:
            _copy_tree(source / relative, staging / relative)
        for relative in PAYLOAD_CURSOR:
            _copy_tree(source / relative, staging / relative)
        for relative in PAYLOAD_FILES:
            dest = staging / relative
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source / relative, dest)

        if stable_source is not None:
            write_user_hooks_config(staging)
        _verify_payload_tree(staging, function="sync_payload", origin=origin)

        version = json.loads((staging / "package.json").read_text(encoding="utf-8"))["version"]
        digest = _digest_tree(staging)
        manifest: dict[str, Any] = {
            "schema_version": 1,
            "version": str(version),
            "digest": digest,
            "origin": origin,
            "source": stable_source if stable_source is not None else str(source),
        }
        (staging / MANIFEST_NAME).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

        if destination.exists():
            backup = destination.parent / f"{RUNTIME_DIRNAME}-backup-{os.getpid()}"
            if backup.exists():
                shutil.rmtree(backup)
            destination.rename(backup)
            try:
                staging.rename(destination)
            except OSError:
                backup.rename(destination)
                backup = None
                raise
            shutil.rmtree(backup)
            backup = None
        else:
            staging.rename(destination)
        _verify_payload_tree(destination, function="sync_payload", origin=origin)
    except Exception:
        if backup is not None and backup.exists() and not destination.exists():
            backup.rename(destination)
        raise
    finally:
        if staging.exists():
            shutil.rmtree(staging)

    return manifest


def write_user_hooks_config(runtime: Path) -> Path:
    """Rewrite runtime hooks.json for user-scope Cursor (cwd is ~/.cursor)."""
    path = runtime / ".cursor" / "hooks.json"
    try:
        raw = path.read_text(encoding="utf-8")
        data: dict[str, Any] = json.loads(raw)
    except OSError as exc:
        raise InstallFailure("hooks.json", "write_user_hooks_config", f"unreadable hooks.json: {exc}") from exc
    except json.JSONDecodeError as exc:
        raise InstallFailure("hooks.json", "write_user_hooks_config", f"invalid hooks.json: {exc}") from exc
    for entries in data.get("hooks", {}).values():
        for entry in entries:
            command = str(entry.get("command", ""))
            entry["command"] = command.replace("python3 .cursor/", "python3 ", 1)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    # Post-write validation: user-scope commands must be runnable from ~/.cursor.
    # Absolute runtime commands are self-contained; relative ones must drop the
    # project prefix (.cursor/).
    rewritten = json.loads(path.read_text(encoding="utf-8"))
    for entries in rewritten.get("hooks", {}).values():
        for entry in entries:
            command = str(entry.get("command", ""))
            argv = shlex.split(command)
            absolute = len(argv) >= 2 and argv[0] == "python3" and argv[1].startswith(("/", "~/"))
            if not absolute and not command.startswith("python3 hooks/"):
                raise InstallFailure(
                    "hooks.json",
                    "write_user_hooks_config",
                    f"user hook command must be absolute or start with 'python3 hooks/': {command!r}",
                )
            if not absolute and ".cursor/hooks/" in command:
                raise InstallFailure(
                    "hooks.json",
                    "write_user_hooks_config",
                    f"user hook command still uses .cursor/hooks/: {command!r}",
                )
    return path
