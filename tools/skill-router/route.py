#!/usr/bin/env python3
"""
Deterministic router for Soluciones-Alexendros/machineroom — Cursor and Pi
No LLM, vendor-neutral, pure Python TF + trigger boost.

Precedence: explicit invocation → specialized intent → generic operator routine.
Usage:
  python tools/skill-router/route.py "audita y publica este repo" --top 3
  python tools/skill-router/route.py --interactive
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import pathlib
import re
import sys
from collections import Counter

ROOT = pathlib.Path(__file__).resolve().parents[2]
_TOOLS = ROOT / "tools"
_boot_spec = importlib.util.spec_from_file_location(
    "mr_tools_bootstrap",
    _TOOLS / "_bootstrap.py",
)
if _boot_spec is None or _boot_spec.loader is None:
    raise RuntimeError(f"cannot load {_TOOLS / '_bootstrap.py'}")
_boot = importlib.util.module_from_spec(_boot_spec)
_boot_spec.loader.exec_module(_boot)
_boot.ensure_tools_on_path()

from operator_routines import ROUTINES, choices  # noqa: E402
from skill_index_load import load_skill_index  # noqa: E402

_STOPWORDS = frozenset(
    {
        "de",
        "del",
        "el",
        "la",
        "las",
        "los",
        "en",
        "con",
        "un",
        "una",
        "y",
        "que",
        "qué",
        "a",
        "mi",
        "este",
        "esta",
        "the",
        "for",
        "of",
        "to",
        "and",
    }
)
_INFORMATIVE = re.compile(
    r"(?ix)^(?:"
    r"qu[eé]\s+es\b|"
    r"what\s+is\b|"
    r"explain\s+what\b|"
    r"explica\s+(?:qu[eé]\s+es\b|qu[eé]\b)|"
    r"how\s+does\b|"
    r"c[oó]mo\s+funciona\b"
    r")"
)
_OPERATIONAL = re.compile(
    r"(?ix)\b(?:"
    r"status|estado|check|audita|auditar|run|assess|ejecuta|implementa|"
    r"haz|pon|prepara|revisa|revisar|define|configura|empaqueta"
    r")\b"
)
_EXPLICIT = re.compile(r"^/([a-z0-9-]+)(?:\s|$)")


def load_index():
    return load_skill_index(ROOT)


def tokenize(s: str):
    return re.findall(r"[a-z0-9áéíóúñ]+", s.lower())


def strip_exclusion_clauses(description: str) -> str:
    """Drop 'Not for …' / '(→ skill)' phrases so exclusions do not score."""
    text = re.split(r"(?i)\bnot for\b", description, maxsplit=1)[0]
    return re.sub(r"\(→\s*[^)]+\)", " ", text)


def scoring_document(skill: dict) -> str:
    return " ".join(
        [
            skill.get("name", ""),
            strip_exclusion_clauses(str(skill.get("description", ""))),
            " ".join(skill.get("keywords", [])),
            " ".join(skill.get("triggers", [])),
        ]
    )


def tfidf_score(query_tokens, doc_tokens, query_counter):
    doc_counter = Counter(doc_tokens)
    score = 0.0
    for t, qf in query_counter.items():
        if t in doc_counter:
            tf = doc_counter[t]
            score += tf * (1.0 + math.log(1.0 + qf)) * 1.5
    if doc_tokens:
        score = score / (math.sqrt(len(doc_tokens)) + 1)
    return score


def match_explicit(prompt: str, names: set[str]) -> str | None:
    text = prompt.strip()
    slash = _EXPLICIT.match(text)
    if slash and slash.group(1) in names:
        return slash.group(1)
    if text in names:
        return text
    first = text.split(None, 1)[0] if text else ""
    if first in names:
        return first
    return None


def is_informative_question(prompt: str) -> bool:
    text = prompt.strip()
    if not text or _OPERATIONAL.search(text):
        return False
    return bool(_INFORMATIVE.search(text))


def query_tokens(prompt: str) -> list[str]:
    return [word for word in tokenize(prompt) if word and word not in _STOPWORDS]


def _trigger_boost(prompt_lower: str, triggers: list[str]) -> float:
    """Longer phrase matches outrank short shared tokens (empaqueta vs paquete deb)."""
    score = 0.0
    for trig in triggers:
        low = trig.lower()
        if low and low in prompt_lower:
            score += 5.0 + 0.05 * len(low)
    return score


def specialized_hits(prompt: str, skills: list[dict]) -> list[tuple[float, dict]]:
    """Trigger / keyword hits only — specialized intent before generic routines."""
    pl = prompt.lower()
    qtok = set(query_tokens(prompt))
    ranked: list[tuple[float, dict]] = []
    for skill in skills:
        score = _trigger_boost(pl, skill.get("triggers", []))
        for kw in skill.get("keywords", []):
            low = kw.lower()
            if low in qtok or (" " in low and low in pl):
                score += 2.0
        if score > 0:
            ranked.append((score, skill))
    ranked.sort(key=lambda item: item[0], reverse=True)
    return ranked


def lexical_rank(prompt: str, skills: list[dict]) -> list[tuple[float, dict]]:
    qtok = query_tokens(prompt)
    qcounter = Counter(qtok)
    pl = prompt.lower()
    ranked: list[tuple[float, dict]] = []
    for skill in skills:
        dtok = tokenize(scoring_document(skill))
        score = tfidf_score(qtok, dtok, qcounter)
        score += _trigger_boost(pl, skill.get("triggers", []))
        for kw in skill.get("keywords", []):
            low = kw.lower()
            if low in qtok or (" " in low and low in pl):
                score += 2.0
        if score > 0:
            ranked.append((score, skill))
    ranked.sort(key=lambda item: item[0], reverse=True)
    return ranked


def route(prompt: str, top: int = 3):
    data = load_index()
    skills = data.get("skills", [])
    by_name = {skill["name"]: skill for skill in skills}
    names = set(by_name)

    explicit = match_explicit(prompt, names)
    if explicit is not None:
        return [(1.0, by_name[explicit])][:top]

    if is_informative_question(prompt):
        return []

    specialized = specialized_hits(prompt, skills)
    routine_names = [ROUTINES[name][1] for name in choices(prompt)]

    ordered: list[tuple[float, dict]] = []
    seen: set[str] = set()
    for score, skill in specialized:
        if skill["name"] not in seen:
            ordered.append((score, skill))
            seen.add(skill["name"])
    for name in routine_names:
        if name not in seen and name in by_name:
            ordered.append((1.0, by_name[name]))
            seen.add(name)

    if ordered:
        return ordered[:top]

    return lexical_rank(prompt, skills)[:top]


def _run_interactive(top: int) -> None:
    while True:
        try:
            p = input("prompt> ").strip()
            if not p:
                continue
            if p in ("exit", "quit"):
                break
            for sc, sk in route(p, top):
                print(f"{sc:.2f} {sk['name']} -> {sk['entry']}")
        except (EOFError, KeyboardInterrupt):
            break


ABSTAIN_PAYLOAD = {
    "abstain": True,
    "reason": "no lexical signal (score=0); refusing automatic first-catalog pick",
    "score_kind": "lexical_not_probabilistic",
}


def _emit_abstain(as_json: bool) -> None:
    if as_json:
        print(json.dumps(ABSTAIN_PAYLOAD, ensure_ascii=False, indent=2))
    else:
        print("ABSTAIN: no lexical signal — do not auto-select a skill")


def _emit_results(results: list, as_json: bool) -> None:
    if as_json:
        rows = [
            {
                "score": sc,
                "name": sk["name"],
                "entry": sk["entry"],
                "score_kind": "lexical_not_probabilistic",
            }
            for sc, sk in results
        ]
        print(json.dumps(rows, ensure_ascii=False, indent=2))
        return
    for sc, sk in results:
        print(f"{sc:.2f} {sk['name']} -> {sk['entry']}  keywords={','.join(sk.get('keywords', [])[:4])}")


def main():
    parser = argparse.ArgumentParser(description="Skill router for Cursor and Pi")
    parser.add_argument("prompt", nargs="*", help="User prompt")
    parser.add_argument("--top", type=int, default=3)
    parser.add_argument("--interactive", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()

    if args.interactive:
        _run_interactive(args.top)
        return

    prompt = " ".join(args.prompt)
    if not prompt:
        prompt = sys.stdin.read().strip()
    results = route(prompt, args.top)
    if not results:
        _emit_abstain(args.json)
        return
    _emit_results(results, args.json)


if __name__ == "__main__":
    main()
