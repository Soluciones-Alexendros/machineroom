"""Cada regla de hygiene.py, en proceso: un árbol que la incumple y otro que no."""

from __future__ import annotations

import importlib.util
import subprocess
from pathlib import Path
from typing import Any

import pytest

HYGIENE = Path(__file__).resolve().parents[1] / "hygiene.py"


@pytest.fixture
def hygiene() -> Any:
    spec = importlib.util.spec_from_file_location("hygiene_rules", HYGIENE)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def tree(root: Path, files: dict[str, str]) -> Path:
    root.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    subprocess.run(["git", "add", "-f", "."], cwd=root, check=True)
    return root


@pytest.mark.parametrize(
    ("files", "expected"),
    [
        ({".pytest_cache/v/cache/lastfailed": "{}"}, "residuo rastreado: .pytest_cache/v/cache/lastfailed"),
        ({"docs/.archivado-2026/a.md": "x\n"}, "residuo rastreado: docs/.archivado-2026/a.md"),
        ({"salida.log": ""}, "residuo rastreado: salida.log"),
        ({"certs/servidor.key": ""}, "secreto rastreado: certs/servidor.key"),
        ({".env.local": ""}, "secreto rastreado: .env.local"),
        ({".machineroom/status.yaml": ""}, "estado local versionado"),
        (
            {"skills/registry.yaml": "", "runtime/Cargo.toml": "", ".husky/pre-commit": ""},
            "hook local versionado: .husky/pre-commit",
        ),
        ({"docs/a.md": "uno\ndos \n"}, "trailing whitespace docs/a.md:2"),
        ({"README.md": "x\n\n[a](docs/no.md)\n"}, "enlace relativo roto README.md:3: docs/no.md"),
        ({"README.md": "[a](/etc)\n"}, "enlace relativo roto README.md:1: /etc"),
        ({"README.md": "bash scripts/no.sh\n"}, "comando documentado inexistente README.md:1"),
        (
            {"a/x.schema.json": '{"$id": "uno"}', "b/x.schema.json": "[]"},
            "a/x.schema.json ($id=uno), b/x.schema.json ($id=?)",
        ),
        (
            {"skills/web-a/references/r.md": "uno\n", "skills/web-b/references/r.md": "dos\n"},
            "referencia duplicada con contenido distinto",
        ),
    ],
)
def test_each_rule_fails(
    hygiene: Any, tmp_path: Path, capsys: pytest.CaptureFixture[str], files: dict[str, str], expected: str
) -> None:
    hygiene.ROOT = tree(tmp_path, files)
    assert hygiene.main() == 1
    out = capsys.readouterr().out
    assert expected in out
    assert "errores: 1\n" in out


def test_accepted_forms(hygiene: Any, tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    links = (
        '[t](docs/a.md "Título") [r](/docs/a.md) [e](docs/con%20espacio.md) [n](<docs/con espacio.md>)\n'
        "[w](https://example.com/x) [m](mailto:a@example.com) [s](#ancla) [q](?x) [f](docs/a.md#h)\n"
        "bash scripts/si.sh\nbash /opt/otro.sh\n"
    )
    root = tree(
        tmp_path,
        {
            "README.md": links,
            "docs/a.md": "x\n",
            "docs/con espacio.md": "x\n",
            "scripts/si.sh": "",
            "tests/fixtures/roto.md": "[a](no.md)\n",
            "a/x.schema.json": '{"$id": "uno"}',
            "b/x.schema.json": '{"$id": "uno"}',
            "skills/web-a/references/r.md": "uno\n",
            "skills/web-b/references/r.md": "canonical: skills/web-a/references/r.md\n",
            "skills/web-a/references/igual.md": "uno\n",
            "skills/web-b/references/igual.md": "uno\n",
        },
    )
    assert hygiene.run_hygiene(root) == 0, capsys.readouterr().out


def test_a_checkout_inside_a_skipped_directory_is_still_checked(hygiene: Any, tmp_path: Path) -> None:
    root = tree(tmp_path / "venv" / "repo", {"docs/a.md": "dos \n", "docs/node_modules/b.md": "dos \n"})
    assert hygiene.run_hygiene(root) == 1
    assert hygiene.ERRORS == ["trailing whitespace docs/a.md:1"]


def test_files_that_cannot_be_read_are_errors(hygiene: Any, tmp_path: Path) -> None:
    files = {
        "a/x.schema.json": '{"$id": "uno"}',
        "b/x.schema.json": '{"$id": "dos"}',
        "c/x.schema.json": "{}",
        "skills/web-a/references/r.md": "uno\n",
        "skills/web-b/references/r.md": "uno\n",
        "tools/informe.json": "{}",
    }
    root = tree(tmp_path, files)
    for rel in ("c/x.schema.json", "skills/web-a/references/r.md", "tools/informe.json"):
        (root / rel).unlink()
    assert hygiene.run_hygiene(root) == 1
    text = "\n".join(hygiene.ERRORS)
    assert "ERROR esquema ilegible c/x.schema.json" in text
    assert "c/x.schema.json ($id=?)" in text
    assert "ERROR referencia ilegible skills/web-a/references/r.md" in text
    assert "ERROR enlace ilegible skills/web-a/references/r.md" in text
    assert "ERROR inspeccionable: tools/informe.json" in text
    assert "referencia duplicada" not in text


def test_an_unlistable_tree_is_not_clean(
    hygiene: Any, tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    assert hygiene.run_hygiene(tmp_path) == 1
    assert "raiz no es un repositorio Git" in capsys.readouterr().out
    monkeypatch.setenv("PATH", str(tmp_path))
    assert hygiene.enumerate_tracked(tmp_path).status == "error"


@pytest.mark.parametrize(
    ("answer", "reason"),
    [
        (FileNotFoundError(), "git ausente"),
        (PermissionError(), "git no ejecutable: PermissionError"),
        (subprocess.TimeoutExpired("git", 1), "timeout enumerando tracked"),
        (subprocess.CompletedProcess([], 128, b"", b""), "git ls-files rc=128"),
        (subprocess.CompletedProcess([], 0, b"\xff\0", b""), "salida de git ls-files no UTF-8"),
    ],
)
def test_enumeration_reasons(
    hygiene: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, answer: object, reason: str
) -> None:
    def run(*_args: object, **_kwargs: object) -> object:
        if isinstance(answer, BaseException):
            raise answer
        return answer

    monkeypatch.setattr(hygiene, "_is_git_repo", lambda _root: True)
    monkeypatch.setattr(hygiene.subprocess, "run", run)
    assert hygiene.enumerate_tracked(tmp_path) == ("error", [], reason)


def test_host_report_inspection_limits(hygiene: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(hygiene, "HOST_AUDIT_MAX_BYTES", 10)
    big = tmp_path / "big.json"
    big.write_text("[" + " " * 20 + "]", encoding="utf-8")
    assert hygiene._inspect_host_audit_json(big) == ("error", "archivo supera presupuesto de inspección")
    link = tmp_path / "link.json"
    link.symlink_to(big)
    assert hygiene._inspect_host_audit_json(link)[0] == "error"
    big.write_text("no", encoding="utf-8")
    assert hygiene._inspect_host_audit_json(big) == ("clear", "")
