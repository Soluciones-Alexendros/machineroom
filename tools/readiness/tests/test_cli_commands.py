"""Códigos de salida y salidas de `readiness.cli`, orden por orden."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness import cli  # noqa: E402

SECRET = "ghp_" + "a" * 36


def outcome(valid: bool = True, blocking: int = 0) -> SimpleNamespace:
    return SimpleNamespace(valid=valid, blocking_failures=blocking, pending=0, scores={"R": 100.0})


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    path = tmp_path / "repo"
    path.mkdir()
    return path


def fake(monkeypatch: pytest.MonkeyPatch, evaluation: Any, evidence: dict[str, Any] | None = None) -> None:
    monkeypatch.setattr(cli, "run_adapters", lambda *_a, **_k: [])
    monkeypatch.setattr(cli, "evaluate_repo", lambda *_a, **_k: ({}, evidence or {}, {"valid": True}, evaluation))


@pytest.mark.parametrize(("evaluation", "code"), [(outcome(), 0), (outcome(blocking=1), 1), (outcome(valid=False), 3)])
def test_audit_and_readiness_exit_codes(
    repo: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, evaluation: Any, code: int
) -> None:
    fake(monkeypatch, evaluation)
    out = tmp_path / "out"
    assert cli.main(["audit", "--repo", str(repo), "--offline", "--out", str(out)]) == code
    assert cli.main(["readiness", "--repo", str(repo), "--evidence", str(out)]) == code


def test_a_detected_secret_is_not_written(
    repo: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    fake(monkeypatch, outcome(), {"token": SECRET})
    out = tmp_path / "out"
    assert cli.main(["audit", "--repo", str(repo), "--offline", "--out", str(out)]) == 3
    assert not out.exists()
    captured = capsys.readouterr()
    assert "secret leaked into evidence.json" in captured.err
    assert SECRET not in captured.out + captured.err


def test_audit_usage_errors(repo: Path, tmp_path: Path) -> None:
    out = str(tmp_path / "out")
    assert cli.main(["audit", "--repo", str(repo), "--out", out]) == 2
    assert cli.main(["audit", "--repo", str(tmp_path / "no"), "--offline", "--out", out]) == 2


def test_readiness_rejects_evidence_it_cannot_trust(
    repo: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    argv = ["readiness", "--repo", str(repo), "--evidence", str(tmp_path)]
    evidence = tmp_path / "evidence.json"
    for content in (b"{", b"\xff", json.dumps({"x": SECRET}).encode()):
        evidence.write_bytes(content)
        assert cli.main(argv) == 3
    evidence.write_text("{}", encoding="utf-8")

    def broken(*_args: object, **_kwargs: object) -> None:
        raise RuntimeError("roto")

    monkeypatch.setattr(cli, "run_adapters", broken)
    assert cli.main(argv) == 3
    assert "cannot verify evidence: roto" in capsys.readouterr().err
    fake(monkeypatch, outcome())
    assert cli.main([*argv, "--json"]) == 0
    assert json.loads(capsys.readouterr().out) == {"valid": True}
    assert cli.main(["readiness", "--repo", str(tmp_path / "no"), "--evidence", str(tmp_path)]) == 2


def test_roadmap_writes_its_bundle_from_real_findings(
    repo: Path, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    evidence = tmp_path / "evidence"
    evidence.mkdir()
    argv = ["roadmap", "--repo", str(repo), "--evidence", str(evidence)]
    assert cli.main(["roadmap", "--repo", str(tmp_path / "no"), "--evidence", str(evidence)]) == 2
    assert cli.main([*argv[:-1], str(tmp_path / "no")]) == 3
    assert cli.main(argv) == 3
    readiness = {
        "commit_sha": "abc",
        "by_criterion": {
            "CI-GATE-001": {"status": "FAIL", "blocking": True, "reason": "rojo"},
            "SBOM-001": {"status": "PASS"},
        },
    }
    (evidence / "readiness.json").write_text(json.dumps(readiness), encoding="utf-8")
    out = tmp_path / "out"
    capsys.readouterr()
    assert cli.main([*argv, "--out", str(out)]) == 0
    assert capsys.readouterr().out == (out / "roadmap.md").read_text(encoding="utf-8")
    findings = json.loads((out / "findings.json").read_text(encoding="utf-8"))["findings"]
    assert [(item["criterion_id"], item["severity"], item["summary"]) for item in findings] == [
        ("CI-GATE-001", "R0", "rojo")
    ]
    assert cli.main([*argv, "--json"]) == 0
    assert isinstance(json.loads(capsys.readouterr().out), dict)
    assert cli.main([*argv, "--out", str(repo / "dentro")]) == 2


def test_roadmap_findings_file(repo: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "evidence.json").write_text("{}", encoding="utf-8")
    argv = ["roadmap", "--repo", str(repo), "--evidence", str(tmp_path)]
    path = tmp_path / "findings.json"
    for content, code in (("{", 3), ('{"x": 1}', 2), ("[]", 0), ('{"findings": []}', 0)):
        path.write_text(content, encoding="utf-8")
        assert cli.main(argv) == code

    def bundle(**_kwargs: object) -> SimpleNamespace:
        return SimpleNamespace(roadmap={"x": SECRET}, report={}, proposals=[])

    monkeypatch.setattr(cli, "generate_roadmap_bundle", bundle)
    assert cli.main(argv) == 3

    def broken(**_kwargs: object) -> None:
        raise ValueError("roto")

    monkeypatch.setattr(cli, "generate_roadmap_bundle", broken)
    assert cli.main(argv) == 3


def test_verify_release_reports_blocked_as_not_pass(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    artifact = tmp_path / "a.bin"
    artifact.write_text("x", encoding="utf-8")
    assert cli.main(["verify-release", "--artifact", str(artifact)]) == 3
    assert "artifact_digest: blocked" in capsys.readouterr().out
    assert cli.main(["verify-release", "--artifact", str(tmp_path / "no"), "--json"]) == 1
    assert json.loads(capsys.readouterr().out)["overall"] == "FAIL"
