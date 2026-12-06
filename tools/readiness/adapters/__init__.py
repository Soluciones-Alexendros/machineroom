"""Readiness evidence adapters (activated + inactive stubs)."""

from __future__ import annotations

from typing import cast

from readiness.adapters.base import AdapterResult, AdapterSpec
from readiness.adapters.ci_gate import CiGateAdapter
from readiness.adapters.cyclonedx import CycloneDxAdapter
from readiness.adapters.inactive import INACTIVE_ADAPTERS
from readiness.adapters.junit import JUnitAdapter
from readiness.adapters.sarif import SarifAdapter
from readiness.adapters.skills import SkillsAdapter
from readiness.adapters.structure import StructureAdapter

ACTIVATED_ADAPTERS = (
    StructureAdapter(),
    JUnitAdapter(),
    CiGateAdapter(),
    SarifAdapter(),
    CycloneDxAdapter(),
    SkillsAdapter(),
)

ALL_ADAPTERS: tuple[AdapterSpec, ...] = cast(
    tuple[AdapterSpec, ...],
    ACTIVATED_ADAPTERS + INACTIVE_ADAPTERS,
)

ADAPTER_BY_ID: dict[str, AdapterSpec] = {a.adapter_id: a for a in ALL_ADAPTERS}

__all__ = [
    "ACTIVATED_ADAPTERS",
    "ADAPTER_BY_ID",
    "ALL_ADAPTERS",
    "INACTIVE_ADAPTERS",
    "AdapterResult",
    "AdapterSpec",
]
