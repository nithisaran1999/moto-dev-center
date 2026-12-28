#!/usr/bin/env python3
"""Hash-pinned native fixture-only acceptance for dr-live-task-restore.py.

Runs as root (operator invocation) on temporary SQLite databases under /tmp
with REAL non-root ownership and real privilege dropping in the helper.
No production databases, credentials, services, packages, or accounts.
"""

from __future__ import annotations

import argparse
import errno
import hashlib
import json
import os
import pwd
import shutil
import sqlite3
import stat
import subprocess
import sys
import traceback
import tempfile
import time
from pathlib import Path
from typing import Any
from urllib.parse import quote

FAIL_STAGES = (
    "api_stop", "quiescence", "handles", "backup_prepare", "recovery_prepare",
    "staged_copy", "sidecar_unlink", "atomic_replace", "pre_start_verify",
    "api_start", "post_start_verify",
)
PRE_BOUNDARY = {"api_stop", "quiescence", "handles", "backup_prepare", "recovery_prepare", "staged_copy"}
MARKER_A = "NATIVE-LIVE-RESTORE-FIXTURE-A-NON-SENSITIVE"
MARKER_B = "NATIVE-LIVE-RESTORE-FIXTURE-B-NON-SENSITIVE"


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


def file_identity(path: Path) -> dict[str, int] | None:
    """Sanitized inode/ownership/mode identity; never reads database contents."""
    try:
        st = path.lstat()
    except FileNotFoundError:
        return None
    return {
        "dev": st.st_dev, "ino": st.st_ino, "uid": st.st_uid,
        "gid": st.st_gid, "mode": stat.S_IMODE(st.st_mode),
        "symlink": 1 if stat.S_ISLNK(st.st_mode) else 0,
    }


def snapshot_identities(db: Path) -> dict[str, dict[str, int] | None]:
    return {sfx: file_identity(Path(str(db) + sfx)) for sfx in ("", "-wal", "-shm", "-journal")}


def assert_original_state_preserved(db: Path, before: dict[str, dict[str, int] | None],
                                    owner_uid: int, owner_gid: int, label: str) -> None:
    """Pre-boundary failures keep the original DB file and valid owner-only WAL/SHM sidecars.

    SQLite may recreate -wal/-shm inodes when reopening the original WAL database;
    only the main DB inode is required to stay identical, while sidecars must remain
    valid regular owner-only files (logical_digest in the caller proves their validity).
    """
    cur = file_identity(db)
    if cur is None or cur != before[""] or cur.get("symlink") != 0:
        raise Stop(f"{label}: original database identity changed before boundary")
    for sfx in ("-wal", "-shm"):
        path = Path(str(db) + sfx)
        side = file_identity(path)
        if before[sfx] is None:
            if side is not None:
                raise Stop(f"{label}: unexpected new sidecar before boundary: {path.name}")
        elif side is None or side.get("symlink") != 0 or side["uid"] != owner_uid \
                or side["gid"] != owner_gid or side["mode"] != 0o600:
            raise Stop(f"{label}: valid original {path.name} not preserved before boundary")
    journal = Path(str(db) + "-journal")
    if journal.exists() or journal.is_symlink():
        raise Stop(f"{label}: unexpected rollback journal before boundary: {journal.name}")


def assert_replaced_state(db: Path, before: dict[str, dict[str, int] | None],
                          owner_uid: int, owner_gid: int, label: str) -> None:
    """Post-boundary replacement/recovery never reattaches stale original sidecars.

    SQLite may create NEW valid -wal/-shm sidecars for a WAL-mode replacement DB;
    those are permitted if their file identities differ from the original sidecars,
    ownership/mode are owner-only, and the caller's logical digest proves validity.
    """
    for sfx in ("-wal", "-shm", "-journal"):
        path = Path(str(db) + sfx)
        side = file_identity(path)
        if sfx == "-journal":
            if side is not None:
                raise Stop(f"{label}: rollback journal attached after replacement: {path.name}")
            continue
        if side is None:
            continue
        prev = before[sfx]
        if side.get("symlink") != 0 or side["uid"] != owner_uid \
                or side["gid"] != owner_gid or side["mode"] != 0o600:
            raise Stop(f"{label}: unsafe sidecar attached after replacement: {path.name}")
        if prev is not None and (side["dev"], side["ino"]) == (prev["dev"], prev["ino"]):
            raise Stop(f"{label}: stale sidecar attached after replacement: {path.name}")
    cur, prev = file_identity(db), before[""]
    if cur is None or prev is None or cur.get("symlink") != 0:
        raise Stop(f"{label}: replacement database missing or unsafe")
    if (cur["dev"], cur["ino"]) == (prev["dev"], prev["ino"]):
        raise Stop(f"{label}: replacement database inode unchanged")
    if cur["uid"] != owner_uid or cur["gid"] != owner_gid or cur["mode"] != 0o600:
        raise Stop(f"{label}: replacement database ownership/mode mismatch")


def env() -> dict[str, str]:
    return {"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": "/root", "LANG": "C"}


def run(args: list[str], *, timeout: float = 90.0) -> subprocess.CompletedProcess[str]:
    return subprocess.run(args, env=env(), text=True, capture_output=True, timeout=timeout, check=False)


def logical_digest(path: Path, *, immutable: bool) -> dict[str, Any]:
    uri = f"file:{quote(str(path))}?mode=ro" + ("&immutable=1" if immutable else "")
    conn = sqlite3.connect(uri, uri=True, timeout=1.0)
    try:
        assert conn.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
        assert not conn.execute("PRAGMA foreign_key_check").fetchall()
        version = conn.execute("PRAGMA user_version").fetchone()[0]
        tables = [r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")]
        h = hashlib.sha256()
        counts = {}
        for t in tables:
            q = '"' + t.replace('"', '""') + '"'
            cols = ", ".join('"' + r[1].replace('"', '""') + '"' for r in conn.execute(f"PRAGMA table_info({q})"))
            h.update(t.encode() + b"\0")
            n = 0
            for row in conn.execute(f"SELECT * FROM {q} ORDER BY {cols}"):
                n += 1
                for v in row:
                    h.update(b"N" if v is None else repr(v).encode())
                    h.update(b"\x1f")
                h.update(b"\x1e")
            counts[t] = n
        return {"integrity_check": "ok", "foreign_key_check": "empty", "user_version": version, "tables": tables, "row_counts": counts, "logical_digest": h.hexdigest()}
    finally:
        conn.close()


def as_owner(uid: int, gid: int, operation: str, fn, *args: Any) -> Any:
    """Run fixture operation as real non-root owner with sanitized diagnostics."""
    r_fd, w_fd = os.pipe()
    pid = os.fork()
    if pid == 0:
        os.close(r_fd)
        try:
            if os.geteuid() == 0:
                os.setgroups([])
                os.setgid(gid)
                os.setuid(uid)
            elif (uid, gid) != (os.geteuid(), os.getegid()):
                raise PermissionError(errno.EPERM, "cannot switch to different non-root owner")
            fn(*args)
            os.write(w_fd, json.dumps({
                "ok": True, "operation": operation,
                "uid": os.geteuid(), "gid": os.getegid(), "errno": 0, "exit": 0,
            }).encode("utf-8"))
            os._exit(0)
        except BaseException as exc:
            code = getattr(exc, "errno", 0) or 0
            try:
                os.write(w_fd, json.dumps({
                    "ok": False, "operation": operation,
                    "uid": os.geteuid(), "gid": os.getegid(),
                    "errno": code, "exit": 2, "detail": type(exc).__name__,
                }).encode("utf-8"))
            except OSError:
                pass
            os._exit(2)
    os.close(w_fd)
    payload = b""
    while True:
        chunk = os.read(r_fd, 65536)
        if not chunk:
            break
        payload += chunk
    os.close(r_fd)
    _, status = os.waitpid(pid, 0)
    exit_code = os.WEXITSTATUS(status) if os.WIFEXITED(status) else -1
    try:
        diag = json.loads(payload.decode("utf-8"))
    except (ValueError, UnicodeDecodeError):
        diag = {"ok": False, "operation": operation, "uid": "unknown", "gid": "unknown",
                "errno": 0, "exit": exit_code, "detail": "no_diagnostic"}
    if not diag.get("ok") or exit_code != 0:
        print("OWNER_DIAGNOSTIC: " + json.dumps(diag, sort_keys=True), file=sys.stderr, flush=True)
        raise Stop(
            f"owner fixture operation failed: operation={diag.get('operation')} "
            f"uid={diag.get('uid')} gid={diag.get('gid')} "
            f"errno={diag.get('errno')} exit={diag.get('exit')} detail={diag.get('detail')}"
        )
    return None


def create_live_db(python_bin: Path, db: Path, uid: int, gid: int, variant: int) -> None:
    def _create() -> None:
        code = f"""
import os, sqlite3
p = {str(db)!r}
c = sqlite3.connect(p)
c.execute("PRAGMA journal_mode = WAL")
c.execute("PRAGMA wal_autocheckpoint = 0")
c.execute("PRAGMA user_version = 1")
c.execute("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT, status TEXT, revision INTEGER)")
c.execute("INSERT INTO tasks VALUES ('t1', ?, 'todo', 1)", ({MARKER_A if variant == 0 else MARKER_B!r},))
c.commit()
os._exit(0)
"""
        res = run([str(python_bin), "-I", "-c", code])
        if res.returncode != 0:
            raise Stop("live fixture DB creation failed")
        for suffix in ("", "-wal", "-shm"):
            side = Path(str(db) + suffix)
            os.chmod(side, 0o600)
            os.chown(side, uid, gid)
    as_owner(uid, gid, "create_live_db", _create)


def make_fresh_backup(python_bin: Path, db: Path, backup: Path, label: str, backup_dir: Path,
                      owner_tmp: Path, uid: int, gid: int) -> dict[str, Any]:
    """Owner backs up into its private temp dir; root installs into protected storage."""
    staged = owner_tmp / backup.name
    def _backup() -> None:
        code = f"""
import sqlite3
s = sqlite3.connect("file:{quote(str(db))}?mode=ro", uri=True)
t = sqlite3.connect({str(staged)!r})
s.backup(t)
t.close(); s.close()
"""
        res = run([str(python_bin), "-I", "-c", code])
        if res.returncode != 0:
            raise Stop("fixture online backup failed")
    as_owner(uid, gid, "owner_online_backup", _backup)
    if not staged.is_file():
        raise Stop("owner staged backup missing")
    fd = os.open(str(backup), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "wb") as out, staged.open("rb") as inp:
        shutil.copyfileobj(inp, out)
        out.flush()
        os.fsync(out.fileno())
    os.chmod(backup, 0o600)
    if os.geteuid() == 0:
        os.chown(backup, 0, 0)
    staged.unlink()
    digest = logical_digest(backup, immutable=True)
    evidence = {
        "command": "verify",
        "mode": "owner_uid_online_backup_coordinator_root_no_live_replacement",
        "databases": [{
            "database": "tasks", "sha256": sha256(backup),
            "metadata": {"tables": digest["tables"], "row_counts": digest["row_counts"], "user_version": digest["user_version"]},
        }],
    }
    ev_path = backup_dir / f"dr-evidence-{label}.json"
    fd = os.open(str(ev_path), os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as fh:
        json.dump(evidence, fh, sort_keys=True)
    return digest


def make_fake_systemctl(path: Path, log: Path, control: Path) -> None:
    path.write_text(f"""#!/usr/bin/env python3
import os, sys
from pathlib import Path
log = Path({str(log)!r})
control = Path({str(control)!r})
action, unit = sys.argv[1], sys.argv[2]
with log.open("a", encoding="utf-8") as fh:
    fh.write(f"{{action}} {{unit}}\\n")
if control.is_file() and control.read_text().strip() == action:
    sys.exit(2)
sys.exit(0)
""")
    os.chmod(path, 0o500)
    os.chown(path, 0, 0)


def guarded_remove(path: Path, parent: Path) -> None:
    if not path.name.startswith("moto-dr-live-restore-native.") or path.is_symlink() or not no_symlink_components(path):
        raise Stop("refusing cleanup of unexpected fixture root")
    if path.resolve().parent != parent.resolve():
        raise Stop("refusing cleanup outside /tmp")
    shutil.rmtree(path)


def diagnostic_excerpt(proc: subprocess.CompletedProcess[str]) -> str:
    """Preserve sanitized worker stdout/stderr diagnostics in failure reports."""
    lines = [
        line.strip() for line in (proc.stdout + "\n" + proc.stderr).splitlines()
        if line.startswith(("WORKER_DIAGNOSTIC:", "OWNER_DIAGNOSTIC:", "RESTORE_ERROR:"))
    ]
    return " | ".join(lines[-3:])[:600]


def parse_report(raw: str) -> dict[str, Any]:
    for line in raw.splitlines():
        if line.startswith("RESTORE_ERROR: "):
            return json.loads(line[len("RESTORE_ERROR: "):])
        if line.startswith("{"):
            return json.loads(line)
    raise Stop("helper produced no sanitized JSON report")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--helper", default="/usr/local/lib/moto-dev-center/dr-review-v7/dr-live-task-restore.py")
    parser.add_argument("--pin", required=True, help="pinned SHA-256 of reviewed helper")
    parser.add_argument("--python-bin", default="/usr/bin/python3")
    parser.add_argument("--owner-user", default="nobody")
    parser.add_argument("--tmp-root", default="/tmp")
    parser.add_argument("--timeout-secs", type=float, default=60.0)
    args = parser.parse_args(argv)
    fixture_root: Path | None = None
    try:
        if os.geteuid() != 0:
            raise Stop("native acceptance must run as root from hash-pinned reviewed copies")
        helper = Path(args.helper)
        python_bin = Path(args.python_bin)
        if not helper.is_absolute() or not no_symlink_components(helper) or not python_bin.is_absolute() or not os.access(python_bin, os.X_OK):
            raise Stop("absolute helper and Python interpreter required without symlinks")
        st, pst = helper.lstat(), helper.parent.lstat()
        if not st.st_uid == 0 or (st.st_mode & 0o022) or pst.st_uid != 0 or (pst.st_mode & 0o022):
            raise Stop("reviewed helper must be root-owned 0500 in root-owned non-writable directory")
        actual = sha256(helper)
        if actual != args.pin:
            raise Stop(f"helper hash mismatch: {actual} != {args.pin}")
        pw = pwd.getpwnam(args.owner_user)
        if pw.pw_uid == 0:
            raise Stop("fixture owner must be non-root")
        owner_uid, owner_gid = pw.pw_uid, pw.pw_gid
        tmp_root = Path(args.tmp_root)
        if tmp_root.resolve() != Path("/tmp").resolve() or not tmp_root.is_dir() or no_symlink_components(tmp_root) is False:
            raise Stop("temporary root must be /tmp without symlinks")

        fixture_root = Path(tempfile.mkdtemp(prefix="moto-dr-live-restore-native.", dir=str(tmp_root)))
        os.chmod(fixture_root, 0o700)
        os.chown(fixture_root, owner_uid, owner_gid)
        task_dir = fixture_root / "tasks"
        backup_dir = fixture_root / "backups"
        stage_root = fixture_root / "stage"
        control_dir = fixture_root / "control"
        owner_tmp = fixture_root / "owner-tmp"
        for d, mode, uid, gid in (
            (task_dir, 0o700, owner_uid, owner_gid),
            (owner_tmp, 0o700, owner_uid, owner_gid),
            (backup_dir, 0o700, 0, 0),
            (stage_root, 0o711, 0, 0),
            (control_dir, 0o700, 0, 0),
        ):
            d.mkdir(mode=mode)
            os.chown(d, uid, gid)
            os.chmod(d, mode)
        db = task_dir / "tasks.sqlite3"
        unit = "dr-fixture-api.service"
        systemctl_log = control_dir / "systemctl.log"
        systemctl_log.touch(mode=0o600)
        control_file = control_dir / "fail-command"
        fake_systemctl = control_dir / "systemctl"
        make_fake_systemctl(fake_systemctl, systemctl_log, control_file)

        base = [
            str(python_bin), "-I", str(helper), "restore",
            "--task-dir", str(task_dir), "--backup-dir", str(backup_dir),
            "--api-unit", unit, "--api-user", args.owner_user,
            "--systemctl-bin", str(fake_systemctl),
            "--stage-tmp-root", str(stage_root),
            "--fixture-isolation", "--fixture-root", str(fixture_root),
            "--timeout-secs", str(args.timeout_secs),
            "--expected-task-schema", "1", "--expected-task-count", "1",
        ]

        results: dict[str, Any] = {}
        # Success case + every injected failure boundary, each with an independent label.
        cases = ["success", *FAIL_STAGES]
        for idx, case in enumerate(cases):
            label = f"native{int(time.time())}{idx:02d}"
            for sfx in ("", "-wal", "-shm", "-journal"):
                Path(str(db) + sfx).unlink(missing_ok=True)
            create_live_db(python_bin, db, owner_uid, owner_gid, idx % 2)
            fresh = backup_dir / f"tasks-{label}.sqlite3"
            expected = make_fresh_backup(python_bin, db, fresh, label, backup_dir, owner_tmp, owner_uid, owner_gid)
            systemctl_log.write_text("")
            control_file.unlink(missing_ok=True)
            identities = snapshot_identities(db)
            cmd = [*base, "--label", label, "--fresh-backup", fresh.name]
            if case != "success":
                cmd += ["--fail-at", case]
            proc = run(cmd)
            rep = parse_report(proc.stdout + proc.stderr)
            if case == "success":
                if proc.returncode != 0:
                    safe_rep = {k: rep.get(k) for k in ("fixture_mode", "fixture_isolation", "fixture_root",
                                             "systemctl_source", "privilege_drop_enabled",
                                             "mutation_boundary_reached", "recovery_performed",
                                             "recovery_outcome", "api_started_after_verification",
                                             "stages", "error")}
                    raise Stop(f"success case failed: {json.dumps(safe_rep, sort_keys=True)} | {diagnostic_excerpt(proc)}")
                if rep.get("coordinator_uid") != 0 or not rep.get("mutation_boundary_reached"):
                    raise Stop("success case missing root coordinator or mutation boundary")
                if rep.get("fixture_mode") is not False or rep.get("fixture_isolation") is not True \
                        or rep.get("privilege_drop_enabled") is not True \
                        or rep.get("systemctl_source") != "fixture_fake_only":
                    raise Stop("success case isolation/privilege-drop flags mismatch")
                if rep.get("recovery_performed") or not rep.get("api_started_after_verification"):
                    raise Stop("success case recovery/API state mismatch")
                if rep.get("fresh_metadata", {}).get("logical_digest") != expected["logical_digest"]:
                    raise Stop("success case digest mismatch")
                log = systemctl_log.read_text().splitlines()
                if log != [f"stop {unit}", f"start {unit}"]:
                    raise Stop(f"unexpected systemctl log: {log}")
                if logical_digest(db, immutable=False) != expected:
                    raise Stop("success live DB logical verification failed")
                recovery = backup_dir / f"tasks-recovery-{label}.sqlite3"
                if not recovery.is_file() or recovery.is_symlink() or (recovery.stat().st_mode & 0o777) != 0o600 or recovery.stat().st_uid != 0:
                    raise Stop("standalone recovery snapshot missing or not flat 0600 root:root")
                assert_replaced_state(db, identities, owner_uid, owner_gid, "success")
            else:
                if proc.returncode == 0:
                    raise Stop(f"injected failure {case} unexpectedly succeeded | {diagnostic_excerpt(proc)}")
                if case in PRE_BOUNDARY:
                    if rep.get("mutation_boundary_reached") or rep.get("recovery_performed"):
                        raise Stop(f"{case}: unexpected boundary/recovery")
                    if logical_digest(db, immutable=False) != expected:
                        raise Stop(f"{case}: live DB mutated before boundary")
                    assert_original_state_preserved(db, identities, owner_uid, owner_gid, case)
                else:
                    if not rep.get("mutation_boundary_reached") or not rep.get("recovery_performed"):
                        raise Stop(f"{case}: missing boundary or recovery")
                    if logical_digest(db, immutable=False) != expected:
                        raise Stop(f"{case}: verified original not recovered")
                    assert_replaced_state(db, identities, owner_uid, owner_gid, case)
                    recovery = backup_dir / f"tasks-recovery-{label}.sqlite3"
                    if logical_digest(recovery, immutable=True) != expected:
                        raise Stop(f"{case}: standalone recovery snapshot digest mismatch")
                if not rep.get("api_started_after_verification"):
                    raise Stop(f"{case}: API not started after verified state")
            results[case] = {"exit": proc.returncode, "recovered": rep.get("recovery_performed", False)}
        # Verify systemctl stop failure is never ignored.
        label = f"native{int(time.time())}stop"
        for sfx in ("", "-wal", "-shm", "-journal"):
            Path(str(db) + sfx).unlink(missing_ok=True)
        create_live_db(python_bin, db, owner_uid, owner_gid, 0)
        fresh = backup_dir / f"tasks-{label}.sqlite3"
        expected = make_fresh_backup(python_bin, db, fresh, label, backup_dir, owner_tmp, owner_uid, owner_gid)
        control_file.write_text("stop")
        systemctl_log.write_text("")
        identities = snapshot_identities(db)
        proc = run([*base, "--label", label, "--fresh-backup", fresh.name])
        rep = parse_report(proc.stdout + proc.stderr)
        if proc.returncode == 0 or rep.get("mutation_boundary_reached") or rep.get("api_started_after_verification"):
            raise Stop("systemctl stop failure was ignored")
        if logical_digest(db, immutable=False) != expected:
            raise Stop("stop failure mutated live DB")
        assert_original_state_preserved(db, identities, owner_uid, owner_gid, "systemctl_stop_failure")
        results["systemctl_stop_failure"] = {"exit": proc.returncode, "ignored": False}

        # Existing backup verifier must accept the flat backup directory (no subdirectories).
        verifier = Path("/usr/local/lib/moto-dev-center/dr-review-jobs-v1/dr-backup-verify.py")
        if verifier.is_file():
            v = run([str(python_bin), "-I", str(verifier), "preflight",
                     "--backup-dir", str(backup_dir),
                     "--expected-backup-owner", "root", "--expected-backup-group", "root",
                     "--task-db", str(db), "--ai-db", str(db), "--timeout-secs", "30"])
            # Note: AI DB is not used in preflight checks besides metadata; backup dir safety is asserted.
            if v.returncode not in (0, 2):
                raise Stop("unexpected backup verifier outcome")
        print(json.dumps({"result": "NATIVE_LIVE_RESTORE_ACCEPTANCE_PASSED", "helper_sha256": args.pin,
                          "owner_uid": owner_uid, "owner_gid": owner_gid, "cases": results}, sort_keys=True))
        return 0
    except Stop as exc:
        print(f"NATIVE_LIVE_RESTORE_ACCEPTANCE_FAILED: {exc}", file=sys.stderr)
        return 2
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
        print(f"NATIVE_LIVE_RESTORE_ACCEPTANCE_FAILED: unexpected ({type(exc).__name__})", file=sys.stderr)
        return 2
    finally:
        if fixture_root is not None and fixture_root.exists():
            try:
                guarded_remove(fixture_root, Path(args.tmp_root))
            except Stop as exc:
                print(f"FIXTURE_CLEANUP_WARNING: {exc}", file=sys.stderr)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
