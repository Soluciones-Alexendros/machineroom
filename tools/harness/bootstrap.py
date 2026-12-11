"""Safe extraction of a previously authenticated machineroom release archive."""

from __future__ import annotations

import argparse
import errno
import hashlib
import io
import json
import shutil
import sys
import tarfile
import tempfile
from pathlib import Path, PurePosixPath

MAX_FILES = 10_000
MAX_TOTAL_BYTES = 100 * 1024 * 1024
LOCK_NAME = "machineroom.lock"


def _member_path(name: str) -> PurePosixPath:
    if not name or "\\" in name:
        raise ValueError(f"invalid archive path: {name!r}")
    path = PurePosixPath(name)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError(f"archive path escape rejected: {name!r}")
    return path


def safe_extract(  # noqa: C901, PLR0912  # zip slip + size gates need explicit branches
    archive_path: Path,
    destination: Path,
    *,
    max_files: int = MAX_FILES,
    max_total_bytes: int = MAX_TOTAL_BYTES,
) -> None:
    """Inspect all members before creating a new private extraction directory."""
    archive_path = archive_path.resolve()
    destination = destination.resolve()
    if destination.exists():
        raise ValueError(f"extraction destination must be new: {destination}")
    if not destination.parent.is_dir():
        raise ValueError(f"extraction parent missing: {destination.parent}")
    created = False
    try:
        with tarfile.open(archive_path, "r:*") as archive:
            members = archive.getmembers()
            if len(members) > max_files:
                raise ValueError("archive file quota exceeded")
            total = sum(member.size for member in members if member.isfile())
            if total > max_total_bytes:
                raise ValueError("archive total byte quota exceeded")
            seen: set[str] = set()
            for member in members:
                member_path = _member_path(member.name)
                if str(member_path) in seen:
                    raise ValueError(f"duplicate archive member: {member_path}")
                seen.add(str(member_path))
                if member.issym() or member.islnk():
                    raise ValueError(f"archive link rejected: {member.name}")
                if not (member.isfile() or member.isdir()):
                    raise ValueError(f"special archive member rejected: {member.name}")
            destination.mkdir(mode=0o700)
            created = True
            for member in members:
                output_path = destination / str(_member_path(member.name))
                if member.isdir():
                    output_path.mkdir(parents=True, exist_ok=True)
                    continue
                output_path.parent.mkdir(parents=True, exist_ok=True)
                source = archive.extractfile(member)
                if source is None:
                    raise ValueError(f"unreadable archive member: {member.name}")
                with source, output_path.open("xb") as output:
                    shutil.copyfileobj(source, output)
                output_path.chmod(member.mode & 0o777)
    except Exception:
        if created:
            shutil.rmtree(destination)
        raise


def persist_release(archive: Path, store: Path, version: str) -> Path:
    """Atomically publish a verified archive to a stable, content-addressed path."""
    with archive.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    store.mkdir(mode=0o700, parents=True, exist_ok=True)
    package = store / digest
    with tempfile.TemporaryDirectory(dir=store) as tmp:
        extracted = Path(tmp) / "extracted"
        safe_extract(archive, extracted)
        source = extracted / f"machineroom-{version}"
        if json.loads((source / "package.json").read_text())["version"] != version:
            raise ValueError("archive version differs from requested release")
        verify_release_lock(source)
        try:
            source.rename(package)
        except OSError as exc:
            if exc.errno not in {errno.ENOTEMPTY, errno.EEXIST} or package.is_symlink():
                raise
            # Reuse only a byte-identical installation, including executable modes.
            if _inventory(source) != _inventory(package):
                raise ValueError(f"installed release has changed: {package}") from exc
    return package.resolve()


def _inventory(root: Path) -> dict[str, tuple[int, str]]:
    inventory = {}
    for path in root.rglob("*"):
        if path.is_symlink():
            raise ValueError(f"unexpected release symlink: {path}")
        if path.is_file():
            with path.open("rb") as stream:
                inventory[path.relative_to(root).as_posix()] = (
                    path.stat().st_mode,
                    hashlib.file_digest(stream, "sha256").hexdigest(),
                )
    return inventory


def _lock_bytes(root: Path) -> bytes:
    files = _inventory(root)
    files.pop(LOCK_NAME, None)
    return (json.dumps({"schema_version": 1, "files": files}, sort_keys=True, indent=2) + "\n").encode()


def write_release_lock(root: Path) -> Path:
    """Write the deterministic inventory of a release-shaped tree in place."""
    root = Path(root)
    target = root / LOCK_NAME
    if target.is_symlink():
        raise ValueError(f"{LOCK_NAME} must not be a symlink: {target}")
    target.write_bytes(_lock_bytes(root))
    return target


def verify_release_lock(root: Path, *, required: bool = False) -> None:
    lock = root / LOCK_NAME
    if not required and not lock.exists() and not lock.is_symlink():
        return  # Historical, attested releases predate the lock.
    if lock.is_symlink() or not lock.is_file() or lock.read_bytes() != _lock_bytes(root):
        raise ValueError(f"{LOCK_NAME} does not match release payload: {root}")


def append_release_lock(archive: Path, version: str) -> None:
    """Include a deterministic inventory in the tar before checksumming and signing."""
    with tempfile.TemporaryDirectory() as work:
        extracted = Path(work) / "extracted"
        safe_extract(archive, extracted)
        package = extracted / f"machineroom-{version}"
        if json.loads((package / "package.json").read_text())["version"] != version:
            raise ValueError("archive version differs from requested release")
        if (package / LOCK_NAME).exists():
            raise ValueError(f"archive already includes {LOCK_NAME}")
        payload = _lock_bytes(package)
    member = tarfile.TarInfo(f"machineroom-{version}/{LOCK_NAME}")
    member.size = len(payload)
    member.mode = 0o644
    with tarfile.open(archive, "a") as tar:
        tar.addfile(member, io.BytesIO(payload))


def main() -> int:
    parser = argparse.ArgumentParser(description="Safely extract a verified machineroom archive")
    parser.add_argument("archive", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--persist-version")
    parser.add_argument("--append-lock", action="store_true")
    args = parser.parse_args()
    try:
        if args.append_lock:
            append_release_lock(args.archive, str(args.destination))
            return 0
        if args.persist_version:
            print(persist_release(args.archive, args.destination, args.persist_version))
            return 0
        safe_extract(args.archive, args.destination)
    except (ValueError, OSError, tarfile.TarError) as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1
    print(str(args.destination.resolve()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
