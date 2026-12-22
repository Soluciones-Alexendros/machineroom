#!/usr/bin/env python3
"""Punto de partida de un plan: estado git, estructura, roadmap y fallos.

No modifica el repositorio. Escribe inicio.json, ESTADO.md y ESTADO.html en --out.

Uso:
    python3 inicio_plan.py <ruta_repo> [--profile P0|P1|P2] [--out DIR]
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import re
import shutil
import subprocess
import sys
import tempfile
from datetime import UTC, datetime
from pathlib import Path
from typing import Any, cast

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import scan_repo  # noqa: E402

logger = logging.getLogger("inicio_plan")

COUNT_FIELDS = 2
MAX_ROADMAP_HEADINGS = 12
MAX_UNRELEASED_ITEMS = 15

ROADMAP_CANDIDATES = (
    "ROADMAP.md",
    "docs/ROADMAP.md",
    "docs/roadmap.md",
    "ROADMAP.txt",
)


def run_git(repo: str, *args: str) -> tuple[int, str]:
    try:
        proc = subprocess.run(
            ["git", "-C", repo, *args],
            capture_output=True,
            text=True,
            timeout=20,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        return 1, str(exc)
    return proc.returncode, (proc.stdout or "").strip()


def git_snapshot(repo: str) -> dict[str, Any]:
    inside_rc, inside = run_git(repo, "rev-parse", "--is-inside-work-tree")
    if inside_rc != 0 or inside != "true":
        return {
            "es_git": False,
            "rama": None,
            "sha": None,
            "sucio": False,
            "adelante": 0,
            "atras": 0,
            "upstream": None,
            "ultimo_commit": None,
        }
    _, rama = run_git(repo, "branch", "--show-current")
    _, sha = run_git(repo, "rev-parse", "--short", "HEAD")
    _, porcelain = run_git(repo, "status", "--porcelain")
    _, upstream = run_git(repo, "rev-parse", "--abbrev-ref", "@{upstream}")
    adelante, atras = 0, 0
    if upstream:
        rc, counts = run_git(repo, "rev-list", "--left-right", "--count", "HEAD...@{upstream}")
        if rc == 0 and counts:
            parts = counts.replace("\t", " ").split()
            if len(parts) == COUNT_FIELDS:
                adelante, atras = int(parts[0]), int(parts[1])
    _, ultimo = run_git(repo, "log", "-1", "--format=%h %s")
    return {
        "es_git": True,
        "rama": rama or None,
        "sha": sha or None,
        "sucio": bool(porcelain),
        "cambios_sin_commit": len([ln for ln in porcelain.splitlines() if ln.strip()]),
        "adelante": adelante,
        "atras": atras,
        "upstream": upstream or None,
        "ultimo_commit": ultimo or None,
    }


def gh_json(args: list[str]) -> object | None:
    if not shutil.which("gh"):
        return None
    try:
        proc = subprocess.run(
            ["gh", *args],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if proc.returncode != 0:
        return None
    raw = (proc.stdout or "").strip()
    if not raw:
        return None
    try:
        return cast("object", json.loads(raw))
    except json.JSONDecodeError:
        return None


def github_vista(repo: str) -> dict[str, Any]:
    view = gh_json(
        [
            "repo",
            "view",
            "--json",
            "nameWithOwner,defaultBranchRef,isArchived,url,description",
        ]
    )
    if not isinstance(view, dict):
        return {"disponible": False}
    default = ""
    ref = view.get("defaultBranchRef")
    if isinstance(ref, dict):
        default = ref.get("name") or ""
    prs = gh_json(
        [
            "pr",
            "list",
            "--state",
            "open",
            "--limit",
            "20",
            "--json",
            "number,title,headRefName,isDraft",
        ]
    )
    issues = gh_json(
        [
            "issue",
            "list",
            "--state",
            "open",
            "--limit",
            "20",
            "--json",
            "number,title,labels",
        ]
    )
    runs: object = []
    if default:
        runs = (
            gh_json(
                [
                    "run",
                    "list",
                    "--branch",
                    default,
                    "--limit",
                    "5",
                    "--json",
                    "conclusion,status,name,headBranch,databaseId",
                ]
            )
            or []
        )
    return {
        "disponible": True,
        "nombre": view.get("nameWithOwner"),
        "url": view.get("url"),
        "descripcion": view.get("description"),
        "archivado": bool(view.get("isArchived")),
        "rama_por_defecto": default,
        "prs_abiertos": prs if isinstance(prs, list) else [],
        "issues_abiertos": issues if isinstance(issues, list) else [],
        "runs_recientes": runs if isinstance(runs, list) else [],
    }


def _roadmap_headings(root: Path) -> tuple[str | None, list[str]]:
    for rel in ROADMAP_CANDIDATES:
        path = root / rel
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            text = ""
        titulos: list[str] = []
        for line in text.splitlines():
            if line.startswith("#"):
                titulos.append(line.lstrip("#").strip())
                if len(titulos) >= MAX_ROADMAP_HEADINGS:
                    break
        return rel, titulos
    return None, []


def _changelog_unreleased(root: Path) -> list[str]:
    changelog = root / "CHANGELOG.md"
    if not changelog.is_file():
        return []
    try:
        text = changelog.read_text(encoding="utf-8", errors="replace")
    except OSError:
        text = ""
    unreleased: list[str] = []
    in_unreleased = False
    for line in text.splitlines():
        if re.match(r"^## \[Unreleased\]", line, re.I):
            in_unreleased = True
            continue
        if in_unreleased and line.startswith("## "):
            break
        if in_unreleased and line.strip().startswith("- "):
            unreleased.append(line.strip()[2:].strip())
        if len(unreleased) >= MAX_UNRELEASED_ITEMS:
            break
    return unreleased


def _local_plans(root: Path) -> list[str]:
    planning = root / ".planning"
    if not planning.is_dir():
        return []
    planes: list[str] = []
    for child in sorted(planning.iterdir()):
        plan = child / "task_plan.md" if child.is_dir() else None
        if plan and plan.is_file():
            planes.append(str(child.relative_to(root)))
    return planes


def leer_roadmap_local(repo: str) -> dict[str, Any]:
    root = Path(repo)
    fichero, titulos = _roadmap_headings(root)
    return {
        "fichero": fichero,
        "titulos": titulos,
        "unreleased": _changelog_unreleased(root),
        "planes_locales": _local_plans(root),
    }


def estructura(repo: str, profile: str) -> dict[str, Any]:
    sh = SCRIPT_DIR / "check-product-structure.sh"
    try:
        proc = subprocess.run(
            ["bash", str(sh), repo, "--profile", profile],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        return {"ok": False, "codigo": 3, "lineas": [str(exc)], "faltantes": []}
    out = (proc.stdout or "") + (proc.stderr or "")
    lineas = [ln for ln in out.splitlines() if ln.strip()]
    faltantes = [ln for ln in lineas if ln.startswith("FALTA") or ln.startswith("PROHIBIDO")]
    avisos = [ln for ln in lineas if ln.startswith("AVISO")]
    return {
        "ok": proc.returncode == 0,
        "codigo": proc.returncode,
        "lineas": lineas,
        "faltantes": faltantes,
        "avisos": avisos,
    }


def _fallo(sev: str, fuente: str, detalle: str) -> dict[str, Any]:
    return {"sev": sev, "fuente": fuente, "detalle": detalle}


def _fallos_escaneo(scan: dict[str, Any]) -> list[dict[str, Any]]:
    fallos: list[dict[str, Any]] = []
    # Leer hallazgos_patrones (sin substring "secret") para no alimentar sinks CodeQL.
    for s in scan.get("hallazgos_patrones") or []:
        if s.get("confianza") == "alta":
            # Solo path:línea:tipo:fingerprint — nunca valor del match
            fp = s.get("fingerprint") or "n/d"
            hallazgo = f"posible hallazgo en {s.get('fichero')}:{s.get('linea')} ({s.get('tipo')}; fp={fp})"
            fallos.append(_fallo("P0", "escaneo", hallazgo))
    for env in scan.get("env_versionados") or []:
        fallos.append(_fallo("P0", "escaneo", f".env versionado: {env}"))
    return fallos


def _fallos_git(git: dict[str, Any]) -> list[dict[str, Any]]:
    fallos: list[dict[str, Any]] = []
    if git.get("es_git") and git.get("sucio"):
        cambios = git.get("cambios_sin_commit", 0)
        fallos.append(_fallo("P2", "git", f"árbol sucio ({cambios} cambios sin commit)"))
    if git.get("atras"):
        fallos.append(
            _fallo(
                "P1",
                "git",
                f"el clon va {git['atras']} commit(s) por detrás del remoto",
            )
        )
    if git.get("adelante") and git.get("atras"):
        fallos.append(_fallo("P1", "git", "rama divergente del remoto"))
    return fallos


def _fallos_github(gh: dict[str, Any]) -> list[dict[str, Any]]:
    fallos: list[dict[str, Any]] = []
    if gh.get("archivado"):
        fallos.append(_fallo("P0", "github", "repositorio archivado"))
    # Vienen del más reciente al más antiguo: un rojo ya corregido no cuenta.
    vistos: set[Any] = set()
    for run in gh.get("runs_recientes") or []:
        if run.get("status") not in (None, "completed") or run.get("name") in vistos:
            continue
        vistos.add(run.get("name"))
        if run.get("conclusion") == "failure":
            fallos.append(_fallo("P1", "ci", f"último job en rojo: {run.get('name')}"))
            break
    return fallos


def fallos_desde(
    scan: dict[str, Any], git: dict[str, Any], est: dict[str, Any], gh: dict[str, Any]
) -> list[dict[str, Any]]:
    fallos = _fallos_escaneo(scan)
    fallos.extend(_fallos_git(git))
    for ln in est.get("faltantes") or []:
        fallos.append(_fallo("P2", "estructura", ln))
    if est.get("ok") is False and not est.get("faltantes"):
        motivo = (est.get("lineas") or ["sin detalle"])[-1]
        fallos.append(_fallo("P2", "estructura", f"no se pudo comprobar: {motivo}"))
    fallos.extend(_fallos_github(gh))
    for dep in (scan.get("salud_dependencias") or [])[:8]:
        fallos.append(_fallo("P3", "dependencias", dep))
    return fallos


def semaforo(fallos: list[dict[str, Any]], git: dict[str, Any]) -> str:
    sevs = {f["sev"] for f in fallos}
    if "P0" in sevs:
        return "rojo"
    if not git.get("es_git"):
        return "amarillo"
    if "P1" in sevs or "P2" in sevs:
        return "amarillo"
    return "verde"


def esc(text: object) -> str:
    return str(text).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")


def _md_git(git: dict[str, Any]) -> list[str]:
    return [
        "## Estado del repo",
        "",
        f"- Git: {'sí' if git.get('es_git') else 'no'}",
        f"- Rama: `{git.get('rama') or 'n/d'}` @ `{git.get('sha') or 'n/d'}`",
        f"- Remoto: `{git.get('upstream') or 'n/d'}` (adelante {git.get('adelante', 0)}, detrás {git.get('atras', 0)})",
        f"- Árbol sucio: {'sí' if git.get('sucio') else 'no'}",
        f"- Último commit: {git.get('ultimo_commit') or 'n/d'}",
    ]


def _md_github(gh: dict[str, Any]) -> list[str]:
    if not gh.get("disponible"):
        return []
    return [
        f"- GitHub: {gh.get('nombre')} ({'archivado' if gh.get('archivado') else 'activo'})",
        f"- Rama por defecto: `{gh.get('rama_por_defecto') or 'n/d'}`",
        f"- PRs abiertos: {len(gh.get('prs_abiertos') or [])}",
        f"- Issues abiertos: {len(gh.get('issues_abiertos') or [])}",
    ]


def _md_counts(rep: dict[str, Any], res: dict[str, Any]) -> list[str]:
    ficheros = res.get("total_ficheros", 0)
    lenguaje = res.get("lenguaje_principal") or "n/d"
    estructura = "OK" if rep["estructura"]["ok"] else "FALLO"
    return [
        f"- Ficheros: {ficheros} | lenguaje: {lenguaje}",
        f"- Estructura {rep['profile']}: {estructura}",
        "",
        "## Camino del producto",
        "",
    ]


def _md_issue(issue: dict[str, Any]) -> str:
    names: list[str] = []
    for lb in issue.get("labels") or []:
        names.append(str(lb.get("name") or "") if isinstance(lb, dict) else str(lb))
    labels = ", ".join(n for n in names if n)
    suffix = f" [{labels}]" if labels else ""
    return f"- #{issue.get('number')} {issue.get('title')}{suffix}"


def _md_pull(pr: dict[str, Any]) -> str:
    draft = " (borrador)" if pr.get("isDraft") else ""
    return f"- PR #{pr.get('number')} {pr.get('title')}{draft} ← `{pr.get('headRefName')}`"


def _sin_camino(road: dict[str, Any], gh: dict[str, Any]) -> bool:
    return (
        not road.get("fichero")
        and not road.get("unreleased")
        and not (gh.get("issues_abiertos") or gh.get("prs_abiertos"))
        and not road.get("planes_locales")
    )


def _md_roadmap(road: dict[str, Any], gh: dict[str, Any]) -> list[str]:
    lines: list[str] = []
    if road.get("fichero"):
        lines.append(f"Fichero: `{road['fichero']}`")
        lines.extend(f"- {t}" for t in road.get("titulos") or [])
    if road.get("unreleased"):
        lines.append("Sin publicar (changelog):")
        lines.extend(f"- {u}" for u in road["unreleased"])
    if gh.get("disponible"):
        lines.extend(_md_issue(i) for i in (gh.get("issues_abiertos") or [])[:10])
        lines.extend(_md_pull(p) for p in (gh.get("prs_abiertos") or [])[:10])
    if road.get("planes_locales"):
        lines.append("Planes locales:")
        lines.extend(f"- `{p}`" for p in road["planes_locales"])
    if _sin_camino(road, gh):
        lines.append("Sin camino documentado todavía.")
    return lines


def _md_fallos(fallos: list[dict[str, Any]]) -> list[str]:
    lines = ["", "## Errores y fallos", ""]
    if not fallos:
        lines.append("Sin hallazgos.")
        return lines
    lines.append("| Sev | Fuente | Detalle |")
    lines.append("|---|---|---|")
    for f in fallos:
        detalle = str(f["detalle"]).replace("|", "\\|")
        lines.append(f"| {f['sev']} | {f['fuente']} | {detalle} |")
    return lines


def _md_next(rep: dict[str, Any]) -> list[str]:
    return [
        "",
        "## Cómo seguir",
        "",
        "1. Si el semáforo es rojo por un hallazgo P0 o un `.env` versionado: parar y rotar.",
        "2. Árbol sucio o clon detrás: preguntar antes de `pull --ff-only`.",
        "3. Con el tablero a la vista, escribir el plan (`/design` o `task_plan.md`).",
        "4. Al terminar el trabajo: etapa de cierre de `project-status`.",
        "",
        f"JSON: `{rep.get('json_path') or 'inicio.json'}`",
        f"Tablero HTML: `{rep.get('html_path') or 'ESTADO.html'}`",
    ]


def to_markdown(rep: dict[str, Any]) -> str:
    git = rep["git"]
    gh = rep["github"]
    sem = rep["semaforo"]
    lines = [
        f"# Estado de partida — {rep.get('nombre') or Path(rep['repo']).name}",
        "",
        f"**Fecha**: {rep['generated_at']} | **Perfil**: {rep['profile']} | **Semáforo**: {sem}",
        "",
    ]
    lines.extend(_md_git(git))
    lines.extend(_md_github(gh))
    lines.extend(_md_counts(rep, rep["scan"].get("resumen") or {}))
    lines.extend(_md_roadmap(rep["roadmap"], gh))
    lines.extend(_md_fallos(rep["fallos"]))
    lines.extend(_md_next(rep))
    return "\n".join(lines) + "\n"


def to_html(rep: dict[str, Any]) -> str:
    sem = rep["semaforo"]
    color = {"verde": "#0f7b4c", "amarillo": "#9a6b00", "rojo": "#b42318"}[sem]
    git = rep["git"]
    gh = rep["github"]
    road = rep["roadmap"]
    fallos_rows = []
    for f in rep["fallos"]:
        fallos_rows.append(f"<tr><td>{esc(f['sev'])}</td><td>{esc(f['fuente'])}</td><td>{esc(f['detalle'])}</td></tr>")
    if not fallos_rows:
        fallos_rows.append('<tr><td colspan="3">Sin hallazgos</td></tr>')
    road_items = []
    for t in road.get("titulos") or []:
        road_items.append(f"<li>{esc(t)}</li>")
    for u in road.get("unreleased") or []:
        road_items.append(f"<li>Sin publicar: {esc(u)}</li>")
    for issue in (gh.get("issues_abiertos") or [])[:10]:
        road_items.append(f"<li>#{esc(issue.get('number'))} {esc(issue.get('title'))}</li>")
    for pr in (gh.get("prs_abiertos") or [])[:10]:
        road_items.append(f"<li>PR #{esc(pr.get('number'))} {esc(pr.get('title'))}</li>")
    if not road_items:
        road_items.append("<li>Sin camino documentado todavía</li>")
    nombre = esc(rep.get("nombre") or Path(rep["repo"]).name)
    return f"""<!DOCTYPE html>
<html lang="es">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Estado de partida — {nombre}</title>
  <style>
    :root {{ color-scheme: light dark; }}
    body {{ font-family: ui-sans-serif, system-ui, sans-serif; margin: 0;
      padding: 1.5rem; line-height: 1.45; max-width: 52rem; }}
    h1 {{ font-size: 1.4rem; margin: 0 0 .4rem; }}
    .pill {{ display: inline-block; padding: .15rem .7rem; border-radius: 999px;
      color: #fff; background: {color}; font-weight: 600; }}
    section {{ margin: 1.4rem 0; }}
    table {{ border-collapse: collapse; width: 100%; }}
    th, td {{ border-bottom: 1px solid #ccc4; text-align: left; padding: .4rem .5rem; vertical-align: top; }}
    th {{ font-size: .85rem; }}
    ul {{ padding-left: 1.2rem; }}
    .meta {{ color: #555; font-size: .9rem; }}
  </style>
</head>
<body>
  <h1>Estado de partida — {nombre}</h1>
  <p class="meta">{esc(rep["generated_at"])} · perfil {esc(rep["profile"])} · <span class="pill">{esc(sem)}</span></p>
  <section>
    <h2>Estado del repo</h2>
    <table>
      <tr><th>Rama</th><td><code>{esc(git.get("rama") or "n/d")}</code> @
        <code>{esc(git.get("sha") or "n/d")}</code></td></tr>
      <tr><th>Remoto</th><td>{esc(git.get("upstream") or "n/d")}
        (adelante {esc(git.get("adelante", 0))}, detrás {esc(git.get("atras", 0))})</td></tr>
      <tr><th>Árbol sucio</th><td>{"sí" if git.get("sucio") else "no"}</td></tr>
      <tr><th>Estructura {esc(rep["profile"])}</th><td>{"OK" if rep["estructura"]["ok"] else "FALLO"}</td></tr>
      <tr><th>GitHub</th><td>{esc(gh.get("nombre") or "n/d")}</td></tr>
    </table>
  </section>
  <section>
    <h2>Camino del producto</h2>
    <ul>{"".join(road_items)}</ul>
  </section>
  <section>
    <h2>Errores y fallos</h2>
    <table>
      <thead><tr><th>Sev</th><th>Fuente</th><th>Detalle</th></tr></thead>
      <tbody>{"".join(fallos_rows)}</tbody>
    </table>
  </section>
</body>
</html>
"""


def build_report(repo: str, profile: str) -> dict[str, Any]:
    repo = os.path.abspath(repo)
    git = git_snapshot(repo)
    scan = scan_repo.scan(repo)
    est = estructura(repo, profile)
    old_cwd = os.getcwd()
    try:
        os.chdir(repo)
        gh = github_vista(repo)
    finally:
        os.chdir(old_cwd)
    road = leer_roadmap_local(repo)
    fallos = fallos_desde(scan, git, est, gh)
    nombre = gh.get("nombre") if gh.get("disponible") else Path(repo).name
    return {
        "repo": repo,
        "nombre": nombre,
        "generated_at": datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "profile": profile,
        "git": git,
        "scan": {"resumen": scan.get("resumen") or {}, "raiz": scan.get("raiz")},
        "estructura": est,
        "github": gh,
        "roadmap": road,
        "fallos": fallos,
        "semaforo": semaforo(fallos, git),
    }


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description="Tablero de partida para un plan de repo")
    ap.add_argument("repo", help="Ruta raíz del repositorio")
    ap.add_argument("--profile", default="P1", choices=["P0", "P1", "P2"])
    ap.add_argument("--out", help="Directorio de salida (inicio.json, ESTADO.md, ESTADO.html)")
    return ap


def main(argv: list[str] | None = None) -> int:
    logging.basicConfig(stream=sys.stderr, level=logging.INFO, format="%(levelname)s: %(message)s")
    args = build_parser().parse_args(argv)
    if not os.path.isdir(args.repo):
        logger.error("'%s' no es un directorio", args.repo)
        return 2
    out = args.out
    if not out:
        out = tempfile.mkdtemp(prefix="inicio-plan-")
        print(f"inicio_plan.py: salida en {out}")
    os.makedirs(out, exist_ok=True)
    scan_repo.warn_if_output_inside_repo(args.repo, out)

    rep = build_report(args.repo, args.profile)
    json_path = os.path.join(out, "inicio.json")
    md_path = os.path.join(out, "ESTADO.md")
    html_path = os.path.join(out, "ESTADO.html")
    rep["json_path"] = json_path
    rep["md_path"] = md_path
    rep["html_path"] = html_path
    md = to_markdown(rep)
    html = to_html(rep)
    try:
        with open(json_path, "w", encoding="utf-8") as fh:
            json.dump(rep, fh, ensure_ascii=False, indent=2)
        with open(md_path, "w", encoding="utf-8") as fh:
            fh.write(md)
        with open(html_path, "w", encoding="utf-8") as fh:
            fh.write(html)
    except OSError as exc:
        logger.error("No se pudo escribir la salida: %s", exc)
        return 1
    print(f"semaforo={rep['semaforo']} md={md_path} html={html_path}")
    if rep["semaforo"] == "rojo":
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
