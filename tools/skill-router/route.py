#!/usr/bin/env python3
"""
Deterministic router for Soluciones-Alexendros/machineroom — Cursor and Pi
No LLM, vendor-neutral, pure Python TF + trigger boost.
Usage:
  python tools/skill-router/route.py "audita y publica este repo" --top 3
  python tools/skill-router/route.py --interactive
"""

import argparse
import importlib.util
import json
import math
import pathlib
import re
import sys
import unicodedata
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


def load_index():
    return load_skill_index(ROOT)


def tokenize(s: str):
    return re.findall(r"[a-z0-9áéíóúñ]+", s.lower())


STOPWORDS = {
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
    "uno",
    "y",
    "o",
    "que",
    "a",
    "al",
    "mi",
    "mis",
    "tu",
    "tus",
    "su",
    "sus",
    "por",
    "para",
    "es",
    "son",
    "the",
    "of",
    "and",
    "or",
    "to",
    "in",
    "on",
    "with",
    "for",
    "my",
    "this",
    "that",
    "is",
    "are",
    "an",
}


def phrase(s: str) -> str:
    """Accent-free tokens without stopwords, space-joined (same rule as `mr route`)."""
    plain = unicodedata.normalize("NFKD", s.lower())
    plain = "".join(ch for ch in plain if not unicodedata.combining(ch))
    return " ".join(t for t in re.findall(r"[a-z0-9]+", plain) if t not in STOPWORDS)


def contains_phrase(haystack: str, needle: str) -> bool:
    """Whole-token containment: `esta` never matches inside `estado`."""
    return bool(needle) and f" {needle} " in f" {haystack} "


def tfidf_score(query_tokens, doc_tokens, query_counter):
    doc_counter = Counter(doc_tokens)
    score = 0.0
    for t, qf in query_counter.items():
        if t in doc_counter:
            tf = doc_counter[t]
            # simple TF-IDF without IDF corpus (corpus small)
            score += tf * (1.0 + math.log(1.0 + qf)) * 1.5
    # length normalization
    if doc_tokens:
        score = score / (math.sqrt(len(doc_tokens)) + 1)
    return score


def route(prompt: str, top: int = 3):
    data = load_index()
    routines = choices(prompt)
    if routines:
        names = [ROUTINES[routine][1] for routine in routines]
        return [(1.0, skill) for name in names for skill in data["skills"] if skill["name"] == name][:top]
    qtok = [
        word
        for word in tokenize(prompt)
        if word
        not in {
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
        }
    ]
    qcounter = Counter(qtok)
    ranked = []
    for sk in data.get("skills", []):
        text = " ".join(
            [
                sk.get("name", ""),
                sk.get("description", ""),
                " ".join(sk.get("keywords", [])),
                " ".join(sk.get("triggers", [])),
            ]
        )
        dtok = tokenize(text)
        score = tfidf_score(qtok, dtok, qcounter)
        # exact trigger boost — critical for Spanish; whole phrases only
        pl = phrase(prompt)
        for trig in sk.get("triggers", []):
            if contains_phrase(pl, phrase(trig)):
                score += 5.0
        for kw in sk.get("keywords", []):
            if contains_phrase(pl, phrase(kw)):
                score += 2.0
        ranked.append((score, sk))
    ranked.sort(key=lambda x: x[0], reverse=True)
    # Lexical score is not calibrated confidence. Abstain when all scores are zero.
    ranked = [(s, sk) for s, sk in ranked if s > 0]
    if not ranked:
        return []
    return ranked[:top]


def _run_interactive(top: int) -> None:
    while True:
        try:
            p = input("prompt> ").strip()
            if not p:
                continue
            if p in ("exit", "quit"):
                break
            results = route(p, top)
            if not results:
                _emit_abstain(False)
            for sc, sk in results:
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
