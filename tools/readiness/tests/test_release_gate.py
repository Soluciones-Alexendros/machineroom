"""Tests for F6.2 release gate dry-run (wrong digest / expired / OK)."""

from __future__ import annotations

import json
from datetime import UTC, datetime, timedelta
from pathlib import Path

from readiness.cli import main
from readiness.release_gate import run_release_gate, sha256_file


def _write(path: Path, text: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def test_wrong_artifact_digest_fails(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "payload-a")
    result = run_release_gate(
        artifact=artifact,
        expected_sha256="0" * 64,
        readiness_json=_write(
            tmp_path / "readiness.json",
            json.dumps({"valid": True, "scores": {"R": 1.0}, "blocking_failures": []}),
        ),
        evidence_json=_write(
            tmp_path / "evidence.json",
            json.dumps({"observed_at": datetime.now(UTC).isoformat()}),
        ),
        dry_run=True,
    )
    assert result.overall == "FAIL"
    digest_check = next(c for c in result.checks if c.name == "artifact_digest")
    assert digest_check.verdict == "FAIL"


def test_expired_evidence_fails(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "payload-b")
    digest = sha256_file(artifact)
    stale = (datetime.now(UTC) - timedelta(days=30)).isoformat()
    result = run_release_gate(
        artifact=artifact,
        expected_sha256=digest,
        readiness_json=_write(
            tmp_path / "readiness.json",
            json.dumps({"valid": True, "scores": {"R": 1.0}, "blocking_failures": []}),
        ),
        evidence_json=_write(tmp_path / "evidence.json", json.dumps({"observed_at": stale})),
        max_age_hours=24.0,
        dry_run=True,
        now=datetime.now(UTC),
    )
    assert result.overall == "FAIL"
    ttl = next(c for c in result.checks if c.name == "evidence_ttl")
    assert ttl.verdict == "FAIL"


def test_dry_run_ok_pass(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "payload-ok")
    digest = sha256_file(artifact)
    sbom = _write(
        tmp_path / "sbom.json",
        json.dumps({"bomFormat": "CycloneDX", "specVersion": "1.5", "components": []}),
    )
    now = datetime.now(UTC)
    result = run_release_gate(
        artifact=artifact,
        expected_sha256=digest,
        sbom=sbom,
        readiness_json=_write(
            tmp_path / "readiness.json",
            json.dumps({"valid": True, "scores": {"R": 0.9, "S": 0.8}, "blocking_failures": []}),
        ),
        evidence_json=_write(
            tmp_path / "evidence.json",
            json.dumps({"observed_at": now.isoformat()}),
        ),
        max_age_hours=168.0,
        dry_run=True,
        now=now,
    )
    assert result.dry_run is True
    assert result.overall == "PASS"
    assert all(c.verdict == "PASS" for c in result.checks)


def test_missing_expected_digest_is_blocked_not_pass(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "payload-c")
    result = run_release_gate(artifact=artifact, expected_sha256=None, dry_run=True)
    assert result.overall != "PASS"
    assert next(c for c in result.checks if c.name == "artifact_digest").verdict == "blocked"


def test_cli_verify_release_wrong_digest(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "cli-payload")
    rc = main(
        [
            "verify-release",
            "--artifact",
            str(artifact),
            "--expected-sha256",
            "deadbeef" * 8,
            "--dry-run",
            "--json",
        ]
    )
    assert rc == 1
