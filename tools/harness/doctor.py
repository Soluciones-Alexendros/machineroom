#!/usr/bin/env python3
"""Read-only installation and capability diagnostics for harnesses."""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import sys
from pathlib import Path
from typing import Any

import yaml

_BC = Path(__file__).resolve().parents[1] / "bootstrap_cli.py"
_spec = importlib.util.spec_from_file_location("mr_bootstrap_cli", _BC)
if _spec is None or _spec.loader is None:
    raise RuntimeError(f"cannot load {_BC}")
_bc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_bc)
TOOLS = _bc.boot(__file__)

from harness.base import Check, build_report, report_exit_code  # noqa: E402
from harness.opencode import opencode_discovery_check, opencode_source_collision_check  # noqa: E402

_VERSION_ASSIGN_RE = re.compile(r"^VERSION=(.+)$", re.MULTILINE)
_LITERAL_VERSION_RE = re.compile(r'^"([0-9][^"$`]*)"$')
_PACKAGE_JSON_REF = "package.json"


def _json_version(path: Path) -> str | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    value = data.get("version")
    return str(value) if value is not None else None


def _version_assignment(text: str) -> str | None:
    match = _VERSION_ASSIGN_RE.search(text)
    return match.group(1).strip() if match else None


def installer_version_check(root: Path, expected: str | None) -> Check:
    """Drift guard: the skills installer may derive the version, never lag behind it."""
    try:
        text = (root / "scripts" / "lib" / "link-skills.sh").read_text(encoding="utf-8")
    except OSError:
        return Check("installer-version", "contract", "fail", "installer missing")
    assignment = _version_assignment(text)
    if assignment is None:
        return Check(
            "installer-version",
            "contract",
            "fail",
            "installer VERSION assignment missing",
        )
    literal = _LITERAL_VERSION_RE.match(assignment)
    if literal is not None:
        value = literal.group(1)
        matches = bool(expected) and value == expected
        return Check(
            "installer-version",
            "contract",
            "pass" if matches else "fail",
            f"installer={value} expected={expected or 'unknown'}",
        )
    if _PACKAGE_JSON_REF in assignment:
        # Derived form keeps package.json as the only source of truth, so it cannot drift.
        return Check(
            "installer-version",
            "contract",
            "pass" if expected else "fail",
            f"installer=derived from package.json expected={expected or 'unknown'}",
        )
    return Check(
        "installer-version",
        "contract",
        "fail",
        f"installer VERSION is neither literal nor package.json-derived: {assignment}",
    )


def version_coherence_checks(root: Path, expected_version: str | None = None) -> list[Check]:
    root = root.resolve()
    package = _json_version(root / "package.json")
    expected = expected_version or package
    checks = [
        Check(
            "package-version",
            "contract",
            ("pass" if package and (expected_version is None or package == expected_version) else "fail"),
            f"package={package or 'missing'} expected={expected or 'unknown'}",
        )
    ]
    plugin = _json_version(root / ".cursor-plugin" / "plugin.json")
    checks.append(
        Check(
            "cursor-plugin-version",
            "contract",
            "pass" if plugin and expected and plugin == expected else "fail",
            f"cursor-plugin={plugin or 'missing'} expected={expected or 'unknown'}",
        )
    )
    checks.append(installer_version_check(root, expected))
    return checks


_HANDOFF_KEYS = (
    "define",
    "continue",
    "implement_front",
    "implement_back",
    "implement_linux",
    "validate",
    "integrate_release",
    "integrate_publish",
    "integrate_hooks",
    "libraries",
)


def legacy_runtime_home_check(home: Path | None = None) -> Check:
    """Fail when only legacy or both home runtimes exist; do not migrate from doctor."""
    from harness.runtime import legacy_runtime_root, runtime_root  # noqa: PLC0415

    home_root = home if home is not None else Path.home()
    current = runtime_root(home_root)
    legacy = legacy_runtime_root(home_root)
    if current.is_dir() and legacy.is_dir():
        return Check(
            "legacy-runtime-home",
            "contract",
            "fail",
            f"two runtimes present: {legacy} and {current}; call migrate_legacy_runtime / remove one",
        )
    if current.is_dir():
        return Check(
            "legacy-runtime-home",
            "contract",
            "pass",
            f"runtime at {current}",
        )
    if legacy.is_dir():
        return Check(
            "legacy-runtime-home",
            "contract",
            "fail",
            f"legacy runtime at {legacy}; call migrate_legacy_runtime",
        )
    return Check(
        "legacy-runtime-home",
        "contract",
        "not_applicable",
        "no home runtime directory",
        required=False,
    )


def runtime_version_check(checkout: Path, home: Path | None = None) -> Check:
    """Compare ``~/.machineroom`` manifest version with the checkout ``package.json``."""
    from harness.runtime import read_runtime_manifest, runtime_root  # noqa: PLC0415

    runtime = runtime_root(home if home is not None else Path.home())
    if not runtime.is_dir():
        return Check(
            "runtime-version",
            "contract",
            "not_applicable",
            "no home runtime directory",
            required=False,
        )
    manifest = read_runtime_manifest(runtime)
    runtime_version = None if manifest is None else manifest.get("version")
    checkout_version = _json_version(checkout / "package.json")
    if not isinstance(runtime_version, str) or not runtime_version:
        return Check(
            "runtime-version",
            "contract",
            "fail",
            f"runtime manifest missing version at {runtime}",
        )
    if not checkout_version:
        return Check(
            "runtime-version",
            "contract",
            "fail",
            "checkout package.json version missing",
        )
    if runtime_version != checkout_version:
        return Check(
            "runtime-version",
            "contract",
            "fail",
            f"runtime {runtime_version} ≠ checkout {checkout_version}",
        )
    return Check(
        "runtime-version",
        "contract",
        "pass",
        f"runtime={runtime_version} checkout={checkout_version}",
    )


def runtime_payload_check(checkout: Path, home: Path | None = None) -> Check:
    """Verify installed runtime payload; use stable set when versions diverge."""
    from harness.runtime import (  # noqa: PLC0415
        PAYLOAD_CURSOR,
        PAYLOAD_DIRS,
        PAYLOAD_FILES,
        STABLE_PAYLOAD_DIRS,
        STABLE_PAYLOAD_FILES,
        read_runtime_manifest,
        runtime_root,
    )

    runtime = runtime_root(home if home is not None else Path.home())
    if not runtime.is_dir():
        return Check(
            "runtime-payload",
            "contract",
            "not_applicable",
            "no home runtime directory",
            required=False,
        )
    manifest = read_runtime_manifest(runtime)
    runtime_version = None if manifest is None else manifest.get("version")
    checkout_version = _json_version(checkout / "package.json")
    matched = (
        isinstance(runtime_version, str) and isinstance(checkout_version, str) and runtime_version == checkout_version
    )
    dirs = PAYLOAD_DIRS + PAYLOAD_CURSOR if matched else STABLE_PAYLOAD_DIRS
    files = PAYLOAD_FILES if matched else STABLE_PAYLOAD_FILES
    missing: list[str] = []
    for relative in dirs:
        if not (runtime / relative).is_dir():
            missing.append(relative)
    for relative in files:
        if not (runtime / relative).is_file():
            missing.append(relative)
    if missing:
        return Check(
            "runtime-payload",
            "contract",
            "fail",
            f"missing {missing[0]}" + (f" (+{len(missing) - 1} more)" if len(missing) > 1 else ""),
        )
    scope = "checkout" if matched else "stable"
    return Check(
        "runtime-payload",
        "contract",
        "pass",
        f"payload complete ({scope} set, {len(dirs) + len(files)} paths)",
    )


def handoff_check(root: Path) -> Check:
    """A project.yaml naming a skill that no longer exists routes nowhere."""
    root = root.resolve()
    project = root / ".machineroom" / "project.yaml"
    if not project.is_file():
        return Check("handoffs", "contract", "not_applicable", "no .machineroom/project.yaml")
    catalog = {p.name for p in (root / "skills").iterdir() if p.is_dir() and (p / "SKILL.md").is_file()}
    try:
        data = yaml.safe_load(project.read_text(encoding="utf-8")) or {}
    except Exception as exc:  # pragma: no cover - unreadable config
        return Check("handoffs", "contract", "fail", f"cannot read project.yaml: {exc}")
    handoffs = data.get("handoffs") or {}
    if not isinstance(handoffs, dict):
        return Check("handoffs", "contract", "fail", "handoffs is not a mapping")
    unknown = [
        f"{key}={value}"
        for key, value in sorted(handoffs.items())
        if isinstance(value, str) and value and value not in catalog
    ]
    if unknown:
        return Check("handoffs", "contract", "fail", "stale: " + ", ".join(unknown))
    declared = sorted(handoffs)
    unused = [key for key in declared if key not in _HANDOFF_KEYS]
    note = f"{len(declared)} handoffs resolve" + (f"; unknown keys: {', '.join(unused)}" if unused else "")
    return Check("handoffs", "contract", "pass", note)


def skill_link_check(root: Path, harness: str, *, source_root: Path | None = None) -> Check:
    root = root.resolve()
    source = (source_root or root).resolve() / "skills"
    skills_dir = {"codex": ".agents/skills", "opencode": ".opencode/skills"}.get(harness, ".cursor/skills")
    destination = root / skills_dir
    expected = (
        sorted(path for path in source.iterdir() if path.is_dir() and (path / "SKILL.md").is_file())
        if source.is_dir()
        else []
    )
    if harness == "codex":
        legacy = root / ".codex/skills"

        def present(path: Path) -> bool:
            return path.exists() or path.is_symlink()

        duplicates = [
            skill.name for skill in expected if present(destination / skill.name) and present(legacy / skill.name)
        ]
        if duplicates:
            return Check("codex-skill-links", "A", "fail", f"duplicate Codex skill ids: {', '.join(duplicates)}")
        if legacy.is_dir() and not any(present(destination / skill.name) for skill in expected):
            destination = legacy
    if not expected or not destination.is_dir():
        return Check(f"{harness}-skill-links", "A", "fail", "catalog or destination missing")
    from harness import naming  # noqa: PLC0415

    runtime_catalog = (Path.home() / naming.RUNTIME_DIRNAME / "skills").resolve()
    relative_count = 0
    for skill in expected:
        link = destination / skill.name
        if not link.is_symlink():
            return Check(f"{harness}-skill-links", "A", "fail", f"not a symlink: {link}")
        if not Path(link.readlink()).is_absolute():
            relative_count += 1
        if not link.exists():
            return Check(f"{harness}-skill-links", "A", "fail", f"broken target: {link}")
        target = link.resolve()
        runtime_skill = runtime_catalog / skill.name
        runtime_ok = runtime_skill.exists() and target == runtime_skill.resolve()
        if target != skill.resolve() and not runtime_ok:
            return Check(f"{harness}-skill-links", "A", "fail", f"wrong or broken target: {link}")
    detail = f"{len(expected)} links resolve to catalog"
    if relative_count:
        detail += f" ({relative_count} relative)"
    return Check(f"{harness}-skill-links", "A", "pass", detail)


def cursor_full_check(
    root: Path,
) -> Check:  # v1/v2 + user/project link checks
    manifest = root.resolve() / ".cursor" / ".machineroom-full-manifest.json"
    try:
        data = json.loads(manifest.read_text(encoding="utf-8"))
        entries = _full_manifest_entries(data)
    except (OSError, json.JSONDecodeError, KeyError, TypeError):
        return Check(
            "cursor-full-components",
            "A",
            "fail",
            "full component manifest missing or invalid",
        )
    user_scope = data.get("scope") == "user"
    source_root = Path(str(data.get("source_root", "")))
    for relative, kind in entries:
        path = manifest.parent / relative
        if kind == "generated":
            # Legacy user-scope hooks.json written as a real file.
            if path.is_symlink() or not path.is_file():
                return Check(
                    "cursor-full-components",
                    "A",
                    "fail",
                    f"invalid generated component: {relative}",
                )
            continue
        if not path.is_symlink() or not path.exists():
            return Check(
                "cursor-full-components",
                "A",
                "fail",
                f"invalid full component: {relative}",
            )
        link_text = Path(path.readlink())
        if user_scope:
            if link_text.is_absolute():
                return Check(
                    "cursor-full-components",
                    "A",
                    "fail",
                    f"user link must be relative: {relative}",
                )
            if source_root.parts and not _resolves_under(path, source_root):
                return Check(
                    "cursor-full-components",
                    "A",
                    "fail",
                    f"user link escapes runtime: {relative}",
                )
        elif not link_text.is_absolute():
            return Check(
                "cursor-full-components",
                "A",
                "fail",
                f"project link must be absolute: {relative}",
            )
    required = {"agents/mr-verifier.md", "hooks.json", "hooks/shell_gate.py"}
    if not user_scope:
        # User rules live in Cursor Settings, so the project rule is project-scope only.
        required.add("rules/machineroom.mdc")
    if not required <= {relative for relative, _kind in entries}:
        return Check(
            "cursor-full-components",
            "A",
            "fail",
            "full component manifest is incomplete",
        )
    scope = "user" if user_scope else "project"
    return Check(
        "cursor-full-components",
        "A",
        "pass",
        f"{len(entries)} full components verified ({scope} scope)",
    )


def _resolves_under(link: Path, root: Path) -> bool:
    try:
        link.resolve().relative_to(root.resolve())
        return True
    except ValueError:
        return False


def _full_manifest_entries(data: dict[str, Any]) -> list[tuple[str, str]]:
    """Accept schema v1 (paths) and v2 ({path, kind}); generated files are owned, not linked."""
    raw = data["resources"]
    if not isinstance(raw, list):
        raise TypeError("resources must be a list")
    entries: list[tuple[str, str]] = []
    for item in raw:
        if isinstance(item, str):
            entries.append((item, "symlink"))
        elif isinstance(item, dict):
            entries.append((str(item["path"]), str(item.get("kind", "symlink"))))
        else:
            raise TypeError(f"invalid manifest resource: {item!r}")
    return entries


def collect_checks(  # noqa: PLR0913  # doctor entry: keyword-only harness/native/full options
    root: Path,
    harness: str,
    expected_version: str | None,
    *,
    native: bool = False,
    source_root: Path | None = None,
    full: bool = False,
    home: Path | None = None,
    check_home: bool = False,
) -> list[Check]:
    """Repo doctor checks; home runtime skipped unless ``home=``, ``check_home``, or ``MR_CHECK_HOME_RUNTIME=1``."""
    source = (source_root or root).resolve()
    if (source / ".runtime-manifest.json").is_file():
        # Machine runtime payload: package.json only (no plugin / installer scripts).
        package = _json_version(source / "package.json")
        checks = [
            Check(
                "package-version",
                "contract",
                ("pass" if package and (expected_version is None or package == expected_version) else "fail"),
                f"package={package or 'missing'} expected={expected_version or package or 'unknown'} (runtime)",
            )
        ]
    else:
        checks = version_coherence_checks(source, expected_version)
        checks.append(handoff_check(source))
    home_root = home if home is not None else Path.home()
    checks.append(runtime_version_check(source, home_root))
    checks.append(runtime_payload_check(source, home_root))
    want_home = home is not None or check_home or os.environ.get("MR_CHECK_HOME_RUNTIME") == "1"
    if want_home:
        checks.append(legacy_runtime_home_check(home))
    expected_skills = {
        path.name for path in (source / "skills").iterdir() if path.is_dir() and (path / "SKILL.md").is_file()
    }
    if harness in {"grok-build", "all"}:
        checks.append(skill_link_check(root, "grok-build", source_root=source))
        if full:
            checks.append(cursor_full_check(root))
        if native:
            from harness.grok import grok_discovery_check  # noqa: PLC0415

            checks.append(grok_discovery_check(root, expected_skills))
    if harness in {"opencode", "all"}:
        checks.append(opencode_source_collision_check(root, source, expected_skills))
        # Level A links always; --native adds B discovery (parity with Grok Build).
        checks.append(skill_link_check(root, "opencode", source_root=source))
        if native:
            checks.append(opencode_discovery_check(root, expected_skills))
    if harness in {"codex", "all"}:
        checks.append(skill_link_check(root, "codex", source_root=source))
        if native:
            from harness.codex import codex_discovery_check  # noqa: PLC0415

            checks.append(codex_discovery_check(root, expected_skills))
    return checks


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Machineroom harness doctor")
    parser.add_argument("--harness", choices=("grok-build", "codex", "opencode", "all"), default="all")
    parser.add_argument("--target", type=Path, default=Path("."))
    parser.add_argument("--source", type=Path, help="Package/catalog source when it differs from target")
    parser.add_argument(
        "--full",
        action="store_true",
        help="Require the complete Cursor component manifest",
    )
    parser.add_argument("--expected-version")
    parser.add_argument(
        "--native",
        action="store_true",
        help="Run native discovery checks when available",
    )
    parser.add_argument(
        "--home",
        type=Path,
        help="Inject home for legacy-runtime-home (tests / explicit opt-in)",
    )
    parser.add_argument(
        "--check-home",
        action="store_true",
        help="Include legacy-runtime-home against real Path.home() (or --home)",
    )
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    root = args.target.resolve()
    source = (args.source or root).resolve()
    if not root.is_dir() or not source.is_dir():
        print(
            f"ERROR: target/source is not a directory: {root} / {source}",
            file=sys.stderr,
        )
        return 2
    checks = collect_checks(
        root,
        args.harness,
        args.expected_version,
        native=args.native,
        source_root=source,
        full=args.full,
        home=args.home.resolve() if args.home else None,
        check_home=args.check_home,
    )
    package = _json_version(source / "package.json")
    report = build_report(
        args.harness,
        checks,
        package_version=package,
        source=str(source),
        target=str(root),
    )
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print(f"{args.harness}: {report['outcome']}")
        for reason in report["reasons"]:
            print(reason)
    return report_exit_code(report)


if __name__ == "__main__":
    raise SystemExit(main())
