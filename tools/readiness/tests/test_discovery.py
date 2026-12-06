"""Discovery build_plan covers synthetic trees for the 13 inventory profiles."""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.discovery import (  # noqa: E402
    INVENTORY_PROFILES,
    build_plan,
    detect_monorepo_markers,
    infer_validation_profiles,
)


def _write(path: Path, text: str = "") -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def _profile_tree(tmp: Path, key: str) -> Path:
    root = tmp / key
    root.mkdir()
    _write(root / "README.md", f"# {key}\n")
    (root / ".github" / "workflows").mkdir(parents=True)
    _write(root / ".github" / "workflows" / "ci.yml", "name: ci\n")

    if key == "afiladocs-web-pnpm":
        _write(root / "pnpm-workspace.yaml", "packages: ['apps/*']\n")
        _write(root / "package.json", '{"name":"afiladocs"}\n')
        _write(root / "apps" / "web" / "package.json", '{"name":"web"}\n')
        _write(root / "next.config.mjs", "export default {}\n")
    elif key == "protonsuite-node-mcp":
        _write(root / "pnpm-workspace.yaml", "packages: ['apps/*']\n")
        _write(root / "package.json", '{"name":"protonsuite"}\n')
        _write(root / "server.json", "{}\n")
    elif key == "atlaps-web-monorepo":
        _write(root / "pnpm-workspace.yaml", "packages: ['apps/*','packages/*']\n")
        _write(root / "package.json", '{"name":"atlaps"}\n')
        _write(root / "apps" / "web" / "package.json", '{"name":"web"}\n')
        _write(root / "packages" / "ui" / "package.json", '{"name":"ui"}\n')
    elif key == "graficasnasve-web":
        _write(root / "package.json", '{"name":"graficasnasve"}\n')
        _write(root / "next.config.mjs", "export default {}\n")
    elif key == "zedazo-rust-workspace":
        _write(root / "Cargo.toml", "[workspace]\nmembers=['crates/*']\n")
        _write(root / "package.json", '{"name":"zedazo-web"}\n')
    elif key == "frontvalencia-web-cms":
        _write(root / "astro.config.mjs", "export default {}\n")
        _write(root / "package.json", '{"name":"frontvalencia"}\n')
        _write(root / "pnpm-workspace.yaml", "packages: ['apps/*']\n")
    elif key == "ilutex-rust-linux-arch":
        _write(root / "Cargo.toml", "[package]\nname='ilutex'\nversion='0.1.0'\n")
        _write(root / "PKGBUILD", "pkgname=ilutex\n")
    elif key == "clienteafirma-java":
        _write(root / "pom.xml", "<project></project>\n")
    elif key == "repo-standard-legado":
        _write(root / "scripts" / "check-structure.sh", "#!/bin/sh\n")
    elif key == "machineroom-python-skills":
        _write(root / "pyproject.toml", "[project]\nname='machineroom'\n")
        _write(root / "package.json", '{"name":"machineroom"}\n')
        _write(
            root / "skills" / "demo" / "SKILL.md",
            "---\nname: demo\ndescription: x\n---\n",
        )
    elif key == "vapelog-web":
        _write(root / "package.json", '{"name":"vapelog"}\n')
        _write(root / "vite.config.ts", "export default {}\n")
    elif key == "loghub-rust-cli":
        _write(root / "Cargo.toml", "[workspace]\nmembers=['crates/*']\n")
    elif key == "omnigramatekh-python-linkml":
        _write(root / "pyproject.toml", "[project]\nname='omnigramatekh'\n")
        _write(root / "package.json", '{"name":"site"}\n')
        _write(root / "schema" / "model.linkml.yaml", "id: https://example.org\n")
    else:
        raise AssertionError(f"unknown profile key {key}")
    return root


def test_inventory_profiles_constant() -> None:
    assert len(INVENTORY_PROFILES) == 13


def test_build_plan_thirteen_profiles(tmp_path: Path) -> None:
    for key in INVENTORY_PROFILES:
        root = _profile_tree(tmp_path, key)
        plan = build_plan(root)
        assert plan["status"] == "draft_inference"
        assert plan["validation_profiles_draft"]
        assert "common" in plan["validation_profiles_draft"]
        assert isinstance(plan["monorepo_markers"], dict)
        assert isinstance(plan["adapters"], list)
        assert any(a["adapter_id"] == "structure" for a in plan["adapters"])
        # Draft only — never treat as PASS evidence by itself
        assert "draft" in plan["note"].lower() or "inference" in plan["note"].lower()


def test_infer_rust_and_arch(tmp_path: Path) -> None:
    root = _profile_tree(tmp_path, "ilutex-rust-linux-arch")
    plan = build_plan(root)
    profiles = plan["validation_profiles_draft"]
    assert "rust" in profiles
    assert "linux-arch" in profiles


def test_infer_java(tmp_path: Path) -> None:
    root = _profile_tree(tmp_path, "clienteafirma-java")
    markers = detect_monorepo_markers(root)
    assert "java" in infer_validation_profiles(root, {}, markers)
