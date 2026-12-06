"""Fase 3: apt/snap/Flatpak status vocabulary and coverage."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import pytest

SCRIPTS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, SCRIPTS)

import vulns_check  # noqa: E402


def test_apt_not_installed() -> None:
    result = vulns_check.check_apt(which_fn=lambda _c: None)
    assert result["status"] == "not_installed"


def test_apt_zero_results() -> None:
    result = vulns_check.check_apt(
        which_fn=lambda _c: "/usr/bin/apt",
        runner=lambda _cmd, _t: (0, ""),
    )
    assert result["status"] == "zero"
    assert result["upgradable"] == 0
    assert result["security"] == 0


def test_apt_ok_with_findings() -> None:
    result = vulns_check.check_apt(
        which_fn=lambda _c: "/usr/bin/apt",
        runner=lambda _cmd, _t: (0, "pkg1/noble-security 1.0\npkg2/noble 2.0\n"),
    )
    assert result["status"] == "ok"
    assert result["upgradable"] == 2
    assert result["security"] == 1


def test_apt_failed_nonzero_empty() -> None:
    """Audit case: binary present, process returns (1, '') → failed, never ok."""
    result = vulns_check.check_apt(
        which_fn=lambda _c: "/usr/bin/apt",
        runner=lambda _cmd, _t: (1, ""),
    )
    assert result["status"] == "failed"
    assert result["code"] == 1


def test_apt_stale_when_offline() -> None:
    result = vulns_check.check_apt(
        which_fn=lambda _c: "/usr/bin/apt",
        runner=lambda _cmd, _t: (0, "pkg/security\n"),
        stale=True,
    )
    assert result["status"] == "stale"


def test_snap_four_situations() -> None:
    assert vulns_check.check_snap(which_fn=lambda _c: None)["status"] == "not_installed"
    assert (
        vulns_check.check_snap(
            which_fn=lambda _c: "/usr/bin/snap",
            runner=lambda _cmd, _t: (0, ""),
        )["status"]
        == "zero"
    )
    assert (
        vulns_check.check_snap(
            which_fn=lambda _c: "/usr/bin/snap",
            runner=lambda _cmd, _t: (0, "Name  Version\ncore  1.0\n"),
        )["status"]
        == "ok"
    )
    assert (
        vulns_check.check_snap(
            which_fn=lambda _c: "/usr/bin/snap",
            runner=lambda _cmd, _t: (1, ""),
        )["status"]
        == "failed"
    )


def test_flatpak_four_situations() -> None:
    assert vulns_check.check_flatpak(which_fn=lambda _c: None)["status"] == "not_installed"
    assert (
        vulns_check.check_flatpak(
            which_fn=lambda _c: "/usr/bin/flatpak",
            runner=lambda _cmd, _t: (0, ""),
        )["status"]
        == "zero"
    )
    assert (
        vulns_check.check_flatpak(
            which_fn=lambda _c: "/usr/bin/flatpak",
            runner=lambda _cmd, _t: (0, "app1\napp2\n"),
        )["status"]
        == "ok"
    )
    assert (
        vulns_check.check_flatpak(
            which_fn=lambda _c: "/usr/bin/flatpak",
            runner=lambda _cmd, _t: (1, ""),
        )["status"]
        == "failed"
    )


def test_coverage_insufficient_when_all_fail() -> None:
    sources = {
        "apt": {"status": "failed"},
        "snap": {"status": "failed"},
        "flatpak": {"status": "not_installed"},
    }
    coverage = vulns_check.coverage_summary(sources)
    assert coverage["insufficient"] is True
    assert coverage["level"] == "insufficient"


def test_coverage_insufficient_when_none_installed() -> None:
    sources = {
        "apt": {"status": "not_installed"},
        "snap": {"status": "not_installed"},
        "flatpak": {"status": "not_installed"},
    }
    coverage = vulns_check.coverage_summary(sources)
    assert coverage["insufficient"] is True


def test_coverage_adequate_when_all_respond() -> None:
    sources = {
        "apt": {"status": "zero"},
        "snap": {"status": "ok", "pending": 1},
        "flatpak": {"status": "zero"},
    }
    coverage = vulns_check.coverage_summary(sources)
    assert coverage["insufficient"] is False
    assert coverage["level"] == "adequate"


def test_main_json_includes_coverage(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    out = tmp_path / "vulns.json"
    monkeypatch.setattr(vulns_check, "has_network", lambda: True)
    monkeypatch.setattr(
        vulns_check,
        "check_apt",
        lambda **_k: {"status": "failed", "reason": "apt query failed", "code": 1},
    )
    monkeypatch.setattr(
        vulns_check,
        "check_snap",
        lambda **_k: {"status": "failed", "reason": "snap query failed", "code": 1},
    )
    monkeypatch.setattr(
        vulns_check,
        "check_flatpak",
        lambda **_k: {"status": "failed", "reason": "flatpak query failed", "code": 1},
    )
    rc = vulns_check.main(["--json", str(out)])
    assert rc == 0
    data = json.loads(out.read_text(encoding="utf-8"))
    assert data["summary"]["coverage"]["insufficient"] is True
    assert data["summary"]["coverage"]["level"] == "insufficient"
