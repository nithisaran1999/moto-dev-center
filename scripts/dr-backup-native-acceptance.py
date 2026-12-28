#!/usr/bin/env python3
"""Fixture-only native acceptance for the reviewed Phase C backup coordinator/worker.

Runs ONLY on temporary SQLite databases beneath a temporary root. Never reads
production databases, credentials, tokens, provider data, or task contents.
Requires root (operator invocation) only to verify the root-owned hash-pinned
reviewed verifier and to test privilege dropping to an existing non-root user.

Do not require new accounts or packages: Python 3 stdlib + an existing non-root
account (defaults to SUDO_USER when non-root, otherwise 'nobody').
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pwd
import shutil
import sqlite3
import stat
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any
from urllib.parse import quote

EXIT_ABORT = 2
EXIT_TIMEOUT = 4
FORBIDDEN_ENV = (
    "PYTHONPATH",
    "PYTHONHOME",
    "PYTHONINSPECT",
    "PYTHONSTARTUP",
    "PYTHONUSERBASE",
    "PYTHONPLATLIBDIR",
)
PRODUCTION_PATHS = (
    Path("/var/lib/moto-dev-center-tasks/tasks.sqlite3"),
    Path("/var/lib/moto-dev-center-ai-usage/usage.sqlite3"),
    Path("/var/backups/moto-dev-center"),
    Path("/etc/moto-dev-center"),
)
SYNTHETIC_MARKER = "NATIVE-FIXTURE-NON-SENSITIVE-ONLY"


class Stop(Exception):
    pass


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def no_symlink_components(path: Path) -> bool:
    cur = Path(path.anchor)
    for part in path.parts[1:]:
        cur = cur / part
        if cur.is_symlink():
            return False
    return True


def sanitized_env() -> dict[str, str]:
    return {"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": "/root", "LANG": "C"}


def run_cmd(args: list[str], *, timeout: float = 60.0) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        args,
        env=sanitized_env(),
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def assert_reviewed_verifier(path: Path, pin: str, python_bin: Path) -> None:
    if os.geteuid() != 0:
        raise Stop("this acceptance harness must be run as root from a reviewed root-owned copy")
    if not path.is_absolute() or not no_symlink_components(path):
        raise Stop("reviewed verifier path must be absolute without symlink components")
    if not python_bin.is_absolute() or not os.access(python_bin, os.X_OK):
        raise Stop("absolute native Python interpreter is required")
    leaked = [k for k in FORBIDDEN_ENV if os.environ.get(k)]
    if leaked:
        raise Stop(f"sanitized environment required ({', '.join(leaked)} set)")
    st = path.lstat()
    pst = path.parent.lstat()
    if not stat.S_ISREG(st.st_mode) or st.st_uid != 0 or (st.st_mode & 0o022):
        raise Stop("reviewed verifier must be root-owned without group/world write")
    if pst.st_uid != 0 or (pst.st_mode & 0o022):
        raise Stop("reviewed verifier directory must be root-owned without group/world write")
    actual = sha256(path)
    if actual != pin:
        raise Stop(f"reviewed verifier hash mismatch: {actual} != {pin}")


def make_dir(path: Path, mode: int, uid: int, gid: int) -> Path:
    path.mkdir(mode=mode)
    os.chmod(path, mode)
    os.chown(path, uid, gid)
    return path


def create_fixture_db(python_bin: Path, db: Path, *, task: bool) -> None:
    """Create a WAL-mode fixture DB with committed uncheckpointed frames."""
    code = f"""
import os, sqlite3
p = {str(db)!r}
c = sqlite3.connect(p)
c.execute("PRAGMA journal_mode = WAL")
c.execute("PRAGMA wal_autocheckpoint = 0")
c.execute("PRAGMA user_version = 1")
if {task!r}:
    c.execute("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT)")
    c.execute("INSERT INTO tasks VALUES ('t1', ?)", ({SYNTHETIC_MARKER!r},))
else:
    c.execute("CREATE TABLE usage (id TEXT PRIMARY KEY, provider TEXT)")
    c.execute("INSERT INTO usage VALUES ('u1', ?)", ({SYNTHETIC_MARKER!r},))
c.commit()
# Exit without closing the SQLite connection to preserve uncheckpointed WAL frames.
os._exit(0)
"""
    result = run_cmd([str(python_bin), "-I", "-c", code])
    if result.returncode != 0:
        raise Stop("fixture database creation failed")
    for suffix in ("", "-wal", "-shm"):
        side = Path(str(db) + suffix)
        if not side.is_file():
            raise Stop(f"fixture sidecar missing: {side.name}")
        os.chmod(side, 0o600)


def metadata_of(path: Path) -> dict[str, Any]:
    conn = sqlite3.connect(f"file:{quote(str(path))}?mode=ro&immutable=1", uri=True)
    try:
        integrity = conn.execute("PRAGMA integrity_check").fetchall()
        fk = conn.execute("PRAGMA foreign_key_check").fetchall()
        version = conn.execute("PRAGMA user_version").fetchone()[0]
        tables = [
            r[0]
            for r in conn.execute(
                "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
            ).fetchall()
        ]
        counts = {
            t: int(conn.execute(f'SELECT count(*) FROM "{t.replace(chr(34), chr(34)*2)}"').fetchone()[0])
            for t in tables
        }
    finally:
        conn.close()
    return {
        "integrity_check": "ok" if integrity == [("ok",)] else "failed",
        "foreign_key_check": "empty" if not fk else "violations",
        "user_version": version,
        "row_counts": counts,
    }


def check_traversable_for_uid(path: Path, uid: int, gid: int) -> None:
    """Verify execute/traverse bits for the non-root worker on every ancestor."""
    cur = Path(path.anchor)
    for part in path.parts[1:]:
        cur = cur / part
        st = cur.lstat()
        mode = stat.S_IMODE(st.st_mode)
        bit = 0o100 if st.st_uid == uid else (0o010 if st.st_gid == gid else 0o001)
        if not (mode & bit):
            raise Stop(
                f"fixture ancestor not traversable for uid {uid}: {cur.name} mode={mode:04o} owner={st.st_uid}:{st.st_gid}"
            )


def guarded_remove(path: Path, tmp_root: Path) -> None:
    if not path.name.startswith("moto-dr-native-acceptance."):
        raise Stop("refusing cleanup of unexpected fixture root")
    if path.is_symlink() or not no_symlink_components(path) or path.resolve().parent != tmp_root.resolve():
        raise Stop("refusing cleanup outside fixture temporary root")
    shutil.rmtree(path)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reviewed-verifier", default="/usr/local/lib/moto-dev-center/dr-review-jobs-v1/dr-backup-verify.py")
    parser.add_argument("--pin", required=True, help="pinned SHA-256 of reviewed verifier")
    parser.add_argument("--python-bin", default="/usr/bin/python3")
    parser.add_argument("--owner-user", default=os.environ.get("SUDO_USER") or "nobody")
    parser.add_argument("--tmp-root", default="/tmp")
    parser.add_argument("--timeout-secs", type=float, default=60.0)
    args = parser.parse_args(argv)
    fixture_root: Path | None = None
    try:
        reviewed = Path(args.reviewed_verifier)
        python_bin = Path(args.python_bin)
        assert_reviewed_verifier(reviewed, args.pin, python_bin)
        if args.timeout_secs <= 0 or args.timeout_secs > 600:
            raise Stop("--timeout-secs must be in (0, 600]")
        try:
            pw = pwd.getpwnam(args.owner_user)
        except KeyError as exc:
            raise Stop(f"existing non-root owner user required: {args.owner_user}") from exc
        if pw.pw_uid == 0:
            raise Stop("fixture owner must be non-root")
        owner_uid, owner_gid = pw.pw_uid, pw.pw_gid
        tmp_root = Path(args.tmp_root)
        if not tmp_root.is_absolute() or not no_symlink_components(tmp_root) or not tmp_root.is_dir():
            raise Stop("temporary root must be an absolute real directory without symlinks")
        if tmp_root.resolve() != Path("/tmp").resolve():
            raise Stop("fixture-only acceptance requires /tmp as temporary root")
        fixture_root = Path(tempfile.mkdtemp(prefix="moto-dr-native-acceptance.", dir=str(tmp_root)))
        os.chmod(fixture_root, 0o700)
        # Fixture root must be traversable by the non-root worker to reach
        # fixture-db; protected/stage/reports stay root-owned private dirs.
        os.chown(fixture_root, owner_uid, owner_gid)
        fixture_db_dir = make_dir(fixture_root / "fixture-db", 0o700, owner_uid, owner_gid)
        protected = make_dir(fixture_root / "protected-backups", 0o700, 0, 0)
        # Root-owned traverse-only parent (0711) lets the owner worker reach
        # its private 0700 snapshot dir while forbidding listing/r/w.
        stage = make_dir(fixture_root / "stage", 0o711, 0, 0)
        reports = make_dir(fixture_root / "reports", 0o700, 0, 0)
        check_traversable_for_uid(fixture_db_dir, owner_uid, owner_gid)
        check_traversable_for_uid(stage, owner_uid, owner_gid)
        task_db = fixture_db_dir / "tasks.sqlite3"
        ai_db = fixture_db_dir / "usage.sqlite3"
        if task_db in PRODUCTION_PATHS or ai_db in PRODUCTION_PATHS or protected in PRODUCTION_PATHS:
            raise Stop("fixture path overlaps production path")
        for db, is_task in ((task_db, True), (ai_db, False)):
            create_fixture_db(python_bin, db, task=is_task)
            for suffix in ("", "-wal", "-shm"):
                os.chown(Path(str(db) + suffix), owner_uid, owner_gid)
        source_before = {
            p.name: (p.stat().st_uid, p.stat().st_gid, stat.S_IMODE(p.stat().st_mode), p.stat().st_ino)
            for db in (task_db, ai_db)
            for p in (db, Path(str(db) + "-wal"), Path(str(db) + "-shm"))
        }
        label = "native-fixture-" + time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
        base = [
            str(python_bin), "-I", str(reviewed),
            "--task-db", str(task_db),
            "--ai-db", str(ai_db),
            "--backup-dir", str(protected),
            "--stage-tmp-root", str(stage),
            "--expected-task-owner", args.owner_user,
            "--expected-ai-owner", args.owner_user,
            "--expected-task-schema", "1",
            "--expected-ai-schema", "1",
            "--expected-backup-owner", "root",
            "--expected-backup-group", "root",
            "--timeout-secs", str(args.timeout_secs),
        ]
        preflight = run_cmd([*base, "preflight", "--json-report", str(reports / "preflight.json")])
        if preflight.returncode != 0:
            raise Stop(f"preflight failed: {preflight.stderr.strip()}")
        verify = run_cmd([*base, "verify", "--label", label, "--json-report", str(reports / "verify.json")])
        if verify.returncode != 0:
            raise Stop(f"verify failed: {verify.stderr.strip()}")
        report = json.loads((reports / "verify.json").read_text())
        if report.get("coordinator_uid") != 0:
            raise Stop("coordinator UID was not root")
        if len(report.get("databases", [])) != 2:
            raise Stop("expected two database entries in sanitized report")
        expected_counts = {"tasks": {"tasks": 1}, "ai-usage": {"usage": 1}}
        for entry in report["databases"]:
            name = entry["database"]
            if entry.get("backup_worker_uid") != owner_uid or entry.get("backup_worker_ran_as_db_owner") is not True:
                raise Stop(f"{name}: worker did not drop to database owner UID")
            if entry.get("source_owner_uid") != owner_uid or entry.get("source_readonly_connection") != "mode=ro&query_only=ON":
                raise Stop(f"{name}: source owner or read-only connection mismatch")
            if not entry.get("source_identity_preserved") or not entry.get("wal_mode_source"):
                raise Stop(f"{name}: source identity or WAL mode check failed")
            if entry.get("private_staged_snapshot") != "verified_then_cleaned":
                raise Stop(f"{name}: private staged snapshot not validated/cleaned")
            if entry.get("isolated_restore") != "verified_then_removed":
                raise Stop(f"{name}: isolated restore not validated/cleaned")
            meta = entry.get("metadata", {})
            if meta.get("integrity_check") != "ok" or meta.get("foreign_key_check") != "empty" or meta.get("user_version") != 1:
                raise Stop(f"{name}: snapshot integrity/foreign-key/schema check failed")
            if meta.get("row_counts") != expected_counts[name]:
                raise Stop(f"{name}: snapshot metadata row counts mismatch")
        source_after = {
            p.name: (p.stat().st_uid, p.stat().st_gid, stat.S_IMODE(p.stat().st_mode), p.stat().st_ino)
            for db in (task_db, ai_db)
            for p in (db, Path(str(db) + "-wal"), Path(str(db) + "-shm"))
        }
        if source_after != source_before or any(uid == 0 for uid, _, _, _ in source_after.values()):
            raise Stop("source database or WAL/SHM sidecar ownership/mode/inode changed or became root-owned")
        if any(list(stage.glob("moto-dr-stage.*")) or list(stage.glob("moto-dr-restore.*"))):
            raise Stop("staging or isolated restore temporary directory was not cleaned")
        backups = {p.name: p for p in protected.iterdir()}
        if set(backups) != {f"tasks-{label}.sqlite3", f"ai-usage-{label}.sqlite3"}:
            raise Stop("unexpected protected backup file set")
        for entry in report["databases"]:
            final = backups[entry["backup_file"]]
            lst = final.lstat()
            if not stat.S_ISREG(lst.st_mode) or final.is_symlink():
                raise Stop("protected backup is not a regular non-symlink file")
            if stat.S_IMODE(lst.st_mode) != 0o600 or lst.st_uid != 0 or lst.st_gid != 0:
                raise Stop("protected backup is not 0600 root:root")
            if sha256(final) != entry["sha256"]:
                raise Stop("protected backup SHA-256 mismatch")
            final_meta = metadata_of(final)
            if final_meta != {
                "integrity_check": "ok",
                "foreign_key_check": "empty",
                "user_version": 1,
                "row_counts": expected_counts[entry["database"]],
            }:
                raise Stop("final protected backup copy failed integrity/schema verification")
            restore_dir = Path(tempfile.mkdtemp(prefix="moto-dr-restore.", dir=str(fixture_root)))
            try:
                os.chmod(restore_dir, 0o700)
                restored = restore_dir / "restored.sqlite3"
                shutil.copyfile(final, restored)
                os.chmod(restored, 0o600)
                if sha256(restored) != entry["sha256"] or metadata_of(restored) != final_meta:
                    raise Stop("isolated restore of final protected backup failed verification")
            finally:
                shutil.rmtree(restore_dir)
        before_timeout = {name: sha256(p) for name, p in backups.items()}
        timed = run_cmd([*base, "verify", "--label", f"{label}-timeout", "--timeout-secs", "0.000001"])
        if timed.returncode != EXIT_TIMEOUT:
            raise Stop(f"bounded timeout did not abort with {EXIT_TIMEOUT}: {timed.returncode}")
        after_timeout = {p.name: sha256(p) for p in protected.iterdir()}
        if after_timeout != before_timeout:
            raise Stop("bounded timeout altered prior successful backups")
        if any(list(stage.glob("moto-dr-stage.*")) or list(stage.glob("moto-dr-restore.*"))):
            raise Stop("bounded timeout left staging directories")
        negative = make_dir(fixture_root / "negative-backups", 0o700, 0, 0)
        (negative / f"tasks-{label}.sqlite3").symlink_to(task_db)
        neg = run_cmd([*base, "--backup-dir", str(negative), "preflight"])
        if neg.returncode != EXIT_ABORT or "non-regular" not in neg.stderr:
            raise Stop("symlink no-follow negative check did not fail closed")
        summary = {
            "result": "NATIVE_FIXTURE_ACCEPTANCE_PASSED",
            "reviewed_verifier_sha256": args.pin,
            "python_bin": str(python_bin),
            "coordinator_uid": 0,
            "fixture_owner": args.owner_user,
            "fixture_owner_uid": owner_uid,
            "fixture_owner_gid": owner_gid,
            "worker_uids": {e["database"]: e["backup_worker_uid"] for e in report["databases"]},
            "source_sidecars_root_owned": False,
            "protected_backups": sorted(before_timeout.keys()),
            "bounded_timeout_exit": EXIT_TIMEOUT,
            "isolated_restore_verified": True,
            "cleanup_verified": True,
        }
        print(json.dumps(summary, sort_keys=True))
        return 0
    except Stop as exc:
        print(f"NATIVE_FIXTURE_ACCEPTANCE_FAILED: {exc}", file=sys.stderr)
        return EXIT_ABORT
    except Exception as exc:  # noqa: BLE001 - no sensitive values or tracebacks
        print(f"NATIVE_FIXTURE_ACCEPTANCE_FAILED: unexpected error ({type(exc).__name__})", file=sys.stderr)
        return EXIT_ABORT
    finally:
        if fixture_root is not None and fixture_root.exists():
            try:
                guarded_remove(fixture_root, Path(args.tmp_root))
            except Stop as exc:
                print(f"FIXTURE_CLEANUP_WARNING: {exc}", file=sys.stderr)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
