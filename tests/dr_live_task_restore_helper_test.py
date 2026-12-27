#!/usr/bin/env python3
"""Fixture regression tests for scripts/dr-live-task-restore.py (actual helper).

Runs the helper itself with --fixture-mode, temporary databases, and a fake
systemctl; no production paths, services, sudo, or credentials.
"""

from __future__ import annotations

import grp
import hashlib
import io
import json
import os
import pwd
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from typing import Any
from unittest import mock
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / "scripts" / "dr-live-task-restore.py"
MARKER = "HELPER-FIXTURE-NON-SENSITIVE"
FAIL_STAGES = (
    "api_stop", "quiescence", "handles", "backup_prepare", "recovery_prepare",
    "staged_copy", "sidecar_unlink", "atomic_replace", "pre_start_verify",
    "api_start", "post_start_verify",
)
PRE_BOUNDARY = {"api_stop", "quiescence", "handles", "backup_prepare", "recovery_prepare", "staged_copy"}


def logical_digest(path: Path, *, immutable: bool = False) -> dict[str, Any]:
    uri = f"file:{quote(str(path))}?mode=ro" + ("&immutable=1" if immutable else "")
    c = sqlite3.connect(uri, uri=True, timeout=1.0)
    try:
        assert c.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
        assert not c.execute("PRAGMA foreign_key_check").fetchall()
        version = c.execute("PRAGMA user_version").fetchone()[0]
        tables = [r[0] for r in c.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")]
        h = hashlib.sha256(); counts = {}
        for t in tables:
            q = '"' + t.replace('"', '""') + '"'
            cols = ", ".join('"' + r[1].replace('"', '""') + '"' for r in c.execute(f"PRAGMA table_info({q})"))
            h.update(t.encode() + b"\0"); n = 0
            for row in c.execute(f"SELECT * FROM {q} ORDER BY {cols}"):
                n += 1
                for v in row:
                    h.update(b"N" if v is None else repr(v).encode()); h.update(b"\x1f")
                h.update(b"\x1e")
            counts[t] = n
        return {"integrity_check": "ok", "foreign_key_check": "empty", "user_version": version, "tables": tables, "row_counts": counts, "logical_digest": h.hexdigest()}
    finally:
        c.close()


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def parse_report(text: str) -> dict[str, Any]:
    for line in text.splitlines():
        if line.startswith("RESTORE_ERROR: "):
            return json.loads(line[len("RESTORE_ERROR: "):])
        if line.startswith("{"):
            return json.loads(line)
    raise AssertionError(f"no sanitized report in output: {text}")


class DrLiveTaskRestoreHelperTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-dr-helper-test.")
        self.root = Path(self.tmp.name)
        self.uid, self.gid = os.geteuid(), os.getegid()
        self.task_dir = self.root / "tasks"
        self.backup_dir = self.root / "backups"
        self.stage_root = self.root / "stage"
        self.control = self.root / "control"
        for d, mode in ((self.task_dir, 0o700), (self.backup_dir, 0o700), (self.stage_root, 0o711), (self.control, 0o700)):
            d.mkdir(mode=mode)
            os.chmod(d, mode)
            if os.geteuid() == 0 and d != self.backup_dir:
                os.chown(d, self.uid, self.gid)
        self.db = self.task_dir / "tasks.sqlite3"
        self.unit = "dr-fixture-api.service"
        self.log = self.control / "systemctl.log"
        self.log.write_text("")
        self.control_file = self.control / "fail-command"
        self.systemctl = self.control / "systemctl"
        self.systemctl.write_text(f"""#!/usr/bin/env python3
import sys
from pathlib import Path
log = Path({str(self.log)!r}); control = Path({str(self.control_file)!r})
action = sys.argv[1]
with log.open("a", encoding="utf-8") as fh: fh.write(f"{{action}} {{sys.argv[2]}}\\n")
if control.is_file() and control.read_text().strip() == action: sys.exit(2)
sys.exit(0)
""")
        self.systemctl.chmod(0o500)
        self.create_live_db()

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def create_live_db(self) -> None:
        for sfx in ("", "-wal", "-shm", "-journal"):
            Path(str(self.db) + sfx).unlink(missing_ok=True)
        conn = sqlite3.connect(self.db)
        conn.execute("PRAGMA journal_mode = WAL")
        conn.execute("PRAGMA wal_autocheckpoint = 0")
        conn.execute("PRAGMA user_version = 1")
        conn.execute("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT)")
        conn.execute("INSERT INTO tasks VALUES ('t1', ?)", (MARKER,))
        conn.commit()
        os.chmod(self.db, 0o600)
        for suffix in ("-wal", "-shm"):
            side = Path(str(self.db) + suffix)
            if side.exists():
                os.chmod(side, 0o600)
        # Leave uncheckpointed WAL frames and a live writer during pre-boundary stop test.
        self.writer = conn

    def prepare_fresh(self, label: str) -> dict[str, Any]:
        self.writer.close()
        backup = self.backup_dir / f"tasks-{label}.sqlite3"
        s = sqlite3.connect(f"file:{self.db}?mode=ro", uri=True)
        t = sqlite3.connect(backup)
        s.backup(t)
        t.close(); s.close()
        os.chmod(backup, 0o600)
        digest = logical_digest(backup, immutable=True)
        evidence = {"databases": [{"database": "tasks", "sha256": sha256(backup),
                                   "metadata": {"tables": digest["tables"], "row_counts": digest["row_counts"], "user_version": digest["user_version"]}}]}
        ev_path = self.backup_dir / f"dr-evidence-{label}.json"
        fd = os.open(str(ev_path), os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(evidence, fh)
        return digest

    def cmd(self, label: str, *extra: str) -> list[str]:
        return [
            sys.executable, "-I", str(HELPER), "restore",
            "--task-dir", str(self.task_dir), "--backup-dir", str(self.backup_dir),
            "--api-unit", self.unit, "--api-user", pwd.getpwuid(self.uid).pw_name,
            "--systemctl-bin", str(self.systemctl), "--stage-tmp-root", str(self.stage_root),
            "--timeout-secs", "60", "--expected-task-schema", "1", "--expected-task-count", "1",
            "--label", label, "--fresh-backup", f"tasks-{label}.sqlite3",
            "--fixture-mode", *extra,
        ]

    def run_helper(self, label: str, *extra: str) -> tuple[int, dict[str, Any]]:
        proc = subprocess.run(self.cmd(label, *extra), text=True, capture_output=True, timeout=90, check=False)
        return proc.returncode, parse_report(proc.stdout + proc.stderr)

    def test_success_prepares_flat_recovery_snapshot_and_updates_state(self) -> None:
        fresh = self.prepare_fresh("success")
        code, rep = self.run_helper("success")
        self.assertEqual(code, 0, rep.get("error"))
        self.assertTrue(rep["mutation_boundary_reached"])
        self.assertFalse(rep["recovery_performed"])
        self.assertTrue(rep["api_started_after_verification"])
        self.assertEqual(rep["fresh_metadata"], fresh)
        self.assertEqual(logical_digest(self.db), fresh)
        recovery = self.backup_dir / "tasks-recovery-success.sqlite3"
        self.assertTrue(recovery.is_file())
        self.assertEqual(recovery.stat().st_mode & 0o777, 0o600)
        self.assertEqual(logical_digest(recovery, immutable=True), fresh)
        self.assertEqual(self.log.read_text().splitlines(), [f"stop {self.unit}", f"start {self.unit}"])
        self.assertEqual(sorted(p.name for p in self.stage_root.iterdir()), [])

    def test_failure_at_every_mutation_boundary(self) -> None:
        for idx, stage in enumerate(FAIL_STAGES):
            with self.subTest(stage=stage):
                label = f"case{idx}"
                self.create_live_db()
                fresh = self.prepare_fresh(label)
                original = logical_digest(self.db)
                before = {sfx: (Path(str(self.db) + sfx).stat().st_dev, Path(str(self.db) + sfx).stat().st_ino,
                                Path(str(self.db) + sfx).stat().st_uid, Path(str(self.db) + sfx).stat().st_gid,
                                Path(str(self.db) + sfx).stat().st_mode & 0o777)
                          for sfx in ("", "-wal", "-shm", "-journal") if Path(str(self.db) + sfx).exists()}
                self.log.write_text("")
                self.control_file.unlink(missing_ok=True)
                code, rep = self.run_helper(label, "--fail-at", stage)
                self.assertNotEqual(code, 0)
                self.assertEqual(rep["error"]["stage"], stage)
                if stage in PRE_BOUNDARY:
                    self.assertFalse(rep["mutation_boundary_reached"])
                    self.assertFalse(rep["recovery_performed"])
                    self.assertEqual(logical_digest(self.db), original)
                    # Original DB inode is preserved and valid owner-only WAL/SHM sidecars remain;
                    # SQLite may recreate -wal/-shm inodes on quiescence/reopen.
                    st = self.db.lstat()
                    self.assertEqual((st.st_dev, st.st_ino), before[""][:2])
                    self.assertEqual((st.st_uid, st.st_gid, st.st_mode & 0o777),
                                     (self.uid, self.gid, 0o600))
                    for sfx in ("-wal", "-shm"):
                        side = Path(str(self.db) + sfx)
                        self.assertTrue(side.is_file() and not side.is_symlink())
                        st = side.lstat()
                        self.assertEqual((st.st_uid, st.st_gid, st.st_mode & 0o777),
                                         (self.uid, self.gid, 0o600))
                    self.assertFalse(Path(str(self.db) + "-journal").exists())
                else:
                    self.assertTrue(rep["mutation_boundary_reached"])
                    self.assertTrue(rep["recovery_performed"])
                    self.assertEqual(logical_digest(self.db), original)
                    # Replacement/recovery must never reattach stale original sidecars.
                    # SQLite may create NEW valid -wal/-shm for the WAL-mode recovered DB.
                    for sfx in ("-wal", "-shm"):
                        side = Path(str(self.db) + sfx)
                        if side.exists():
                            st = side.lstat()
                            self.assertFalse(side.is_symlink())
                            self.assertEqual((st.st_uid, st.st_gid, st.st_mode & 0o777),
                                             (self.uid, self.gid, 0o600))
                            if sfx in before:
                                self.assertNotEqual((st.st_dev, st.st_ino), before[sfx][:2])
                    self.assertFalse(Path(str(self.db) + "-journal").exists())
                    st = self.db.lstat()
                    self.assertNotEqual((st.st_dev, st.st_ino), before[""][:2])
                    self.assertEqual((st.st_uid, st.st_gid, st.st_mode & 0o777), (self.uid, self.gid, 0o600))
                    recovery = self.backup_dir / f"tasks-recovery-{label}.sqlite3"
                    self.assertEqual(logical_digest(recovery, immutable=True), original)
                self.assertTrue(rep["api_started_after_verification"])
                self.assertNotIn(MARKER, json.dumps(rep))
                del fresh

    def test_systemctl_stop_failure_never_ignored(self) -> None:
        original = self.prepare_fresh("stopfail")
        self.control_file.write_text("stop")
        self.log.write_text("")
        code, rep = self.run_helper("stopfail")
        self.assertNotEqual(code, 0)
        self.assertFalse(rep["mutation_boundary_reached"])
        self.assertFalse(rep["api_started_after_verification"])
        self.assertEqual(logical_digest(self.db), original)

    def test_flat_backup_dir_stays_compatible_with_backup_verifier(self) -> None:
        fresh = self.prepare_fresh("compat")
        self.run_helper("compat")
        verifier = ROOT / "scripts" / "dr-backup-verify.py"
        proc = subprocess.run(
            [sys.executable, "-I", str(verifier), "preflight",
             "--backup-dir", str(self.backup_dir),
             "--expected-backup-owner", pwd.getpwuid(self.uid).pw_name,
             "--expected-backup-group", grp.getgrgid(self.gid).gr_name,
             "--task-db", str(self.db), "--ai-db", str(self.db), "--timeout-secs", "30"],
            text=True, capture_output=True, timeout=60, check=False,
        )
        self.assertEqual(proc.returncode, 0, f"{proc.stdout}\n{proc.stderr}")
        self.assertEqual(sorted(p.name for p in self.backup_dir.iterdir()),
                         ["dr-evidence-compat.json", "tasks-compat.sqlite3", "tasks-recovery-compat.sqlite3"])
        del fresh


    def test_owner_worker_drops_privileges_at_staged_copy_boundary(self) -> None:
        import importlib.util

        spec = importlib.util.spec_from_file_location("dr_live_task_restore", HELPER)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        sys.modules["dr_live_task_restore"] = module
        spec.loader.exec_module(module)
        staged = self.stage_root / "moto-dr-live-restore.staged"
        staged.mkdir(mode=0o711)
        target = staged / "replacement.sqlite3"
        target.write_bytes(b"placeholder")
        os.chmod(target, 0o600)
        target_uid = self.uid + 1  # distinct non-root UID permission boundary
        calls: list[tuple[str, int]] = []

        class ChildExit(Exception):
            pass

        def fake_setgroups(groups): calls.append(("setgroups", len(groups)))
        def fake_setgid(gid): calls.append(("setgid", gid))
        def fake_setuid(uid): calls.append(("setuid", uid))
        def fake_exit(code): raise ChildExit()

        try:
            with mock.patch.object(module.os, "geteuid", return_value=0), \
                 mock.patch.object(module.os, "fork", return_value=0), \
                 mock.patch.object(module.os, "dup2", return_value=2), \
                 mock.patch.object(module.os, "setgroups", side_effect=fake_setgroups), \
                 mock.patch.object(module.os, "setgid", side_effect=fake_setgid), \
                 mock.patch.object(module.os, "setuid", side_effect=fake_setuid), \
                 mock.patch.object(module.os, "_exit", side_effect=fake_exit), \
                 mock.patch.object(module, "owner_staged_validate",
                                   side_effect=PermissionError(13, "Permission denied")):
                with self.assertRaises(ChildExit):
                    module.run_owner(target_uid, self.gid, module.owner_staged_validate,
                                     target, {}, 0.0, deadline=time.monotonic() + 30, stage="staged_copy")
            self.assertEqual(calls[0], ("setgroups", 0))
            self.assertEqual(calls[1], ("setgid", self.gid))
            self.assertEqual(calls[2], ("setuid", target_uid))
        finally:
            shutil.rmtree(staged)

    def test_worker_diagnostic_reports_operation_uid_gid_errno_exit(self) -> None:
        import importlib.util

        spec = importlib.util.spec_from_file_location("dr_live_task_restore", HELPER)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        sys.modules["dr_live_task_restore"] = module
        spec.loader.exec_module(module)
        diag = json.dumps({"ok": False, "operation": "staged_copy", "uid": self.uid + 1,
                           "gid": self.gid, "errno": 13, "exit": 2,
                           "detail": "PermissionError"}).encode()
        stream = io.StringIO()
        with self.assertRaisesRegex(module.RestoreError, "operation=staged_copy"):
            module.parse_worker_diagnostic(
                diag, 2 << 8, b"Permission denied at /tmp/secret/path\n", "staged_copy",
                diagnostic_stream=stream,
            )
        text = stream.getvalue() + str(sys.exc_info()[1])
        self.assertIn("WORKER_DIAGNOSTIC", stream.getvalue())
        self.assertIn('"errno": 13', stream.getvalue())
        self.assertIn('"uid":', stream.getvalue())
        self.assertIn('"stderr_tail":', stream.getvalue())
        self.assertNotIn("/tmp/secret", stream.getvalue())
        del text

    def test_worker_success_payload_requires_result_key(self) -> None:
        import importlib.util

        spec = importlib.util.spec_from_file_location("dr_live_task_restore", HELPER)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        sys.modules["dr_live_task_restore"] = module
        spec.loader.exec_module(module)
        stream = io.StringIO()
        ok_payload = json.dumps({"ok": True, "operation": "backup_prepare", "uid": self.uid,
                                 "gid": self.gid, "errno": 0, "exit": 0,
                                 "result": {"user_version": 1}}).encode()
        self.assertEqual(
            module.parse_worker_diagnostic(ok_payload, 0, b"", "backup_prepare", diagnostic_stream=stream),
            {"user_version": 1},
        )
        missing = json.dumps({"ok": True, "operation": "backup_prepare", "uid": self.uid,
                              "gid": self.gid, "errno": 0, "exit": 0}).encode()
        with self.assertRaisesRegex(module.RestoreError, "success payload missing result"):
            module.parse_worker_diagnostic(missing, 0, b"", "backup_prepare", diagnostic_stream=stream)

    def test_fixture_isolation_separated_from_privilege_dropping(self) -> None:
        fx_root = Path(tempfile.mkdtemp(prefix="moto-dr-live-restore-native.", dir="/tmp"))
        try:
            os.chmod(fx_root, 0o700)
            sub = {name: fx_root / name for name in ("tasks", "backups", "stage", "control")}
            for d, mode in ((sub["tasks"], 0o700), (sub["backups"], 0o700),
                            (sub["stage"], 0o711), (sub["control"], 0o700)):
                d.mkdir(mode=mode)
                os.chmod(d, mode)
            fake_sc = sub["control"] / "systemctl"
            fake_sc.write_text("#!/bin/sh\nexit 0\n")
            fake_sc.chmod(0o500)
            label = "isolation"
            fresh = self.prepare_fresh(label)
            base = [
                sys.executable, "-I", str(HELPER), "restore",
                "--task-dir", str(sub["tasks"]), "--backup-dir", str(sub["backups"]),
                "--api-unit", "dr-fixture-api.service", "--api-user", pwd.getpwuid(self.uid).pw_name,
                "--systemctl-bin", str(fake_sc), "--stage-tmp-root", str(sub["stage"]),
                "--timeout-secs", "30", "--expected-task-schema", "1", "--expected-task-count", "1",
                "--label", label, "--fresh-backup", f"tasks-{label}.sqlite3",
                "--fixture-isolation", "--fixture-root", str(fx_root),
            ]
            proc = subprocess.run(base, text=True, capture_output=True, timeout=60, check=False)
            rep = parse_report(proc.stdout + proc.stderr)
            self.assertNotEqual(proc.returncode, 0)
            self.assertEqual(rep["fixture_isolation"], True)
            self.assertEqual(rep["fixture_mode"], False)
            # Direct isolation enforcement test (no root needed) proves path/fake-systemctl boundaries.
            import importlib.util
            spec = importlib.util.spec_from_file_location("dr_live_task_restore", HELPER)
            module = importlib.util.module_from_spec(spec)
            sys.modules["dr_live_task_restore"] = module
            spec.loader.exec_module(module)
            ns = module.parse_args(["restore", "--fresh-backup", "x",
                                    "--api-unit", "dr-fixture-api.service",
                                    "--fixture-isolation", "--fixture-root", str(fx_root)])
            iso_report: dict = {}
            module.enforce_fixture_isolation(ns, sub["tasks"], sub["backups"], sub["stage"], fake_sc, iso_report)
            self.assertEqual(iso_report["systemctl_source"], "fixture_fake_only")
            self.assertEqual(iso_report["fixture_root"], fx_root.name)
            with self.assertRaisesRegex(module.RestoreError, "outside fixture root"):
                module.enforce_fixture_isolation(ns, Path("/var/lib/moto-dev-center-tasks"),
                                                 sub["backups"], sub["stage"], fake_sc, {})
            self.assertFalse(rep["mutation_boundary_reached"])
            self.assertFalse(rep["api_started_after_verification"])
            del fresh
        finally:
            shutil.rmtree(fx_root)


    def test_sqlite_cantopen_diagnostics_and_inaccessible_stage(self) -> None:
        import importlib.util

        spec = importlib.util.spec_from_file_location("dr_live_task_restore", HELPER)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        sys.modules["dr_live_task_restore"] = module
        spec.loader.exec_module(module)
        # Real SQLite error code/name from an inaccessible path.
        try:
            sqlite3.connect("file:/nonexistent-dr-fixture-dir/standalone.sqlite3?mode=rw", uri=True)
        except sqlite3.Error as exc:
            diag = module.sqlite_diag(exc, "standalone_online_backup")
        else:
            raise AssertionError("expected SQLite OperationalError")
        self.assertIn("operation=standalone_online_backup", diag)
        self.assertIn("sqlite_errorcode=14", diag)
        self.assertIn("sqlite_errorname=SQLITE_CANTOPEN", diag)
        self.assertIn(f"uid={self.uid}", diag)
        self.assertIn(f"gid={self.gid}", diag)

        # Real filesystem boundary: non-writable stage parent prevents owner-private staging.
        label = "cantopen"
        fresh = self.prepare_fresh(label)
        blocked_stage = self.root / "blocked-stage"
        blocked_stage.mkdir(mode=0o500)
        os.chmod(blocked_stage, 0o500)
        dest = self.backup_dir / f"tasks-recovery-{label}.sqlite3"
        try:
            with self.assertRaises(module.RestoreError) as ctx:
                module.build_standalone_recovery_snapshot(
                    self.db, dest, self.backup_dir, blocked_stage,
                    self.uid, self.gid, self.uid, self.gid, time.monotonic() + 30,
                )
        finally:
            os.chmod(blocked_stage, 0o700)
            shutil.rmtree(blocked_stage)
        self.assertIn("operation=make_guard_dir", str(ctx.exception))
        self.assertIn("errno=13", str(ctx.exception))
        self.assertFalse(dest.exists())
        del fresh


    def test_native_fixture_isolation_backup_dir_without_fixture_mode(self) -> None:
        import importlib.util

        spec = importlib.util.spec_from_file_location("dr_live_task_restore", HELPER)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        sys.modules["dr_live_task_restore"] = module
        spec.loader.exec_module(module)
        fx_root = Path(tempfile.mkdtemp(prefix="moto-dr-live-restore-native.", dir="/tmp"))
        try:
            backups = fx_root / "backups"
            backups.mkdir(mode=0o700)
            sample = backups / "tasks-sample.sqlite3"
            sample.write_bytes(b"placeholder")
            os.chmod(sample, 0o600)
            # Native fixture isolation (fixture_mode=false, real privilege drop) accepts
            # the contained backup directory with strict ownership/mode checks.
            module.check_backup_dir(backups, fixture_mode=False, fixture_isolation=True, fixture_root=fx_root)
            # Production path restrictions remain unchanged when isolation is off:
            # a backup dir inside the repository cwd is rejected for production.
            repo_backups = Path.cwd() / "target" / "moto-dr-live-restore-native.test-backups"
            repo_backups.mkdir(mode=0o700, parents=True, exist_ok=True)
            try:
                os.chmod(repo_backups, 0o700)
                sample2 = repo_backups / "tasks-sample.sqlite3"
                sample2.write_bytes(b"placeholder")
                os.chmod(sample2, 0o600)
                outer_root = fx_root.parent
                self.assertEqual(
                    module.check_backup_dir(backups, fixture_mode=False, fixture_isolation=True,
                                            fixture_root=fx_root),
                    "validated_fixture_root",
                )
                with self.assertRaisesRegex(module.RestoreError, "outside validated fixture root"):
                    module.check_backup_dir(repo_backups, fixture_mode=False, fixture_isolation=True,
                                            fixture_root=fx_root)
                # Production check still rejects repo cwd when isolation is disabled,
                # but allows a normal protected /tmp path with production scope.
                with self.assertRaisesRegex(module.RestoreError, "outside protected location"):
                    module.check_backup_dir(repo_backups, fixture_mode=False, fixture_isolation=False)
                prod_safe = Path(tempfile.mkdtemp(prefix="moto-dr-prod-safe.", dir="/tmp"))
                try:
                    os.chmod(prod_safe, 0o700)
                    self.assertEqual(
                        module.check_backup_dir(prod_safe, fixture_mode=False, fixture_isolation=False),
                        "production",
                    )
                finally:
                    shutil.rmtree(prod_safe)
            finally:
                shutil.rmtree(repo_backups)
            # Strict mode/flat-file checks are NOT bypassed by fixture isolation.
            os.chmod(sample, 0o644)
            with self.assertRaisesRegex(module.RestoreError, "mode/ownership mismatch"):
                module.check_backup_dir(backups, fixture_mode=False, fixture_isolation=True, fixture_root=fx_root)
            os.chmod(sample, 0o600)
            subdir = backups / "nested"
            subdir.mkdir(mode=0o700)
            with self.assertRaisesRegex(module.RestoreError, "unsafe or missing regular file"):
                module.check_backup_dir(backups, fixture_mode=False, fixture_isolation=True, fixture_root=fx_root)
        finally:
            shutil.rmtree(fx_root)

    def test_unexpected_exception_emits_sanitized_traceback_diagnostics(self) -> None:
        import importlib.util
        from contextlib import redirect_stderr, redirect_stdout

        spec = importlib.util.spec_from_file_location("dr_live_task_restore_diag", HELPER)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        secret = "PRIVATE-DIAGNOSTIC-MUST-NOT-LEAK-0123456789"
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(module, "parse_args", side_effect=RuntimeError(secret)), \
             redirect_stdout(out), redirect_stderr(err):
            code = module.main(["restore"])
        self.assertEqual(code, module.EXIT_ABORT)
        self.assertNotIn("UnboundLocalError", err.getvalue())
        self.assertNotIn(secret, err.getvalue())
        self.assertNotIn(secret, out.getvalue())
        diag_line = next(line for line in err.getvalue().splitlines()
                         if line.startswith("UNEXPECTED_DIAGNOSTIC: "))
        diag = json.loads(diag_line[len("UNEXPECTED_DIAGNOSTIC: "):])
        self.assertEqual(diag["script"], "dr-live-task-restore.py")
        self.assertEqual(diag["exception"], "RuntimeError")
        self.assertEqual(diag["uid"], os.geteuid())
        self.assertEqual(diag["gid"], os.getegid())
        self.assertTrue(any(frame["function"] == "main" and isinstance(frame["line"], int)
                            for frame in diag["frames"]))
        self.assertTrue(all(not frame["script"].startswith("/") for frame in diag["frames"]))
        self.assertNotIn(str(HELPER), diag_line)
        report = parse_report(err.getvalue())
        self.assertEqual(report["error"]["stage"], "unexpected")
        self.assertEqual(report["error"]["reason"], "RuntimeError")
        self.assertEqual(report["error"]["diagnostic"], diag)


if __name__ == "__main__":
    unittest.main()
