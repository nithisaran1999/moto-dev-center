#!/usr/bin/env python3
"""Read only PRAGMA user_version from an existing owner-only SQLite database.

This reviewed helper MUST be executed as the database owner UID/GID (never as
root). It verifies absolute non-symlink paths, regular owner-only files and
sidecars, opens the database with a read-only query-only SQLite URI, and prints
only the integer schema version. It never reads table rows or prints secrets.
"""

from __future__ import annotations

import argparse
import fcntl
import os
import sqlite3
import stat
import sys
from pathlib import Path
from urllib.parse import quote

EXIT_ABORT = 2
MAX_SCHEMA_VERSION = 1_000_000
FORBIDDEN_ROOT_PYTHON_ENV = (
    "PYTHONPATH",
    "PYTHONHOME",
    "PYTHONINSPECT",
    "PYTHONSTARTUP",
    "PYTHONUSERBASE",
    "PYTHONPLATLIBDIR",
)


class Abort(Exception):
    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


def has_symlink_component(path: Path) -> bool:
    if path.is_symlink():
        return True
    current = Path(path.anchor)
    for part in path.parts[1:]:
        current = current / part
        if current.is_symlink():
            return True
    return False


def assert_safe_source(info: os.stat_result) -> None:
    if not stat.S_ISREG(info.st_mode):
        raise Abort("helper source must be a regular file")
    if stat.S_IMODE(info.st_mode) & 0o022:
        raise Abort("helper must not be group/world writable")
    if os.geteuid() == 0:
        if info.st_uid != 0 or info.st_gid != 0:
            raise Abort("root execution requires a root-owned helper")
        for key in FORBIDDEN_ROOT_PYTHON_ENV:
            if key in os.environ:
                raise Abort(f"unsafe Python environment variable: {key}")


def assert_safe_execution_context(script_path: str) -> None:
    if script_path == "-":
        if fcntl.fcntl(0, fcntl.F_GETFL) & os.O_ACCMODE != os.O_RDONLY:
            raise Abort("helper source descriptor must be read-only")
        assert_safe_source(os.fstat(0))
        return
    if not os.path.isabs(script_path):
        raise Abort("helper path must be absolute")
    helper = Path(script_path)
    if has_symlink_component(helper):
        raise Abort("helper path must not contain symlinks")
    assert_safe_source(helper.lstat())


def check_regular_owner_file(path: Path, uid: int) -> None:
    try:
        info = path.lstat()
    except OSError as exc:
        raise Abort(f"cannot stat database path: {exc.strerror}") from exc
    if not stat.S_ISREG(info.st_mode):
        raise Abort("database path is not a regular file")
    if info.st_uid != uid:
        raise Abort("database file is not owned by the invoking UID")
    if stat.S_IMODE(info.st_mode) != 0o600:
        raise Abort("database file must have owner-only mode 0600")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", required=True)
    parser.add_argument("--expected-uid", type=int, required=True)
    args = parser.parse_args(argv)
    db = Path(args.db)
    if not db.is_absolute() or ".." in db.parts or has_symlink_component(db):
        raise Abort("database path must be absolute without symlinks or traversal")
    if args.expected_uid <= 0 or args.expected_uid != os.geteuid():
        raise Abort("helper must run as the expected non-root database owner")
    return args


def read_user_version(db: Path, uid: int) -> int:
    check_regular_owner_file(db, uid)
    for suffix in ("-wal", "-shm"):
        sidecar = Path(f"{db}{suffix}")
        if sidecar.exists() or sidecar.is_symlink():
            check_regular_owner_file(sidecar, uid)
    uri = f"file:{quote(str(db))}?mode=ro&query_only=ON"
    try:
        connection = sqlite3.connect(uri, uri=True, timeout=1.0)
        try:
            connection.execute("PRAGMA busy_timeout = 1000")
            row = connection.execute("PRAGMA user_version").fetchone()
        finally:
            connection.close()
    except sqlite3.Error as exc:
        raise Abort(f"read-only schema query failed: {type(exc).__name__}") from exc
    if row is None or not isinstance(row[0], int) or not 0 <= row[0] <= MAX_SCHEMA_VERSION:
        raise Abort("invalid or unknown database schema version")
    return row[0]


def main(argv: list[str]) -> int:
    try:
        assert_safe_execution_context(sys.argv[0])
        args = parse_args(argv)
        version = read_user_version(Path(args.db), args.expected_uid)
    except Abort as exc:
        print(f"ABORT ({EXIT_ABORT}): {exc.reason}", file=sys.stderr)
        return EXIT_ABORT
    except Exception as exc:  # noqa: BLE001 - never leak database contents in tracebacks
        print(f"ABORT ({EXIT_ABORT}): unexpected error ({type(exc).__name__})", file=sys.stderr)
        return EXIT_ABORT
    print(version)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
