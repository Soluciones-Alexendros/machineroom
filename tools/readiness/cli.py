"""Offline readiness CLI: audit | readiness.

Usage:
  PYTHONPATH=tools python -m readiness.cli audit --repo <path> --offline --out <dir>
  PYTHONPATH=tools python -m readiness.cli readiness --repo <path> --evidence <dir> --json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from readiness.paths import PathEscapeError, assert_out_outside_repo, atomic_write_text, resolve_confined
from readiness.runner import evaluate_repo, run_adapters


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="readiness.cli", description="Offline readiness audit")
    sub = parser.add_subparsers(dest="command", required=True)

    audit = sub.add_parser("audit", help="Discover + collect offline evidence")
    audit.add_argument("--repo", required=True, type=Path)
    audit.add_argument("--offline", action="store_true", default=False)
    audit.add_argument("--out", required=True, type=Path)
    audit.add_argument("--commit", default="offline")
    audit.add_argument("--maturity", default="P1")

    ready = sub.add_parser("readiness", help="Evaluate evidence against catalog")
    ready.add_argument("--repo", required=True, type=Path)
    ready.add_argument("--evidence", required=True, type=Path)
    ready.add_argument("--json", action="store_true", default=False)
    ready.add_argument("--commit", default="offline")
    ready.add_argument("--maturity", default="P1")

    args = parser.parse_args(argv)
    try:
        if args.command == "audit":
            return cmd_audit(args)
        if args.command == "readiness":
            return cmd_readiness(args)
    except PathEscapeError as exc:
        print(f"readiness: path escape: {exc}", file=sys.stderr)
        return 2
    return 2


def cmd_audit(args: argparse.Namespace) -> int:
    if not args.offline:
        print("readiness: F2 requires --offline", file=sys.stderr)
        return 2
    repo = args.repo.resolve(strict=False)
    if not repo.is_dir():
        print(f"readiness: repo not a directory: {repo}", file=sys.stderr)
        return 2
    out = args.out.resolve(strict=False)
    assert_out_outside_repo(out, repo)
    # Confine any symlink under repo before scanning.
    resolve_confined(repo, repo)
    plan, evidence_doc, readiness_doc, evaluation = evaluate_repo(
        repo,
        commit_sha=args.commit,
        maturity=args.maturity,
        offline=True,
    )
    out.mkdir(parents=True, exist_ok=True)
    _write_json(out / "inventory.json", plan)
    _write_json(out / "evidence.json", evidence_doc)
    _write_json(out / "readiness.json", readiness_doc)
    blob = json.dumps(evidence_doc)
    if "ghp_" in blob:
        print("readiness: secret leaked into evidence.json", file=sys.stderr)
        return 3
    if not evaluation.valid:
        return 3
    if evaluation.blocking_failures > 0:
        return 1
    return 0


def cmd_readiness(args: argparse.Namespace) -> int:
    repo = args.repo.resolve(strict=False)
    evidence_dir = args.evidence.resolve(strict=False)
    if not repo.is_dir():
        print(f"readiness: repo not a directory: {repo}", file=sys.stderr)
        return 2
    evidence_path = evidence_dir / "evidence.json"
    if not evidence_path.is_file():
        print(f"readiness: missing evidence.json under {evidence_dir}", file=sys.stderr)
        return 3
    try:
        evidence_doc = json.loads(evidence_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"readiness: cannot verify evidence: {exc}", file=sys.stderr)
        return 3
    if "ghp_" in json.dumps(evidence_doc):
        print("readiness: evidence contains unredacted secret", file=sys.stderr)
        return 3
    # Re-run adapters offline for verification against current tree when possible;
    # if adapters error hard, exit 3.
    try:
        results = run_adapters(repo, offline=True)
        _, _, readiness_doc, evaluation = evaluate_repo(
            repo,
            evidence_results=results,
            commit_sha=args.commit,
            maturity=args.maturity,
            offline=True,
        )
    except Exception as exc:  # noqa: BLE001
        print(f"readiness: cannot verify evidence: {exc}", file=sys.stderr)
        return 3
    if args.json:
        print(json.dumps(readiness_doc, indent=2, sort_keys=True))
    else:
        print(
            f"valid={evaluation.valid} blocking={evaluation.blocking_failures} "
            f"pending={evaluation.pending} R={evaluation.scores.get('R')}"
        )
    if not evaluation.valid:
        return 3
    if evaluation.blocking_failures > 0:
        return 1
    return 0


def _write_json(path: Path, doc: dict[str, Any]) -> None:
    atomic_write_text(path, json.dumps(doc, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    raise SystemExit(main())
