"""bootstrap.py: publication of a verified archive and its command line."""

from __future__ import annotations

import io
import json
import sys
import tarfile
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from harness import bootstrap  # noqa: E402

VERSION = "1.2.3"


def _archive(path: Path, members: dict[str, str], *, kind: bytes = tarfile.REGTYPE) -> Path:
    with tarfile.open(path, "w") as tar:
        for name, text in members.items():
            info = tarfile.TarInfo(name)
            info.type = kind
            info.size = len(text.encode()) if kind == tarfile.REGTYPE else 0
            tar.addfile(info, io.BytesIO(text.encode()))
    return path


def _release(tmp_path: Path, version: str = VERSION) -> Path:
    root = f"machineroom-{VERSION}"
    package = json.dumps({"version": version})
    return _archive(tmp_path / "release.tar", {f"{root}/package.json": package, f"{root}/a/b.txt": "x"})


def _main(monkeypatch: pytest.MonkeyPatch, *args: object) -> int:
    monkeypatch.setattr(sys, "argv", ["bootstrap.py", *map(str, args)])
    return bootstrap.main()


def test_persist_publishes_once_and_detects_drift(tmp_path: Path) -> None:
    archive = _release(tmp_path)
    store = tmp_path / "store"
    package = bootstrap.persist_release(archive, store, VERSION)
    assert (package / "a/b.txt").read_text(encoding="utf-8") == "x"
    assert bootstrap.persist_release(archive, store, VERSION) == package
    (package / "a/b.txt").write_text("changed", encoding="utf-8")
    with pytest.raises(ValueError, match="installed release has changed"):
        bootstrap.persist_release(archive, store, VERSION)
    assert [path.name for path in store.iterdir()] == [package.name]


def test_persist_never_follows_a_planted_link(tmp_path: Path) -> None:
    archive = _release(tmp_path)
    store = tmp_path / "store"
    package = bootstrap.persist_release(archive, store, VERSION)
    moved = package.rename(tmp_path / "elsewhere")
    package.symlink_to(moved)
    with pytest.raises(OSError):
        bootstrap.persist_release(archive, store, VERSION)


def test_version_mismatch_publishes_nothing(tmp_path: Path) -> None:
    archive = _release(tmp_path, "9.9.9")
    with pytest.raises(ValueError, match="differs from requested"):
        bootstrap.persist_release(archive, tmp_path / "store", VERSION)
    assert not list((tmp_path / "store").iterdir())
    with pytest.raises(ValueError, match="differs from requested"):
        bootstrap.append_release_lock(archive, VERSION)


def test_command_line(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    archive = _release(tmp_path)
    assert _main(monkeypatch, archive, tmp_path / "out") == 0
    assert capsys.readouterr().out.strip() == str(tmp_path / "out")
    assert _main(monkeypatch, archive, tmp_path / "out") == 1
    assert "ERROR: extraction destination must be new" in capsys.readouterr().err
    assert _main(monkeypatch, archive, VERSION, "--append-lock") == 0
    assert _main(monkeypatch, archive, VERSION, "--append-lock") == 1
    assert "already includes machineroom.lock" in capsys.readouterr().err
    assert _main(monkeypatch, archive, tmp_path / "store", "--persist-version", VERSION) == 0
    assert Path(capsys.readouterr().out.strip(), "machineroom.lock").is_file()
    archive.write_bytes(b"not a tar")
    assert _main(monkeypatch, archive, tmp_path / "other") == 1
    assert not (tmp_path / "other").exists()


@pytest.mark.parametrize("kind", [tarfile.FIFOTYPE, tarfile.CHRTYPE, tarfile.LNKTYPE])
def test_special_members_are_rejected(tmp_path: Path, kind: bytes) -> None:
    archive = _archive(tmp_path / "special.tar", {"dir/x": ""}, kind=kind)
    with pytest.raises(ValueError, match="rejected"):
        bootstrap.safe_extract(archive, tmp_path / "out")
    assert not (tmp_path / "out").exists()


def test_extraction_needs_a_parent_and_a_byte_quota(tmp_path: Path) -> None:
    archive = _release(tmp_path)
    with pytest.raises(ValueError, match="extraction parent missing"):
        bootstrap.safe_extract(archive, tmp_path / "missing/out")
    with pytest.raises(ValueError, match="total byte quota"):
        bootstrap.safe_extract(archive, tmp_path / "out", max_total_bytes=1)


def test_lock_must_be_a_regular_file(tmp_path: Path) -> None:
    root = tmp_path / "tree"
    root.mkdir()
    (root / bootstrap.LOCK_NAME).symlink_to(tmp_path / "victim")
    with pytest.raises(ValueError, match="must not be a symlink"):
        bootstrap.write_release_lock(root)
    with pytest.raises(ValueError, match="does not match"):
        bootstrap.verify_release_lock(root)
    (root / bootstrap.LOCK_NAME).unlink()
    bootstrap.verify_release_lock(root)
    with pytest.raises(ValueError, match="does not match"):
        bootstrap.verify_release_lock(root, required=True)
    (root / "link").symlink_to(tmp_path)
    with pytest.raises(ValueError, match="unexpected release symlink"):
        bootstrap.write_release_lock(root)
