#!/usr/bin/env python3
"""Reviewable disaster-recovery online backup and isolated restore verifier.

Coordinator/worker safety model:
- Root runs only a reviewed, hash-verified, root-owned copy with a sanitized
  Python environment. Root coordinates, validates completed snapshots, and
  preserves them in protected root-owned storage; root NEVER opens a live
  production SQLite database or its WAL/SHM sidecars.
- Each SQLite source backup runs as the existing database owner (UID/GID) with
  read-only connections (mode=ro&query_only=ON) into a private, owner-owned
  temporary snapshot directory. Root then validates the completed snapshot and
  transfers a verified root-owned copy into protected backup storage.
- Previous successful backups are never overwritten or automatically deleted.
- No live restore, no service stop, no deploy, no sudo, no sensitive output.

Fixture runs as a non-root user exercise the same staging/validation/transfer
pipeline in-process; fixture tests do NOT prove native UID isolation, which
requires operator verification on the native host.
"""

from __future__ import annotations

import argparse
import grp
import hashlib
import json
import os
import pwd
import re
import shutil
import signal
import sqlite3
import stat
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from urllib.parse import quote

EXIT_ABORT = 2  # unsafe path, permission, precondition, invalid argument, interrupt
EXIT_VERIFY = 3  # checksum/integrity/foreign-key/schema/metadata verification failure
EXIT_TIMEOUT = 4  # bounded deadline exceeded
EXIT_SOURCE_IDENTITY = 5  # source or sidecar identity changed (ownership/mode/inode/set)

NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
DEFAULT_TASK_DB = "/var/lib/moto-dev-center-tasks/tasks.sqlite3"
DEFAULT_AI_DB = "/var/lib/moto-dev-center-ai-usage/usage.sqlite3"
DEFAULT_JOBS_DB = "/var/lib/moto-dev-center-jobs/jobs.sqlite3"
DEFAULT_BACKUP_DIR = "/var/backups/moto-dev-center"
BACKUP_FILE_MODE = 0o600
BACKUP_DIR_MODE = 0o700
STAGE_DIR_MODE = 0o700
RESTORE_DIR_MODE = 0o700
BACKUP_PAGE_BATCH = 32
BACKUP_SLEEP_SECS = 0.01
MAX_TABLES = 64
MAX_SNAPSHOT_BYTES = 4 * 1024 * 1024
FORBIDDEN_ROOT_PYTHON_ENV = (
    "PYTHONPATH",
    "PYTHONHOME",
    "PYTHONINSPECT",
    "PYTHONSTARTUP",
    "PYTHONUSERBASE",
    "PYTHONPLATLIBDIR",
)


class Abort(Exception):
    def __init__(self, code: int, reason: str) -> None:
        super().__init__(reason)
        self.code = code
        self.reason = reason


@dataclass(frozen=True)
class FileStamp:
    mode: int
    uid: int
    gid: int
    ino: int
    size: int
    mtime_ns: int
    sha256: str | None = None


def stamp(path: Path, *, digest: bool = False, deadline: float | None = None) -> FileStamp:
    try:
        st = path.lstat()
    except OSError as exc:
        raise Abort(EXIT_ABORT, f"cannot stat {path.name}: {exc.strerror}") from exc
    if not stat.S_ISREG(st.st_mode):
        raise Abort(EXIT_ABORT, f"not a regular file: {path.name}")
    checksum = None
    if digest:
        try:
            h = hashlib.sha256()
            with path.open("rb") as fh:
                while True:
                    chunk = fh.read(1024 * 1024)
                    if not chunk:
                        break
                    if deadline is not None:
                        deadline_guard(deadline)
                    h.update(chunk)
            checksum = h.hexdigest()
        except OSError as exc:
            raise Abort(EXIT_ABORT, f"cannot hash {path.name}: {exc.strerror}") from exc
    return FileStamp(
        mode=stat.S_IMODE(st.st_mode),
        uid=st.st_uid,
        gid=st.st_gid,
        ino=st.st_ino,
        size=st.st_size,
        mtime_ns=st.st_mtime_ns,
        sha256=checksum,
    )


def has_symlink_component(path: Path) -> bool:
    current = Path(path.anchor)
    for part in path.parts[1:]:
        current = current / part
        if current.is_symlink():
            return True
    return False


def verify_ancestors(path: Path) -> None:
    """Reject symlink components anywhere in the path to the reviewed copy."""
    if not path.is_absolute():
        raise Abort(EXIT_ABORT, "reviewed script path must be absolute under root")
    if has_symlink_component(path):
        raise Abort(EXIT_ABORT, "reviewed script path contains symlink components")
    for parent in path.parents:
        try:
            st = os.lstat(parent)
        except OSError as exc:
            raise Abort(EXIT_ABORT, "cannot inspect reviewed script ancestors") from exc
        if stat.S_ISLNK(st.st_mode):
            raise Abort(EXIT_ABORT, f"ancestor path is a symlink: {parent}")


def deadline_guard(deadline: float) -> None:
    if time.monotonic() > deadline:
        raise Abort(EXIT_TIMEOUT, "bounded operation deadline exceeded")


def assert_safe_execution_context(script_arg: str) -> None:
    """Never execute a user-writable worktree script as root."""
    if os.geteuid() != 0:
        return
    script_path = Path(script_arg)
    if not script_path.is_absolute():
        script_path = Path.cwd() / script_path
    verify_ancestors(script_path)
    try:
        st = os.lstat(script_path)
        parent = script_path.parent
        pst = os.lstat(parent)
    except OSError as exc:
        raise Abort(EXIT_ABORT, "cannot inspect reviewed script path") from exc
    if not stat.S_ISREG(st.st_mode) or st.st_uid != 0 or (st.st_mode & 0o022):
        raise Abort(EXIT_ABORT, "root execution requires a root-owned script without group/world write")
    if pst.st_uid != 0 or (pst.st_mode & 0o022):
        raise Abort(EXIT_ABORT, "root execution requires a root-owned script directory without group/world write")
    if not os.path.isabs(sys.executable):
        raise Abort(EXIT_ABORT, "root execution requires an absolute Python interpreter path")
    leaked = [key for key in FORBIDDEN_ROOT_PYTHON_ENV if os.environ.get(key)]
    if leaked:
        raise Abort(EXIT_ABORT, f"root execution requires sanitized Python environment ({', '.join(leaked)} set)")


def connect_readonly(path: Path, deadline: float, *, immutable: bool = False) -> sqlite3.Connection:
    """Open with mode=ro; source connections additionally enable query_only."""
    uri = f"file:{quote(str(path))}?mode=ro"
    if immutable:
        uri += "&immutable=1"
    conn = sqlite3.connect(uri, uri=True, timeout=1.0)
    conn.execute("PRAGMA busy_timeout = 1000")
    conn.set_progress_handler(lambda: deadline_guard(deadline), 1000)
    if not immutable:
        conn.execute("PRAGMA query_only = ON")
        if int(conn.execute("PRAGMA query_only").fetchone()[0]) != 1:
            conn.close()
            raise Abort(EXIT_ABORT, f"{path.name}: read-only source connection could not be enforced")
    return conn


def verify_database_file(
    path: Path,
    expected_schema: int,
    deadline: float,
    label: str,
) -> dict[str, Any]:
    """Return sanitized metadata only; never read or emit row contents."""
    deadline_guard(deadline)
    if path.stat().st_size > MAX_SNAPSHOT_BYTES:
        raise Abort(EXIT_VERIFY, f"{label}: database size exceeds review bound")
    try:
        conn = connect_readonly(path, deadline, immutable=True)
        try:
            integrity = conn.execute("PRAGMA integrity_check").fetchall()
            if integrity != [("ok",)]:
                raise Abort(EXIT_VERIFY, f"{label}: integrity_check failed")
            fk = conn.execute("PRAGMA foreign_key_check").fetchall()
            if fk:
                raise Abort(EXIT_VERIFY, f"{label}: foreign_key_check reported violations")
            version = conn.execute("PRAGMA user_version").fetchone()[0]
            if version != expected_schema:
                raise Abort(
                    EXIT_VERIFY,
                    f"{label}: schema version {version} != expected {expected_schema}",
                )
            tables = [
                row[0]
                for row in conn.execute(
                    "SELECT name FROM sqlite_master WHERE type='table' "
                    "AND name NOT LIKE 'sqlite_%' ORDER BY name LIMIT ?",
                    (MAX_TABLES + 1,),
                ).fetchall()
            ]
            if len(tables) > MAX_TABLES:
                raise Abort(EXIT_VERIFY, f"{label}: table count exceeds review bound")
            counts: dict[str, int] = {}
            for table in tables:
                deadline_guard(deadline)
                quoted = '"' + table.replace('"', '""') + '"'
                counts[table] = int(conn.execute(f"SELECT count(*) FROM {quoted}").fetchone()[0])
            page_count = int(conn.execute("PRAGMA page_count").fetchone()[0])
            journal_mode = str(conn.execute("PRAGMA journal_mode").fetchone()[0])
        finally:
            conn.close()
    except sqlite3.DatabaseError as exc:
        raise Abort(EXIT_VERIFY, f"{label}: SQLite verification failed ({type(exc).__name__})") from exc
    return {
        "integrity_check": "ok",
        "foreign_key_check": "empty",
        "user_version": version,
        "journal_mode": journal_mode,
        "page_count": page_count,
        "tables": tables,
        "row_counts": counts,
    }


def uid_for(name: str) -> int:
    try:
        return pwd.getpwnam(name).pw_uid
    except KeyError as exc:
        raise Abort(EXIT_ABORT, f"expected owner does not exist: {name}") from exc


def gid_for(name: str) -> int:
    try:
        return grp.getgrnam(name).gr_gid
    except KeyError as exc:
        raise Abort(EXIT_ABORT, f"expected group does not exist: {name}") from exc


def preflight_backup_dir(
    backup_dir: Path,
    cwd: Path,
    expected_owner: str,
    expected_group: str,
) -> dict[str, Any]:
    """Fail-closed ownership/permission/path check; never provisions or mutates."""
    if not backup_dir.is_absolute():
        raise Abort(EXIT_ABORT, "backup directory must be absolute")
    if any(c in str(backup_dir) for c in "\n\r"):
        raise Abort(EXIT_ABORT, "backup directory contains control characters")
    if ".." in backup_dir.parts:
        raise Abort(EXIT_ABORT, "backup directory must not contain traversal")
    if has_symlink_component(backup_dir):
        raise Abort(EXIT_ABORT, "backup directory must not contain symlinks")
    if not backup_dir.is_dir():
        raise Abort(EXIT_ABORT, "backup directory does not exist; provision it manually with mode 0700")
    st = backup_dir.lstat()
    mode = stat.S_IMODE(st.st_mode)
    if mode != BACKUP_DIR_MODE:
        raise Abort(EXIT_ABORT, f"backup directory mode {mode:04o} != required 0700 (not auto-changed)")
    expected_uid, expected_gid = uid_for(expected_owner), gid_for(expected_group)
    if st.st_uid != expected_uid or st.st_gid != expected_gid:
        raise Abort(
            EXIT_ABORT,
            f"backup directory ownership {st.st_uid}:{st.st_gid} != expected {expected_uid}:{expected_gid} (not auto-changed)",
        )
    resolved = backup_dir.resolve()
    for root in (Path("/home"), Path("/srv/pi"), Path("/opt/moto-dev-center"), cwd.resolve()):
        if resolved == root or root in resolved.parents:
            raise Abort(EXIT_ABORT, "backup directory must be outside repositories, home, /srv/pi and release root")
    if resolved in (Path("/"), Path("/var"), Path("/tmp")):
        raise Abort(EXIT_ABORT, "backup directory is too broad")
    entries = list(backup_dir.iterdir())
    for entry in entries:
        if entry.is_symlink() or not entry.is_file():
            raise Abort(EXIT_ABORT, f"unexpected non-regular entry in protected backup directory: {entry.name}")
        if stat.S_IMODE(entry.lstat().st_mode) != BACKUP_FILE_MODE or entry.stat().st_uid != expected_uid:
            raise Abort(EXIT_ABORT, f"existing backup artifact is not owner-only: {entry.name}")
    return {"mode": f"{mode:04o}", "owner": expected_owner, "group": expected_group, "existing_backups": len(entries)}


def sidecar_paths(db: Path) -> list[Path]:
    return [Path(str(db) + suffix) for suffix in ("-wal", "-shm", "-journal")]


def is_wal_database(db: Path) -> bool:
    try:
        with db.open("rb") as fh:
            header = fh.read(100)
    except OSError as exc:
        raise Abort(EXIT_ABORT, f"cannot read header of {db.name}: {exc.strerror}") from exc
    return len(header) >= 20 and header[18] == 2 and header[19] == 2


def preflight_source(db: Path, expected_owner: str | None, *, allow_missing_wal_sidecar: bool = False) -> dict[str, Any]:
    if not db.is_absolute() or ".." in db.parts or has_symlink_component(db):
        raise Abort(EXIT_ABORT, f"unsafe source path: {db.name}")
    info = stamp(db)
    if info.mode != BACKUP_FILE_MODE:
        raise Abort(EXIT_ABORT, f"{db.name}: source database mode {info.mode:04o} != required 0600")
    if expected_owner and info.uid != uid_for(expected_owner):
        raise Abort(EXIT_ABORT, f"{db.name}: source owner UID {info.uid} != expected {uid_for(expected_owner)}")
    sidecars = {}
    wal_mode = is_wal_database(db)
    for side in sidecar_paths(db):
        if side.exists() or side.is_symlink():
            if side.is_symlink() or not side.is_file():
                raise Abort(EXIT_ABORT, f"unsafe sidecar: {side.name}")
            sidecars[side.name] = stamp(side)
    if wal_mode and not allow_missing_wal_sidecar:
        # Read-only WAL opens require -wal/-shm to pre-exist so no read can
        # create root-owned production sidecars.
        for required in (f"{db.name}-wal", f"{db.name}-shm"):
            if required not in sidecars:
                raise Abort(
                    EXIT_ABORT,
                    f"{db.name}: WAL source missing {required}; refusing read-only open that could create root-owned sidecars",
                )
    return {"source": info, "sidecars": sidecars, "wal_mode": wal_mode}


def assert_source_identity_unchanged(before: dict[str, Any], db: Path) -> bool:
    """Require fixed ownership/mode/inode/sidecar set; allow normal concurrent commits."""
    after = preflight_source(db, None, allow_missing_wal_sidecar=True)
    current = after["source"]
    prior = before["source"]
    identity = ("mode", "uid", "gid", "ino")
    if any(getattr(current, f) != getattr(prior, f) for f in identity):
        raise Abort(EXIT_SOURCE_IDENTITY, f"{db.name}: source ownership/mode/inode changed")
    if set(after["sidecars"]) != set(before["sidecars"]):
        raise Abort(EXIT_SOURCE_IDENTITY, f"{db.name}: sidecar set changed (no checkpoint/deletion permitted)")
    for name, old in before["sidecars"].items():
        new = after["sidecars"][name]
        if any(getattr(new, f) != getattr(old, f) for f in identity):
            raise Abort(EXIT_SOURCE_IDENTITY, f"{db.name}: live {name} ownership/mode/inode changed")
    return (current.size, current.mtime_ns) != (prior.size, prior.mtime_ns) or any(
        (after["sidecars"][n].size, after["sidecars"][n].mtime_ns)
        != (before["sidecars"][n].size, before["sidecars"][n].mtime_ns)
        for n in before["sidecars"]
    )


def online_backup(src: Path, dest: Path, deadline: float, label: str) -> None:
    """SQLite native online backup called only under the existing DB owner UID/GID."""
    deadline_guard(deadline)
    fd = os.open(str(dest), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, BACKUP_FILE_MODE)
    os.close(fd)
    try:
        source = connect_readonly(src, deadline)
        try:
            def _progress(*_status: object) -> None:
                deadline_guard(deadline)

            target = sqlite3.connect(str(dest), timeout=1.0)
            try:
                source.backup(
                    target,
                    pages=BACKUP_PAGE_BATCH,
                    progress=_progress,
                    sleep=BACKUP_SLEEP_SECS,
                )
                deadline_guard(deadline)
            finally:
                target.close()
        finally:
            source.close()
    except BaseException as exc:
        try:
            dest.unlink(missing_ok=True)
        except OSError:
            pass
        if isinstance(exc, KeyboardInterrupt):
            raise Abort(EXIT_ABORT, f"{label}: interrupted; incomplete snapshot removed") from exc
        if isinstance(exc, (OSError, sqlite3.Error)):
            raise Abort(
                EXIT_VERIFY,
                f"{label}: online backup failed ({type(exc).__name__}); incomplete snapshot removed",
            ) from exc
        raise


def make_private_dir(
    parent: Path,
    prefix: str,
    *,
    uid: int | None = None,
    gid: int | None = None,
    mode: int = STAGE_DIR_MODE,
) -> Path:
    resolved_parent = parent.resolve()
    if not resolved_parent.is_dir() or has_symlink_component(resolved_parent):
        raise Abort(EXIT_ABORT, "private temporary root must be a real directory")
    if not os.access(resolved_parent, os.W_OK | os.X_OK):
        raise Abort(EXIT_ABORT, "private temporary root is not writable")
    path = Path(tempfile.mkdtemp(prefix=prefix, dir=str(resolved_parent)))
    os.chmod(path, mode)
    if uid is not None and gid is not None:
        os.chown(path, uid, gid)
    return path


def guarded_cleanup(temp_dir: Path, parent: Path, allowed_prefixes: tuple[str, ...]) -> None:
    if not temp_dir.name.startswith(allowed_prefixes):
        raise Abort(EXIT_ABORT, "refusing cleanup of unexpected temporary directory")
    if temp_dir.is_symlink() or has_symlink_component(temp_dir):
        raise Abort(EXIT_ABORT, "refusing cleanup of symlinked temporary directory")
    if temp_dir.resolve().parent != parent.resolve():
        raise Abort(EXIT_ABORT, "refusing cleanup outside private temporary root")
    shutil.rmtree(temp_dir)


def worker_step(label: str, fn):
    """Wrap a worker operation with sanitized operation/errno diagnostics."""
    try:
        return fn()
    except Abort as exc:
        raise Abort(exc.code, f"operation={label} errno={exc.code} reason={exc.reason}") from exc
    except OSError as exc:
        raise Abort(
            EXIT_ABORT,
            f"operation={label} errno={exc.errno or 0} reason={exc.strerror or 'io_error'}",
        ) from exc


def worker_snapshot(
    src: Path,
    snapshot: Path,
    before: dict[str, Any],
    deadline: float,
    label: str,
) -> dict[str, Any]:
    """Runs under the existing DB owner UID/GID; never as root."""
    concurrent_activity = worker_step(
        "source_identity_precheck", lambda: assert_source_identity_unchanged(before, src)
    )
    worker_step("online_backup", lambda: online_backup(src, snapshot, deadline, label))
    concurrent_activity = (
        worker_step("source_identity_postcheck", lambda: assert_source_identity_unchanged(before, src))
        or concurrent_activity
    )
    return {
        "effective_uid": os.geteuid(),
        "effective_gid": os.getegid(),
        "source_owner_uid": before["source"].uid,
        "concurrent_live_activity": concurrent_activity,
        "snapshot": snapshot.name,
    }


def run_owner_worker(
    src: Path,
    owner_dir: Path,
    before: dict[str, Any],
    deadline: float,
    label: str,
) -> dict[str, Any]:
    """Fork and drop to DB owner UID/GID (root), or run in-process (fixture non-root)."""
    owner_uid, owner_gid = before["source"].uid, before["source"].gid
    snapshot = owner_dir / "snapshot.sqlite3"
    result_path = owner_dir / "worker-result.json"
    if os.geteuid() != 0:
        result = worker_snapshot(src, snapshot, before, deadline, label)
        with result_path.open("w", encoding="utf-8") as fh:
            json.dump(result, fh, sort_keys=True)
        return result
    if owner_uid == 0:
        raise Abort(EXIT_ABORT, f"{src.name}: refusing root-owned production database source")
    pid = os.fork()
    if pid == 0:
        try:
            os.setgroups([])
            os.setgid(owner_gid)
            os.setuid(owner_uid)
            result = worker_snapshot(src, snapshot, before, deadline, label)

            def _write_result() -> None:
                fd = os.open(str(result_path), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
                with os.fdopen(fd, "w", encoding="utf-8") as fh:
                    json.dump(result, fh, sort_keys=True)
                    fh.write("\n")

            worker_step("worker_result_write", _write_result)
            os._exit(0)
        except Abort as exc:
            print(
                f"WORKER_DIAGNOSTIC: uid={os.geteuid()} gid={os.getegid()} "
                f"stage=worker_abort errno={exc.code} path={src.name} detail={exc.reason}",
                file=sys.stderr,
                flush=True,
            )
            os._exit(exc.code if 1 <= exc.code <= 125 else EXIT_ABORT)
        except OSError as exc:
            print(
                f"WORKER_DIAGNOSTIC: uid={os.geteuid()} gid={os.getegid()} "
                f"stage=worker_io errno={exc.errno or 0} path={src.name} detail={exc.strerror or 'io_error'}",
                file=sys.stderr,
                flush=True,
            )
            os._exit(EXIT_ABORT)
        except BaseException as exc:
            print(
                f"WORKER_DIAGNOSTIC: uid={os.geteuid()} gid={os.getegid()} "
                f"stage=worker_unexpected errno=0 path={src.name} detail={type(exc).__name__}",
                file=sys.stderr,
                flush=True,
            )
            os._exit(EXIT_ABORT)
    # Parent (root) waits with bounded timeout, then kills on deadline expiry.
    while True:
        if time.monotonic() > deadline:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
            try:
                os.waitpid(pid, 0)
            except ChildProcessError:
                pass
            raise Abort(EXIT_TIMEOUT, f"{src.name}: owner backup worker exceeded deadline")
        try:
            waited, status = os.waitpid(pid, os.WNOHANG)
        except ChildProcessError as exc:
            raise Abort(EXIT_ABORT, f"{src.name}: owner backup worker disappeared") from exc
        if waited == pid:
            if not os.WIFEXITED(status) or os.WEXITSTATUS(status) != 0:
                code = os.WEXITSTATUS(status) if os.WIFEXITED(status) else EXIT_VERIFY
                raise Abort(
                    code,
                    f"{src.name}: owner backup worker failed (exit {code}); see WORKER_DIAGNOSTIC for operation and errno",
                )
            break
        time.sleep(0.01)
    try:
        with result_path.open("r", encoding="utf-8") as fh:
            result = json.load(fh)
    except (OSError, json.JSONDecodeError) as exc:
        raise Abort(EXIT_VERIFY, f"{src.name}: owner backup worker result unreadable") from exc
    if result.get("effective_uid") != owner_uid or result.get("source_owner_uid") != owner_uid:
        raise Abort(EXIT_ABORT, f"{src.name}: owner backup worker UID mismatch")
    return result


def preserve_snapshot(snapshot: Path, dest: Path, expected_uid: int, deadline: float) -> FileStamp:
    """Root preserves a verified completed snapshot into protected storage."""
    if dest.exists() or dest.is_symlink():
        raise Abort(EXIT_ABORT, f"backup already exists; refusing overwrite: {dest.name}")
    fd = os.open(str(dest), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, BACKUP_FILE_MODE)
    try:
        with os.fdopen(fd, "wb") as out:
            with snapshot.open("rb") as inp:
                while True:
                    chunk = inp.read(1024 * 1024)
                    if not chunk:
                        break
                    deadline_guard(deadline)
                    out.write(chunk)
    except BaseException:
        dest.unlink(missing_ok=True)
        raise
    os.chmod(dest, BACKUP_FILE_MODE)
    if os.geteuid() == 0:
        os.chown(dest, expected_uid, expected_uid)
    return stamp(dest, digest=True, deadline=deadline)


def process_database(
    name: str,
    db: Path,
    expected_schema: int,
    backup_dir: Path,
    label: str,
    stage_root: Path,
    deadline: float,
    expected_owner: str | None,
    expected_backup_uid: int,
) -> dict[str, Any]:
    before = preflight_source(db, expected_owner)
    backup_path = backup_dir / f"{name}-{label}.sqlite3"
    if not NAME_RE.fullmatch(backup_path.name):
        raise Abort(EXIT_ABORT, f"unsafe backup file name: {backup_path.name}")
    if backup_path.exists() or backup_path.is_symlink():
        raise Abort(EXIT_ABORT, f"backup already exists; refusing overwrite: {backup_path.name}")
    # Root-owned traverse-only staging parent (0711): non-root owner workers
    # cannot list, read, or write it, but can traverse to their own 0700 dir.
    stage_dir = make_private_dir(stage_root, "moto-dr-stage.", mode=0o711)
    try:
        owner_dir = make_private_dir(
            stage_dir, f"{name}.", uid=before["source"].uid, gid=before["source"].gid
        )
        worker = run_owner_worker(db, owner_dir, before, deadline, name)
        snapshot = owner_dir / "snapshot.sqlite3"
        snap_stamp = stamp(snapshot, digest=True, deadline=deadline)
        if snap_stamp.mode != BACKUP_FILE_MODE or snap_stamp.uid != before["source"].uid:
            raise Abort(EXIT_ABORT, f"{name}: staged snapshot is not owner-only for DB owner")
        snap_meta = verify_database_file(snapshot, expected_schema, deadline, f"{name} staged snapshot")

        # Root validates an isolated restore of the completed snapshot before
        # preserving a root-owned copy in protected backup storage.
        restore_dir = make_private_dir(stage_dir, "moto-dr-restore.")
        try:
            restored_path = restore_dir / "restored.sqlite3"
            shutil.copyfile(snapshot, restored_path)
            os.chmod(restored_path, BACKUP_FILE_MODE)
            restored_stamp = stamp(restored_path, digest=True, deadline=deadline)
            if restored_stamp.sha256 != snap_stamp.sha256:
                raise Abort(EXIT_VERIFY, f"{name}: isolated restore checksum mismatch")
            restored_meta = verify_database_file(restored_path, expected_schema, deadline, f"{name} isolated restore")
            if restored_meta != snap_meta:
                raise Abort(EXIT_VERIFY, f"{name}: isolated restore metadata mismatch")
        finally:
            guarded_cleanup(restore_dir, stage_dir, ("moto-dr-restore.",))

        backup_stamp = preserve_snapshot(snapshot, backup_path, expected_backup_uid, deadline)
        if backup_stamp.sha256 != snap_stamp.sha256:
            raise Abort(EXIT_VERIFY, f"{name}: preserved backup checksum mismatch")
        concurrent_activity = assert_source_identity_unchanged(before, db) or bool(
            worker.get("concurrent_live_activity")
        )
        return {
            "database": name,
            "source_mode": f"{before['source'].mode:04o}",
            "source_owner_uid": before["source"].uid,
            "backup_worker_uid": worker["effective_uid"],
            "backup_worker_ran_as_db_owner": worker["effective_uid"] == before["source"].uid,
            "source_readonly_connection": "mode=ro&query_only=ON",
            "source_identity_preserved": True,
            "concurrent_live_activity": concurrent_activity,
            "wal_mode_source": before["wal_mode"],
            "source_sidecars": sorted(before["sidecars"].keys()),
            "private_staged_snapshot": "verified_then_cleaned",
            "isolated_restore": "verified_then_removed",
            "backup_file": backup_path.name,
            "sha256": backup_stamp.sha256,
            "backup_mode": f"{backup_stamp.mode:04o}",
            "metadata": snap_meta,
        }
    except BaseException:
        backup_path.unlink(missing_ok=True)
        raise
    finally:
        guarded_cleanup(stage_dir, stage_root, ("moto-dr-stage.",))


def default_identity() -> tuple[str, str]:
    if os.geteuid() == 0:
        return "root", "root"
    pw = pwd.getpwuid(os.geteuid())
    return pw.pw_name, grp.getgrgid(pw.pw_gid).gr_name


def parse_args(argv: list[str]) -> argparse.Namespace:
    default_owner, default_group = default_identity()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("preflight", "verify"))
    parser.add_argument("--task-db", default=DEFAULT_TASK_DB)
    parser.add_argument("--ai-db", default=DEFAULT_AI_DB)
    parser.add_argument("--jobs-db", default=None)
    parser.add_argument("--jobs-only", action="store_true")
    parser.add_argument("--backup-dir", default=DEFAULT_BACKUP_DIR)
    parser.add_argument("--label", default=time.strftime("%Y%m%dT%H%M%SZ", time.gmtime()))
    parser.add_argument("--expected-task-schema", type=int, default=1)
    parser.add_argument("--expected-ai-schema", type=int, default=1)
    parser.add_argument("--expected-jobs-schema", type=int, default=1)
    parser.add_argument("--expected-task-owner", default=None)
    parser.add_argument("--expected-ai-owner", default=None)
    parser.add_argument("--expected-jobs-owner", default=None)
    parser.add_argument("--expected-backup-owner", default=default_owner)
    parser.add_argument("--expected-backup-group", default=default_group)
    parser.add_argument("--stage-tmp-root", default=tempfile.gettempdir())
    parser.add_argument("--timeout-secs", type=float, default=60.0)
    parser.add_argument("--json-report", default=None)
    args = parser.parse_args(argv)
    if not NAME_RE.fullmatch(args.label):
        raise Abort(EXIT_ABORT, "invalid backup label")
    if args.timeout_secs <= 0 or args.timeout_secs > 600:
        raise Abort(EXIT_ABORT, "--timeout-secs must be in (0, 600]")
    if args.expected_task_schema < 0 or args.expected_ai_schema < 0 or args.expected_jobs_schema < 0:
        raise Abort(EXIT_ABORT, "schema versions must be non-negative")
    if args.jobs_only and args.jobs_db is None:
        raise Abort(EXIT_ABORT, "--jobs-only requires --jobs-db")
    return args


def main(argv: list[str]) -> int:
    try:
        assert_safe_execution_context(sys.argv[0])
        args = parse_args(argv)
    except Abort as exc:
        print(f"ABORT ({exc.code}): {exc.reason}", file=sys.stderr)
        return exc.code
    start = time.monotonic()
    deadline = start + args.timeout_secs
    cwd = Path.cwd()
    report: dict[str, Any] = {
        "command": args.command,
        "utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "mode": "owner_uid_online_backup_coordinator_root_no_live_replacement",
        "snapshot_semantics": "consistent_point_in_time_not_stationary_live_copy",
        "coordinator_uid": os.geteuid(),
        "databases": [],
    }
    try:
        backup_dir = Path(args.backup_dir)
        expected_backup_uid = uid_for(args.expected_backup_owner)
        report["backup_storage"] = preflight_backup_dir(
            backup_dir, cwd, args.expected_backup_owner, args.expected_backup_group
        )
        stage_root = Path(args.stage_tmp_root)
        if not stage_root.is_absolute() or has_symlink_component(stage_root):
            raise Abort(EXIT_ABORT, "private staging root must be absolute without symlinks")
        if args.jobs_only:
            targets = [
                ("jobs", Path(args.jobs_db), args.expected_jobs_schema, args.expected_jobs_owner)
            ]
        else:
            targets = [
                ("tasks", Path(args.task_db), args.expected_task_schema, args.expected_task_owner),
                ("ai-usage", Path(args.ai_db), args.expected_ai_schema, args.expected_ai_owner),
            ]
            if args.jobs_db is not None:
                targets.append(
                    ("jobs", Path(args.jobs_db), args.expected_jobs_schema, args.expected_jobs_owner)
                )
        for name, db, expected_schema, expected_owner in targets:
            deadline_guard(deadline)
            before = preflight_source(db, expected_owner)
            if args.command == "verify":
                entry = process_database(
                    name,
                    db,
                    expected_schema,
                    backup_dir,
                    args.label,
                    stage_root,
                    deadline,
                    expected_owner,
                    expected_backup_uid,
                )
            else:
                entry = {
                    "database": name,
                    "source_mode": f"{before['source'].mode:04o}",
                    "source_owner_uid": before["source"].uid,
                    "source_readonly_connection": "mode=ro&query_only=ON",
                    "wal_mode_source": before["wal_mode"],
                    "source_sidecars": sorted(before["sidecars"].keys()),
                    "preflight": "passed",
                }
            report["databases"].append(entry)
        if args.json_report is not None:
            report_path = Path(args.json_report)
            if not report_path.is_absolute() or has_symlink_component(report_path):
                raise Abort(EXIT_ABORT, "unsafe JSON report path")
            fd = os.open(str(report_path), os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW, 0o600)
            with os.fdopen(fd, "w", encoding="utf-8") as fh:
                json.dump(report, fh, sort_keys=True, indent=2)
                fh.write("\n")
        print(json.dumps(report, sort_keys=True))
        return 0
    except Abort as exc:
        print(f"ABORT ({exc.code}): {exc.reason}", file=sys.stderr)
        return exc.code
    except KeyboardInterrupt:
        print("ABORT (2): interrupted; incomplete artifacts removed", file=sys.stderr)
        return 130
    except Exception as exc:  # noqa: BLE001 - never leak sensitive values in tracebacks
        print(f"ABORT ({EXIT_ABORT}): unexpected verification error ({type(exc).__name__})", file=sys.stderr)
        return EXIT_ABORT


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
