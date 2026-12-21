"""Repositorio git mínimo para los tests de versionado."""

from __future__ import annotations

import subprocess
from pathlib import Path


class GitRepo:
    def __init__(self, root: Path) -> None:
        self.root = root

    def git(self, *args: str) -> str:
        result = subprocess.run(["git", *args], cwd=self.root, capture_output=True, text=True, check=True)
        return result.stdout.strip()

    def write(self, relative: str, text: str) -> Path:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def skill(self, name: str, version: str, body: str = "") -> Path:
        text = f'---\nname: {name}\nmetadata:\n  version: "{version}"\n---\n{body}'
        return self.write(f"skills/{name}/SKILL.md", text)

    def commit(self, message: str = "cambio") -> None:
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)
