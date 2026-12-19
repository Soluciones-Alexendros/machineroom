#!/usr/bin/env python3
"""One source per instruction concept across AGENTS.md, the Cursor rule and docs.

The map exists twice on purpose: the human table in ``docs/STANDARD.md`` and the
``CONCEPTS`` tuple here. The validator fails when they diverge, when the owner no
longer states its concept, or when another instruction file restates it. That is
the regression test for issue #176 (the same contract living in three files).

Exit codes: 0 clean, 1 findings, 2 usage.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STANDARD = "docs/STANDARD.md"
INSTRUCTION_FILES = (
    "AGENTS.md",
    "docs/contracts/execution-contract.md",
    "docs/STANDARD.md",
    "docs/TAXONOMY.md",
    "docs/GLOSARIO.md",
    "docs/install.md",
    "docs/harness-setup.md",
    "templates/product/AGENTS.md",
)
# Generated copies of the execution contract. They restate the owner on purpose
# and are excluded from the restatement check; drift is a render --check failure.
DERIVED_FILES = (
    ".cursor/rules/machineroom.mdc",
    ".claude/rules/machineroom.md",
    ".grok/rules/machineroom.md",
    "rendered/claude-code/rules/machineroom.md",
    "rendered/cursor/rules/machineroom.mdc",
    "rendered/grok-agents-window/rules/machineroom.md",
    "rendered/grok-tui/rules/machineroom.md",
)
SECTION_START = "## Instruction sources (SSOT)"
ROW = re.compile(r"^\|\s*(?P<name>[a-z][a-z-]+)\s*\|\s*`(?P<owner>[^`]+)`\s*\|\s*$")


@dataclass(frozen=True)
class Concept:
    """A normative concept and the only file allowed to spell it out."""

    name: str
    owner: str
    markers: tuple[str, ...]


CONCEPTS = (
    Concept(
        "execution-contract",
        "docs/contracts/execution-contract.md",
        ("run_registered", "run_operation(", "write_scope"),
    ),
    Concept("lifecycle", "AGENTS.md", ("--bump", "→ role-back", "DEFINE (plan-specification)")),
    Concept("skill-standard", "docs/STANDARD.md", ("≤ 500 lines", "5000 tokens")),
    Concept("taxonomy-count", "docs/TAXONOMY.md", ("18 skills",)),
    Concept("language", "docs/GLOSARIO.md", ("**español**",)),
    Concept("harness-install", "docs/install.md", ("mr install --harness",)),
    Concept("fleet-contract", "templates/product/AGENTS.md", ("Dependabot", "Renovate")),
)

ERRORS: list[str] = []


def _read(root: Path, rel: str) -> str:
    try:
        return (root / rel).read_text(encoding="utf-8")
    except OSError:
        return ""


def _line_of(text: str, marker: str) -> int:
    index = text.find(marker)
    return text[:index].count("\n") + 1 if index >= 0 else 0


def declared_map(root: Path) -> dict[str, str]:
    """Rows of the human table in docs/STANDARD.md: concept -> single source."""
    text = _read(root, STANDARD)
    if SECTION_START not in text:
        ERRORS.append(f"FAIL docs_ssot map: {STANDARD} sin sección '{SECTION_START}'")
        return {}
    section = text.split(SECTION_START, 1)[1].split("\n## ", 1)[0]
    rows: dict[str, str] = {}
    for line in section.splitlines():
        match = ROW.match(line.strip())
        if not match:
            continue
        rows[match.group("name")] = match.group("owner")
    return rows


def check_map(root: Path) -> None:
    """The table and the machine tuple must name the same concepts and owners."""
    declared = declared_map(root)
    expected = {concept.name: concept.owner for concept in CONCEPTS}
    for name, owner in expected.items():
        if name not in declared:
            ERRORS.append(f"FAIL docs_ssot map: falta el concepto '{name}' en {STANDARD}")
        elif declared[name] != owner:
            ERRORS.append(f"FAIL docs_ssot map: '{name}' apunta a {declared[name]!r} y el owner real es {owner!r}")
    for name in sorted(set(declared) - set(expected)):
        ERRORS.append(f"FAIL docs_ssot map: concepto no registrado en docs_ssot.py: '{name}'")


def check_concepts(root: Path) -> None:
    """The owner states the concept; every other instruction file stays silent."""
    for concept in CONCEPTS:
        owner_text = _read(root, concept.owner)
        if not (root / concept.owner).is_file():
            ERRORS.append(f"FAIL docs_ssot {concept.name}: falta la fuente {concept.owner}")
            continue
        if not any(marker in owner_text for marker in concept.markers):
            ERRORS.append(f"FAIL docs_ssot {concept.name}: {concept.owner} ya no enuncia el concepto")
        for rel in INSTRUCTION_FILES:
            if rel == concept.owner or rel in DERIVED_FILES:
                continue
            text = _read(root, rel)
            for marker in concept.markers:
                if marker in text:
                    ERRORS.append(
                        f"FAIL docs_ssot {concept.name}: {rel}:{_line_of(text, marker)} repite "
                        f"'{marker}' (fuente única: {concept.owner})"
                    )


def run(root: Path) -> int:
    ERRORS.clear()
    check_map(root)
    check_concepts(root)
    for error in ERRORS:
        print(error, file=sys.stderr)
    if ERRORS:
        print(f"DOCS SSOT: FAIL ({len(ERRORS)})", file=sys.stderr)
        return 1
    print(f"docs SSOT OK ({len(CONCEPTS)} concepts)")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="One source per instruction concept")
    parser.add_argument("--root", type=Path, default=ROOT)
    return run(parser.parse_args(argv).root.resolve())


if __name__ == "__main__":
    raise SystemExit(main())
