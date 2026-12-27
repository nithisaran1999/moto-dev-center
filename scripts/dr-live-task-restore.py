#!/usr/bin/env python3
"""Reviewed live task database restore coordinator (root-owned execution copy only).

Single state machine for production and fixture-only acceptance:
1. Fail-closed preflight: reviewed root-owned copy, sanitized env, protected
   FLAT backup storage, owner-only live state, fresh verified backup.
2. API-only stop; never ignore stop failures; verify quiescence and absence of
   remaining file handles before any live-state mutation.
3. Before the mutation boundary prepare and validate BOTH:
   - a coherent standalone recovery snapshot (flat regular 0600 root:root file
     in protected backup storage; built from original DB + WAL via SQLite online
     backup, no sidecars, does not break dr-backup-verify.py), and
   - a staged replacement validated against the fresh backup.
4. MUTATION BOUNDARY = first live sidecar modification. Any failure at or
   beyond this boundary recovers the verified original from the standalone
   recovery snapshot via atomic replacement with no old WAL/SHM attached.
5. Never start the API with unverified database state; bounded timeouts,
   checksums, durable fsync writes, guarded cleanup, sanitized JSON reporting.

Fixture mode (--fixture-mode) permits non-root container execution for tests
with an injected --systemctl-bin; native acceptance executes this helper as
root from a hash-pinned root-owned copy with real privilege dropping.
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
import select
import stat
import subprocess
import sys
import tempfile
import traceback
import time
from pathlib import Path
from typing import Any
from urllib.parse import quote

EXIT_ABORT = 2
EXIT_VERIFY = 3
EXIT_TIMEOUT = 4
EXIT_RECOVERY = 5

NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
DEFAULT_TASK_DIR = "/var/lib/moto-dev-center-tasks"
DEFAULT_BACKUP_DIR = "/var/backups/moto-dev-center"
DEFAULT_API_UNIT = "moto-dev-center-api.service"
DEFAULT_API_USER = "moto-dev-center-api"
DEFAULT_SYSTEMCTL = "/usr/bin/systemctl"
DIR_MODE = 0o700
STAGE_PARENT_MODE = 0o711
FILE_MODE = 0o600
FORBIDDEN_ENV = (
    "PYTHONPATH", "PYTHONHOME", "PYTHONINSPECT", "PYTHONSTARTUP",
    "PYTHONUSERBASE", "PYTHONPLATLIBDIR",
)
FAIL_STAGES = (
    "api_stop", "quiescence", "handles", "backup_prepare", "recovery_prepare",
    "staged_copy", "sidecar_unlink", "atomic_replace", "pre_start_verify",
    "api_start", "post_start_verify",
)


class RestoreError(Exception):
    def __init__(self, code: int, stage: str, reason: str) -> None:
        super().__init__(reason)
        self.code = code
        self.stage = stage
        self.reason = reason


def deadline_guard(deadline: float, stage: str) -> None:
    if time.monotonic() > deadline:
        raise RestoreError(EXIT_TIMEOUT, stage, "bounded deadline exceeded")


def has_symlink_component(path: Path) -> bool:
    cur = Path(path.anchor)
    for part in path.parts[1:]:
        cur = cur / part
        if cur.is_symlink():
            return True
    return False


def sha256(path: Path, deadline: float, stage: str) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            deadline_guard(deadline, stage)
            h.update(chunk)
    return h.hexdigest()


def uid_for(name: str) -> int:
    try:
        return pwd.getpwnam(name).pw_uid
    except KeyError as exc:
        raise RestoreError(EXIT_ABORT, "preflight", f"unknown user: {name}") from exc


def gid_for(name: str) -> int:
    try:
        return pwd.getpwnam(name).pw_gid
    except KeyError as exc:
        raise RestoreError(EXIT_ABORT, "preflight", f"unknown user: {name}") from exc


def assert_execution_context(script_arg: str, fixture_mode: bool) -> None:
    if not os.path.isabs(sys.executable):
        raise RestoreError(EXIT_ABORT, "preflight", "absolute Python interpreter required")
    leaked = [k for k in FORBIDDEN_ENV if os.environ.get(k)]
    if leaked:
        raise RestoreError(EXIT_ABORT, "preflight", f"sanitized Python environment required ({', '.join(leaked)} set)")
    if fixture_mode:
        return
    if os.geteuid() != 0:
        raise RestoreError(EXIT_ABORT, "preflight", "root-owned reviewed copy required")
    path = Path(script_arg)
    if not path.is_absolute() or has_symlink_component(path):
        raise RestoreError(EXIT_ABORT, "preflight", "reviewed script path must be absolute without symlinks")
    try:
        st, pst = os.lstat(path), os.lstat(path.parent)
    except OSError as exc:
        raise RestoreError(EXIT_ABORT, "preflight", "cannot inspect reviewed script path") from exc
    if not stat.S_ISREG(st.st_mode) or st.st_uid != 0 or (st.st_mode & 0o022):
        raise RestoreError(EXIT_ABORT, "preflight", "root-owned non-writable reviewed script required")
    if pst.st_uid != 0 or (pst.st_mode & 0o022):
        raise RestoreError(EXIT_ABORT, "preflight", "root-owned non-writable reviewed directory required")


def sqlite_diag(exc: sqlite3.Error, operation: str) -> str:
    """Sanitized SQLite error diagnostics (never paths, values, or contents)."""
    return (
        f"operation={operation} uid={os.geteuid()} gid={os.getegid()} "
        f"sqlite_errorcode={getattr(exc, 'sqlite_errorcode', 0) or 0} "
        f"sqlite_errorname={getattr(exc, 'sqlite_errorname', '') or ''} "
        f"errno={getattr(exc, 'errno', 0) or 0} detail={type(exc).__name__}"
    )


def logical_digest(path: Path, *, immutable: bool, deadline: float, stage: str) -> dict[str, Any]:
    """Canonicalized row-content digest; never returns or prints row values."""
    deadline_guard(deadline, stage)
    uri = f"file:{quote(str(path))}?mode=ro" + ("&immutable=1" if immutable else "")
    conn = sqlite3.connect(uri, uri=True, timeout=1.0)
    conn.set_progress_handler(lambda: deadline_guard(deadline, stage), 1000)
    try:
        integrity = conn.execute("PRAGMA integrity_check").fetchall()
        fk = conn.execute("PRAGMA foreign_key_check").fetchall()
        version = int(conn.execute("PRAGMA user_version").fetchone()[0])
        tables = [
            r[0] for r in conn.execute(
                "SELECT name FROM sqlite_master WHERE type='table' "
                "AND name NOT LIKE 'sqlite_%' ORDER BY name LIMIT 65"
            ).fetchall()
        ]
        if len(tables) > 64:
            raise RestoreError(EXIT_VERIFY, stage, "table count exceeds review bound")
        h = hashlib.sha256()
        counts: dict[str, int] = {}
        for table in tables:
            deadline_guard(deadline, stage)
            q = '"' + table.replace('"', '""') + '"'
            cols = ", ".join('"' + r[1].replace('"', '""') + '"' for r in conn.execute(f"PRAGMA table_info({q})"))
            h.update(table.encode("utf-8") + b"\0")
            n = 0
            for row in conn.execute(f"SELECT * FROM {q} ORDER BY {cols}"):
                n += 1
                if n > 100_000:
                    raise RestoreError(EXIT_VERIFY, stage, "row count exceeds review bound")
                for value in row:
                    h.update(b"N" if value is None else repr(value).encode("utf-8"))
                    h.update(b"\x1f")
                h.update(b"\x1e")
            counts[table] = n
    except sqlite3.DatabaseError as exc:
        raise RestoreError(EXIT_VERIFY, stage, sqlite_diag(exc, f"logical_digest:{stage}")) from exc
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


def check_file(path: Path, mode: int, uid: int, *, gid: int | None = None, stage: str = "preflight") -> None:
    if path.is_symlink() or not path.is_file():
        raise RestoreError(EXIT_ABORT, stage, f"unsafe or missing regular file: {path.name}")
    st = path.lstat()
    if stat.S_IMODE(st.st_mode) != mode or st.st_uid != uid or (gid is not None and st.st_gid != gid):
        raise RestoreError(EXIT_ABORT, stage, f"mode/ownership mismatch: {path.name}")


def check_dir(path: Path, mode: int, uid: int, *, gid: int | None = None, stage: str = "preflight") -> None:
    if path.is_symlink() or not path.is_dir():
        raise RestoreError(EXIT_ABORT, stage, f"unsafe or missing directory: {path.name}")
    st = path.lstat()
    if stat.S_IMODE(st.st_mode) != mode or st.st_uid != uid or (gid is not None and st.st_gid != gid):
        raise RestoreError(EXIT_ABORT, stage, f"directory mode/ownership mismatch: {path.name}")


def check_backup_dir(backup_dir: Path, fixture_mode: bool, fixture_isolation: bool = False,
                     fixture_root: Path | None = None) -> str:
    if not backup_dir.is_absolute() or ".." in backup_dir.parts or has_symlink_component(backup_dir):
        raise RestoreError(EXIT_ABORT, "preflight", "unsafe backup directory path")
    expected_uid, expected_gid = (0, 0) if os.geteuid() == 0 else (os.geteuid(), os.getegid())
    check_dir(backup_dir, DIR_MODE, expected_uid, gid=expected_gid)
    resolved = backup_dir.resolve()
    if fixture_isolation:
        # Isolated fixtures are contained under the validated temporary fixture root;
        # production path restrictions are unchanged for non-fixture runs.
        if fixture_root is None or not fixture_root.name.startswith("moto-dr-live-restore-native.") \
                or has_symlink_component(fixture_root) or Path("/tmp") not in fixture_root.resolve().parents:
            raise RestoreError(EXIT_ABORT, "preflight", "backup_dir isolation requires validated --fixture-root")
        root = fixture_root.resolve()
        if resolved == root or root not in resolved.parents:
            raise RestoreError(EXIT_ABORT, "preflight", "backup_dir outside validated fixture root")
        scope = "validated_fixture_root"
    else:
        for protected in (Path("/home"), Path("/srv/pi"), Path("/opt/moto-dev-center"), Path.cwd().resolve()):
            if resolved == protected or protected in resolved.parents:
                raise RestoreError(EXIT_ABORT, "preflight", "backup directory outside protected location")
        scope = "production"
    # Flat regular owner-only files only: no directories that break dr-backup-verify.py.
    for entry in backup_dir.iterdir():
        check_file(entry, FILE_MODE, expected_uid, gid=expected_gid, stage="preflight")
    return scope


def sanitize_tail(raw: str) -> str:
    """Redact absolute paths from captured worker stderr before reporting."""
    import re
    lines = [line.strip() for line in raw.splitlines() if line.strip()]
    tail = " | ".join(lines[-3:])[:240]
    return re.sub(r"/[^\s\"']+/", lambda m: Path(m.group(0)).name + "/", tail)


def parse_worker_diagnostic(payload: bytes, exit_code: int, stderr_raw: bytes, stage: str, *, diagnostic_stream=None) -> Any:
    """Parse child result/diagnostic payload and surface sanitized worker diagnostics."""
    try:
        message = json.loads(payload.decode("utf-8"))
    except (ValueError, UnicodeDecodeError):
        message = {"ok": False, "operation": stage, "uid": "unknown", "gid": "unknown",
                   "errno": 0, "exit": exit_code, "detail": "no_diagnostic"}
    message["stderr_tail"] = sanitize_tail(stderr_raw.decode("utf-8", "replace"))
    message["exit"] = message.get("exit", exit_code)
    if not message.get("ok") or exit_code != 0:
        print("WORKER_DIAGNOSTIC: " + json.dumps(message, sort_keys=True), file=diagnostic_stream or sys.stderr, flush=True)
        raise RestoreError(
            EXIT_ABORT, stage,
            f"owner worker error: operation={message.get('operation')} "
            f"uid={message.get('uid')} gid={message.get('gid')} "
            f"errno={message.get('errno')} exit={message.get('exit')} "
            f"detail={message.get('detail')} stderr={message.get('stderr_tail')}",
        )
    if "result" not in message:
        raise RestoreError(EXIT_ABORT, stage, "owner worker success payload missing result")
    return message["result"]


def run_owner(uid: int, gid: int, fn, *args: Any, deadline: float, stage: str) -> Any:
    """Run a live-DB operation under the existing DB owner UID/GID with diagnostics."""
    deadline_guard(deadline, stage)
    if os.geteuid() == 0 and uid != 0:
        r_fd, w_fd = os.pipe()
        err_r, err_w = os.pipe()
        pid = os.fork()
        if pid == 0:
            os.close(r_fd)
            os.close(err_r)
            os.dup2(err_w, 2)
            os.close(err_w)
            try:
                os.setgroups([])
                os.setgid(gid)
                os.setuid(uid)
                result = fn(*args)
                os.write(w_fd, json.dumps({"ok": True, "operation": stage,
                                           "uid": os.geteuid(), "gid": os.getegid(),
                                           "errno": 0, "exit": 0, "stderr_tail": "",
                                           "result": result}).encode("utf-8"))
                os.close(w_fd)
                os._exit(0)
            except BaseException as exc:
                diag = {
                    "ok": False, "operation": stage,
                    "uid": os.geteuid(), "gid": os.getegid(),
                    "errno": getattr(exc, "errno", 0) or 0,
                    "sqlite_errorcode": getattr(exc, "sqlite_errorcode", 0)
                                        or getattr(getattr(exc, "__cause__", None), "sqlite_errorcode", 0) or 0,
                    "sqlite_errorname": getattr(exc, "sqlite_errorname", "")
                                        or getattr(getattr(exc, "__cause__", None), "sqlite_errorname", "") or "",
                    "exit": EXIT_ABORT, "detail": type(exc).__name__,
                    "stderr_tail": "",
                }
                try:
                    os.write(w_fd, json.dumps(diag).encode("utf-8"))
                except OSError:
                    pass
                os.close(w_fd)
                os._exit(EXIT_ABORT)
        os.close(w_fd)
        os.close(err_w)
        payload = b""
        stderr_raw = b""
        while True:
            deadline_guard(deadline, stage)
            try:
                waited, status = os.waitpid(pid, os.WNOHANG)
            except ChildProcessError as exc:
                os.close(r_fd); os.close(err_r)
                raise RestoreError(EXIT_ABORT, stage, "owner worker disappeared") from exc
            r_ready, _, _ = select.select([r_fd, err_r], [], [], 0.01)
            if r_fd in r_ready:
                chunk = os.read(r_fd, 65536)
                if chunk:
                    payload += chunk
            if err_r in r_ready:
                chunk = os.read(err_r, 65536)
                if chunk:
                    stderr_raw += chunk
            if waited == pid:
                # Drain remaining pipe data without blocking.
                for fd in (r_fd, err_r):
                    try:
                        while True:
                            chunk = os.read(fd, 65536)
                            if not chunk:
                                break
                            if fd == r_fd:
                                payload += chunk
                            else:
                                stderr_raw += chunk
                    except OSError:
                        pass
                os.close(r_fd); os.close(err_r)
                exit_code = os.WEXITSTATUS(status) if os.WIFEXITED(status) else -1
                return parse_worker_diagnostic(payload, exit_code, stderr_raw, stage)
    if uid != os.geteuid():
        raise RestoreError(EXIT_ABORT, stage, f"owner UID {uid} not available in non-root fixture context")
    return fn(*args)

def owner_quiescence(db: Path) -> None:
    conn = sqlite3.connect(str(db), timeout=0.0, isolation_level=None)
    try:
        conn.execute("PRAGMA busy_timeout = 0")
        conn.execute("BEGIN IMMEDIATE")
        conn.execute("ROLLBACK")
    except sqlite3.Error as exc:
        raise RestoreError(EXIT_ABORT, "quiescence", sqlite_diag(exc, "owner_quiescence")) from exc
    finally:
        conn.close()


def owner_staged_validate(src: Path, expected: dict[str, Any], deadline: float) -> None:
    check_file(src, FILE_MODE, os.geteuid(), stage="staged_copy")
    meta = logical_digest(src, immutable=True, deadline=deadline, stage="staged_copy")
    if meta != expected:
        raise RestoreError(EXIT_VERIFY, "staged_copy", "staged file logical verification mismatch")
    with src.open("rb") as fh:
        os.fsync(fh.fileno())


def owner_atomic_replace(src: Path, live: Path, deadline: float, stage: str) -> None:
    deadline_guard(deadline, stage)
    os.replace(src, live)
    dir_fd = os.open(str(live.parent), os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(dir_fd)
    finally:
        os.close(dir_fd)
    check_file(live, FILE_MODE, os.geteuid(), stage=stage)
    for sfx in ("-wal", "-shm", "-journal"):
        if Path(str(live) + sfx).exists():
            raise RestoreError(EXIT_VERIFY, stage, f"unexpected sidecar attached: {live.name}{sfx}")


def owner_live_verify(db: Path, expected: dict[str, Any], deadline: float, stage: str) -> None:
    meta = logical_digest(db, immutable=False, deadline=deadline, stage=stage)
    if meta != expected:
        raise RestoreError(EXIT_VERIFY, stage, "live database logical verification mismatch")


def owner_basic_verify(db: Path, expected_schema: int, expected_count: int, deadline: float, stage: str) -> None:
    meta = logical_digest(db, immutable=False, deadline=deadline, stage=stage)
    if meta["integrity_check"] != "ok" or meta["foreign_key_check"] != "empty":
        raise RestoreError(EXIT_VERIFY, stage, "live database integrity/foreign-key verification failed")
    if meta["user_version"] != expected_schema or sum(meta["row_counts"].values()) != expected_count:
        raise RestoreError(EXIT_VERIFY, stage, "live database schema/count verification failed")


def make_guard_dir(parent: Path, prefix: str, *, mode: int = STAGE_PARENT_MODE) -> Path:
    if not parent.is_absolute() or not parent.is_dir() or has_symlink_component(parent):
        raise RestoreError(EXIT_ABORT, "preflight", "unsafe temporary parent")
    try:
        path = Path(tempfile.mkdtemp(prefix=prefix, dir=str(parent)))
        os.chmod(path, mode)
    except OSError as exc:
        raise RestoreError(
            EXIT_ABORT, "preflight",
            f"operation=make_guard_dir uid={os.geteuid()} gid={os.getegid()} "
            f"errno={exc.errno or 0} detail={type(exc).__name__}",
        ) from exc
    return path


def guarded_cleanup(path: Path, parent: Path, prefixes: tuple[str, ...]) -> None:
    if not path.name.startswith(prefixes) or path.is_symlink() or has_symlink_component(path):
        raise RestoreError(EXIT_ABORT, "cleanup", "refusing cleanup of unexpected path")
    if path.resolve().parent != parent.resolve():
        raise RestoreError(EXIT_ABORT, "cleanup", "refusing cleanup outside parent")
    shutil.rmtree(path)


def systemctl(bin_path: Path, unit: str, action: str, deadline: float) -> None:
    deadline_guard(deadline, f"systemctl_{action}")
    remaining = max(0.1, min(10.0, deadline - time.monotonic()))
    try:
        result = subprocess.run(
            [str(bin_path), action, unit], text=True, capture_output=True,
            timeout=remaining, check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise RestoreError(EXIT_ABORT, f"systemctl_{action}", f"systemctl {action} failed ({type(exc).__name__})") from exc
    if result.returncode != 0:
        raise RestoreError(EXIT_ABORT, f"systemctl_{action}", f"systemctl {action} returned {result.returncode}")


def check_no_handles(db: Path, deadline: float) -> None:
    deadline_guard(deadline, "handles")
    target = str(db.resolve())
    holders = []
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        try:
            for fd in (Path("/proc") / pid / "fd").iterdir():
                try:
                    link = os.readlink(fd)
                except OSError:
                    continue
                if link.endswith(" (deleted)"):
                    continue
                if link == target or link.startswith(target + "-"):
                    holders.append(f"pid={pid} fd={fd.name}")
        except OSError:
            continue
    if holders:
        raise RestoreError(EXIT_ABORT, "handles", "remaining task database file handles: " + ", ".join(holders[:8]))


def root_install_owner_file(src: Path, dest: Path, uid: int, gid: int, deadline: float, stage: str) -> None:
    """Root reads protected backup and installs an owner-private 0600 file."""
    if dest.exists() or dest.is_symlink():
        raise RestoreError(EXIT_ABORT, stage, f"refusing overwrite: {dest.name}")
    fd = os.open(str(dest), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, FILE_MODE)
    try:
        with os.fdopen(fd, "wb") as out, src.open("rb") as inp:
            while chunk := inp.read(1024 * 1024):
                deadline_guard(deadline, stage)
                out.write(chunk)
            out.flush()
            os.fsync(out.fileno())
        if os.geteuid() == 0:
            os.chown(dest, uid, gid)
    except BaseException:
        dest.unlink(missing_ok=True)
        raise
    check_file(dest, FILE_MODE, uid, gid=gid, stage=stage)


def build_standalone_recovery_snapshot(
    db: Path,
    dest: Path,
    backup_dir: Path,
    stage_dir: Path,
    uid: int,
    gid: int,
    expected_backup_uid: int,
    expected_backup_gid: int,
    deadline: float,
) -> dict[str, Any]:
    """Online backup of quiesced DB+WAL into owner-private staging, then root-preserved flat file."""
    owner_dir = make_guard_dir(stage_dir, "recovery-.")
    os.chmod(owner_dir, 0o700)
    if os.geteuid() == 0:
        os.chown(owner_dir, uid, gid)
    tmp_snapshot = owner_dir / "standalone.sqlite3"
    fd = os.open(str(tmp_snapshot), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, FILE_MODE)
    os.close(fd)
    if os.geteuid() == 0:
        os.chown(tmp_snapshot, uid, gid)
    try:
        def _backup() -> None:
            try:
                src = sqlite3.connect(f"file:{quote(str(db))}?mode=ro", uri=True, timeout=1.0)
                src.set_progress_handler(lambda: deadline_guard(deadline, "recovery_prepare"), 1000)
                target = sqlite3.connect(f"file:{quote(str(tmp_snapshot))}?mode=rw", uri=True, timeout=1.0)
                try:
                    src.backup(
                        target, pages=32,
                        progress=lambda *_: deadline_guard(deadline, "recovery_prepare"),
                        sleep=0.01,
                    )
                finally:
                    target.close()
                    src.close()
            except sqlite3.Error as exc:
                raise RestoreError(EXIT_VERIFY, "recovery_prepare", sqlite_diag(exc, "standalone_online_backup")) from exc

        run_owner(uid if os.geteuid() == 0 else os.geteuid(), gid, _backup,
                  deadline=deadline, stage="recovery_prepare")
        staged_meta = logical_digest(tmp_snapshot, immutable=True, deadline=deadline, stage="recovery_prepare")
        # Root preserves completed standalone snapshot as a flat 0600 file in protected storage.
        root_install_owner_file(tmp_snapshot, dest, expected_backup_uid, expected_backup_gid,
                                deadline, "recovery_prepare")
        return logical_digest(dest, immutable=True, deadline=deadline, stage="recovery_prepare")
    except BaseException:
        dest.unlink(missing_ok=True)
        raise
    finally:
        guarded_cleanup(owner_dir, stage_dir, ("recovery-."))

def enforce_fixture_isolation(args, task_dir: Path, backup_dir: Path, stage_root: Path,
                               systemctl_bin: Path, report: dict[str, Any]) -> None:
        if args.fixture_mode:
            raise RestoreError(EXIT_ABORT, "preflight", "fixture isolation and non-root fixture mode are mutually exclusive")
        if args.fixture_root is None:
            raise RestoreError(EXIT_ABORT, "preflight", "--fixture-root required with --fixture-isolation")
        fx_root = Path(args.fixture_root)
        if not fx_root.is_absolute() or not fx_root.name.startswith("moto-dr-live-restore-native.") \
                or has_symlink_component(fx_root) or Path("/tmp") not in fx_root.resolve().parents:
            raise RestoreError(EXIT_ABORT, "preflight", "fixture root must be a temporary /tmp native acceptance directory")
        for label, path in (("task_dir", task_dir), ("backup_dir", backup_dir),
                            ("stage_tmp_root", stage_root), ("systemctl_bin", systemctl_bin)):
            resolved = Path(path).resolve()
            if resolved == fx_root.resolve() or fx_root.resolve() not in resolved.parents:
                raise RestoreError(EXIT_ABORT, "preflight", f"fixture isolation violated: {label} outside fixture root")
        if systemctl_bin.resolve() == Path("/usr/bin/systemctl").resolve() or not args.api_unit.startswith("dr-fixture-"):
            raise RestoreError(EXIT_ABORT, "preflight", "fixture isolation requires fake systemctl and fixture API unit")
        report["fixture_root"] = fx_root.name
        report["systemctl_source"] = "fixture_fake_only"
        if os.geteuid() == 0:
            report["privilege_drop_enabled"] = True

def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("preflight", "restore"))
    parser.add_argument("--task-dir", default=DEFAULT_TASK_DIR)
    parser.add_argument("--backup-dir", default=DEFAULT_BACKUP_DIR)
    parser.add_argument("--api-unit", default=DEFAULT_API_UNIT)
    parser.add_argument("--api-user", default=DEFAULT_API_USER)
    parser.add_argument("--systemctl-bin", default=DEFAULT_SYSTEMCTL)
    parser.add_argument("--fresh-backup", required=True)
    parser.add_argument("--label", default=time.strftime("%Y%m%dT%H%M%SZ", time.gmtime()))
    parser.add_argument("--expected-task-schema", type=int, default=1)
    parser.add_argument("--expected-task-count", type=int, default=1)
    parser.add_argument("--stage-tmp-root", default="/tmp")
    parser.add_argument("--timeout-secs", type=float, default=120.0)
    parser.add_argument("--json-report", default=None)
    parser.add_argument("--fixture-mode", action="store_true")
    parser.add_argument("--fixture-isolation", action="store_true")
    parser.add_argument("--fixture-root", default=None)
    parser.add_argument("--fail-at", choices=("", *FAIL_STAGES), default="")
    args = parser.parse_args(argv)
    if not NAME_RE.fullmatch(args.label):
        raise RestoreError(EXIT_ABORT, "preflight", "invalid label")
    if args.timeout_secs <= 0 or args.timeout_secs > 600:
        raise RestoreError(EXIT_ABORT, "preflight", "--timeout-secs must be in (0, 600]")
    return args


def main(argv: list[str]) -> int:
    args: argparse.Namespace | None = None
    stage_dir: Path | None = None
    report: dict[str, Any] = {
        "command": None, "utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "coordinator_uid": os.geteuid(), "mutation_boundary_reached": False,
        "recovery_performed": False, "recovery_outcome": "not_needed",
        "api_started_after_verification": False, "fixture_isolation": False,
        "privilege_drop_enabled": os.geteuid() == 0,
        "stages": [], "error": None,
    }
    deadline = time.monotonic() + 600.0
    try:
        args = parse_args(argv)
        report["command"] = args.command
        report["fixture_mode"] = args.fixture_mode
        report["fixture_isolation"] = args.fixture_isolation
        assert_execution_context(sys.argv[0], args.fixture_mode)
        deadline = time.monotonic() + args.timeout_secs
        report["command"] = args.command
        report["fixture_mode"] = args.fixture_mode
        report["fixture_isolation"] = args.fixture_isolation
        report["fail_at"] = args.fail_at
        task_dir, backup_dir, stage_root = Path(args.task_dir), Path(args.backup_dir), Path(args.stage_tmp_root)
        db = task_dir / "tasks.sqlite3"
        api_uid, api_gid = uid_for(args.api_user), gid_for(args.api_user)
        systemctl_bin = Path(args.systemctl_bin)
        if not systemctl_bin.is_absolute() or not os.access(systemctl_bin, os.X_OK):
            raise RestoreError(EXIT_ABORT, "preflight", "absolute executable systemctl binary required")
        if args.fixture_isolation:
            enforce_fixture_isolation(args, task_dir, backup_dir, stage_root, systemctl_bin, report)

        report["backup_dir_scope"] = check_backup_dir(
            backup_dir, args.fixture_mode, args.fixture_isolation,
            Path(args.fixture_root) if args.fixture_root else None,
        )
        check_dir(task_dir, DIR_MODE, api_uid, gid=api_gid)
        check_file(db, FILE_MODE, api_uid, gid=api_gid)
        for sfx in ("-wal", "-shm", "-journal"):
            side = Path(str(db) + sfx)
            if side.exists() or side.is_symlink():
                check_file(side, FILE_MODE, api_uid, gid=api_gid)
        fresh = Path(args.fresh_backup)
        if not fresh.is_absolute():
            fresh = backup_dir / fresh
        if fresh.parent.resolve() != backup_dir.resolve():
            raise RestoreError(EXIT_ABORT, "preflight", "fresh backup must reside in protected backup directory")
        backup_owner = 0 if os.geteuid() == 0 else os.geteuid()
        check_file(fresh, FILE_MODE, backup_owner, stage="backup_prepare")
        evidence = json.loads((backup_dir / f"dr-evidence-{args.label}.json").read_text())
        entry = next(e for e in evidence["databases"] if e["database"] == "tasks")
        fresh_checksum = sha256(fresh, deadline, "backup_prepare")
        if fresh_checksum != entry["sha256"]:
            raise RestoreError(EXIT_VERIFY, "backup_prepare", "fresh backup checksum mismatch")
        fresh_meta = logical_digest(fresh, immutable=True, deadline=deadline, stage="backup_prepare")
        if fresh_meta["integrity_check"] != "ok" or fresh_meta["foreign_key_check"] != "empty":
            raise RestoreError(EXIT_VERIFY, "backup_prepare", "fresh backup integrity/foreign-key failure")
        if fresh_meta["user_version"] != args.expected_task_schema:
            raise RestoreError(EXIT_VERIFY, "backup_prepare", "fresh backup schema mismatch")
        if sum(fresh_meta["row_counts"].values()) != args.expected_task_count:
            raise RestoreError(EXIT_VERIFY, "backup_prepare", "fresh backup task count mismatch")
        report["fresh_backup"] = fresh.name
        report["fresh_sha256"] = fresh_checksum
        report["fresh_metadata"] = fresh_meta
        report["stages"].append("preflight_ok")
        if args.command == "preflight":
            print(json.dumps(report, sort_keys=True))
            return 0

        api_stopped = False
        expected_state: dict[str, Any] | None = None
        original_meta: dict[str, Any] | None = None
        recovery_file: Path | None = None

        def recover(reason: str) -> None:
            nonlocal expected_state
            if report["recovery_performed"]:
                return
            if recovery_file is None or original_meta is None:
                raise RestoreError(EXIT_RECOVERY, "recovery", "no verified standalone recovery snapshot available")
            report["recovery_performed"] = True
            report["recovery_outcome"] = "recovering"
            report["stages"].append("recovery_started")
            for sfx in ("-wal", "-shm", "-journal"):
                Path(str(db) + sfx).unlink(missing_ok=True)
            tmp = task_dir / f"tasks.sqlite3.recovery.{args.label}"
            root_install_owner_file(recovery_file, tmp, api_uid, api_gid, deadline, "recovery")
            try:
                run_owner(api_uid, api_gid, owner_staged_validate, tmp, original_meta, deadline, deadline=deadline, stage="recovery")
                run_owner(api_uid, api_gid, owner_atomic_replace, tmp, db, deadline, "recovery", deadline=deadline, stage="recovery")
            except BaseException:
                tmp.unlink(missing_ok=True)
                raise
            run_owner(api_uid, api_gid, owner_live_verify, db, original_meta, deadline, "recovery", deadline=deadline, stage="recovery")
            expected_state = original_meta
            report["recovery_outcome"] = "recovered_original"
            report["stages"].append("original_recovered")

        try:
            # API-only stop: never ignore failures.
            systemctl(systemctl_bin, args.api_unit, "stop", deadline)
            api_stopped = True
            report["stages"].append("api_stopped")
            if args.fail_at == "api_stop":
                raise RestoreError(EXIT_ABORT, "api_stop", "injected failure after API stop")

            run_owner(api_uid, api_gid, owner_quiescence, db, deadline=deadline, stage="quiescence")
            check_no_handles(db, deadline)
            if args.fail_at in ("quiescence", "handles"):
                raise RestoreError(EXIT_ABORT, args.fail_at, f"injected {args.fail_at} failure")
            report["stages"].append("quiescence_ok")

            # Prepare and validate BOTH recovery snapshot and replacement BEFORE boundary.
            stage_dir = make_guard_dir(stage_root, "moto-dr-live-restore.")
            original_meta = run_owner(
                api_uid, api_gid,
                lambda: logical_digest(db, immutable=False, deadline=deadline, stage="backup_prepare"),
                deadline=deadline, stage="backup_prepare",
            )
            recovery_file = backup_dir / f"tasks-recovery-{args.label}.sqlite3"
            backup_uid = 0 if os.geteuid() == 0 else os.geteuid()
            backup_gid = 0 if os.geteuid() == 0 else os.getegid()
            recovery_meta = build_standalone_recovery_snapshot(
                db, recovery_file, backup_dir, stage_dir, api_uid, api_gid,
                backup_uid, backup_gid, deadline,
            )
            if recovery_meta != original_meta:
                recovery_file.unlink(missing_ok=True)
                recovery_file = None
                raise RestoreError(EXIT_VERIFY, "recovery_prepare", "standalone recovery snapshot not coherent with original")
            report["recovery_snapshot"] = recovery_file.name
            report["recovery_sha256"] = sha256(recovery_file, deadline, "recovery_prepare")
            report["original_metadata"] = original_meta
            if args.fail_at == "recovery_prepare":
                raise RestoreError(EXIT_ABORT, "recovery_prepare", "injected recovery preparation failure")
            report["stages"].append("recovery_snapshot_validated")

            staged = stage_dir / "replacement.sqlite3"
            root_install_owner_file(fresh, staged, api_uid, api_gid, deadline, "staged_copy")
            run_owner(api_uid, api_gid, owner_staged_validate, staged, fresh_meta, deadline, deadline=deadline, stage="staged_copy")
            if sha256(staged, deadline, "staged_copy") != fresh_checksum:
                raise RestoreError(EXIT_VERIFY, "staged_copy", "staged copy checksum mismatch")
            if args.fail_at in ("backup_prepare", "staged_copy"):
                raise RestoreError(EXIT_ABORT, args.fail_at, f"injected {args.fail_at} failure")
            report["stages"].append("replacement_validated")

            # MUTATION BOUNDARY: first live sidecar modification.
            report["mutation_boundary_reached"] = True
            if args.fail_at == "sidecar_unlink":
                raise RestoreError(EXIT_ABORT, "sidecar_unlink", "injected failure at mutation boundary")
            for sfx in ("-wal", "-shm", "-journal"):
                side = Path(str(db) + sfx)
                if side.exists() or side.is_symlink():
                    if side.is_symlink() or not side.is_file():
                        raise RestoreError(EXIT_ABORT, "sidecar_unlink", "unsafe live sidecar")
                    side.unlink()
            report["stages"].append("sidecars_reconciled")

            live_tmp = task_dir / f"tasks.sqlite3.restore.{args.label}"
            root_install_owner_file(staged, live_tmp, api_uid, api_gid, deadline, "atomic_replace")
            try:
                run_owner(api_uid, api_gid, owner_staged_validate, live_tmp, fresh_meta, deadline, deadline=deadline, stage="atomic_replace")
                if args.fail_at == "atomic_replace":
                    raise RestoreError(EXIT_ABORT, "atomic_replace", "injected failure before atomic rename")
                run_owner(api_uid, api_gid, owner_atomic_replace, live_tmp, db, deadline, "atomic_replace", deadline=deadline, stage="atomic_replace")
            except BaseException:
                live_tmp.unlink(missing_ok=True)
                raise
            expected_state = fresh_meta
            report["stages"].append("atomic_replacement_ok")
            run_owner(api_uid, api_gid, owner_live_verify, db, fresh_meta, deadline, "pre_start_verify", deadline=deadline, stage="pre_start_verify")
            if args.fail_at == "pre_start_verify":
                raise RestoreError(EXIT_VERIFY, "pre_start_verify", "injected pre-start verification failure")
            report["stages"].append("pre_start_verify_ok")

            # Start API only after verified database state.
            systemctl(systemctl_bin, args.api_unit, "start", deadline)
            report["api_started_after_verification"] = True
            report["stages"].append("api_started_after_verification")
            if args.fail_at == "api_start":
                raise RestoreError(EXIT_ABORT, "api_start", "injected failure after API start")
            run_owner(api_uid, api_gid, owner_live_verify, db, fresh_meta, deadline, "post_start_verify", deadline=deadline, stage="post_start_verify")
            if args.fail_at == "post_start_verify":
                raise RestoreError(EXIT_VERIFY, "post_start_verify", "injected post-start verification failure")
            report["stages"].append("post_start_verify_ok")
            report["result"] = "RESTORE_OK"
            print(json.dumps(report, sort_keys=True))
            return 0
        except RestoreError as exc:
            # Recovery for every failure beyond the mutation boundary.
            if report["mutation_boundary_reached"] and not report["recovery_performed"]:
                if report["api_started_after_verification"]:
                    systemctl(systemctl_bin, args.api_unit, "stop", deadline)
                    report["api_started_after_verification"] = False
                recover(exc.reason)
            # If API was stopped and no verified state exists yet, verify before restart.
            if api_stopped and not report["api_started_after_verification"]:
                if expected_state is not None:
                    run_owner(api_uid, api_gid, owner_live_verify, db, expected_state, deadline, "pre_restart_verify", deadline=deadline, stage="pre_restart_verify")
                elif not report["mutation_boundary_reached"]:
                    run_owner(api_uid, api_gid, owner_basic_verify, db, args.expected_task_schema, args.expected_task_count, deadline, "pre_restart_verify", deadline=deadline, stage="pre_restart_verify")
                else:
                    raise RestoreError(EXIT_ABORT, "recovery", "cannot start API: no verified database state")
                systemctl(systemctl_bin, args.api_unit, "start", deadline)
                report["api_started_after_verification"] = True
                report["stages"].append("api_restarted_after_verified_recovery")
            raise
    except RestoreError as exc:
        if report["recovery_performed"] and report["recovery_outcome"] == "recovering":
            report["recovery_outcome"] = "recovery_failed"
        report["error"] = {"code": exc.code, "stage": exc.stage, "reason": exc.reason,
                           "mutation_boundary_reached": report["mutation_boundary_reached"],
                           "recovery_performed": report["recovery_performed"],
                           "recovery_outcome": report["recovery_outcome"],
                           "api_started_after_verification": report["api_started_after_verification"]}
        print("RESTORE_ERROR: " + json.dumps(report, sort_keys=True), file=sys.stderr)
        return exc.code
    except KeyboardInterrupt:
        report["error"] = {"code": EXIT_ABORT, "stage": "interrupted", "reason": "interrupted"}
        print("RESTORE_ERROR: " + json.dumps(report, sort_keys=True), file=sys.stderr)
        return 130
    except Exception as exc:  # noqa: BLE001 - sanitized traceback diagnostics only
        frames = [
            {"script": Path(frame.filename).name, "line": frame.lineno, "function": frame.name}
            for frame in traceback.extract_tb(exc.__traceback__)[-5:]
        ]
        diagnostic = {
            "script": Path(__file__).name, "exception": type(exc).__name__,
            "uid": os.geteuid(), "gid": os.getegid(), "frames": frames,
        }
        print("UNEXPECTED_DIAGNOSTIC: " + json.dumps(diagnostic, sort_keys=True), file=sys.stderr, flush=True)
        report["error"] = {"code": EXIT_ABORT, "stage": "unexpected", "reason": type(exc).__name__,
                           "diagnostic": diagnostic}
        print("RESTORE_ERROR: " + json.dumps(report, sort_keys=True), file=sys.stderr)
        return EXIT_ABORT
    finally:
        if args is not None and stage_dir is not None and stage_dir.exists():
            try:
                guarded_cleanup(stage_dir, Path(args.stage_tmp_root), ("moto-dr-live-restore.",))
            except RestoreError as exc:
                print(f"CLEANUP_WARNING: {exc.reason}", file=sys.stderr)
        if args is not None and args.json_report is not None:
            try:
                fd = os.open(args.json_report, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW, FILE_MODE)
                with os.fdopen(fd, "w", encoding="utf-8") as fh:
                    json.dump(report, fh, sort_keys=True, indent=2)
                    fh.write("\n")
            except OSError:
                pass


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
