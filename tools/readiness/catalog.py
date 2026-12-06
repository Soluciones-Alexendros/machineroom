"""Load and validate readiness criteria, profiles, and policy digests."""

from __future__ import annotations

import hashlib
import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import yaml
from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[2]
CONFIG = ROOT / "config" / "readiness"
SCHEMAS = CONFIG / "schemas"
PROFILES = CONFIG / "profiles"
MATURITY_ORDER = ("P0", "P1", "P2")


@dataclass(frozen=True)
class Criterion:
    id: str
    title: str
    domain: str
    applies_to: tuple[str, ...]
    required_for: tuple[str, ...]
    weight: float
    blocking: bool
    evidence_types: tuple[str, ...]
    evaluator: str
    freshness_hours: int | None
    references: tuple[str, ...]


@dataclass(frozen=True)
class Catalog:
    criteria: dict[str, Criterion]
    profiles: dict[str, tuple[str, ...]]
    evaluators: frozenset[str]
    fleet: dict[str, Any]
    policy_digest: str


class CatalogError(ValueError):
    """Invalid readiness catalog or profile."""


def _load_yaml(path: Path) -> dict[str, Any]:
    data = yaml.safe_load(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise CatalogError(f"{path}: root must be a mapping")
    return data


def _validator(name: str) -> Draft202012Validator:
    schema = json.loads((SCHEMAS / name).read_text(encoding="utf-8"))
    return Draft202012Validator(schema)


def _canonical_bytes(obj: Any) -> bytes:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()


def load_catalog(config_root: Path = CONFIG) -> Catalog:
    criteria_path = config_root / "criteria.yaml"
    fleet_path = config_root / "fleet.yaml"
    profiles_dir = config_root / "profiles"
    schemas_dir = config_root / "schemas"

    criteria_doc = _load_yaml(criteria_path)
    Draft202012Validator(json.loads((schemas_dir / "criteria.schema.json").read_text())).validate(criteria_doc)

    evaluators = frozenset(str(x) for x in criteria_doc["evaluators"])
    criteria: dict[str, Criterion] = {}
    for raw in criteria_doc["criteria"]:
        cid = str(raw["id"])
        if cid in criteria:
            raise CatalogError(f"duplicate criterion id: {cid}")
        evaluator = str(raw["evaluator"])
        if evaluator not in evaluators:
            raise CatalogError(f"{cid}: evaluator {evaluator!r} not in allowlist")
        weight = float(raw["weight"])
        if weight <= 0:
            raise CatalogError(f"{cid}: weight must be positive")
        criteria[cid] = Criterion(
            id=cid,
            title=str(raw["title"]),
            domain=str(raw["domain"]),
            applies_to=tuple(raw["applies_to"]),
            required_for=tuple(raw["required_for"]),
            weight=weight,
            blocking=bool(raw["blocking"]),
            evidence_types=tuple(raw["evidence_types"]),
            evaluator=evaluator,
            freshness_hours=raw["freshness_hours"],
            references=tuple(raw.get("references") or ()),
        )

    profile_validator = Draft202012Validator(
        json.loads((schemas_dir / "profile.schema.json").read_text(encoding="utf-8"))
    )
    profiles: dict[str, tuple[str, ...]] = {}
    for path in sorted(profiles_dir.glob("*.yaml")):
        doc = _load_yaml(path)
        profile_validator.validate(doc)
        pid = str(doc["id"])
        if pid in profiles:
            raise CatalogError(f"duplicate profile id: {pid}")
        ids = tuple(str(x) for x in doc["criterion_ids"])
        missing = [i for i in ids if i not in criteria]
        if missing:
            raise CatalogError(f"profile {pid}: unknown criteria {missing}")
        profiles[pid] = ids

    fleet = _load_yaml(fleet_path) if fleet_path.is_file() else {"schema_version": 1}
    digest_payload = {
        "criteria": criteria_doc,
        "profiles": {k: list(v) for k, v in sorted(profiles.items())},
        "fleet": fleet,
    }
    digest = "sha256:" + hashlib.sha256(_canonical_bytes(digest_payload)).hexdigest()
    return Catalog(
        criteria=criteria,
        profiles=profiles,
        evaluators=evaluators,
        fleet=fleet,
        policy_digest=digest,
    )


def maturity_chain(level: str, fleet: dict[str, Any]) -> list[str]:
    profiles = fleet.get("maturity_profiles") or {}
    if level not in profiles:
        raise CatalogError(f"unknown maturity level: {level}")
    ordered: list[str] = []
    current = level
    seen: set[str] = set()
    while current:
        if current in seen:
            raise CatalogError(f"maturity cycle at {current}")
        seen.add(current)
        ordered.append(current)
        inherits = list((profiles.get(current) or {}).get("inherits") or [])
        current = inherits[0] if inherits else ""
    ordered.reverse()
    return ordered


def select_criteria(
    catalog: Catalog,
    *,
    validation_profiles: list[str],
    maturity: str = "P1",
) -> dict[str, Criterion]:
    """Union of criteria from profiles, filtered by maturity; no weight duplication.

    Maturity inheritance (P1 includes P0, P2 includes P1): a criterion applies when
    ``required_for`` intersects the maturity chain ending at ``maturity``.
    """
    chain = set(maturity_chain(maturity, catalog.fleet))
    selected: dict[str, Criterion] = {}
    for profile in validation_profiles:
        if profile not in catalog.profiles:
            raise CatalogError(f"unknown validation profile: {profile}")
        for cid in catalog.profiles[profile]:
            crit = catalog.criteria[cid]
            if chain.isdisjoint(crit.required_for):
                continue
            selected[cid] = crit
    return selected
