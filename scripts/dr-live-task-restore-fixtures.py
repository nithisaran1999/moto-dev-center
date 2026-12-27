#!/usr/bin/env python3
"""Fixture-only helpers validating the live task database restore sequence.

Operates ONLY on temporary databases supplied by fixture callers. Never opens
production paths, credentials, or service state. Uses Python 3 stdlib only.
Sanitized logical digests compare row contents by hashing canonicalized tuples
without ever printing or returning row values.
"""

from __future__ import annotations

import hashlib
import os
import shutil
import sqlite3
import stat
from pathlib import Path
from typing import Any
from urllib.parse import quote

MAX_TABLES = 64
MAX_ROWS = 100_000
SIDECARS = ("-wal", "-shm", "-journal")


class FixtureAbort(Exception):
    pass


def quote_ident(name: str) -> str:
    return '"' + name.replace('"', '""') + '"'


def logical_digest(path: Path, *, immutable: bool = False) -> dict[str, Any]:
    """Sanitized logical verification of a SQLite database (including its WAL)."""
    uri = f"file:{quote(str(path))}?mode=ro" + ("&immutable=1" if immutable else "")
    conn = sqlite3.connect(uri, uri=True, timeout=1.0)
    try:
        integrity = conn.execute("PRAGMA integrity_check").fetchall()
        fk = conn.execute("PRAGMA foreign_key_check").fetchall()
        version = int(conn.execute("PRAGMA user_version").fetchone()[0])
        tables = [
            r[0]
            for r in conn.execute(
                "SELECT name FROM sqlite_master WHERE type='table' "
                "AND name NOT LIKE 'sqlite_%' ORDER BY name LIMIT ?",
                (MAX_TABLES + 1,),
            ).fetchall()
        ]
        if len(tables) > MAX_TABLES:
            raise FixtureAbort("table count exceeds fixture bound")
        h = hashlib.sha256()
        counts: dict[str, int] = {}
        for table in tables:
            h.update(table.encode("utf-8") + b"\0")
            cols = ",\n".join(quote_ident(r[1]) for r in conn.execute(f"PRAGMA table_info({quote_ident(table)})"))
            rows = conn.execute(f"SELECT * FROM {quote_ident(table)} ORDER BY {cols}")
            n = 0
            for row in rows:
                n += 1
                if n > MAX_ROWS:
                    raise FixtureAbort("row count exceeds fixture bound")
                for value in row:
                    h.update(b"N" if value is None else repr(value).encode("utf-8"))
                    h.update(b"\x1f")
                h.update(b"\x1e")
            counts[table] = n
    except sqlite3.DatabaseError as exc:
        raise FixtureAbort(f"SQLite logical verification failed ({type(exc).__name__})") from exc
    finally:
        conn.close()
    return {
        "integrity_check": "ok" if integrity == [("ok",)] else "failed",
        "foreign_key_check": "empty" if not fk else "violations",
        "user_version": version,
        "tables": tables,
        "row_counts": counts,
        "logical_digest": h.hexdigest(),
    }


def assert_no_writers(db: Path) -> None:
    """Quiescence check: no other writer holds a lock on the database."""
    conn = sqlite3.connect(str(db), timeout=0.0, isolation_level=None)
    try:
        conn.execute("PRAGMA busy_timeout = 0")
        conn.execute("BEGIN IMMEDIATE")
        conn.execute("ROLLBACK")
    except sqlite3.OperationalError as exc:
        raise FixtureAbort(f"database still has a writer ({exc})") from exc
    finally:
        conn.close()


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def preserve_original(db: Path, preserve_dir: Path) -> dict[str, Any]:
    """Preserve coherent original DB + WAL/SHM/journal before touching live state."""
    preserve_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    os.chmod(preserve_dir, 0o700)
    files: dict[str, str] = {}
    for suffix in ("", *SIDECARS):
        src = Path(str(db) + suffix)
        if src.is_symlink():
            raise FixtureAbort(f"unsafe symlinked source: {src.name}")
        if src.is_file():
            dst = preserve_dir / f"tasks.sqlite3{suffix}"
            if dst.exists() or dst.is_symlink():
                raise FixtureAbort(f"refusing overwrite: {dst.name}")
            fd = os.open(str(dst), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
            with os.fdopen(fd, "wb") as out, src.open("rb") as inp:
                shutil.copyfileobj(inp, out)
                out.flush()
                os.fsync(out.fileno())
            os.chmod(dst, 0o600)
            files[dst.name] = sha256(dst)
    if "tasks.sqlite3" not in files:
        raise FixtureAbort("original database missing during preservation")
    # Verify the preserved DB + its preserved WAL are logically coherent.
    preserved_meta = logical_digest(preserve_dir / "tasks.sqlite3")
    return {"files": files, "logical": preserved_meta}


def reconcile_live_sidecars(db: Path) -> list[str]:
    """Remove only stale live sidecars after original preservation."""
    removed = []
    for suffix in SIDECARS:
        side = Path(str(db) + suffix)
        if side.is_symlink():
            raise FixtureAbort(f"unsafe symlinked live sidecar: {side.name}")
        if side.exists():
            side.unlink()
            removed.append(side.name)
    return removed


def prepare_replacement(
    backup: Path,
    live_db: Path,
    expected: dict[str, Any],
    label: str,
    owner_uid: int,
) -> Path:
    """Create and validate a durable staged replacement before atomic rename."""
    if sha256(backup) != expected["backup_sha256"]:
        raise FixtureAbort("backup checksum mismatch")
    tmp = live_db.parent / f"tasks.sqlite3.restore.{label}"
    fd = os.open(str(tmp), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    try:
        with os.fdopen(fd, "wb") as out, backup.open("rb") as inp:
            shutil.copyfileobj(inp, out)
            out.flush()
            os.fsync(out.fileno())
        os.chmod(tmp, 0o600)
        if os.geteuid() == 0:
            os.chown(tmp, owner_uid, owner_uid)
        # Immutable read avoids creating -wal/-shm sidecars for the temporary
        # filename before atomic rename; the staged copy is fully self-contained.
        meta = logical_digest(tmp, immutable=True)
        for key in ("integrity_check", "foreign_key_check", "user_version", "tables", "row_counts", "logical_digest"):
            if meta[key] != expected["logical"][key]:
                raise FixtureAbort(f"staged replacement {key} mismatch")
        st = tmp.lstat()
        if stat.S_IMODE(st.st_mode) != 0o600 or st.st_uid != owner_uid:
            raise FixtureAbort("staged replacement ownership/mode mismatch")
        return tmp
    except BaseException:
        for suffix in SIDECARS:
            Path(str(tmp) + suffix).unlink(missing_ok=True)
        tmp.unlink(missing_ok=True)
        raise


def atomic_replace(tmp: Path, live_db: Path, owner_uid: int, dir_mode: int = 0o700) -> None:
    """Atomic same-directory rename with directory fsync and no stale sidecars."""
    os.replace(tmp, live_db)
    st = live_db.lstat()
    if stat.S_IMODE(st.st_mode) != 0o600 or st.st_uid != owner_uid:
        raise FixtureAbort("replaced database ownership/mode mismatch")
    dir_fd = os.open(str(live_db.parent), os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(dir_fd)
    finally:
        os.close(dir_fd)
    if stat.S_IMODE(live_db.parent.lstat().st_mode) != dir_mode:
        raise FixtureAbort("live database directory mode mismatch")
    for suffix in SIDECARS:
        if Path(str(live_db) + suffix).exists():
            raise FixtureAbort("stale WAL/SHM attached to restored database")


def recover_original(preserve_dir: Path, live_db: Path, expected_original: dict[str, Any], owner_uid: int) -> None:
    """Restore the coherent preserved original (including WAL) on failure."""
    for suffix in SIDECARS:
        Path(str(live_db) + suffix).unlink(missing_ok=True)
    original = preserve_dir / "tasks.sqlite3"
    tmp = live_db.parent / f"tasks.sqlite3.recovery.{os.getpid()}"
    fd = os.open(str(tmp), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    try:
        with os.fdopen(fd, "wb") as out, original.open("rb") as inp:
            shutil.copyfileobj(inp, out)
            out.flush()
            os.fsync(out.fileno())
        os.chmod(tmp, 0o600)
        if os.geteuid() == 0:
            os.chown(tmp, owner_uid, owner_uid)
        os.replace(tmp, live_db)
    except BaseException:
        tmp.unlink(missing_ok=True)
        raise
    # Restore authoritative preserved WAL/journal; -shm is derived and rebuilt by SQLite.
    for suffix in ("-wal", "-journal"):
        src = preserve_dir / f"tasks.sqlite3{suffix}"
        if src.is_file():
            dst = Path(str(live_db) + suffix)
            if dst.exists() or dst.is_symlink():
                raise FixtureAbort(f"unexpected live sidecar during recovery: {dst.name}")
            fd = os.open(str(dst), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
            with os.fdopen(fd, "wb") as out, src.open("rb") as inp:
                shutil.copyfileobj(inp, out)
                out.flush()
                os.fsync(out.fileno())
            os.chmod(dst, 0o600)
            if os.geteuid() == 0:
                os.chown(dst, owner_uid, owner_uid)
    if logical_digest(live_db) != expected_original["logical"]:
        raise FixtureAbort("recovered original logical verification failed")
