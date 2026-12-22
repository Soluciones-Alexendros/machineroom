"""Tests for F6.2 release gate (dry-run and --install real artifact path)."""

from __future__ import annotations

import base64
import json
import tarfile
import zipfile
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
from readiness import release_gate
from readiness.cli import main
from readiness.release_gate import run_release_gate, sha256_file


def _write(path: Path, text: str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def _write_release_workflow(repo: Path) -> None:
    wf = repo / ".github/workflows"
    wf.mkdir(parents=True, exist_ok=True)
    (wf / "release.yml").write_text(
        "jobs:\n  provenance:\n    steps:\n      - run: cosign sign-blob\n      - run: sha256sum -c SHA256SUMS\n",
        encoding="utf-8",
    )


def _minimal_sigstore(digest: str) -> dict[str, object]:
    return {
        "base64Signature": "dGVzdA==",
        "cert": "cert-material",
        "digest": digest,
    }


def _make_tar_gz(path: Path, inner_name: str = "README.txt", content: str = "hello") -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(path, "w:gz") as archive:
        data = content.encode("utf-8")
        info = tarfile.TarInfo(name=inner_name)
        info.size = len(data)
        archive.addfile(info, fileobj=__import__("io").BytesIO(data))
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
    assert all(c.verdict == "PASS" for c in result.checks if c.verdict != "not_applicable")


def test_missing_expected_digest_is_blocked_not_pass(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "payload-c")
    result = run_release_gate(artifact=artifact, expected_sha256=None, dry_run=True)
    assert result.overall != "PASS"
    assert next(c for c in result.checks if c.name == "artifact_digest").verdict == "blocked"


def test_install_mode_missing_sbom_fails(tmp_path: Path) -> None:
    artifact = _make_tar_gz(tmp_path / "pkg.tar.gz")
    digest = sha256_file(artifact)
    result = run_release_gate(
        artifact=artifact,
        expected_sha256=digest,
        dry_run=False,
    )
    assert result.overall == "FAIL"
    assert next(c for c in result.checks if c.name == "sbom").verdict == "FAIL"


def test_install_mode_missing_sig_when_repo_signs_fails(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    _write_release_workflow(repo)
    artifact = _make_tar_gz(tmp_path / "pkg.tar.gz")
    digest = sha256_file(artifact)
    sbom = _write(
        tmp_path / "sbom.json",
        json.dumps({"bomFormat": "CycloneDX", "specVersion": "1.5", "components": []}),
    )
    result = run_release_gate(
        artifact=artifact,
        expected_sha256=digest,
        sbom=sbom,
        dry_run=False,
        repo=repo,
    )
    assert result.overall == "FAIL"
    assert next(c for c in result.checks if c.name == "signature").verdict == "FAIL"


def test_install_mode_bad_sigstore_bundle_fails(tmp_path: Path) -> None:
    artifact = _make_tar_gz(tmp_path / "pkg.tar.gz")
    digest = sha256_file(artifact)
    bundle = _write(tmp_path / "pkg.tar.gz.sigstore.json", json.dumps({"foo": "bar"}))
    sbom = _write(
        tmp_path / "sbom.json",
        json.dumps({"bomFormat": "CycloneDX", "specVersion": "1.5", "components": []}),
    )
    result = run_release_gate(
        artifact=artifact,
        expected_sha256=digest,
        sbom=sbom,
        sigstore_bundle=bundle,
        dry_run=False,
    )
    assert result.overall == "FAIL"
    assert next(c for c in result.checks if c.name == "signature").verdict == "FAIL"


def test_install_mode_happy_path_tar_extract(tmp_path: Path) -> None:
    artifact = _make_tar_gz(tmp_path / "release" / "machineroom-1.0.0.tar.gz")
    digest = sha256_file(artifact)
    bundle_path = artifact.parent / f"{artifact.name}.sigstore.json"
    _write(bundle_path, json.dumps(_minimal_sigstore(digest)))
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
            json.dumps({"valid": True, "scores": {"R": 1.0}, "blocking_failures": []}),
        ),
        evidence_json=_write(
            tmp_path / "evidence.json",
            json.dumps({"observed_at": now.isoformat()}),
        ),
        dry_run=False,
        now=now,
    )
    assert result.dry_run is False
    assert result.overall == "PASS"
    smoke = next(c for c in result.checks if c.name == "smoke_install")
    assert smoke.verdict == "PASS"


def test_install_mode_sha256sums_sidecar_for_signed_repo(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    _write_release_workflow(repo)
    artifact = _make_tar_gz(tmp_path / "assets" / "machineroom-1.0.0.tar.gz")
    digest = sha256_file(artifact)
    _write(
        artifact.parent / f"{artifact.name}.sigstore.json",
        json.dumps(_minimal_sigstore(digest)),
    )
    _write(artifact.parent / "SHA256SUMS", f"{digest}  {artifact.name}\n")
    sbom = _write(
        tmp_path / "sbom.json",
        json.dumps({"bomFormat": "CycloneDX", "specVersion": "1.5", "components": []}),
    )
    now = datetime.now(UTC)
    result = run_release_gate(
        artifact=artifact,
        expected_sha256=digest,
        sbom=sbom,
        repo=repo,
        readiness_json=_write(
            tmp_path / "readiness.json",
            json.dumps({"valid": True, "scores": {"R": 1.0}, "blocking_failures": []}),
        ),
        evidence_json=_write(
            tmp_path / "evidence.json",
            json.dumps({"observed_at": now.isoformat()}),
        ),
        dry_run=False,
        now=now,
    )
    assert result.overall == "PASS"
    assert next(c for c in result.checks if c.name == "provenance_checksums").verdict == "PASS"


def test_cli_verify_release_wrong_digest(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "pkg.bin", "cli-payload")
    rc = main(
        [
            "verify-release",
            "--artifact",
            str(artifact),
            "--expected-sha256",
            "deadbeef" * 8,
            "--json",
        ]
    )
    assert rc == 1


def test_cli_verify_release_install_requires_sbom(tmp_path: Path) -> None:
    artifact = _make_tar_gz(tmp_path / "pkg.tar.gz")
    digest = sha256_file(artifact)
    rc = main(
        [
            "verify-release",
            "--artifact",
            str(artifact),
            "--expected-sha256",
            digest,
            "--install",
            "--json",
        ]
    )
    assert rc == 1


def _cosign_v3_bundle(digest: str) -> dict[str, object]:
    """Forma que escribe `cosign sign-blob --bundle` desde la v3 (sigstore bundle v0.3)."""
    return {
        "mediaType": "application/vnd.dev.sigstore.bundle.v0.3+json",
        "verificationMaterial": {"certificate": {"rawBytes": "Y2VydA=="}},
        "messageSignature": {
            "messageDigest": {
                "algorithm": "SHA2_256",
                "digest": base64.b64encode(bytes.fromhex(digest)).decode("ascii"),
            },
            "signature": "c2ln",
        },
    }


def test_cosign_v3_bundle_is_recognized_and_bound_to_the_artifact(tmp_path: Path) -> None:
    artifact = _write(tmp_path / "a.tar.gz", "x")
    bundle = tmp_path / "a.tar.gz.sigstore.json"

    def verdict(document: object) -> str:
        bundle.write_text(json.dumps(document), encoding="utf-8")
        return release_gate.verify_sigstore_bundle(artifact, bundle, required=True).verdict

    assert verdict(_cosign_v3_bundle(sha256_file(artifact))) == "PASS"
    assert verdict(_cosign_v3_bundle("0" * 64)) == "FAIL"
    unreadable = _cosign_v3_bundle(sha256_file(artifact))
    unreadable["messageSignature"] = {"signature": "x", "messageDigest": {"digest": "***"}}
    assert verdict(unreadable) == "FAIL"
    assert verdict({"mediaType": "x", "messageSignature": {}}) == "FAIL"
    assert verdict({"mediaType": "x", "signature": "y"}) == "PASS"


@pytest.mark.parametrize(
    ("line", "verdict"),
    [
        ("{d}  mi paquete.bin", "PASS"),
        ("{d} *mi paquete.bin", "PASS"),
        ("{d}  ./mi paquete.bin", "PASS"),
        ("{d}  otro.bin", "FAIL"),
        ("{d}", "FAIL"),
        ("# {d}  mi paquete.bin", "FAIL"),
        ("zz  mi paquete.bin", "FAIL"),
    ],
)
def test_sha256sums_line_forms(tmp_path: Path, line: str, verdict: str) -> None:
    artifact = _write(tmp_path / "mi paquete.bin", "x")
    sums = _write(tmp_path / "SHA256SUMS", line.format(d=sha256_file(artifact)) + "\n")
    assert release_gate.verify_sha256sums_sidecar(artifact, sums, required=True).verdict == verdict


def test_missing_artifact_with_its_sidecars_present_fails(tmp_path: Path) -> None:
    _write(tmp_path / "a.zip.sigstore.json", "{}")
    _write(tmp_path / "SHA256SUMS", "")
    result = run_release_gate(artifact=tmp_path / "a.zip", dry_run=False)
    assert result.overall == "FAIL"
    failed = {check.name for check in result.checks if "missing" in check.detail or "extract failed" in check.detail}
    assert failed >= {"artifact_digest", "signature", "provenance_checksums", "smoke_install"}


@pytest.mark.parametrize(
    ("document", "verdict"),
    [
        (None, "FAIL"),
        ("{", "FAIL"),
        ("[]", "FAIL"),
        ("{}", "blocked"),
        ('{"bomFormat": "CycloneDX"}', "PASS"),
        ('{"spdxVersion": "SPDX-2.3"}', "PASS"),
    ],
)
def test_sbom_documents(tmp_path: Path, document: str | None, verdict: str) -> None:
    path = tmp_path / "sbom.json"
    if document is not None:
        path.write_text(document, encoding="utf-8")
    assert release_gate.verify_sbom(path, required=True).verdict == verdict


@pytest.mark.parametrize(
    ("document", "verdict"),
    [
        (None, "FAIL"),
        ("{", "FAIL"),
        ('{"valid": false}', "FAIL"),
        ('{"valid": true, "blocking_failures": 2}', "FAIL"),
        ('{"valid": true}', "PASS"),
    ],
)
def test_dod_documents(tmp_path: Path, document: str | None, verdict: str) -> None:
    path = tmp_path / "readiness.json"
    if document is not None:
        path.write_text(document, encoding="utf-8")
    assert release_gate.verify_dod_scores(path).verdict == verdict


@pytest.mark.parametrize(
    ("document", "verdict"),
    [
        (None, "FAIL"),
        ("{", "FAIL"),
        ("{}", "blocked"),
        ('{"timestamp": "ayer"}', "FAIL"),
        ('{"timestamp": "2026-01-01T12:00:00Z"}', "PASS"),
        ('{"timestamp": "2026-01-01T12:00:00"}', "PASS"),
        ('{"timestamp": "2026-01-03T00:00:00Z"}', "blocked"),
        ('{"timestamp": "2025-12-31T00:00:00Z"}', "FAIL"),
    ],
)
def test_evidence_freshness(tmp_path: Path, document: str | None, verdict: str) -> None:
    path = tmp_path / "evidence.json"
    if document is not None:
        path.write_text(document, encoding="utf-8")
    now = datetime(2026, 1, 2, tzinfo=UTC)
    assert release_gate.verify_evidence_ttl(path, max_age=timedelta(hours=24), now=now).verdict == verdict


def test_smoke_extract_formats(tmp_path: Path) -> None:
    plain = _write(tmp_path / "x.txt", "x")
    with tarfile.open(tmp_path / "a.tar", "w") as archive:
        archive.add(plain, "x.txt")
    with zipfile.ZipFile(tmp_path / "a.zip", "w") as archive_zip:
        archive_zip.write(plain, "x.txt")
    with tarfile.open(tmp_path / "vacio.tar", "w"):
        pass
    with tarfile.open(tmp_path / "escapa.tar", "w") as archive:
        archive.add(plain, "../fuera.txt")
    verdicts = {
        name: release_gate.smoke_extract_install(tmp_path / name).verdict
        for name in ("a.tar", "a.zip", "vacio.tar", "escapa.tar", "x.txt")
    }
    assert verdicts == {
        "a.tar": "PASS",
        "a.zip": "PASS",
        "vacio.tar": "FAIL",
        "escapa.tar": "FAIL",
        "x.txt": "not_applicable",
    }


def test_repo_patterns_need_a_release_workflow(tmp_path: Path) -> None:
    for probe in (release_gate.repo_signs_releases, release_gate.repo_uses_sha256sums):
        assert not probe(None)
        assert not probe(tmp_path)
    _write_release_workflow(tmp_path)
    for probe in (release_gate.repo_signs_releases, release_gate.repo_uses_sha256sums):
        assert probe(tmp_path)


def test_aggregate_never_promotes() -> None:
    def overall(*verdicts: release_gate.GateVerdict) -> str:
        return release_gate._aggregate([release_gate.CheckResult("x", verdict) for verdict in verdicts])

    assert overall() == "not_applicable"
    assert overall("PASS", "not_applicable") == "PASS"
    assert overall("PASS", "not_run") == "not_run"
    assert overall("not_run", "blocked") == "blocked"
    assert overall("blocked", "FAIL") == "FAIL"
