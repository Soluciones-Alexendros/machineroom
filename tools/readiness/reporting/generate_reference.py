"""Generate docs/readiness/criteria-reference.md from the YAML catalog."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.catalog import load_catalog  # noqa: E402


HEADER = """# Readiness criteria reference

Generated from `config/readiness/`. Do not edit by hand; regenerate with:

```bash
uv run --project tools python tools/readiness/reporting/generate_reference.py --write
```

"""


def render() -> str:
    catalog = load_catalog()
    lines = [HEADER.rstrip(), "", f"policy_digest: `{catalog.policy_digest}`", ""]
    lines.append("## Criteria")
    lines.append("")
    lines.append("| ID | Title | Domain | Weight | Blocking | Required for | Applies to | Evaluator |")
    lines.append("| --- | --- | --- | ---: | --- | --- | --- | --- |")
    for cid in sorted(catalog.criteria):
        c = catalog.criteria[cid]
        lines.append(
            f"| `{c.id}` | {c.title} | {c.domain} | {c.weight:g} | "
            f"{'yes' if c.blocking else 'no'} | {', '.join(c.required_for)} | "
            f"{', '.join(c.applies_to)} | `{c.evaluator}` |"
        )
    lines.append("")
    lines.append("## Profiles")
    lines.append("")
    for pid in sorted(catalog.profiles):
        ids = ", ".join(f"`{x}`" for x in catalog.profiles[pid])
        lines.append(f"- **{pid}**: {ids}")
    lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    parser.add_argument(
        "--out",
        type=Path,
        default=ROOT / "docs" / "readiness" / "criteria-reference.md",
    )
    parser.add_argument("--check", action="store_true", help="Fail if file differs from generated")
    args = parser.parse_args(argv)
    text = render()
    if args.check:
        if not args.out.is_file():
            print(f"missing {args.out}", file=sys.stderr)
            return 1
        if args.out.read_text(encoding="utf-8") != text:
            print(f"stale {args.out}; regenerate with --write", file=sys.stderr)
            return 1
        print("criteria-reference parity: OK")
        return 0
    if args.write:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
        print(f"wrote {args.out}")
        return 0
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
