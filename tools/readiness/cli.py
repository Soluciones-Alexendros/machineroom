"""Offline readiness CLI: audit | readiness | roadmap | verify-release.

Usage:
  PYTHONPATH=tools python -m readiness.cli audit --repo <path> --offline --out <dir>
  PYTHONPATH=tools python -m readiness.cli readiness --repo <path> --evidence <dir> --json
  PYTHONPATH=tools python -m readiness.cli roadmap --repo <path> --evidence <dir> --dry-run
  PYTHONPATH=tools python -m readiness.cli verify-release --artifact <path>   # default: --dry-run
  PYTHONPATH=tools python -m readiness.cli verify-release --artifact <path> --install --repo . ...
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from readiness.paths import PathEscapeError, assert_out_outside_repo, atomic_write_text, resolve_confined
from readiness.release_gate import run_release_gate
from readiness.reporting.extract import collect_findings
from readiness.reporting.roadmap import generate_roadmap_bundle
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

    road = sub.add_parser(
        "roadmap",
        help="Corrective roadmap + report (dry-run proposals; never creates GitHub issues)",
    )
    road.add_argument("--repo", required=True, type=Path)
    road.add_argument("--evidence", required=True, type=Path, help="Dir with readiness.json / evidence.json")
    road.add_argument(
        "--dry-run",
        action="store_true",
        default=True,
        help="Never create GitHub issues (always true; proposals stay dry_run)",
    )
    road.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Write report.md/roadmap.md/JSON outside repo (optional)",
    )
    road.add_argument("--json", action="store_true", default=False)
    road.add_argument("--commit", default=None)
    road.add_argument("--findings", type=Path, default=None, help="Optional findings.json override")

    verify = sub.add_parser(
        "verify-release",
        help="Release gate: dry-run (default) or --install for real artifact validation",
    )
    verify.add_argument("--artifact", required=True, type=Path, help="Release artifact file to hash")
    verify.add_argument("--expected-sha256", default=None, help="Expected SHA-256 (hex or sha256:hex)")
    verify.add_argument("--sbom", type=Path, default=None, help="CycloneDX/SPDX JSON path (required with --install)")
    verify.add_argument(
        "--sigstore-bundle",
        type=Path,
        default=None,
        help="Cosign sigstore JSON bundle (auto-detect <artifact>.sigstore.json when present)",
    )
    verify.add_argument(
        "--sha256sums",
        type=Path,
        default=None,
        help="SHA256SUMS sidecar (auto-detect when present; required for repos that ship checksum files)",
    )
    verify.add_argument(
        "--repo",
        type=Path,
        default=None,
        help="Repo root for release signing/checksum patterns (.github/workflows/release.yml)",
    )
    verify.add_argument("--readiness-json", type=Path, default=None, help="Path to readiness.json")
    verify.add_argument("--evidence-json", type=Path, default=None, help="Path to evidence.json (TTL)")
    verify.add_argument(
        "--max-age-hours",
        type=float,
        default=168.0,
        help="Evidence TTL in hours (default 168 = 7d)",
    )
    verify.add_argument(
        "--install",
        action="store_true",
        default=False,
        help="Real release mode: require digest+SBOM, verify sigstore/SHA256SUMS when repo patterns match, "
        "smoke-extract archive into a temp dir only (default is dry-run)",
    )
    verify.add_argument("--json", action="store_true", default=False)

    args = parser.parse_args(argv)
    try:
        if args.command == "audit":
            return cmd_audit(args)
        if args.command == "readiness":
            return cmd_readiness(args)
        if args.command == "roadmap":
            return cmd_roadmap(args)
        if args.command == "verify-release":
            return cmd_verify_release(args)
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
    documents = {"inventory.json": plan, "evidence.json": evidence_doc, "readiness.json": readiness_doc}
    # Antes de escribir: un secreto detectado no debe quedar en el disco.
    for name, document in documents.items():
        if "ghp_" in json.dumps(document):
            print(f"readiness: secret leaked into {name}", file=sys.stderr)
            return 3
    out.mkdir(parents=True, exist_ok=True)
    for name, document in documents.items():
        _write_json(out / name, document)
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
    except (OSError, ValueError) as exc:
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


def cmd_roadmap(args: argparse.Namespace) -> int:
    """Build corrective roadmap; proposals are always dry-run (no GitHub issues)."""
    del args.dry_run  # flag documented; proposals always dry_run=True
    repo = args.repo.resolve(strict=False)
    evidence_dir = args.evidence.resolve(strict=False)
    if not repo.is_dir():
        print(f"readiness: repo not a directory: {repo}", file=sys.stderr)
        return 2
    if not evidence_dir.is_dir():
        print(f"readiness: evidence dir missing: {evidence_dir}", file=sys.stderr)
        return 3

    readiness_doc = _load_json_optional(evidence_dir / "readiness.json")
    evidence_doc = _load_json_optional(evidence_dir / "evidence.json")
    if readiness_doc is None and evidence_doc is None:
        print(f"readiness: need readiness.json or evidence.json under {evidence_dir}", file=sys.stderr)
        return 3

    explicit: list[dict[str, Any]] = []
    findings_path = args.findings
    if findings_path is None:
        candidate = evidence_dir / "findings.json"
        if candidate.is_file():
            findings_path = candidate
    if findings_path is not None:
        try:
            loaded = json.loads(Path(findings_path).read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            print(f"readiness: cannot read findings: {exc}", file=sys.stderr)
            return 3
        if isinstance(loaded, list):
            explicit = [dict(x) for x in loaded if isinstance(x, dict)]
        elif isinstance(loaded, dict) and isinstance(loaded.get("findings"), list):
            explicit = [dict(x) for x in loaded["findings"] if isinstance(x, dict)]
        else:
            print("readiness: findings.json must be a list or {findings: [...]}", file=sys.stderr)
            return 2

    findings = collect_findings(
        readiness=readiness_doc,
        evidence=evidence_doc,
        explicit=explicit,
    )
    commit_sha = (
        args.commit or (readiness_doc or {}).get("commit_sha") or (evidence_doc or {}).get("commit_sha") or "offline"
    )
    try:
        bundle = generate_roadmap_bundle(
            findings=findings,
            readiness=readiness_doc or {},
            evidence_sha=str(commit_sha),
            commit_sha=str(commit_sha),
        )
    except Exception as exc:  # noqa: BLE001
        print(f"readiness: roadmap planning failed: {exc}", file=sys.stderr)
        return 3

    # Secret hygiene on generated blobs
    for blob in (bundle.roadmap, bundle.report, bundle.proposals):
        if "ghp_" in json.dumps(blob):
            print("readiness: secret leaked into roadmap artifacts", file=sys.stderr)
            return 3

    if args.out is not None:
        out = args.out.resolve(strict=False)
        assert_out_outside_repo(out, repo)
        out.mkdir(parents=True, exist_ok=True)
        _write_json(out / "findings.json", {"schema_version": 1, "findings": bundle.findings})
        _write_json(out / "roadmap.json", bundle.roadmap)
        _write_json(out / "report.json", bundle.report)
        _write_json(out / "issue_proposals.json", {"schema_version": 1, "proposals": bundle.proposals})
        atomic_write_text(out / "roadmap.md", bundle.roadmap_md)
        atomic_write_text(out / "report.md", bundle.report_md)

    if args.json:
        print(json.dumps(bundle.roadmap, indent=2, sort_keys=True))
    else:
        print(bundle.roadmap_md, end="" if bundle.roadmap_md.endswith("\n") else "\n")
    return 0


def cmd_verify_release(args: argparse.Namespace) -> int:
    """F6.2 release gate. Exit 0 only on overall PASS; never promote skip/blocked."""
    dry_run = not args.install
    repo = args.repo.resolve(strict=False) if args.repo is not None else None
    result = run_release_gate(
        artifact=args.artifact,
        expected_sha256=args.expected_sha256,
        sbom=args.sbom,
        sigstore_bundle=args.sigstore_bundle,
        sha256sums=args.sha256sums,
        readiness_json=args.readiness_json,
        evidence_json=args.evidence_json,
        max_age_hours=args.max_age_hours,
        dry_run=dry_run,
        repo=repo,
    )
    payload = result.to_dict()
    if args.json:
        print(json.dumps(payload, indent=2, sort_keys=True))
    else:
        print(f"dry_run={result.dry_run} overall={result.overall}")
        for check in result.checks:
            print(f"  {check.name}: {check.verdict} — {check.detail}")
    if result.overall == "PASS":
        return 0
    if result.overall == "FAIL":
        return 1
    # blocked / not_run / not_applicable — not PASS
    return 3


def _load_json_optional(path: Path) -> dict[str, Any] | None:
    if not path.is_file():
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return data if isinstance(data, dict) else None


def _write_json(path: Path, doc: dict[str, Any]) -> None:
    atomic_write_text(path, json.dumps(doc, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    raise SystemExit(main())
