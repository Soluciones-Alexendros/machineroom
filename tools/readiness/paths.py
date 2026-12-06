"""Path confinement helpers for readiness CLI and adapters."""

from __future__ import annotations

import os
from pathlib import Path


class PathEscapeError(ValueError):
    """Path escapes the allowed root (symlink or relative escape)."""


def resolve_confined(path: Path, root: Path) -> Path:
    """Resolve path and ensure it stays under root.

    Rejects symlink escapes and ``..`` traversal out of root.
    """
    root_resolved = root.resolve(strict=False)
    # Resolve intermediate symlinks carefully: walk parents.
    candidate = path if path.is_absolute() else root_resolved / path
    try:
        resolved = candidate.resolve(strict=False)
    except OSError as exc:
        raise PathEscapeError(f"cannot resolve path: {exc}") from exc
    try:
        resolved.relative_to(root_resolved)
    except ValueError as exc:
        raise PathEscapeError(f"path escapes root {root_resolved}: {resolved}") from exc
    # Also reject if any parent component is a symlink pointing outside.
    cur = Path(resolved.anchor) if resolved.is_absolute() else Path()
    for part in resolved.parts[1:] if resolved.is_absolute() else resolved.parts:
        cur = cur / part
        if cur.is_symlink():
            link_target = cur.resolve(strict=False)
            try:
                link_target.relative_to(root_resolved)
            except ValueError as exc:
                raise PathEscapeError(f"symlink escapes root: {cur} -> {link_target}") from exc
    return resolved


def assert_out_outside_repo(out_dir: Path, repo: Path) -> None:
    """Require --out to be outside the audited checkout."""
    out_r = out_dir.resolve(strict=False)
    repo_r = repo.resolve(strict=False)
    try:
        out_r.relative_to(repo_r)
    except ValueError:
        return
    raise PathEscapeError(f"--out must be outside repo checkout: {out_r} is under {repo_r}")


def atomic_write_text(path: Path, text: str, *, encoding: str = "utf-8") -> None:
    """Write via temporary sibling then rename (atomic on same filesystem)."""
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        tmp.write_text(text, encoding=encoding)
        os.replace(tmp, path)
    finally:
        if tmp.exists():
            tmp.unlink(missing_ok=True)
