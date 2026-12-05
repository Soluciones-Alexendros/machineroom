"""Recoverable directory activation on Linux, preserving the public runtime path."""

from __future__ import annotations

import ctypes
import fcntl
import json
import os
import uuid
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

ROLLBACK_SLOTS = 2


def _exchange(left: Path, right: Path) -> None:
    libc = ctypes.CDLL(None, use_errno=True)
    rename = libc.renameat2
    rename.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
    rename.restype = ctypes.c_int
    # AT_FDCWD and RENAME_EXCHANGE from the Linux ABI.
    if rename(-100, os.fsencode(left), -100, os.fsencode(right), 2) != 0:
        error = ctypes.get_errno()
        raise OSError(error, f"runtime filesystem does not support atomic exchange: {os.strerror(error)}", left)


def _sync_directory(path: Path) -> None:
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


class Activation:
    def __init__(self, destination: Path) -> None:
        self.destination = destination
        self.store = destination.with_name(f".activation-{destination.name}")
        self.journal = self.store / "state.json"

    def new_slot(self) -> Path:
        return self.store / uuid.uuid4().hex

    def _slot(self, name: str) -> Path:
        if uuid.UUID(hex=name).hex != name:
            raise ValueError(f"invalid runtime activation slot: {name}")
        return self.store / name

    def _read(self) -> dict[str, Any]:
        if not self.journal.exists():
            return {"retained": []}
        state = json.loads(self.journal.read_text(encoding="utf-8"))
        if not isinstance(state, dict):
            raise ValueError(f"runtime activation state must be an object: {self.journal}")
        return state

    def _write(self, state: dict[str, Any]) -> None:
        temporary = self.store / "state.tmp"
        with temporary.open("w", encoding="utf-8") as stream:
            json.dump(state, stream)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, self.journal)
        _sync_directory(self.store)

    def _recover(self, state: dict[str, Any]) -> None:
        pending = state.get("pending")
        if pending is None:
            return
        slot = self._slot(pending["slot"])
        if self.destination.is_symlink() or slot.is_symlink():
            raise ValueError("unexpected symlink during runtime activation recovery")
        if self.destination.exists() and self.destination.stat().st_ino == pending["inode"]:
            if pending["had_runtime"]:
                _exchange(slot, self.destination)
            else:
                self.destination.rename(slot)
            _sync_directory(self.destination.parent)
            _sync_directory(self.store)
        self._write({"retained": state["retained"]})

    @contextmanager
    def locked(self) -> Iterator[None]:
        self.store.mkdir(parents=True, mode=0o700, exist_ok=True)
        if self.store.is_symlink():
            raise ValueError(f"runtime activation store is a symlink: {self.store}")
        with (self.store / "lock").open("a", encoding="utf-8") as lock:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX)
            self._recover(self._read())
            yield

    def publish_alias(self, current: Path) -> None:
        """Publish the compatibility path. The exchanged directory is the migration backup."""
        target = self.destination
        if target.is_symlink() or (target.exists() and not target.is_dir()):
            raise ValueError(f"unexpected runtime migration target: {target}")
        slot = self.new_slot()
        slot.symlink_to(os.path.relpath(current, target.parent))
        if target.exists():
            _exchange(slot, target)
        else:
            slot.rename(target)
        _sync_directory(target.parent)
        _sync_directory(self.store)

    def previous(self) -> Path | None:
        retained = self._read()["retained"]
        return self._slot(retained[0]) if retained else None

    def activate(self, slot: Path, verify: Callable[[Path], None]) -> None:
        state = self._read()
        if self.destination.is_symlink() or slot.is_symlink():
            raise ValueError("runtime activation requires real directories")
        had_runtime = self.destination.exists()
        state["pending"] = {"slot": slot.name, "inode": slot.stat().st_ino, "had_runtime": had_runtime}
        self._write(state)
        try:
            if had_runtime:
                _exchange(slot, self.destination)
            else:
                slot.rename(self.destination)
            _sync_directory(self.destination.parent)
            _sync_directory(self.store)
            verify(self.destination)
        except Exception:
            self._recover(state)
            raise
        retained = [name for name in state["retained"] if name != slot.name]
        if had_runtime:
            retained.insert(0, slot.name)
        # Older directories stay on disk as recovery backups outside the rollback window.
        self._write({"retained": retained[:ROLLBACK_SLOTS]})
