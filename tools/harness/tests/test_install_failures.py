"""Install/update failures name component, function and detail (plan-testing).

The full Cursor component installer was retired in M11 (#170); its conflict,
rollback and post-link validation behaviors are covered by
``runtime/tests/harness_install.rs``. The machine-runtime failure contract is
still owned by ``harness.runtime`` (retained until M12).
"""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from harness.runtime import (  # noqa: E402
    InstallFailure,
    require_runtime,
    sync_payload,
    write_user_hooks_config,
)


def _minimal_source(tmp_path: Path) -> Path:
    """Checkout-shaped tree missing package.json (sync must name that component)."""
    src = tmp_path / "src"
    (src / "skills" / "fixture").mkdir(parents=True)
    (src / "skills" / "fixture" / "SKILL.md").write_text("---\nname: fixture\n---\n")
    for relative in (
        ".cursor/agents",
        ".cursor/hooks",
        ".cursor/rules",
        "extensions/machineroom",
    ):
        (src / relative).mkdir(parents=True)
    (src / ".cursor" / "hooks.json").write_text(
        '{"version":1,"hooks":{"sessionStart":[{"command":"mr hook session-start --protocol cursor"}]}}\n'
    )
    (src / "extensions" / "machineroom" / "index.ts").write_text("export {}\n")
    # deliberately no package.json
    return src


def test_sync_missing_package_json_names_component(tmp_path: Path) -> None:
    src = _minimal_source(tmp_path)
    dest = tmp_path / "home" / ".machineroom"
    dest.parent.mkdir()
    with pytest.raises(InstallFailure) as caught:
        sync_payload(src, dest, origin="sync")
    failure = caught.value
    assert failure.component == "package.json"
    assert failure.function == "sync_payload"
    assert "missing" in failure.detail.lower() or "package.json" in failure.detail
    assert failure.to_dict() == {
        "component": "package.json",
        "function": "sync_payload",
        "detail": failure.detail,
    }


def test_require_runtime_missing_names_component(tmp_path: Path) -> None:
    home = tmp_path / "home"
    home.mkdir()
    with pytest.raises(InstallFailure) as caught:
        require_runtime(home)
    assert caught.value.component == "runtime"
    assert caught.value.function == "require_runtime"


def test_write_user_hooks_invalid_json_names_function(tmp_path: Path) -> None:
    runtime = tmp_path / ".machineroom"
    (runtime / ".cursor").mkdir(parents=True)
    (runtime / ".cursor" / "hooks.json").write_text("{not-json", encoding="utf-8")
    with pytest.raises(InstallFailure) as caught:
        write_user_hooks_config(runtime)
    assert caught.value.component == "hooks.json"
    assert caught.value.function == "write_user_hooks_config"
