#!/usr/bin/env python3
"""sessionStart hook: inject a pointer to the SSOT rule, not a copy of it.

The execution contract lives in `docs/contracts/execution-contract.md`.
`.cursor/rules/machineroom.mdc` is the generated Cursor surface of that source
(alwaysApply). Duplicating its prose here drifted once already, so this hook
emits a short summary bound to the generated rule digest:
`tools/validate/contract_parity.py` recomputes the digest and fails when the
hook and the rule disagree.
"""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

# Hooks run from the installed runtime, whose files are digest-verified: never
# write __pycache__ next to them.
sys.dont_write_bytecode = True

RULE = Path(__file__).resolve().parents[1] / "rules" / "machineroom.mdc"


def rule_digest(path: Path) -> str:
    """SHA-256 of the rule bytes; the only value shared with the validator."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def summary(digest: str) -> str:
    return (
        "Machineroom Cursor contract (SSOT: docs/contracts/execution-contract.md): "
        "Spanish with the operator, technical ids in English. Product mutation only via "
        "tools/execution run_registered; allowed-tools is not authorization. Never call a "
        "skip, missing dependency or not_run a PASS. Routing and phases: repo AGENTS.md. "
        "Skill authoring: fleet docs/STANDARD.md. "
        f"rule_sha256={digest[:16]}"
    )


def main() -> int:
    try:
        digest = rule_digest(RULE)
    except OSError as exc:
        print(
            f"FAIL contract session_start: unreadable rule {RULE}: {exc}",
            file=sys.stderr,
        )
        fallback = "machineroom contract unavailable; read .cursor/rules/machineroom.mdc"
        json.dump({"additional_context": fallback}, sys.stdout)
        sys.stdout.write("\n")
        return 0
    json.dump({"additional_context": summary(digest)}, sys.stdout, ensure_ascii=True)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
