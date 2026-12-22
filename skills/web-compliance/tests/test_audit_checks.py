"""Controles de audit_page: casos que antes se juzgaban mal y red contra un servidor local."""

from __future__ import annotations

import importlib.util
import threading
from collections.abc import Callable, Iterator
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

import pytest

_SPEC = importlib.util.spec_from_file_location(
    "web_audit_page_checks", Path(__file__).resolve().parents[1] / "scripts" / "audit_page.py"
)
assert _SPEC is not None and _SPEC.loader is not None
audit_page: Any = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(audit_page)

ALL_CHECKS = 22
RC_ERROR = 2


def page(html: str) -> Any:
    parser = audit_page.PageParser()
    parser.feed(html)
    return parser


CASES: list[tuple[str, str, str]] = [
    ("check_title", "<title>" + "a" * 40 + "</title><svg><title>icono</title></svg>", "PASS"),
    ("check_title", "<svg><title>" + "a" * 40 + "</title></svg>", "FAIL"),
    ("check_title", "<title>corto</title>", "WARN"),
    ("check_meta_description", "", "FAIL"),
    ("check_meta_description", '<meta name="description" content="corta">', "WARN"),
    ("check_robots_meta", '<meta name="robots" content="none">', "WARN"),
    ("check_robots_meta", '<meta name="robots" content="max-image-preview:large">', "PASS"),
    ("check_hreflang", "", "NA"),
    ("check_hreflang", '<link rel="alternate" hreflang="es" href="/">', "WARN"),
    ("check_hreflang", '<link rel="alternate" hreflang="español" href="/">', "FAIL"),
    (
        "check_hreflang",
        '<link rel="alternate" hreflang="es" href="/"><link rel="alternate" hreflang="x-default" href="/">',
        "PASS",
    ),
    ("check_headings", "<h1>a</h1><h2>b</h2>", "PASS"),
    ("check_headings", "<h1>a</h1><h3>b</h3>", "FAIL"),
    ("check_img_alt", "", "NA"),
    ("check_img_alt", '<img src="a" alt="">', "PASS"),
    ("check_img_alt", '<img src="a">', "FAIL"),
    ("check_img_dimensions", "", "NA"),
    ("check_img_dimensions", '<img src="a" width="1" height="1">', "PASS"),
    ("check_img_dimensions", '<img src="a">', "WARN"),
    ("check_html_lang", "<html>", "FAIL"),
    ("check_html_lang", '<html lang="es-419">', "PASS"),
    ("check_html_lang", '<html lang="e">', "FAIL"),
    ("check_viewport", "", "FAIL"),
    ("check_viewport", '<meta name="viewport" content="width=600">', "WARN"),
    ("check_skip_link", '<a href="#main">Saltar al contenido</a>', "PASS"),
    ("check_skip_link", '<a href="/x">Saltar</a>', "FAIL"),
    ("check_form_labels", '<input type="submit"><input type="reset">', "NA"),
    ("check_form_labels", "<label>Nombre <input></label>", "PASS"),
    ("check_form_labels", '<label for="a">A</label><input id="a">', "PASS"),
    ("check_form_labels", "<label>Nombre</label><input>", "FAIL"),
    ("check_jsonld", "", "WARN"),
    ("check_jsonld", '<script type="application/ld+json">{roto</script>', "FAIL"),
    ("check_content_parity", "<script>" + "palabra " * 80 + "</script>", "WARN"),
    ("check_content_parity", "<style>" + "a " * 80 + "</style>", "WARN"),
    ("check_content_parity", "<p>" + "palabra " * 80 + "</p>", "PASS"),
    ("check_charset", '<meta charset="utf-8">', "PASS"),
    ("check_charset", '<meta http-equiv="Content-Type" content="text/html; charset=UTF-8">', "PASS"),
    ("check_charset", "", "WARN"),
    ("check_og_tags", "", "WARN"),
    ("check_og_tags", '<meta property="og:title" content="t">', "WARN"),
    ("check_cookie_banner", "", "WARN"),
    ("check_cookie_banner", '<script src="https://cdn.test/cookieconsent.js"></script>', "PASS"),
]


@pytest.mark.parametrize(("check", "html", "status"), CASES)
def test_control(check: str, html: str, status: str) -> None:
    assert getattr(audit_page, check)(page(html))["status"] == status


def test_jsonld_lee_el_grafo() -> None:
    html = '<script type="application/ld+json">{"@graph": [{"@type": "Organization"}, {"@type": ["A", "B"]}]}</script>'
    assert audit_page.check_jsonld(page(html))["evidencia"] == "Tipos: A,B, Organization"


@pytest.mark.parametrize(
    ("html", "local", "status"),
    [
        ("", False, "WARN"),
        ('<link rel="canonical" href="/a">', False, "PASS"),
        ('<link rel="canonical" href="https://x.test/b">', False, "WARN"),
        ('<link rel="canonical" href="/a"><link rel="canonical" href="/b">', False, "FAIL"),
        ('<link rel="canonical" href="/a">', True, "PASS"),
    ],
)
def test_canonical(html: str, local: bool, status: str) -> None:
    assert audit_page.check_canonical(page(html), "https://x.test/a", local)["status"] == status


@pytest.mark.parametrize(
    ("headers", "url", "https", "security"),
    [
        ({}, "http://x.test", "FAIL", "FAIL"),
        ({"strict-transport-security": "1", "referrer-policy": "x"}, "https://x.test", "PASS", "WARN"),
        ({}, "https://x.test", "WARN", "FAIL"),
    ],
)
def test_cabeceras(headers: dict[str, str], url: str, https: str, security: str) -> None:
    assert audit_page.check_https(url, url, headers, False)["status"] == https
    assert audit_page.check_security_headers(headers, False)["status"] == security


def test_contenido_mixto() -> None:
    parser = page('<img src="http://x.test/a.png">')
    assert audit_page.check_mixed_content(parser, "https://x.test", False)["status"] == "FAIL"
    assert audit_page.check_mixed_content(parser, "http://x.test", False)["status"] == "NA"


@pytest.mark.parametrize(
    ("text", "blocked"),
    [
        ("User-agent: *\nDisallow: /", True),
        ("User-agent: GPTBot\nDisallow: /\n\nUser-agent: *\nDisallow: /admin", False),
        ("User-agent: GPTBot\nUser-agent: *\nDisallow: / # todo", True),
        ("User-agent: *\nDisallow:\nUser-agent: Bot\nDisallow: /", False),
        ("User-agent: *\nDisallow: /\nAllow: /", False),
        ("Disallow: /", False),
    ],
)
def test_solo_bloquea_todo_el_grupo_general(text: str, blocked: bool) -> None:
    assert audit_page._blocks_every_crawler(text) is blocked


@pytest.fixture
def site() -> Iterator[tuple[str, dict[str, tuple[int, bytes]]]]:
    """Servidor en 127.0.0.1 con las rutas que ponga cada prueba."""
    routes: dict[str, tuple[int, bytes]] = {}

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            code, body = routes.get(self.path, (404, b""))
            self.send_response(code)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: object) -> None:
            return

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    yield f"http://127.0.0.1:{server.server_port}", routes
    server.shutdown()
    server.server_close()
    thread.join()


@pytest.fixture(autouse=True)
def _sin_proxy(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("no_proxy", "127.0.0.1")


def _status(result: dict[str, Any], key: str) -> str:
    return str(next(c["status"] for c in result["checks"] if c["script_key"] == key))


def test_auditoria_en_linea(site: tuple[str, dict[str, tuple[int, bytes]]]) -> None:
    base, routes = site
    routes["/"] = (200, b"<html lang='es'><h1>a</h1>")
    routes["/robots.txt"] = (200, b"User-agent: *\nDisallow: /admin\nSitemap: /sitemap.xml\n")
    routes["/sitemap.xml"] = (200, b"<urlset><url></url></urlset>")
    result = audit_page.audit(url=base + "/")
    assert result["error"] is None
    assert result["http"]["status"] == audit_page.HTTP_OK
    assert len(result["checks"]) == ALL_CHECKS
    assert (_status(result, "robots_txt"), _status(result, "sitemap")) == ("PASS", "PASS")


def test_robots_y_sitemap_ausentes_o_bloqueantes(site: tuple[str, dict[str, tuple[int, bytes]]]) -> None:
    base, routes = site
    assert audit_page.check_robots_txt(base, False)["evidencia"] == "robots.txt HTTP 404"
    assert audit_page.check_sitemap(base, "", False)["status"] == "WARN"
    routes["/robots.txt"] = (200, b"User-agent: *\nDisallow: /\n")
    assert audit_page.check_robots_txt(base, False)["status"] == "FAIL"


def test_errores_de_red(site: tuple[str, dict[str, tuple[int, bytes]]]) -> None:
    base, _ = site
    assert audit_page.audit(url=base + "/no")["error"] == f"HTTP 404 en {base}/no"
    unreachable = audit_page.audit(url="http://127.0.0.1:1/")
    assert unreachable["error"].startswith("URLError")
    assert audit_page.check_robots_txt("http://127.0.0.1:1/", False)["status"] == "WARN"


@pytest.mark.parametrize("url", ["file:///etc/hostname", "ftp://x.test/", "sin-esquema"])
def test_solo_se_descarga_por_http(url: str, capsys: pytest.CaptureFixture[str]) -> None:
    result = audit_page.audit(url=url)
    assert "solo se admiten URL http(s)" in result["error"]
    assert result["checks"] == []
    run: Callable[[list[str]], int] = audit_page.main
    assert run([url]) == RC_ERROR
