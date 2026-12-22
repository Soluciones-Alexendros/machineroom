"""Release gate checks (F6.2): digest, SBOM, optional signature, DoD scores, evidence TTL.

Dry-run (default) documents intent without requiring full release inputs.
``--install`` mode validates a real artifact (SBOM required; smoke extract in tmpdir only).

UNKNOWN / skip / missing evidence never map to PASS.
"""

from __future__ import annotations

import base64
import binascii
import hashlib
import json
import shutil
import tarfile
import tempfile
import zipfile
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any, Literal

GateVerdict = Literal["PASS", "FAIL", "blocked", "not_run", "not_applicable"]


@dataclass
class CheckResult:
    name: str
    verdict: GateVerdict
    detail: str = ""


@dataclass
class ReleaseGateResult:
    dry_run: bool
    overall: GateVerdict
    checks: list[CheckResult] = field(default_factory=list)
    reasons: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "dry_run": self.dry_run,
            "overall": self.overall,
            "checks": [{"name": c.name, "verdict": c.verdict, "detail": c.detail} for c in self.checks],
            "reasons": list(self.reasons),
        }


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _parse_iso(ts: str) -> datetime | None:
    text = ts.strip()
    if text.endswith("Z"):
        text = text[:-1] + "+00:00"
    try:
        dt = datetime.fromisoformat(text)
    except ValueError:
        return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _load_json(path: Path) -> dict[str, Any] | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return data if isinstance(data, dict) else None


def repo_signs_releases(repo: Path | None) -> bool:
    """True when the repo ships cosign sign-blob bundles on release (machineroom pattern)."""
    if repo is None or not repo.is_dir():
        return False
    workflow = repo / ".github/workflows/release.yml"
    if not workflow.is_file():
        return False
    text = workflow.read_text(encoding="utf-8", errors="replace")
    return "cosign" in text and "sign-blob" in text


def repo_uses_sha256sums(repo: Path | None) -> bool:
    if repo is None or not repo.is_dir():
        return False
    workflow = repo / ".github/workflows/release.yml"
    if not workflow.is_file():
        return False
    text = workflow.read_text(encoding="utf-8", errors="replace")
    return "SHA256SUMS" in text and "sha256sum -c" in text


def default_sigstore_bundle(artifact: Path) -> Path:
    return artifact.parent / f"{artifact.name}.sigstore.json"


def default_sha256sums(artifact: Path) -> Path:
    return artifact.parent / "SHA256SUMS"


def _sigstore_bundle_has_signature_material(bundle: dict[str, Any]) -> bool:
    if bundle.get("base64Signature") and (bundle.get("cert") or bundle.get("chain")):
        return True
    if bundle.get("mediaType") and bundle.get("signature"):
        return True
    # `message` es la forma antigua; cosign v3 escribe `messageSignature` (bundle v0.3).
    for key in ("messageSignature", "message"):
        message = bundle.get(key)
        if isinstance(message, dict) and message.get("signature"):
            return True
    return False


def _sigstore_bundle_digest(bundle: dict[str, Any]) -> str | None:
    """SHA-256 (hex) que el bundle dice haber firmado, si lo declara."""
    claimed = bundle.get("digest") or bundle.get("artifact_digest")
    if isinstance(claimed, str):
        return claimed.lower().removeprefix("sha256:")
    message = bundle.get("messageSignature")
    signed = message.get("messageDigest") if isinstance(message, dict) else None
    encoded = signed.get("digest") if isinstance(signed, dict) else None
    if not isinstance(encoded, str):
        return None
    try:
        return base64.b64decode(encoded, validate=True).hex()
    except binascii.Error:
        return encoded


def verify_sigstore_bundle(
    artifact: Path,
    bundle_path: Path | None,
    *,
    required: bool,
) -> CheckResult:
    if bundle_path is None:
        if required:
            return CheckResult(
                "signature",
                "FAIL",
                "repo release workflow signs artifacts; --sigstore-bundle or sidecar .sigstore.json required",
            )
        return CheckResult("signature", "not_applicable", "no sigstore bundle path (optional)")
    if not artifact.is_file():
        return CheckResult("signature", "FAIL", f"artifact missing: {artifact}")
    if not bundle_path.is_file():
        return CheckResult("signature", "FAIL", f"sigstore bundle missing: {bundle_path}")
    data = _load_json(bundle_path)
    if data is None:
        return CheckResult("signature", "FAIL", f"sigstore bundle not valid JSON: {bundle_path}")
    if not _sigstore_bundle_has_signature_material(data):
        return CheckResult(
            "signature",
            "FAIL",
            "sigstore bundle JSON lacks cosign signature material (not PASS)",
        )
    digest = sha256_file(artifact)
    claimed = _sigstore_bundle_digest(data)
    if claimed is not None and claimed != digest:
        return CheckResult(
            "signature",
            "FAIL",
            f"bundle digest claim mismatch: bundle={claimed} artifact={digest}",
        )
    return CheckResult("signature", "PASS", f"sigstore bundle present for sha256={digest}")


def _parse_sha256sums_line(line: str) -> tuple[str, str] | None:
    stripped = line.strip()
    if not stripped or stripped.startswith("#"):
        return None
    digest, _, name = stripped.partition(" ")
    # `sha256sum -b` marca el nombre con un asterisco; el nombre puede llevar espacios.
    name = name.strip().removeprefix("*")
    if not name:
        return None
    if len(digest) != 64 or not all(c in "0123456789abcdefABCDEF" for c in digest):
        return None
    return digest.lower(), name


def verify_sha256sums_sidecar(
    artifact: Path,
    sums_path: Path | None,
    *,
    required: bool,
) -> CheckResult:
    if sums_path is None:
        if required:
            return CheckResult("provenance_checksums", "FAIL", "SHA256SUMS sidecar required for this repo pattern")
        return CheckResult("provenance_checksums", "not_applicable", "no SHA256SUMS path provided")
    if not artifact.is_file():
        return CheckResult("provenance_checksums", "FAIL", f"artifact missing: {artifact}")
    if not sums_path.is_file():
        return CheckResult("provenance_checksums", "FAIL", f"SHA256SUMS missing: {sums_path}")
    digest = sha256_file(artifact)
    names = {artifact.name, f"./{artifact.name}", artifact.resolve().name}
    matched = False
    for line in sums_path.read_text(encoding="utf-8", errors="replace").splitlines():
        parsed = _parse_sha256sums_line(line)
        if parsed is None:
            continue
        file_digest, file_name = parsed
        if file_name in names and file_digest == digest.lower():
            matched = True
            break
    if not matched:
        return CheckResult(
            "provenance_checksums",
            "FAIL",
            f"artifact {artifact.name} not listed in SHA256SUMS with matching digest {digest}",
        )
    return CheckResult("provenance_checksums", "PASS", f"SHA256SUMS lists sha256={digest}")


def verify_artifact_digest(
    artifact: Path,
    *,
    expected_sha256: str | None,
    release_mode: bool,
) -> CheckResult:
    if not artifact.is_file():
        return CheckResult("artifact_digest", "FAIL", f"artifact missing: {artifact}")
    digest = sha256_file(artifact)
    if not expected_sha256:
        if release_mode:
            return CheckResult(
                "artifact_digest",
                "FAIL",
                f"--install requires --expected-sha256 (artifact sha256={digest})",
            )
        return CheckResult(
            "artifact_digest",
            "blocked",
            f"artifact present sha256={digest}; expected digest not provided (dry-run cannot PASS)",
        )
    expected = expected_sha256.lower().removeprefix("sha256:")
    if digest.lower() != expected.lower():
        return CheckResult(
            "artifact_digest",
            "FAIL",
            f"digest mismatch: got={digest} expected={expected}",
        )
    return CheckResult("artifact_digest", "PASS", f"sha256={digest}")


def verify_sbom(sbom_path: Path | None, *, required: bool) -> CheckResult:
    if sbom_path is None:
        if required:
            return CheckResult("sbom", "FAIL", "--install requires --sbom (CycloneDX/SPDX JSON)")
        return CheckResult(
            "sbom",
            "not_applicable",
            "no --sbom path given (optional check skipped; not a PASS)",
        )
    if not sbom_path.is_file():
        return CheckResult("sbom", "FAIL", f"SBOM missing: {sbom_path}")
    data = _load_json(sbom_path)
    if data is None:
        return CheckResult("sbom", "FAIL", f"SBOM not valid JSON: {sbom_path}")
    bom_format = str(data.get("bomFormat") or "")
    spec = str(data.get("specVersion") or data.get("spdxVersion") or "")
    if bom_format.upper() == "CYCLONEDX" or spec.startswith("1.") or "spdxVersion" in data:
        return CheckResult("sbom", "PASS", f"recognized SBOM format bomFormat={bom_format!r} spec={spec!r}")
    return CheckResult(
        "sbom",
        "blocked",
        "JSON present but CycloneDX/SPDX markers not recognized (not PASS)",
    )


def verify_dod_scores(readiness_json: Path | None) -> CheckResult:
    if readiness_json is None:
        return CheckResult("dod_scores", "not_run", "readiness.json path not provided")
    if not readiness_json.is_file():
        return CheckResult("dod_scores", "FAIL", f"readiness.json missing: {readiness_json}")
    data = _load_json(readiness_json)
    if data is None:
        return CheckResult("dod_scores", "FAIL", "readiness.json not valid JSON")
    valid = data.get("valid")
    blocking = data.get("blocking_failures") or data.get("blocking") or []
    scores = data.get("scores") if isinstance(data.get("scores"), dict) else {}
    if valid is not True:
        return CheckResult(
            "dod_scores",
            "FAIL",
            f"readiness.valid={valid!r} scores={scores} blocking={blocking}",
        )
    if blocking:
        return CheckResult("dod_scores", "FAIL", f"blocking_failures present: {blocking}")
    return CheckResult("dod_scores", "PASS", f"valid=true scores={scores}")


def verify_evidence_ttl(
    evidence_json: Path | None,
    *,
    max_age: timedelta,
    now: datetime | None = None,
) -> CheckResult:
    if evidence_json is None:
        return CheckResult("evidence_ttl", "not_run", "evidence.json path not provided")
    if not evidence_json.is_file():
        return CheckResult("evidence_ttl", "FAIL", f"evidence.json missing: {evidence_json}")
    data = _load_json(evidence_json)
    if data is None:
        return CheckResult("evidence_ttl", "FAIL", "evidence.json not valid JSON")
    observed = data.get("observed_at") or data.get("generated_at") or data.get("timestamp")
    if not observed or not isinstance(observed, str):
        return CheckResult(
            "evidence_ttl",
            "blocked",
            "no observed_at/generated_at/timestamp in evidence (cannot prove freshness)",
        )
    dt = _parse_iso(observed)
    if dt is None:
        return CheckResult("evidence_ttl", "FAIL", f"unparseable timestamp: {observed!r}")
    now_utc = now or datetime.now(UTC)
    age = now_utc - dt
    if age > max_age:
        return CheckResult(
            "evidence_ttl",
            "FAIL",
            f"evidence expired age={age} max_age={max_age} observed_at={observed}",
        )
    if age < timedelta(0):
        return CheckResult("evidence_ttl", "blocked", f"evidence timestamp in the future: {observed}")
    return CheckResult("evidence_ttl", "PASS", f"age={age} max_age={max_age}")


def smoke_extract_install(artifact: Path) -> CheckResult:
    """Extract archive into a temp dir; no host mutation outside that directory."""
    name = artifact.name.lower()
    tmp = Path(tempfile.mkdtemp(prefix="readiness-release-smoke-"))
    try:
        if name.endswith((".tar.gz", ".tgz")):
            with tarfile.open(artifact, mode="r:gz") as archive:
                archive.extractall(tmp, filter="data")
        elif name.endswith(".tar"):
            with tarfile.open(artifact, mode="r:") as archive:
                archive.extractall(tmp, filter="data")
        elif name.endswith(".zip"):
            with zipfile.ZipFile(artifact) as archive:
                archive.extractall(tmp)
        else:
            return CheckResult(
                "smoke_install",
                "not_applicable",
                f"no extract handler for {artifact.name} (install mode still valid for digest/SBOM/sig)",
            )
        files = [p for p in tmp.rglob("*") if p.is_file()]
        if not files:
            return CheckResult("smoke_install", "FAIL", f"extract produced no files under {tmp}")
        return CheckResult("smoke_install", "PASS", f"extracted {len(files)} file(s) into temp dir")
    except (OSError, tarfile.TarError, zipfile.BadZipFile) as exc:
        return CheckResult("smoke_install", "FAIL", f"extract failed: {exc}")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def _aggregate(checks: list[CheckResult]) -> GateVerdict:
    """PASS only if every applicable check is PASS; never promote skip/blocked/not_run."""
    if any(c.verdict == "FAIL" for c in checks):
        return "FAIL"
    if any(c.verdict in {"blocked", "not_run"} for c in checks):
        if any(c.verdict == "blocked" for c in checks):
            return "blocked"
        return "not_run"
    applicable = [c for c in checks if c.verdict != "not_applicable"]
    if not applicable:
        return "not_applicable"
    if all(c.verdict == "PASS" for c in applicable):
        return "PASS"
    return "blocked"


def run_release_gate(  # noqa: PLR0913 — explicit gate inputs; no kwargs bag
    *,
    artifact: Path,
    expected_sha256: str | None = None,
    sbom: Path | None = None,
    sigstore_bundle: Path | None = None,
    sha256sums: Path | None = None,
    readiness_json: Path | None = None,
    evidence_json: Path | None = None,
    max_age_hours: float = 168.0,
    dry_run: bool = True,
    repo: Path | None = None,
    now: datetime | None = None,
) -> ReleaseGateResult:
    release_mode = not dry_run
    require_signature = repo_signs_releases(repo)
    require_checksums = repo_uses_sha256sums(repo) and release_mode

    bundle_path = sigstore_bundle
    if bundle_path is None:
        candidate = default_sigstore_bundle(artifact)
        if candidate.is_file() or require_signature:
            bundle_path = candidate

    sums_path = sha256sums
    if sums_path is None and default_sha256sums(artifact).is_file():
        sums_path = default_sha256sums(artifact)

    checks: list[CheckResult] = [
        verify_artifact_digest(artifact, expected_sha256=expected_sha256, release_mode=release_mode),
        verify_sbom(sbom, required=release_mode),
        verify_sigstore_bundle(artifact, bundle_path, required=require_signature and release_mode),
        verify_sha256sums_sidecar(artifact, sums_path, required=require_checksums),
        verify_dod_scores(readiness_json),
        verify_evidence_ttl(
            evidence_json,
            max_age=timedelta(hours=max_age_hours),
            now=now,
        ),
    ]
    if release_mode:
        checks.append(smoke_extract_install(artifact))

    overall = _aggregate(checks)
    reasons = [f"{c.name}:{c.verdict}" + (f" — {c.detail}" if c.detail else "") for c in checks]
    return ReleaseGateResult(dry_run=dry_run, overall=overall, checks=checks, reasons=reasons)
