#!/usr/bin/env python3
"""Render surface rules from the neutral execution-contract source.

The normative text lives only in ``docs/contracts/execution-contract.md``.
This checkout generator materializes:

* ``.cursor/rules/machineroom.mdc`` — Cursor/Grok-compat rule with ``alwaysApply``
* ``.claude/rules/machineroom.md`` — Claude Code rule (prepared for phase 2)
* ``.grok/rules/machineroom.md`` — Grok TUI rule (prepared for phase 3)

``--check`` does not write: exit 1 when a generated file is missing or differs.
The later ``runtime/src/render/`` module (issue #235) may replace this helper;
until then this is the checkout source of the generated files.

Usage: python3 tools/contracts/render_execution_contract.py [--root DIR] [--check]
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path("docs/contracts/execution-contract.md")
CURSOR_DESCRIPTION = (
    "Enforce machineroom execution contract in Cursor — mutations only through "
    "tools/execution and run_registered, evidence-bound gates, and explicit "
    "operator consent for host-mutating skills"
)
OUTPUTS = (
    Path(".cursor/rules/machineroom.mdc"),
    Path(".claude/rules/machineroom.md"),
    Path(".grok/rules/machineroom.md"),
)


def read_source(root: Path) -> str:
    path = root / SOURCE
    text = path.read_text(encoding="utf-8")
    if text.startswith("---\n"):
        raise ValueError(f"{SOURCE} must not carry client frontmatter")
    if not text.endswith("\n"):
        text += "\n"
    return text


def render_cursor(body: str) -> str:
    return (
        "---\n"
        f"description: {CURSOR_DESCRIPTION}\n"
        "alwaysApply: true\n"
        "---\n"
        "\n"
        f"{body}"
    )


def render_plain(body: str) -> str:
    return body


def expected_outputs(root: Path) -> dict[Path, str]:
    body = read_source(root)
    return {
        root / ".cursor/rules/machineroom.mdc": render_cursor(body),
        root / ".claude/rules/machineroom.md": render_plain(body),
        root / ".grok/rules/machineroom.md": render_plain(body),
    }


def generate(root: Path, *, check: bool = False) -> list[str]:
    changed: list[str] = []
    for path, content in expected_outputs(root).items():
        current = path.read_text(encoding="utf-8") if path.is_file() else None
        if current == content:
            continue
        changed.append(str(path.relative_to(root)))
        if check:
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
    return changed


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Render execution-contract rules from the neutral source")
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--check", action="store_true", help="do not write; fail on drift")
    args = parser.parse_args(argv)
    root = args.root.resolve()
    try:
        changed = generate(root, check=args.check)
    except (OSError, ValueError) as exc:
        print(f"FAIL execution-contract render: {exc}", file=sys.stderr)
        return 1
    for relative in changed:
        print(relative)
    if args.check and changed:
        print(
            "ERROR: generated execution-contract rules are stale; "
            "run tools/contracts/render_execution_contract.py",
            file=sys.stderr,
        )
        return 1
    if not args.check:
        print(f"execution-contract render OK ({len(OUTPUTS)} files)")
    elif not changed:
        print("execution-contract render check OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
