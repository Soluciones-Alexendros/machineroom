"""CI-GATE-001 adapter: evaluate staged needs JSON via tools/validate/ci_gate.evaluate."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

from readiness.adapters.base import AdapterResult
from readiness.evidence.normalize import redact_secrets
from readiness.host_rules import ci_invokes_reusable, is_canon_host, reusable_workflows
from readiness.paths import PathEscapeError, resolve_confined

DEFAULT_CANDIDATES = (
    "reports/ci-gate.json",
    "readiness-evidence/ci-gate.json",
)


def _load_ci_gate_module() -> Any:
    here = Path(__file__).resolve()
    gate_path = here.parents[2] / "validate" / "ci_gate.py"
    spec = importlib.util.spec_from_file_location("readiness_ci_gate_mod", gate_path)
    if spec is None or spec.loader is None:
        raise OSError(f"cannot load ci_gate from {gate_path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


def _parse_doc(data: dict[str, Any]) -> tuple[dict[str, Any], set[str], set[str], bool]:
    needs = data.get("needs")
    if not isinstance(needs, dict):
        raise ValueError("needs must be object")
    required_raw = data.get("required_jobs")
    if required_raw is None:
        raise ValueError("required_jobs missing")
    if isinstance(required_raw, str):
        required = {s for s in required_raw.split() if s}
    elif isinstance(required_raw, list):
        required = {str(s) for s in required_raw if str(s).strip()}
    else:
        raise ValueError("required_jobs must be string or array")
    skips_raw = data.get("allowed_skips", [])
    if isinstance(skips_raw, str):
        allowed = {s for s in skips_raw.split() if s}
    elif isinstance(skips_raw, list):
        allowed = {str(s) for s in skips_raw if str(s).strip()}
    else:
        raise ValueError("allowed_skips must be string or array")
    hold = bool(data.get("hold", False))
    return needs, required, allowed, hold


class CiGateAdapter:
    adapter_id = "ci-gate"
    criterion_id = "CI-GATE-001"
    activated = True
    artifact_globs: tuple[str, ...] = DEFAULT_CANDIDATES

    def artifact_paths(self, root: Path) -> list[Path]:
        found: list[Path] = []
        for rel in self.artifact_globs:
            candidate = root / rel
            if not candidate.exists():
                continue
            try:
                found.append(resolve_confined(candidate, root))
            except PathEscapeError:
                continue
        return found

    def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
        del offline
        paths = self.artifact_paths(root)
        if not paths:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="UNKNOWN",
                reason="ci-gate evidence absent",
                activated=True,
                artifact_present=False,
            )
        path = paths[0]
        try:
            raw = path.read_text(encoding="utf-8", errors="replace")
            data = json.loads(raw)
        except (OSError, json.JSONDecodeError) as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(f"cannot read ci-gate json: {exc}"),
                activated=True,
                artifact_present=True,
            )
        if not isinstance(data, dict):
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason="ci-gate json root must be object",
                activated=True,
                artifact_present=True,
            )
        host_equivalence: str | None = None
        try:
            needs, required, allowed, hold = _parse_doc(data)
            mod = _load_ci_gate_module()
            code, msg = mod.evaluate(needs, required, allowed, hold)
            if code != 0 and "caller-reusable-path" in required and is_canon_host(root):
                reusables = reusable_workflows(root)
                if reusables and ci_invokes_reusable(root):
                    reduced = required - {"caller-reusable-path"}
                    reduced_code, reduced_msg = mod.evaluate(needs, reduced, allowed, hold)
                    if reduced_code == 0:
                        code = 0
                        msg = (
                            "host reusable equivalence: "
                            f"{len(reusables)} reusable workflow(s) invoked from ci.yml"
                        )
                        host_equivalence = "caller-reusable-path"
                    else:
                        msg = reduced_msg
        except (ValueError, OSError) as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(str(exc)),
                activated=True,
                artifact_present=True,
                evidence={"path": str(path.relative_to(root.resolve()))},
            )
        rel = str(path.relative_to(root.resolve()))
        evidence = {
            "path": rel,
            "exit_code": code,
            "message": redact_secrets(msg),
            "required_count": len(required),
        }
        if host_equivalence is not None:
            evidence["host_equivalence"] = host_equivalence
        if code == 0:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="PASS",
                reason="ci-gate evaluate OK",
                activated=True,
                artifact_present=True,
                evidence=evidence,
            )
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status="FAIL",
            reason=redact_secrets(msg),
            activated=True,
            artifact_present=True,
            evidence=evidence,
        )
