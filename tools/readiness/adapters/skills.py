"""Skills adapter: SKILL-FORMAT-001 on mini skill frontmatter fixtures."""

from __future__ import annotations

from pathlib import Path

import yaml

from readiness.adapters.base import AdapterResult
from readiness.evidence.normalize import redact_secrets
from readiness.paths import PathEscapeError, resolve_confined

REQUIRED_KEYS = ("name", "description")


class SkillsAdapter:
    adapter_id = "skills"
    criterion_id = "SKILL-FORMAT-001"
    activated = True
    artifact_globs: tuple[str, ...] = ("skills/*/SKILL.md",)

    def artifact_paths(self, root: Path) -> list[Path]:
        skills_dir = root / "skills"
        if not skills_dir.is_dir():
            return []
        found: list[Path] = []
        for child in sorted(skills_dir.iterdir()):
            skill_md = child / "SKILL.md"
            if not skill_md.is_file():
                continue
            try:
                found.append(resolve_confined(skill_md, root))
            except PathEscapeError:
                continue
        return found

    def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
        del offline
        paths = self.artifact_paths(root)
        if not paths:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="UNKNOWN",
                reason="no skills/*/SKILL.md under root",
                activated=True,
                artifact_present=False,
            )
        errors: list[str] = []
        checked = 0
        for path in paths:
            checked += 1
            try:
                text = path.read_text(encoding="utf-8")
            except OSError as exc:
                errors.append(f"{path.name}: read error {exc}")
                continue
            err = _validate_frontmatter(text, path.name)
            if err:
                errors.append(redact_secrets(err))
        if errors:
            # Invalid YAML / unclosed frontmatter → ERROR; missing required keys → FAIL
            status = "ERROR" if any("YAML" in e or "not closed" in e or "missing YAML" in e for e in errors) else "FAIL"
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status=status,
                reason=redact_secrets("; ".join(errors[:5])),
                activated=True,
                artifact_present=True,
                evidence={"checked": checked, "errors": errors},
            )
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status="PASS",
            reason=f"{checked} skill frontmatter(s) valid",
            activated=True,
            artifact_present=True,
            evidence={"checked": checked},
        )


def _validate_frontmatter(text: str, label: str) -> str | None:
    if not text.startswith("---"):
        return f"{label}: missing YAML frontmatter"
    parts = text.split("---", 2)
    if len(parts) < 3:
        return f"{label}: frontmatter not closed"
    try:
        meta = yaml.safe_load(parts[1])
    except yaml.YAMLError as exc:
        return f"{label}: invalid YAML frontmatter: {exc}"
    if not isinstance(meta, dict):
        return f"{label}: frontmatter must be a mapping"
    missing = [k for k in REQUIRED_KEYS if not meta.get(k)]
    if missing:
        return f"{label}: missing keys {missing}"
    return None
