"""Transactional installation of the complete Cursor harness component set.

Cursor scopes differ, so the component set is scope-aware:

* Project scope (``<project>/.cursor``): hooks, rules and agents are read from the
  repository, so every component is an absolute symlink into the checkout catalog.
* User scope (``~/.cursor``): the catalog is ``$HOME/.machineroom``. Every owned
  path is a relative symlink into that runtime. ``hooks.json`` is rewritten in the
  runtime for user cwd semantics, then linked. The project rule is omitted.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

TOOLS = Path(__file__).resolve().parents[1]
_boot_spec = __import__("importlib.util", fromlist=["util"]).spec_from_file_location(
    "mr_tools_bootstrap",
    TOOLS / "_bootstrap.py",
)
if _boot_spec is None or _boot_spec.loader is None:
    raise RuntimeError(f"cannot load {TOOLS / '_bootstrap.py'}")
_boot = __import__("importlib.util", fromlist=["util"]).module_from_spec(_boot_spec)
_boot_spec.loader.exec_module(_boot)
_boot.ensure_tools_on_path()

from harness import naming  # noqa: E402
from harness.runtime import (
    InstallFailure,
    format_failure,
    make_relative_symlink,
    managed_runtime_alias,
    write_user_hooks_config,
)

MANIFEST_NAME = ".machineroom-full-manifest.json"
JOURNAL_NAME = ".machineroom-full-journal.json"
LEGACY_MANIFEST_NAME = ".machineroom-full-manifest.json"
SCHEMA_VERSION = 2
RULE_RELATIVE = "rules/machineroom.mdc"
USER_RULE_NOTE = (
    "Cursor reads project rules only from <project>/.cursor/rules and keeps user rules in "
    "Customize -> Rules, so rules/machineroom.mdc is omitted at user scope. "
    "Paste it into Customize -> Rules if you want the contract globally."
)


class ConflictError(InstallFailure):
    """Preflight conflict: destination is foreign or the wrong type."""

    def __init__(self, detail: str, *, component: str = "hooks.json") -> None:
        super().__init__(component, "install_full", detail)


@dataclass(frozen=True)
class Resource:
    """One owned component: a symlink into the catalog (project absolute, user relative)."""

    relative: str
    kind: str
    source: Path | None = None
    content: str | None = None  # retained for journal compatibility; unused for user hooks


def _config_dir(target: Path) -> Path:
    return target if target.name == ".cursor" else target / ".cursor"


def _hooks_config(source_root: Path, *, user_scope: bool) -> str:
    raw = (source_root / ".cursor" / "hooks.json").read_text(encoding="utf-8")
    data: dict[str, Any] = json.loads(raw)
    if user_scope:
        for entries in data.get("hooks", {}).values():
            for entry in entries:
                command = str(entry.get("command", ""))
                entry["command"] = command.replace("python3 .cursor/", "python3 ", 1)
    return json.dumps(data, indent=2, ensure_ascii=False) + "\n"


def _resources(source_root: Path, *, user_scope: bool, prepare_user_hooks: bool = True) -> list[Resource]:
    source_root = source_root.resolve()
    if user_scope and prepare_user_hooks:
        write_user_hooks_config(source_root)
    resources = [
        Resource(f"skills/{source.name}", "symlink", source)
        for source in sorted((source_root / "skills").iterdir())
        if source.is_dir() and (source / "SKILL.md").is_file()
    ]
    resources.extend(
        Resource(f"agents/{source.name}", "symlink", source)
        for source in sorted((source_root / ".cursor" / "agents").glob("*.md"))
    )
    if not user_scope:
        resources.append(Resource(RULE_RELATIVE, "symlink", source_root / ".cursor" / RULE_RELATIVE))
    resources.append(Resource("hooks.json", "symlink", source_root / ".cursor" / "hooks.json"))
    resources.extend(
        Resource(f"hooks/{source.name}", "symlink", source)
        for source in sorted((source_root / ".cursor" / "hooks").glob("*.py"))
    )
    missing = [
        str(resource.source)
        for resource in resources
        if resource.kind == "symlink" and (resource.source is None or not resource.source.exists())
    ]
    if missing:
        raise ValueError(f"Cursor source resources missing: {missing}")
    return resources


def _owned_by(path: Path, source_root: Path) -> bool:
    try:
        path.resolve().relative_to(source_root.resolve())
        return True
    except ValueError:
        return False


def _manifest_owns(relative: str, manifest: dict[str, Any] | None) -> bool:
    if manifest is None:
        return False
    return any(entry["path"] == relative for entry in _manifest_entries(manifest))


def _migratable(destination: Path, relative: str, manifest: dict[str, Any] | None) -> bool:
    """Prior install listed this path and it still resolves under the prior source_root."""
    if not _manifest_owns(relative, manifest) or manifest is None:
        return False
    previous_root = Path(str(manifest.get("source_root", "")))
    if not previous_root.parts:
        return False
    try:
        destination.resolve().relative_to(previous_root.resolve())
        return True
    except ValueError:
        return False


def _state(path: Path) -> str:
    if path.is_symlink():
        return "symlink"
    if path.is_file():
        return "file"
    if path.exists():
        return "other"
    return "absent"


def _source_of(resource: Resource) -> Path:
    if resource.source is None:
        raise ValueError(f"symlink resource without source: {resource.relative}")
    return resource.source


def _manifest_entries(manifest: dict[str, Any]) -> list[dict[str, str]]:
    """Normalize schema v1 (list of paths) and v2 (list of {path, kind})."""
    entries: list[dict[str, str]] = []
    for item in manifest.get("resources", []):
        if isinstance(item, str):
            entries.append({"path": item, "kind": "symlink"})
        else:
            entries.append({"path": str(item["path"]), "kind": str(item.get("kind", "symlink"))})
    return entries


def _owned_generated(relative: str, manifest: dict[str, Any] | None) -> bool:
    if manifest is None:
        return False
    return any(entry["path"] == relative and entry["kind"] == "generated" for entry in _manifest_entries(manifest))


def _preflight_symlink(
    resource: Resource,
    destination: Path,
    state: str,
    source_root: Path,
    manifest: dict[str, Any] | None,
) -> str:
    component = resource.relative
    if state == "absent":
        return "changed"
    if state == "file":
        # Migrate owned generated hooks.json (previous user-scope layout) to a symlink.
        if resource.relative == "hooks.json" and _owned_generated(resource.relative, manifest):
            return "changed"
        raise ConflictError(f"real file/dir conflict: {destination}", component=component)
    if state != "symlink":
        raise ConflictError(f"real file/dir conflict: {destination}", component=component)
    if not destination.exists():
        if manifest and _manifest_owns(resource.relative, manifest):
            previous = Path(str(manifest.get("source_root", "")))
            relative = _source_of(resource).relative_to(source_root)
            if previous.is_absolute() and destination.resolve() == (previous / relative).resolve():
                return "changed"
        raise ConflictError(f"broken symlink conflict: {destination}", component=component)
    if destination.resolve() == _source_of(resource).resolve():
        return "skipped"
    if _owned_by(destination, source_root) or _migratable(destination, resource.relative, manifest):
        return "changed"
    raise ConflictError(f"foreign symlink conflict: {destination}", component=component)


def _verify_installed_link(resource: Resource, destination: Path, *, user_scope: bool, source_root: Path) -> None:
    component = resource.relative
    if not destination.is_symlink():
        raise InstallFailure(component, "install_full", f"expected symlink after install: {destination}")
    if not destination.exists():
        raise InstallFailure(component, "install_full", f"broken symlink after install: {destination}")
    link_text = Path(os.readlink(destination))
    if user_scope:
        if link_text.is_absolute():
            raise InstallFailure(
                component,
                "install_full",
                f"user link must be relative: {destination} -> {link_text}",
            )
        try:
            destination.resolve().relative_to(source_root.resolve())
        except ValueError as exc:
            raise InstallFailure(
                component,
                "install_full",
                f"link escapes runtime: {destination} -> {destination.resolve()}",
            ) from exc
    elif not link_text.is_absolute():
        raise InstallFailure(
            component,
            "install_full",
            f"project link must be absolute: {destination} -> {link_text}",
        )
    if destination.resolve() != _source_of(resource).resolve():
        raise InstallFailure(
            component,
            "install_full",
            f"link resolves to wrong target: {destination.resolve()} != {_source_of(resource).resolve()}",
        )


def _preflight(
    resources: list[Resource],
    config: Path,
    source_root: Path,
    manifest: dict[str, Any] | None,
) -> tuple[int, int]:
    changed = skipped = 0
    for resource in resources:
        destination = config / resource.relative
        outcome = _preflight_symlink(resource, destination, _state(destination), source_root, manifest)
        if outcome == "changed":
            changed += 1
        else:
            skipped += 1
    return changed, skipped


def _write_json(path: Path, data: dict[str, Any]) -> None:
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    os.replace(temporary, path)


def _rollback(journal_path: Path) -> None:
    if not journal_path.is_file():
        return
    journal: dict[str, Any] = json.loads(journal_path.read_text(encoding="utf-8"))
    for entry in reversed(journal["entries"]):
        if not entry.get("applied"):
            continue
        destination = Path(entry["destination"])
        if destination.is_symlink() or destination.is_file():
            destination.unlink()
        previous = entry.get("previous") or {}
        if previous.get("kind") == "symlink":
            os.symlink(previous["target"], destination)
        elif previous.get("kind") == "file":
            destination.write_text(previous["content"], encoding="utf-8")
    journal_path.unlink(missing_ok=True)


def _action(resource: Resource, destination: Path) -> str:
    state = _state(destination)
    if state == "absent":
        return "created"
    if state == "symlink" and destination.exists() and destination.resolve() == _source_of(resource).resolve():
        return "unchanged"
    return "replaced"


def _snapshot(destination: Path, *, owned_generated: bool) -> dict[str, str]:
    state = _state(destination)
    if state == "symlink":
        return {"kind": "symlink", "target": os.readlink(destination)}
    if state == "file" and owned_generated:
        return {"kind": "file", "content": destination.read_text(encoding="utf-8")}
    return {"kind": "absent"}


def _apply(resource: Resource, destination: Path, action: str, *, relative: bool) -> None:
    if action == "unchanged":
        return
    if destination.is_symlink() or destination.is_file():
        destination.unlink()
    source = _source_of(resource)
    if relative:
        make_relative_symlink(source, destination)
    else:
        os.symlink(str(source.resolve()), destination)


def _prune(  # noqa: PLR0913, PLR0917  # prune needs prior entries + journal/manifest context
    previous: list[dict[str, str]],
    config: Path,
    source_root: Path,
    journal: dict[str, Any],
    journal_path: Path,
    manifest: dict[str, Any] | None,
) -> list[str]:
    """Drop owned links that the current scope no longer installs (e.g. the rule at user scope)."""
    pruned: list[str] = []
    for entry in previous:
        destination = config / entry["path"]
        if not destination.is_symlink():
            continue
        if not (_owned_by(destination, source_root) or _migratable(destination, entry["path"], manifest)):
            continue
        record = {
            "destination": str(destination),
            "kind": "pruned",
            "action": "removed",
            "previous": {"kind": "symlink", "target": os.readlink(destination)},
            "applied": False,
        }
        journal["entries"].append(record)
        _write_json(journal_path, journal)
        destination.unlink()
        record["applied"] = True
        _write_json(journal_path, journal)
        pruned.append(entry["path"])
        parent = destination.parent
        if parent != config and parent.is_dir() and not any(parent.iterdir()):
            parent.rmdir()
    return pruned


def install_full(  # noqa: C901  # user/project scope + link/verify branches
    source_root: Path,
    target: Path,
    *,
    dry_run: bool = False,
    user_scope: bool = False,
) -> dict[str, Any]:
    target = target.resolve()
    if user_scope:
        if target.name != ".cursor":
            raise InstallFailure(
                "runtime",
                "install_full",
                f"user scope target must be a .cursor directory, got: {target}",
            )
        sibling = target.parent / naming.RUNTIME_DIRNAME
        if not sibling.is_dir() or (sibling.is_symlink() and not managed_runtime_alias(target.parent)):
            raise InstallFailure(
                "runtime",
                "install_full",
                f"runtime missing: {sibling} (run scripts/runtime-sync.sh install --version X.Y.Z)",
            )
        source_root = sibling.resolve()
    else:
        source_root = source_root.resolve()
    if target in {Path("/"), Path("/etc"), Path("/usr"), Path("/var"), Path("/root")}:
        raise InstallFailure("runtime", "install_full", f"privileged target rejected: {target}")
    resources = _resources(source_root, user_scope=user_scope, prepare_user_hooks=not dry_run)
    config = _config_dir(target)
    manifest_path = config / MANIFEST_NAME
    existing: dict[str, Any] | None = None
    if manifest_path.is_file() and not manifest_path.is_symlink():
        existing = json.loads(manifest_path.read_text(encoding="utf-8"))
    changed, skipped = _preflight(resources, config, source_root, existing)
    omitted = [RULE_RELATIVE] if user_scope else []
    result: dict[str, Any] = {
        "harness": "cursor",
        "components": "full",
        "scope": "user" if user_scope else "project",
        "target": str(target),
        "source_root": str(source_root),
        "installed": len(resources),
        "changed": changed,
        "skipped": skipped,
        "conflicts": 0,
        "omitted": omitted,
        "dry_run": dry_run,
        "status": "ok",
        "version": _json_version(source_root),
    }
    if user_scope:
        result["notes"] = [USER_RULE_NOTE]
    if dry_run:
        return result

    config.mkdir(parents=True, exist_ok=True)
    journal_path = config / JOURNAL_NAME
    journal: dict[str, Any] = {"schema_version": SCHEMA_VERSION, "entries": []}
    try:
        for resource in resources:
            destination = config / resource.relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            owned = _owned_generated(resource.relative, existing)
            entry = {
                "destination": str(destination),
                "kind": resource.kind,
                "action": _action(resource, destination),
                "previous": _snapshot(destination, owned_generated=owned),
                "applied": False,
            }
            journal["entries"].append(entry)
            _write_json(journal_path, journal)
            _apply(resource, destination, str(entry["action"]), relative=user_scope)
            _verify_installed_link(resource, destination, user_scope=user_scope, source_root=source_root)
            entry["applied"] = True
            _write_json(journal_path, journal)
        previous_entries = _manifest_entries(existing) if existing else []
        current = {resource.relative for resource in resources}
        stale = [entry for entry in previous_entries if entry["path"] not in current]
        pruned = _prune(stale, config, source_root, journal, journal_path, existing)
        manifest = {
            "schema_version": SCHEMA_VERSION,
            "source_root": str(source_root),
            "components": "full",
            "scope": "user" if user_scope else "project",
            "resources": [{"path": resource.relative, "kind": resource.kind} for resource in resources],
            "omitted": omitted,
            "version": _json_version(source_root),
        }
        _write_json(config / MANIFEST_NAME, manifest)
        journal_path.unlink(missing_ok=True)
    except Exception:
        _rollback(journal_path)
        raise
    if pruned:
        result["pruned"] = pruned
    return result


def _validated_manifest(source_root: Path, target: Path) -> tuple[Path, dict[str, Any]]:
    config = _config_dir(target.resolve())
    path = config / MANIFEST_NAME
    if not path.is_file() or path.is_symlink():
        raise ValueError("full Cursor manifest missing or invalid")
    data: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    recorded = data.get("source_root")
    if (
        not isinstance(recorded, str)
        or not Path(recorded).is_absolute()
        or Path(recorded).resolve() != source_root.resolve()
    ):
        raise ValueError("manifest belongs to another source checkout")
    for relative in (entry["path"] for entry in _manifest_entries(data)):
        if Path(relative).is_absolute() or ".." in Path(relative).parts:
            raise ValueError(f"manifest path escape: {relative}")
    return config, data


def uninstall_full(  # noqa: C901  # owned/foreign/generated cleanup branches
    source_root: Path,
    target: Path,
    *,
    dry_run: bool = False,
) -> dict[str, Any]:
    if target.name == ".cursor":
        sibling = target.resolve().parent / naming.RUNTIME_DIRNAME
        if sibling.is_dir() and (target / MANIFEST_NAME).is_file():
            manifest_peek = json.loads((target / MANIFEST_NAME).read_text(encoding="utf-8"))
            if manifest_peek.get("scope") == "user":
                source_root = sibling
    config, manifest = _validated_manifest(source_root, target)
    user_scope = manifest.get("scope") == "user"
    removed = 0
    retained: list[str] = []
    for entry in _manifest_entries(manifest):
        relative = entry["path"]
        destination = config / relative
        if not destination.exists() and not destination.is_symlink():
            continue
        if entry["kind"] == "generated":
            # Legacy user-scope generated hooks.json
            if destination.is_symlink() or not destination.is_file():
                retained.append(relative)
                continue
            if destination.read_text(encoding="utf-8") != _hooks_config(source_root.resolve(), user_scope=user_scope):
                retained.append(relative)
                continue
        elif not destination.is_symlink() or not _owned_by(destination, source_root):
            retained.append(relative)
            continue
        if not dry_run:
            destination.unlink()
        removed += 1
    if not dry_run:
        (config / MANIFEST_NAME).unlink(missing_ok=True)
    return {
        "harness": "cursor",
        "components": "full",
        "scope": manifest.get("scope", "project"),
        "target": str(target.resolve()),
        "removed": removed,
        "retained": retained,
        "dry_run": dry_run,
        "status": "ok",
    }


def _json_version(source_root: Path) -> str:
    data = json.loads((source_root / "package.json").read_text(encoding="utf-8"))
    return str(data["version"])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Install the complete Cursor harness")
    parser.add_argument("--source", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--target", type=Path, required=True)
    parser.add_argument(
        "--user",
        action="store_true",
        help="User scope (~/.cursor): relative links from $HOME/.machineroom",
    )
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--uninstall", action="store_true")
    parser.add_argument("--yes", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    source = args.source
    try:
        result = (
            uninstall_full(source, args.target, dry_run=args.dry_run)
            if args.uninstall
            else install_full(source, args.target, dry_run=args.dry_run, user_scope=args.user)
        )
    except InstallFailure as exc:
        failure = exc.to_dict()
        print(format_failure(exc.component, exc.function, exc.detail), file=sys.stderr)
        if args.json:
            print(
                json.dumps(
                    {
                        "status": ("conflict" if isinstance(exc, ConflictError) else "failed"),
                        "detail": exc.detail,
                        "failures": [failure],
                    }
                )
            )
        return 1
    except (ValueError, OSError) as exc:
        failure = {
            "component": "runtime",
            "function": "install_full",
            "detail": str(exc),
        }
        print(
            format_failure(failure["component"], failure["function"], failure["detail"]),
            file=sys.stderr,
        )
        if args.json:
            print(json.dumps({"status": "failed", "detail": str(exc), "failures": [failure]}))
        return 1
    print(
        json.dumps(result, ensure_ascii=False) if args.json else f"Cursor full {result['status']}: {result['target']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
