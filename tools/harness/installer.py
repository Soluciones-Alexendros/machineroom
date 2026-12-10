"""Harness layout contract shared by the remaining development validators.

The installation logic moved to the native Rust adapters (M11, #170). Only the
path specs and runtime payload inventory remain here because
``tools/validate/release_coherence.py`` and the development canaries still
consume them; deleting this module is tracked for M12 (#171).
"""

from __future__ import annotations

import os
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path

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
    """Harnesses the native adapters are allowed to touch."""

    GROK_BUILD = "grok-build"
    CODEX = "codex"
    OPENCODE = "opencode"


@dataclass(frozen=True)
class HarnessSpec:
    """On-disk contract for one harness.

    ``project_root`` / ``user_root`` are relative directory names. The user
    root resolves against ``$HOME`` unless ``xdg_config`` is set, in which case
    it resolves against ``${XDG_CONFIG_HOME:-$HOME/.config}``.
    """

    harness: Harness
    project_root: str
    user_root: str
    xdg_config: bool
    full_components: bool
    binary: str


HARNESS_SPECS: dict[Harness, HarnessSpec] = {
    Harness.GROK_BUILD: HarnessSpec(
        harness=Harness.GROK_BUILD,
        project_root=".cursor",
        user_root=".cursor",
        xdg_config=False,
        full_components=True,
        binary="grok",
    ),
    Harness.CODEX: HarnessSpec(
        harness=Harness.CODEX,
        project_root=".agents",
        user_root=".agents",
        xdg_config=False,
        full_components=False,
        binary="codex",
    ),
    Harness.OPENCODE: HarnessSpec(
        harness=Harness.OPENCODE,
        project_root=".opencode",
        user_root="opencode",
        xdg_config=True,
        full_components=False,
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
        path.name: path.resolve()
        for path in sorted(root.iterdir())
        if path.is_dir() and (path / "SKILL.md").is_file()
    }
