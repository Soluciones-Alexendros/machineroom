"""Finding helpers: fingerprint reuse, linking, and deduplication."""

from readiness.findings.dedup import (
    deduplicate_findings,
    ensure_fingerprint,
    link_finding,
    normalize_location,
)

__all__ = [
    "deduplicate_findings",
    "ensure_fingerprint",
    "link_finding",
    "normalize_location",
]
