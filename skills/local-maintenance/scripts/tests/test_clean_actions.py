"""Acciones de limpieza: qué orden lanza cada una y cuándo se da por fallida.

Ninguna prueba toca el sistema: las órdenes se capturan, salvo el borrado por
antigüedad, que se ejerce de verdad dentro de `tmp_path`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import time
from collections.abc import Callable
from pathlib import Path
from types import SimpleNamespace

import clean_routine as cr
import pytest

KEEP = 5
RC_FAILED = 1
RC_BLOCKED = 3
RC_USAGE = 2
DAY = 86_400
Commands = list[str]


@pytest.fixture(autouse=True)
def _estado_limpio(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(cr, "_STATE", cr._CleanState())
    monkeypatch.setattr(cr, "ACTION_RESULTS", [])


@pytest.fixture
def spy(monkeypatch: pytest.MonkeyPatch) -> Callable[..., Commands]:
    """Captura las órdenes y responde a todas con el mismo código."""

    def install(rc: int = 0, out: str = "") -> Commands:
        seen: Commands = []

        def capture(cmd: str, timeout: int = 10) -> tuple[int, str]:
            seen.append(cmd)
            return rc, out

        def run(cmd: str, timeout: int = 10) -> str:
            seen.append(cmd)
            return out

        monkeypatch.setattr(cr, "run_capture", capture)
        monkeypatch.setattr(cr, "run", run)
        monkeypatch.setattr(cr, "which", lambda cmd: f"/usr/bin/{cmd}")
        return seen

    return install


@pytest.mark.parametrize(
    ("mgr", "action", "fragment"),
    [
        ("pacman", cr.clean_package_cache, "paccache -r -k 5"),
        ("apt", cr.clean_package_cache, "apt-get autoclean"),
        ("dnf", cr.clean_package_cache, "dnf clean packages -y"),
        ("pacman", cr.clean_orphans, "pacman -Rns --noconfirm uno 'dos;x'"),
        ("apt", cr.clean_orphans, "apt autoremove --purge -y"),
        ("dnf", cr.clean_orphans, "dnf autoremove -y"),
        ("apt", cr.clean_needrestart, "needrestart -r a"),
        ("apt", cr.update_firmware, "fwupdmgr update"),
        ("apt", cr.clean_journal, "--vacuum-time='7d; x' --vacuum-size=500M"),
    ],
)
def test_orden_y_fallo_de_cada_accion(
    spy: Callable[..., Commands], mgr: str, action: Callable[[], int], fragment: str
) -> None:
    cr._STATE.pkg_mgr = mgr
    cr._STATE.keep_versions = KEEP
    cr._STATE.with_firmware = True
    cr._STATE.journal_vacuum_time = "7d; x"
    seen = spy(0, "uno\ndos;x\n")
    assert action() == 0
    assert any(fragment in cmd for cmd in seen)

    spy(1, "uno\n")
    with pytest.raises(RuntimeError):
        action()


def test_sin_huerfanos_no_llama_a_pacman_rns(spy: Callable[..., Commands]) -> None:
    cr._STATE.pkg_mgr = "pacman"
    seen = spy(0, "")
    assert cr.clean_orphans() == 0
    assert not any("-Rns" in cmd for cmd in seen)


def test_firmware_sin_nada_que_actualizar_no_es_un_fallo(spy: Callable[..., Commands]) -> None:
    cr._STATE.with_firmware = True
    spy(2)
    assert cr.update_firmware() == 0


def test_firmware_exige_peticion_explicita(spy: Callable[..., Commands]) -> None:
    seen = spy()
    assert cr.update_firmware() == 0
    assert seen == []


def test_herramientas_opcionales_ausentes(spy: Callable[..., Commands], monkeypatch: pytest.MonkeyPatch) -> None:
    seen = spy()
    monkeypatch.setattr(cr, "which", lambda cmd: None)
    assert cr.clean_needrestart() == 0
    assert cr.update_firmware() == 0
    assert seen == []


def test_temporales(spy: Callable[..., Commands], capsys: pytest.CaptureFixture[str]) -> None:
    seen = spy()
    assert cr.clean_temp() == 0
    assert [cmd.split()[1] for cmd in seen] == ["/tmp", "/var/tmp"]
    assert "Temporales limpiados" in capsys.readouterr().out

    spy(1)
    assert cr.clean_temp() == 0
    assert "Limpieza parcial" in capsys.readouterr().out

    spy(124)
    with pytest.raises(RuntimeError):
        cr.clean_temp()


def test_borra_solo_lo_antiguo_y_dentro_de_la_ruta(tmp_path: Path) -> None:
    root = tmp_path / "con espacio"
    root.mkdir()
    outside = tmp_path / "con"
    old, new = root / "viejo", root / "nuevo"
    for path in (old, new, outside):
        path.write_text("x", encoding="utf-8")
    stamp = time.time() - 40 * DAY
    os.utime(old, (stamp, stamp))
    os.utime(outside, (stamp, stamp))
    assert cr._delete_old_files(str(root), "-atime +30")
    assert (old.exists(), new.exists(), outside.exists()) == (False, True, True)


def test_cache_de_usuario_respeta_navegadores_y_rutas_con_espacios(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    home = tmp_path / "mi casa"
    cache = home / ".cache"
    stamp = time.time() - 40 * DAY
    kept, dropped = cache / "mozilla" / "a", cache / "otra" / "b"
    thumb = cache / "thumbnails" / "c.png"
    outside = tmp_path / "mi"
    for path in (kept, dropped, thumb, outside):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("x", encoding="utf-8")
        os.utime(path, (stamp, stamp))
    monkeypatch.setenv("HOME", str(home))
    assert cr.clean_userspace_caches() == 0
    assert (kept.exists(), dropped.exists(), thumb.exists(), outside.exists()) == (True, False, False, True)


@pytest.mark.parametrize(
    ("rc", "out", "message"),
    [(0, "", "Sin servicios fallidos"), (0, "a.service\n", "1 servicios"), (1, "", "No se pudo comprobar")],
)
def test_verificacion_posterior(
    spy: Callable[..., Commands], capsys: pytest.CaptureFixture[str], rc: int, out: str, message: str
) -> None:
    spy(rc, out)
    cr.verify_clean()
    assert message in capsys.readouterr().out


def _snapshot(base: Path, **changes: object) -> Path:
    path = base / "s1"
    (path / "sub").mkdir(parents=True)
    (path / "a.txt").write_text("a", encoding="utf-8")
    (path / "sub" / "b.txt").write_text("b", encoding="utf-8")
    meta: dict[str, object] = {
        "id": "s1",
        "target_host": "h",
        "backend": "tar-config",
        "coverage": "x",
        "content_hash": hashlib.sha256(b"ab").hexdigest(),
        "recovery_scope": "partial",
        "backend_status": "ok",
        "backend_required": True,
    }
    meta.update(changes)
    (path / "metadata.json").write_text(json.dumps(meta), encoding="utf-8")
    return path


def test_snapshot_valido(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("SNAPSHOT_DIR", str(tmp_path))
    path = _snapshot(tmp_path)
    assert cr.validate_snapshot("s1") == (True, str(path))
    assert cr._handle_validate_snapshot({"snapshot_id": "s1"}) == 0


@pytest.mark.parametrize(
    ("changes", "message"),
    [
        ({"id": "otro"}, "does not match"),
        ({"backend": " "}, "missing required field: backend"),
        ({"backend_status": "failed"}, "backend_status=failed"),
        ({"recovery_scope": "none"}, "recovery_scope insufficient"),
        ({"content_hash": "0"}, "content_hash mismatch"),
    ],
)
def test_snapshot_rechazado(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, changes: dict[str, object], message: str
) -> None:
    monkeypatch.setenv("SNAPSHOT_DIR", str(tmp_path))
    _snapshot(tmp_path, **changes)
    ok, detail = cr.validate_snapshot("s1")
    assert not ok
    assert message in detail


@pytest.mark.parametrize(("content", "message"), [("{", "unreadable"), ("[]", "must be an object"), (None, "missing")])
def test_metadatos_ilegibles(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, content: str | None, message: str
) -> None:
    monkeypatch.setenv("SNAPSHOT_DIR", str(tmp_path))
    (tmp_path / "s1").mkdir()
    if content is not None:
        (tmp_path / "s1" / "metadata.json").write_text(content, encoding="utf-8")
    assert message in cr.validate_snapshot("s1")[1]
    assert cr._handle_validate_snapshot({"snapshot_id": "s1"}) == RC_FAILED


@pytest.mark.parametrize("bad", ["", "..", "a/b", "no-existe"])
def test_identificador_de_snapshot_invalido(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, bad: str) -> None:
    monkeypatch.setenv("SNAPSHOT_DIR", str(tmp_path))
    assert not cr.validate_snapshot(bad)[0]


def test_crear_snapshot_guarda_el_id_solo_si_sale_bien(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    calls: list[tuple[str, str]] = []

    def backend(sid: str, base: str) -> int:
        calls.append((sid, base))
        return 0

    monkeypatch.setattr("snapshot_state.create_snapshot_backend", backend)
    assert cr._handle_create_snapshot({"snapshot_dir": str(tmp_path)}) == 0
    assert calls == [(cr._STATE.snapshot_id, str(tmp_path))]
    assert cr._STATE.snapshot_id.startswith("snap-")
    monkeypatch.setattr("snapshot_state.create_snapshot_backend", lambda sid, base: RC_FAILED)
    assert cr._handle_create_snapshot({}) == RC_FAILED


def test_parametros_aprobados_mandan_sobre_el_estado() -> None:
    plan = {
        "snapshot_id": "s",
        "pkg_mgr": "dnf",
        "keep_versions": "5",
        "journal_time": "1d",
        "journal_size": "1M",
        "with_firmware": 1,
    }
    cr.apply_operation_params(plan)
    assert cr.effective_operation_params() == {**plan, "keep_versions": KEEP, "with_firmware": True}
    cr.apply_operation_params(dict.fromkeys(plan))
    assert cr._STATE.pkg_mgr == "dnf"


@pytest.mark.parametrize("value", ["-1", "tres"])
def test_versiones_a_conservar_invalidas(value: str) -> None:
    with pytest.raises(SystemExit) as error:
        cr.build_parser().parse_args(["--keep-versions", value])
    assert error.value.code == RC_USAGE


def _registry(monkeypatch: pytest.MonkeyPatch, outcomes: dict[str, str]) -> list[str]:
    seen: list[str] = []

    def run_registered(op: str, params: dict[str, object], target: str = ".") -> SimpleNamespace:
        seen.append(op)
        outcome = outcomes.get(op, "succeeded")
        return SimpleNamespace(outcome=outcome, detail="d", returncode=0 if outcome == "succeeded" else 1, run_id="r")

    monkeypatch.setattr(cr, "run_registered", run_registered)
    monkeypatch.setattr(cr, "detect_pkg_mgr", lambda: "apt")
    monkeypatch.setattr(cr, "verify_clean", lambda: None)
    return seen


@pytest.mark.parametrize(
    ("outcomes", "expected"),
    [
        ({}, 0),
        ({"clean_temp": "failed"}, RC_FAILED),
        ({"clean_temp": "blocked"}, RC_BLOCKED),
        ({"clean_temp": "blocked", "clean_journal": "failed"}, RC_FAILED),
    ],
)
def test_ejecucion_completa(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, outcomes: dict[str, str], expected: int
) -> None:
    monkeypatch.setenv("SNAPSHOT_DIR", str(tmp_path))
    _snapshot(tmp_path)
    seen = _registry(monkeypatch, outcomes)
    out = tmp_path / "salida.json"
    assert cr.main(["--execute", "--snapshot-id", "s1", "--json", str(out)]) == expected
    assert "update_firmware" not in seen
    summary = json.loads(out.read_text(encoding="utf-8"))["summary"]
    assert summary["failed"] == len(outcomes)
    assert summary["skipped"] == 1


@pytest.mark.parametrize(("outcome", "expected"), [("blocked", RC_BLOCKED), ("failed", RC_FAILED)])
def test_sin_snapshot_no_se_limpia_nada(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, outcome: str, expected: int
) -> None:
    seen = _registry(monkeypatch, {"create_snapshot": outcome})
    out = tmp_path / "salida.json"
    assert cr.main(["--execute", "--json", str(out)]) == expected
    assert seen == ["create_snapshot"]
    assert out.is_file()


def test_snapshot_invalido_detiene_la_limpieza(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("SNAPSHOT_DIR", str(tmp_path))
    seen = _registry(monkeypatch, {"validate_snapshot": "failed"})
    assert cr.main(["--execute", "--snapshot-id", "s1"]) == RC_FAILED
    assert seen == ["validate_snapshot"]


def test_sin_gestor_de_paquetes(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(cr, "detect_pkg_mgr", lambda: "")
    assert cr.main([]) == RC_FAILED


def test_json_que_no_se_puede_escribir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    _registry(monkeypatch, {})
    assert cr.main(["--json", str(tmp_path / "no" / "existe.json")]) == RC_FAILED


def test_los_handlers_aplican_los_parametros(monkeypatch: pytest.MonkeyPatch) -> None:
    handlers: dict[str, Callable[[dict[str, object]], int | None]] = {}
    monkeypatch.setattr(cr, "register_handler", handlers.__setitem__)
    monkeypatch.setattr(cr, "clean_journal", lambda: 0)
    monkeypatch.setattr(cr, "clean_temp", lambda: None)
    cr._register_handlers()
    assert handlers["clean_journal"]({"journal_time": "1d"}) == 0
    assert cr._STATE.journal_vacuum_time == "1d"
    assert handlers["clean_temp"]({}) is None
    assert isinstance(cr.build_parser(), argparse.ArgumentParser)
