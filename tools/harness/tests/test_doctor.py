"""Harness report aggregation and static installation checks."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import jsonschema
import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from harness.base import Check, build_report, report_exit_code  # noqa: E402
from harness.cursor_install import install_full  # noqa: E402
from harness.doctor import (  # noqa: E402
    collect_checks,
    cursor_full_check,
    installer_version_check,
    legacy_runtime_home_check,
    runtime_payload_check,
    runtime_version_check,
    skill_link_check,
    version_coherence_checks,
)
from harness.runtime import (  # noqa: E402
    MANIFEST_NAME,
    InstallFailure,
    make_relative_symlink,
    require_payload_present,
    sync_payload,
)


def _schema() -> dict[str, Any]:
    data = json.loads(
        (ROOT / "tools" / "contracts" / "schemas" / "harness-report.schema.json").read_text(encoding="utf-8")
    )
    assert isinstance(data, dict)
    return data


def test_valid_report_matches_schema() -> None:
    report = build_report("grok-build", [Check("native", "B", "pass", "loaded")], package_version="1.2.3")
    jsonschema.validate(report, _schema())
    assert report["outcome"] == "pass"
    assert report_exit_code(report) == 0


def test_failed_required_check_blocks_pass() -> None:
    report = build_report("cursor", [Check("plugin", "A", "fail", "missing")])
    assert report["outcome"] == "fail"
    assert report_exit_code(report) == 1


def test_required_not_run_is_never_pass() -> None:
    report = build_report("cursor", [Check("native", "C", "not_run", "agent unavailable")])
    assert report["outcome"] == "not_run"
    assert report_exit_code(report) == 3  # noqa: PLR2004  # not_run exit code


def test_optional_not_run_does_not_hide_required_pass() -> None:
    report = build_report(
        "grok-build",
        [
            Check("native", "B", "pass", "loaded"),
            Check("optional-ui", "C", "not_run", "not applicable", required=False),
        ],
    )
    assert report["outcome"] == "pass"


def _versioned_repo(root: Path, version: str = "1.2.3") -> None:
    (root / "skills" / "fixture-skill").mkdir(parents=True)
    (root / "skills" / "fixture-skill" / "SKILL.md").write_text("---\nname: fixture-skill\n---\n")
    (root / ".cursor-plugin").mkdir()
    (root / ".cursor-plugin" / "plugin.json").write_text(json.dumps({"version": version}))
    (root / "package.json").write_text(json.dumps({"version": version}))
    (root / "scripts" / "lib").mkdir(parents=True)
    (root / "scripts" / "lib" / "link-skills.sh").write_text(f'VERSION="{version}"\n')


@pytest.mark.parametrize(
    ("case", "expected", "check_id", "detail"),
    [
        ("all", (0, "pass"), "grok-build-skill-links", "1 links resolve to catalog"),
        ("missing-link", (1, "fail"), "codex-skill-links", "not a symlink: {root}/project/.codex/skills/fixture-skill"),
        (
            "duplicate",
            (1, "fail"),
            "opencode-source-collision",
            "duplicate skill ids from config sources: ../skills: fixture-skill",
        ),
        ("absent", (3, "not_run"), "opencode-native-discovery", "opencode binary not on PATH"),
        (
            "unsupported",
            (3, "blocked"),
            "opencode-native-discovery",
            "OpenCode V2 required (V1 config differs); version='1.2.3'",
        ),
        ("invalid-target", (2, None), None, "ERROR: target/source is not a directory: "),
    ],
)
def test_doctor_cli_parity_corpus(
    tmp_path: Path, case: str, expected: tuple[int, str | None], check_id: str | None, detail: str
) -> None:
    exit_code, outcome = expected
    _versioned_repo(tmp_path)
    project = tmp_path / "project"
    home = tmp_path / "home"
    binaries = tmp_path / "bin"
    home.mkdir()
    binaries.mkdir()
    for root in (".codex", ".cursor", ".opencode"):
        skills = project / root / "skills"
        skills.mkdir(parents=True)
        if case != "missing-link" or root != ".codex":
            (skills / "fixture-skill").symlink_to(tmp_path / "skills/fixture-skill")
    if case == "duplicate":
        (project / "opencode.json").write_text('{"skills":["../skills"]}', encoding="utf-8")
    if case == "unsupported":
        stub = binaries / "opencode"
        stub.write_text("#!/bin/sh\n[ \"$1\" = --version ] || exit 1\nprintf '1.2.3\\n'\n", encoding="utf-8")
        stub.chmod(0o700)

    args = ["--source", str(tmp_path), "--target", str(project), "--json"]
    if case in {"absent", "unsupported"}:
        args += ["--harness", "opencode", "--native"]
    if case == "invalid-target":
        args += ["--target", str(tmp_path / "missing")]
    environment = {
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(home / ".config"),
        "PATH": str(binaries),
        "MR_OPENCODE_NATIVE_OPT_IN": "1",
    }
    call = subprocess.run(
        [sys.executable, str(ROOT / "tools/harness/doctor.py"), *args],
        cwd=project,
        env=environment,
        capture_output=True,
        check=False,
        text=True,
        timeout=15,
    )
    assert call.returncode == exit_code, (call.stdout, call.stderr)
    if rust := os.environ.get("MR_TEST_RUST_BIN"):
        native = subprocess.run(
            [rust, "doctor", *args],
            cwd=project,
            env=environment,
            capture_output=True,
            check=False,
            text=True,
            timeout=15,
        )
        assert native.returncode == call.returncode
        assert native.stderr == call.stderr
        if call.stdout:
            assert json.loads(native.stdout) == json.loads(call.stdout)
        else:
            assert native.stdout == ""
    if outcome is None:
        assert call.stdout == ""
        assert call.stderr == f"{detail}{tmp_path / 'missing'} / {tmp_path}\n"
        return
    assert call.stderr == ""
    report = json.loads(call.stdout)
    jsonschema.validate(report, _schema())
    assert report["outcome"] == outcome
    checks = {check["id"]: check for check in report["checks"]}
    assert checks[check_id]["outcome"] == outcome
    assert checks[check_id]["detail"] == detail.format(root=tmp_path)
    if outcome != "pass":
        assert f"{check_id}: {checks[check_id]['detail']}" in report["reasons"]
    else:
        for harness in ("grok-build", "opencode", "codex"):
            assert checks[f"{harness}-skill-links"]["outcome"] == "pass"


def test_version_drift_is_detected(tmp_path: Path) -> None:
    _versioned_repo(tmp_path)
    checks = version_coherence_checks(tmp_path, "1.2.3")
    assert all(check.outcome == "pass" for check in checks)
    (tmp_path / ".cursor-plugin" / "plugin.json").write_text(json.dumps({"version": "1.2.2"}))
    checks = version_coherence_checks(tmp_path, "1.2.3")
    assert any(check.outcome == "fail" and "cursor-plugin" in check.check_id for check in checks)


def _installer(tmp_path: Path, assignment: str) -> None:
    path = tmp_path / "scripts" / "lib" / "link-skills.sh"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(assignment + "\n", encoding="utf-8")


def test_installer_version_accepts_package_json_derivation(tmp_path: Path) -> None:
    derived = 'VERSION="$(python3 -c \'import json; print(json.load(open("$ROOT/package.json"))["version"])\'")'
    _installer(tmp_path, derived)
    check = installer_version_check(tmp_path, "1.2.3")
    assert check.outcome == "pass", check.detail
    assert "derived" in check.detail


def test_installer_version_flags_stale_literal(tmp_path: Path) -> None:
    _installer(tmp_path, 'VERSION="1.2.2"')
    check = installer_version_check(tmp_path, "1.2.3")
    assert check.outcome == "fail"
    assert "1.2.2" in check.detail


def test_installer_version_flags_unrecognized_assignment(tmp_path: Path) -> None:
    _installer(tmp_path, 'VERSION="$(cat VERSION.txt)"')
    check = installer_version_check(tmp_path, "1.2.3")
    assert check.outcome == "fail"
    assert "neither literal" in check.detail


def test_cursor_full_check_accepts_project_and_user_scope(tmp_path: Path) -> None:
    project = tmp_path / "project"
    install_full(ROOT, project)
    assert cursor_full_check(project).outcome == "pass"
    user_home = tmp_path / "home"
    user_home.mkdir()
    sync_payload(ROOT, user_home / ".machineroom", origin="sync")
    install_full(ROOT, user_home / ".cursor", user_scope=True)
    check = cursor_full_check(user_home)
    assert check.outcome == "pass", check.detail
    assert "user scope" in check.detail


def test_cursor_full_check_rejects_missing_generated_hooks(tmp_path: Path) -> None:
    user_home = tmp_path / "home"
    user_home.mkdir()
    sync_payload(ROOT, user_home / ".machineroom", origin="sync")
    install_full(ROOT, user_home / ".cursor", user_scope=True)
    (user_home / ".cursor" / "hooks.json").unlink()
    assert cursor_full_check(user_home).outcome == "fail"


def test_real_checkout_version_coherence_passes() -> None:
    """Regression: the shipped installer must satisfy the doctor that verifies it."""
    checks = version_coherence_checks(ROOT, None)
    assert [check.outcome for check in checks] == ["pass"] * 3, [check.detail for check in checks]


def test_legacy_runtime_home_fails_without_migrating(tmp_path: Path) -> None:
    legacy = tmp_path / ".autoworkspace"
    legacy.mkdir()
    (legacy / "marker").write_text("keep\n", encoding="utf-8")
    check = legacy_runtime_home_check(tmp_path)
    assert check.outcome == "fail"
    assert "migrate_legacy_runtime" in check.detail
    assert legacy.is_dir()
    assert (legacy / "marker").read_text(encoding="utf-8") == "keep\n"


def test_legacy_runtime_home_pass_when_migrated(tmp_path: Path) -> None:
    (tmp_path / ".machineroom").mkdir()
    check = legacy_runtime_home_check(tmp_path)
    assert check.outcome == "pass"


def test_legacy_runtime_home_fails_when_both_exist(tmp_path: Path) -> None:
    (tmp_path / ".machineroom").mkdir()
    (tmp_path / ".autoworkspace").mkdir()
    check = legacy_runtime_home_check(tmp_path)
    assert check.outcome == "fail"
    assert "two runtimes present" in check.detail
    assert "migrate_legacy_runtime" in check.detail


def test_collect_checks_skips_legacy_home_by_default(tmp_path: Path, monkeypatch: Any) -> None:
    _versioned_repo(tmp_path)
    destination = tmp_path / ".cursor" / "skills"
    destination.mkdir(parents=True)
    (destination / "fixture-skill").symlink_to(tmp_path / "skills" / "fixture-skill")
    isolated = tmp_path / "isolated-home"
    isolated.mkdir()
    monkeypatch.setattr(Path, "home", lambda: isolated)
    monkeypatch.delenv("MR_CHECK_HOME_RUNTIME", raising=False)
    checks = collect_checks(tmp_path, "grok-build", "1.2.3")
    assert not any(check.check_id == "legacy-runtime-home" for check in checks)
    runtime_checks = {check.check_id: check for check in checks if check.check_id.startswith("runtime-")}
    assert runtime_checks["runtime-version"].outcome == "not_applicable"
    assert runtime_checks["runtime-payload"].outcome == "not_applicable"
    assert runtime_checks["runtime-version"].required is False


def test_collect_checks_runs_home_when_injected(tmp_path: Path, monkeypatch: Any) -> None:
    _versioned_repo(tmp_path)
    destination = tmp_path / ".cursor" / "skills"
    destination.mkdir(parents=True)
    (destination / "fixture-skill").symlink_to(tmp_path / "skills" / "fixture-skill")
    home = tmp_path / "fake-home"
    home.mkdir()
    (home / ".machineroom").mkdir()
    monkeypatch.delenv("MR_CHECK_HOME_RUNTIME", raising=False)
    checks = collect_checks(tmp_path, "grok-build", "1.2.3", home=home)
    home_checks = [check for check in checks if check.check_id == "legacy-runtime-home"]
    assert len(home_checks) == 1
    assert home_checks[0].outcome == "pass"


def test_runtime_version_detects_mismatch(tmp_path: Path) -> None:
    checkout = tmp_path / "checkout"
    home = tmp_path / "home"
    checkout.mkdir()
    (checkout / "package.json").write_text(json.dumps({"version": "9.1.0"}), encoding="utf-8")
    runtime = home / ".machineroom"
    runtime.mkdir(parents=True)
    (runtime / MANIFEST_NAME).write_text(
        json.dumps({"schema_version": 1, "version": "9.0.2", "digest": "abc", "origin": "release:9.0.2"}),
        encoding="utf-8",
    )
    check = runtime_version_check(checkout, home)
    assert check.outcome == "fail"
    assert "9.0.2" in check.detail and "9.1.0" in check.detail


def test_runtime_payload_uses_stable_set_when_versions_diverge(tmp_path: Path) -> None:
    checkout = tmp_path / "checkout"
    home = tmp_path / "home"
    checkout.mkdir()
    (checkout / "package.json").write_text(json.dumps({"version": "9.1.0"}), encoding="utf-8")
    sync_payload(ROOT, home / ".machineroom", origin="sync")
    # Divergent versions: stable set must not require scripts/runtime-sync.sh or structured_failure.
    (home / ".machineroom" / MANIFEST_NAME).write_text(
        json.dumps({"schema_version": 1, "version": "9.0.2", "digest": "x", "origin": "release:9.0.2"}),
        encoding="utf-8",
    )
    (home / ".machineroom" / "scripts" / "runtime-sync.sh").unlink(missing_ok=True)
    (home / ".machineroom" / "tools" / "structured_failure.py").unlink(missing_ok=True)
    assert runtime_payload_check(checkout, home).outcome == "pass"
    (home / ".machineroom" / "tools" / "execution" / "deny_list.py").unlink()
    check = runtime_payload_check(checkout, home)
    assert check.outcome == "fail"
    assert "tools/execution/deny_list.py" in check.detail


def test_runtime_checks_not_applicable_without_runtime(tmp_path: Path) -> None:
    checkout = tmp_path / "checkout"
    home = tmp_path / "home"
    checkout.mkdir()
    home.mkdir()
    (checkout / "package.json").write_text(json.dumps({"version": "9.1.0"}), encoding="utf-8")
    version = runtime_version_check(checkout, home)
    payload = runtime_payload_check(checkout, home)
    assert version.outcome == "not_applicable" and version.required is False
    assert payload.outcome == "not_applicable" and payload.required is False


def test_missing_payload_file_names_relative_path(tmp_path: Path) -> None:
    release = tmp_path / "machineroom-9.1.0"
    sync_payload(ROOT, release, origin="sync")
    (release / "tools" / "structured_failure.py").unlink()
    with pytest.raises(InstallFailure) as caught:
        require_payload_present(release, origin="release:9.1.0")
    assert caught.value.detail == "payload missing file: tools/structured_failure.py (release 9.1.0)"
    assert "traceback" not in caught.value.detail.lower()


def test_skill_links_must_resolve_to_catalog(tmp_path: Path) -> None:
    _versioned_repo(tmp_path)
    destination = tmp_path / ".codex" / "skills"
    destination.mkdir(parents=True)
    (destination / "fixture-skill").symlink_to(tmp_path / "skills" / "fixture-skill")
    check = skill_link_check(tmp_path, "codex")
    assert check.outcome == "pass"
    (destination / "fixture-skill").unlink()
    make_relative_symlink(tmp_path / "skills" / "fixture-skill", destination / "fixture-skill")
    check = skill_link_check(tmp_path, "codex")
    assert check.outcome == "pass"
    assert "relative" in check.detail
    (destination / "fixture-skill").unlink()
    (destination / "fixture-skill").symlink_to("relative-target")
    check = skill_link_check(tmp_path, "codex")
    assert check.outcome == "fail"


def test_codex_level_a_rejects_duplicate_catalog_id(tmp_path: Path) -> None:
    _versioned_repo(tmp_path)
    for relative in (".codex/skills", ".agents/skills"):
        destination = tmp_path / relative
        destination.mkdir(parents=True)
        (destination / "fixture-skill").symlink_to(tmp_path / "skills" / "fixture-skill")
    check = skill_link_check(tmp_path, "codex")
    assert check.outcome == "fail"
    assert check.detail == "duplicate Codex skill ids: fixture-skill"
