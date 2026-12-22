"""Tablero de partida y escaneo: qué cuenta como fallo y qué no."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import inicio_plan  # noqa: E402
import scan_repo  # noqa: E402

GIT_ENV = {
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t.test",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t.test",
}
CLEAN: dict[str, Any] = {"es_git": True}
STRUCTURE_OK: dict[str, Any] = {"ok": True}


def _git(root: Path, *args: str) -> None:
    subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True, env={**os.environ, **GIT_ENV})


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    root = tmp_path / "repo"
    root.mkdir()
    _git(root, "init", "-q", "-b", "main")
    (root / "README.md").write_text("# demo\n", encoding="utf-8")
    _git(root, "add", "-A")
    _git(root, "commit", "-qm", "inicio")
    return root


# --- scan_repo ---


def test_un_env_ignorado_no_es_versionado(repo: Path) -> None:
    (repo / ".gitignore").write_text(".env\n", encoding="utf-8")
    (repo / ".env").write_text("A=1\n", encoding="utf-8")
    assert scan_repo.scan(str(repo))["env_versionados"] == []
    _git(repo, "add", "-f", ".env")
    report = scan_repo.scan(str(repo))
    assert report["env_versionados"] == [".env"]
    assert report["artefactos_trackeados"] == [".env"]


def test_los_artefactos_se_ven_tambien_en_un_worktree(repo: Path, tmp_path: Path) -> None:
    (repo / "módulo.pyc").write_bytes(b"x")
    _git(repo, "add", "-f", "módulo.pyc")
    _git(repo, "commit", "-qm", "pyc")
    linked = tmp_path / "wt"
    _git(repo, "worktree", "add", "-q", str(linked), "-b", "otra")
    assert scan_repo.check_tracked_artifacts(str(linked)) == ["módulo.pyc"]


def test_git_roto_no_inventa_ficheros(tmp_path: Path) -> None:
    (tmp_path / ".git").write_text("gitdir: /no/existe\n", encoding="utf-8")
    assert scan_repo.tracked_files(str(tmp_path)) is None


def test_una_tuberia_no_bloquea_el_escaneo(tmp_path: Path) -> None:
    os.mkfifo(tmp_path / "cola")
    (tmp_path / "a.py").write_text("x = 1\n", encoding="utf-8")
    assert scan_repo.scan(str(tmp_path))["resumen"]["total_ficheros"] == 1


@pytest.mark.parametrize("name", ["requirements.txt", "pyproject.toml", "Cargo.toml", "go.mod"])
def test_un_manifiesto_que_no_es_utf8_no_aborta(tmp_path: Path, name: str) -> None:
    (tmp_path / name).write_bytes(b"\xff\xfe\x00")
    assert isinstance(scan_repo.check_dependency_health(str(tmp_path)), list)


@pytest.mark.parametrize("content", ["[]", "{roto"])
def test_package_json_ilegible_se_informa(tmp_path: Path, content: str) -> None:
    (tmp_path / "package.json").write_text(content, encoding="utf-8")
    assert any("no se pudo parsear" in line for line in scan_repo.check_dependency_health(str(tmp_path)))


def test_dependencias_sin_fijar_por_ecosistema(tmp_path: Path) -> None:
    nested = tmp_path / "packages" / "a"
    nested.mkdir(parents=True)
    (nested / "package.json").write_text('{"devDependencies": {"x": "*"}}', encoding="utf-8")
    (tmp_path / "pyproject.toml").write_text('"y" = "*"\n', encoding="utf-8")
    (tmp_path / "Cargo.toml").write_text('z = "*"\n', encoding="utf-8")
    (tmp_path / "go.mod").write_text("module m\nrequire (\ngithub.com/a/b\n)\n", encoding="utf-8")
    text = "\n".join(scan_repo.check_dependency_health(str(tmp_path)))
    for expected in ("packages/a/package.json", "'y'", "'z'", "go.mod:3"):
        assert expected in text


# --- inicio_plan ---


@pytest.mark.parametrize(
    ("runs", "failed"),
    [
        ([{"name": "ci", "conclusion": "success"}, {"name": "ci", "conclusion": "failure"}], None),
        ([{"name": "ci", "conclusion": "failure"}, {"name": "ci", "conclusion": "success"}], "ci"),
        (
            [{"name": "ci", "conclusion": "success"}, {"name": "web", "conclusion": "failure"}],
            "web",
        ),
        (
            [
                {"name": "ci", "status": "in_progress", "conclusion": ""},
                {"name": "ci", "status": "completed", "conclusion": "failure"},
            ],
            "ci",
        ),
    ],
)
def test_solo_cuenta_la_ultima_ejecucion_de_cada_workflow(runs: list[dict[str, str]], failed: str | None) -> None:
    found = inicio_plan.fallos_desde({}, CLEAN, STRUCTURE_OK, {"runs_recientes": runs})
    assert [f["detalle"] for f in found] == ([f"último job en rojo: {failed}"] if failed else [])


def test_estructura_sin_comprobar_no_queda_en_verde() -> None:
    broken = {"ok": False, "codigo": 3, "lineas": ["bash: no existe"], "faltantes": []}
    found = inicio_plan.fallos_desde({}, CLEAN, broken, {})
    assert found[0]["detalle"] == "no se pudo comprobar: bash: no existe"
    assert inicio_plan.semaforo(found, CLEAN) == "amarillo"


def test_fallos_por_origen_y_semaforo() -> None:
    scan = {
        "hallazgos_patrones": [
            {"confianza": "alta", "fichero": "a.py", "linea": 1, "tipo": "JWT"},
            {"confianza": "baja", "fichero": "b.py", "linea": 1, "tipo": "JWT"},
        ],
        "env_versionados": [".env"],
        "salud_dependencias": ["x"],
    }
    git = {"es_git": True, "sucio": True, "cambios_sin_commit": 2, "adelante": 1, "atras": 1}
    structure = {"ok": False, "faltantes": ["FALTA LICENSE"]}
    found = inicio_plan.fallos_desde(scan, git, structure, {"archivado": True})
    assert [f["sev"] for f in found] == ["P0", "P0", "P2", "P1", "P1", "P2", "P0", "P3"]
    assert inicio_plan.semaforo(found, git) == "rojo"
    assert inicio_plan.semaforo([], {"es_git": False}) == "amarillo"
    assert inicio_plan.semaforo([], git) == "verde"


def test_git_adelante_y_atras(repo: Path, tmp_path: Path) -> None:
    remote = tmp_path / "remoto.git"
    subprocess.run(["git", "clone", "-q", "--bare", str(repo), str(remote)], check=True)
    _git(repo, "remote", "add", "origin", str(remote))
    _git(repo, "fetch", "-q", "origin")
    _git(repo, "branch", "-q", "-u", "origin/main")
    _git(repo, "commit", "-q", "--allow-empty", "-m", "local")
    snapshot = inicio_plan.git_snapshot(str(repo))
    assert (snapshot["rama"], snapshot["upstream"]) == ("main", "origin/main")
    assert (snapshot["adelante"], snapshot["atras"], snapshot["sucio"]) == (1, 0, False)


def _fake_gh(responses: dict[str, tuple[int, str]]) -> Callable[..., SimpleNamespace]:
    def run(argv: list[str], **kwargs: object) -> SimpleNamespace:
        code, out = responses.get(argv[1], (1, ""))
        return SimpleNamespace(returncode=code, stdout=out)

    return run


def test_vista_de_github(monkeypatch: pytest.MonkeyPatch) -> None:
    view = {"nameWithOwner": "o/r", "defaultBranchRef": {"name": "main"}, "isArchived": False}
    responses = {
        "repo": (0, json.dumps(view)),
        "pr": (0, '[{"number": 1, "title": "t", "isDraft": true, "headRefName": "b"}]'),
        "issue": (0, "{roto"),
        "run": (0, "[]"),
    }
    monkeypatch.setattr("inicio_plan.shutil.which", lambda cmd: cmd)
    monkeypatch.setattr("inicio_plan.subprocess.run", _fake_gh(responses))
    vista = inicio_plan.github_vista(".")
    assert (vista["nombre"], vista["rama_por_defecto"]) == ("o/r", "main")
    assert (len(vista["prs_abiertos"]), vista["issues_abiertos"]) == (1, [])
    monkeypatch.setattr("inicio_plan.subprocess.run", _fake_gh({"repo": (0, "")}))
    assert inicio_plan.github_vista(".") == {"disponible": False}
    monkeypatch.setattr("inicio_plan.shutil.which", lambda cmd: None)
    assert inicio_plan.gh_json(["repo"]) is None


def test_roadmap_local(tmp_path: Path) -> None:
    (tmp_path / "docs").mkdir()
    (tmp_path / "docs" / "ROADMAP.md").write_text("# Uno\ntexto\n" + "## Dos\n" * 20, encoding="utf-8")
    items = "- cosa\n" * 20
    (tmp_path / "CHANGELOG.md").write_text(f"## [Unreleased]\n{items}## [1.0]\n- vieja\n", encoding="utf-8")
    plan = tmp_path / ".planning" / "p1"
    plan.mkdir(parents=True)
    (plan / "task_plan.md").write_text("", encoding="utf-8")
    road = inicio_plan.leer_roadmap_local(str(tmp_path))
    assert road["fichero"] == "docs/ROADMAP.md"
    assert len(road["titulos"]) == inicio_plan.MAX_ROADMAP_HEADINGS
    assert road["unreleased"] == ["cosa"] * inicio_plan.MAX_UNRELEASED_ITEMS
    assert road["planes_locales"] == [".planning/p1"]


def test_tablero_con_github_y_fallos() -> None:
    report = {
        "repo": "/x/r",
        "generated_at": "hoy",
        "profile": "P1",
        "semaforo": "rojo",
        "git": CLEAN,
        "estructura": {"ok": False},
        "scan": {},
        "github": {
            "disponible": True,
            "nombre": "o/r",
            "issues_abiertos": [{"number": 3, "title": "<i>", "labels": [{"name": "bug"}, "ux"]}],
            "prs_abiertos": [{"number": 4, "title": "p", "isDraft": True, "headRefName": "b"}],
        },
        "roadmap": {"fichero": "R.md", "titulos": ["Uno"], "unreleased": ["dos"], "planes_locales": ["p"]},
        "fallos": [{"sev": "P0", "fuente": "x", "detalle": "a|b<c>"}],
    }
    md = inicio_plan.to_markdown(report)
    for expected in ("#3 <i> [bug, ux]", "PR #4 p (borrador)", "a\\|b<c>", "Planes locales:", "Fichero: `R.md`"):
        assert expected in md
    html = inicio_plan.to_html(report)
    assert "a|b&lt;c&gt;" in html
    assert "#3 &lt;i&gt;" in html


def test_salida_imposible(repo: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    out = tmp_path / "out"
    (out / "inicio.json").mkdir(parents=True)
    monkeypatch.setattr(inicio_plan, "github_vista", lambda repo: {"disponible": False})
    assert inicio_plan.main([str(repo), "--out", str(out)]) == 1
