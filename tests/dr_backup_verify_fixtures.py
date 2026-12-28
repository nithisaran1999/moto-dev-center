#!/usr/bin/env python3
"""Fixture tests for scripts/dr-backup-verify.py (temporary databases only).

No production, host, or service state is read or modified.
"""

from __future__ import annotations

import importlib.util
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "dr-backup-verify.py"
SECRET_MARKER = "SENSITIVE-TASK-ROW-DO-NOT-PRINT-9f7e2a"
AI_SECRET_MARKER = "SENSITIVE-AI-PROVIDER-ROW-DO-NOT-PRINT-3c1b"


def load_module():
    spec = importlib.util.spec_from_file_location("dr_backup_verify", SCRIPT)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["dr_backup_verify"] = module
    spec.loader.exec_module(module)
    return module


def run_verifier(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        text=True,
        capture_output=True,
        timeout=60,
        check=False,
    )


def fixture_db_with_wal(path: Path, *, task: bool, fk_violation: bool = False):
    fd = os.open(str(path), os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
    os.close(fd)
    conn = sqlite3.connect(path)
    conn.execute("PRAGMA journal_mode = WAL")
    conn.execute("PRAGMA wal_autocheckpoint = 0")
    conn.execute("PRAGMA user_version = 1")
    if task:
        conn.execute("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT)")
        conn.execute("INSERT INTO tasks VALUES ('t1', ?)", (SECRET_MARKER,))
    else:
        conn.execute("CREATE TABLE usage (id TEXT PRIMARY KEY, provider TEXT)")
        conn.execute("CREATE TABLE accounts (id TEXT PRIMARY KEY, name TEXT)")
        conn.execute("INSERT INTO usage VALUES ('u1', ?)", (AI_SECRET_MARKER,))
        conn.execute("INSERT INTO accounts VALUES ('a1', 'acct')")
        if fk_violation:
            conn.execute("CREATE TABLE child (id TEXT PRIMARY KEY, account TEXT REFERENCES accounts(id))")
            conn.execute("INSERT INTO child VALUES ('c1', 'missing-account')")
    conn.commit()
    return conn


class DrBackupVerifyFixtures(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-dr-verify-test.")
        self.root = Path(self.tmp.name)
        self.backups = self.tmp_root("backups", mode=0o700)
        self.restore_tmp = self.tmp_root("restore-tmp", mode=0o700)
        self.task_db = self.root / "tasks.sqlite3"
        self.ai_db = self.root / "usage.sqlite3"
        self.task_conn = fixture_db_with_wal(self.task_db, task=True)
        self.ai_conn = fixture_db_with_wal(self.ai_db, task=False)

    def tearDown(self) -> None:
        self.task_conn.close()
        self.ai_conn.close()
        self.tmp.cleanup()

    def tmp_root(self, name: str, *, mode: int = 0o700) -> Path:
        path = self.root / name
        path.mkdir(mode=mode)
        os.chmod(path, mode)
        return path

    def base_args(self) -> list[str]:
        return [
            "--task-db", str(self.task_db),
            "--ai-db", str(self.ai_db),
            "--backup-dir", str(self.backups),
            "--stage-tmp-root", str(self.restore_tmp),
            "--label", "fixture20260101T000000Z",
        ]

    def snapshot_live_files(self) -> dict[str, object]:
        result: dict[str, object] = {}
        for db in (self.task_db, self.ai_db):
            for path in [db, Path(str(db) + "-wal"), Path(str(db) + "-shm")]:
                if path.exists():
                    st = path.lstat()
                    result[path.name] = (st.st_mode, st.st_uid, st.st_gid, st.st_ino)
        return result

    def test_online_backup_includes_wal_and_isolated_restore_is_clean(self) -> None:
        self.assertTrue(Path(str(self.task_db) + "-wal").stat().st_size > 0)
        self.assertTrue(Path(str(self.ai_db) + "-wal").stat().st_size > 0)
        before = self.snapshot_live_files()
        result = run_verifier("verify", *self.base_args())
        self.assertEqual(result.returncode, 0, f"{result.stdout}\n{result.stderr}")
        self.assertEqual(self.snapshot_live_files(), before)
        report = json.loads(result.stdout)
        self.assertEqual(report["snapshot_semantics"], "consistent_point_in_time_not_stationary_live_copy")
        self.assertEqual(len(report["databases"]), 2)
        for entry in report["databases"]:
            self.assertEqual(entry["backup_mode"], "0600")
            self.assertEqual(entry["private_staged_snapshot"], "verified_then_cleaned")
            self.assertEqual(entry["isolated_restore"], "verified_then_removed")
            self.assertTrue(entry["backup_worker_ran_as_db_owner"])
            self.assertEqual(entry["source_readonly_connection"], "mode=ro&query_only=ON")
            self.assertTrue(entry["source_identity_preserved"])
            self.assertTrue(entry["wal_mode_source"])
            self.assertEqual(entry["metadata"]["integrity_check"], "ok")
            self.assertEqual(entry["metadata"]["foreign_key_check"], "empty")
            self.assertEqual(entry["metadata"]["user_version"], 1)
            self.assertEqual(len(entry["sha256"]), 64)
        self.assertEqual(report["databases"][0]["metadata"]["row_counts"]["tasks"], 1)
        self.assertEqual(report["databases"][1]["metadata"]["row_counts"]["usage"], 1)
        self.assertEqual(list(self.restore_tmp.iterdir()), [])
        backup_files = sorted(p.name for p in self.backups.iterdir())
        self.assertEqual(
            backup_files,
            ["ai-usage-fixture20260101T000000Z.sqlite3", "tasks-fixture20260101T000000Z.sqlite3"],
        )
        for p in self.backups.iterdir():
            self.assertEqual(p.stat().st_mode & 0o777, 0o600)
            self.assertGreater(p.stat().st_size, 0)
        combined = result.stdout + result.stderr
        self.assertNotIn(SECRET_MARKER, combined)
        self.assertNotIn(AI_SECRET_MARKER, combined)

    def test_active_wal_writer_allows_concurrent_commits(self) -> None:
        stop = threading.Event()
        errors: list[Exception] = []

        def writer() -> None:
            conn = sqlite3.connect(self.task_db, timeout=1.0)
            try:
                i = 0
                while not stop.is_set():
                    conn.execute("INSERT INTO tasks VALUES (?, ?)", (f"w{i}", f"commit-{i}"))
                    conn.commit()
                    i += 1
                    time.sleep(0.002)
            except Exception as exc:  # noqa: BLE001
                errors.append(exc)
            finally:
                conn.close()

        thread = threading.Thread(target=writer, daemon=True)
        thread.start()
        try:
            result = run_verifier("verify", *self.base_args())
        finally:
            stop.set()
            thread.join(timeout=5)
        self.assertEqual(errors, [])
        self.assertEqual(result.returncode, 0, f"{result.stdout}\n{result.stderr}")
        report = json.loads(result.stdout)
        tasks_entry = next(e for e in report["databases"] if e["database"] == "tasks")
        self.assertTrue(tasks_entry["source_identity_preserved"])
        self.assertGreaterEqual(tasks_entry["metadata"]["row_counts"]["tasks"], 1)
        self.assertEqual(tasks_entry["metadata"]["integrity_check"], "ok")
        self.assertEqual(self.snapshot_live_files(), self.snapshot_live_files())
        self.assertEqual(list(self.restore_tmp.iterdir()), [])

    def test_preflight_is_read_only_and_reports_metadata(self) -> None:
        before = self.snapshot_live_files()
        result = run_verifier("preflight", *self.base_args())
        self.assertEqual(result.returncode, 0, f"{result.stdout}\n{result.stderr}")
        self.assertEqual(self.snapshot_live_files(), before)
        self.assertEqual(list(self.backups.iterdir()), [])
        self.assertNotIn(SECRET_MARKER, result.stdout)
        self.assertEqual(json.loads(result.stdout)["backup_storage"]["mode"], "0700")

    def test_wrong_expected_schema_aborts(self) -> None:
        result = run_verifier("verify", *self.base_args(), "--expected-task-schema", "2")
        self.assertEqual(result.returncode, 3, f"{result.stdout}\n{result.stderr}")
        self.assertIn("ABORT (3)", result.stderr)
        self.assertEqual(list(self.restore_tmp.iterdir()), [])

    def test_foreign_key_violation_aborts_without_printing_content(self) -> None:
        self.ai_conn.close()
        for p in (self.ai_db, Path(str(self.ai_db) + "-wal"), Path(str(self.ai_db) + "-shm")):
            p.unlink(missing_ok=True)
        self.ai_conn = fixture_db_with_wal(self.ai_db, task=False, fk_violation=True)
        result = run_verifier("verify", *self.base_args())
        self.assertEqual(result.returncode, 3, f"{result.stdout}\n{result.stderr}")
        self.assertIn("foreign_key_check", result.stderr)
        self.assertNotIn("missing-account", result.stdout + result.stderr)

    def test_json_report_is_owner_only_and_sanitized(self) -> None:
        report_path = self.root / "evidence.json"
        result = run_verifier("preflight", *self.base_args(), "--json-report", str(report_path))
        self.assertEqual(result.returncode, 0, f"{result.stdout}\n{result.stderr}")
        self.assertEqual(report_path.stat().st_mode & 0o777, 0o600)
        body = report_path.read_text()
        self.assertNotIn(SECRET_MARKER, body)
        self.assertNotIn(AI_SECRET_MARKER, body)
        self.assertEqual(json.loads(body)["mode"], "owner_uid_online_backup_coordinator_root_no_live_replacement")

    def test_fail_closed_backup_directory_provisioning(self) -> None:
        loose = self.tmp_root("loose-backups", mode=0o755)
        result = run_verifier("preflight", *self.base_args(), "--backup-dir", str(loose))
        self.assertEqual(result.returncode, 2)
        self.assertIn("not auto-changed", result.stderr)
        self.assertEqual(loose.stat().st_mode & 0o777, 0o755)
        symlink = self.root / "linked-backups"
        symlink.symlink_to(self.backups)
        result = run_verifier("preflight", *self.base_args(), "--backup-dir", str(symlink))
        self.assertEqual(result.returncode, 2)
        self.assertIn("symlink", result.stderr)
        with tempfile.TemporaryDirectory(dir=ROOT, prefix=".dr-backup-unsafe.") as repo_dir:
            os.chmod(repo_dir, 0o700)
            result = run_verifier("preflight", *self.base_args(), "--backup-dir", repo_dir)
            self.assertEqual(result.returncode, 2)
            self.assertIn("outside", result.stderr)
        result = run_verifier("preflight", *self.base_args(), "--expected-backup-owner", "root")
        if os.geteuid() != 0:
            self.assertEqual(result.returncode, 2)
            self.assertIn("ownership", result.stderr)
            self.assertEqual(self.backups.stat().st_mode & 0o777, 0o700)

    def test_root_execution_guard_requires_reviewed_copy_and_clean_env(self) -> None:
        module = load_module()
        with mock.patch.object(module.os, "geteuid", return_value=0):
            with self.assertRaisesRegex(module.Abort, "root-owned script"):
                module.assert_safe_execution_context(str(SCRIPT))
        reviewed_dir = self.tmp_root("reviewed", mode=0o700)
        reviewed_script = reviewed_dir / "verified.py"
        reviewed_script.write_bytes(SCRIPT.read_bytes())
        os.chmod(reviewed_script, 0o500)
        root_stat = os.stat(reviewed_script)
        fake_root = mock.Mock(st_mode=root_stat.st_mode | 0o100000, st_uid=0, st_gid=0)
        real_lstat = module.os.lstat

        def fake_lstat(path):
            p = Path(path)
            if p in (reviewed_script, reviewed_dir):
                return fake_root
            return real_lstat(path)

        with mock.patch.object(module.os, "geteuid", return_value=0), \
             mock.patch.object(module.os, "lstat", side_effect=fake_lstat), \
             mock.patch.dict(os.environ, {"PYTHONPATH": "/tmp/untrusted"}, clear=False):
            with self.assertRaisesRegex(module.Abort, "sanitized Python environment"):
                module.assert_safe_execution_context(str(reviewed_script))
        with mock.patch.object(module.os, "geteuid", return_value=0), \
             mock.patch.object(module.os, "lstat", side_effect=fake_lstat), \
             mock.patch.dict(os.environ, {}, clear=True):
            module.assert_safe_execution_context(str(reviewed_script))

    def test_wal_source_missing_shm_refuses_readonly_open(self) -> None:
        Path(str(self.task_db) + "-shm").unlink()
        result = run_verifier("preflight", *self.base_args())
        self.assertEqual(result.returncode, 2)
        self.assertIn("root-owned sidecars", result.stderr)
        self.assertFalse(Path(str(self.task_db) + "-shm").exists())

    def test_source_identity_mutation_aborts(self) -> None:
        module = load_module()
        real_online_backup = module.online_backup

        def mutate_identity(src: Path, dest: Path, deadline: float, label: str) -> None:
            real_online_backup(src, dest, deadline, label)
            if label == "tasks":
                Path(str(src) + "-wal").unlink()

        with mock.patch.object(module, "online_backup", side_effect=mutate_identity):
            self.assertEqual(module.main(["verify", *self.base_args()]), 5)
        self.assertEqual(list(self.restore_tmp.iterdir()), [])

    def test_bounded_timeout_and_incomplete_backup_cleanup(self) -> None:
        module = load_module()
        dest = self.backups / "incomplete-fixture.sqlite3"
        with self.assertRaisesRegex(module.Abort, "deadline exceeded"):
            module.online_backup(self.task_db, dest, time.monotonic() - 1, "tasks")
        self.assertFalse(dest.exists())
        result = run_verifier("verify", *self.base_args(), "--timeout-secs", "0.000001")
        self.assertEqual(result.returncode, 4)
        self.assertIn("ABORT (4)", result.stderr)
        self.assertEqual(list(self.backups.iterdir()), [])
        self.assertEqual(list(self.restore_tmp.iterdir()), [])

    def test_interruption_and_permission_and_corrupt_snapshot_handling(self) -> None:
        module = load_module()
        first = run_verifier("verify", *self.base_args())
        self.assertEqual(first.returncode, 0)
        preserved = {p.name: p.read_bytes() for p in self.backups.iterdir()}
        real_verify = module.verify_database_file

        def interrupt(*args, **kwargs):
            raise KeyboardInterrupt()

        with mock.patch.object(module, "verify_database_file", side_effect=interrupt):
            self.assertEqual(
                module.main(["verify", *self.base_args(), "--label", "interrupted20260101T000000Z"]),
                130,
            )
        self.assertEqual(list(self.restore_tmp.iterdir()), [])
        self.assertFalse((self.backups / "tasks-interrupted20260101T000000Z.sqlite3").exists())
        self.assertEqual({p.name: p.read_bytes() for p in self.backups.iterdir()}, preserved)

        loose_tmp = self.tmp_root("restore-ro", mode=0o500)
        result = run_verifier("verify", *self.base_args(), "--label", "perm20260101T000000Z", "--stage-tmp-root", str(loose_tmp))
        self.assertEqual(result.returncode, 2)
        self.assertIn("not writable", result.stderr)
        self.assertEqual({p.name for p in self.backups.iterdir()}, set(preserved.keys()))

        corrupt = self.root / "corrupt.sqlite3"
        corrupt.write_bytes(b"not a sqlite database at all")
        with self.assertRaisesRegex(module.Abort, "SQLite verification failed"):
            real_verify(corrupt, 1, time.monotonic() + 10, "corrupt snapshot")
        failed_dest = self.backups / "failed20260101T000000Z.sqlite3"
        with self.assertRaisesRegex(module.Abort, "incomplete snapshot removed"):
            module.online_backup(corrupt, failed_dest, time.monotonic() + 10, "tasks")
        self.assertFalse(failed_dest.exists())
        timeout_dest = self.backups / "timeout20260101T000000Z.sqlite3"
        with mock.patch.object(module, "deadline_guard", side_effect=module.Abort(4, "deadline exceeded")):
            with self.assertRaisesRegex(module.Abort, "deadline exceeded"):
                module.online_backup(self.task_db, timeout_dest, time.monotonic() + 10, "tasks")
        self.assertFalse(timeout_dest.exists())
        self.assertEqual({p.name for p in self.backups.iterdir()}, set(preserved.keys()))

    def test_invalid_timeout_and_existing_backup_abort_preserves_prior(self) -> None:
        result = run_verifier("preflight", *self.base_args(), "--timeout-secs", "0")
        self.assertEqual(result.returncode, 2)
        first = run_verifier("verify", *self.base_args())
        self.assertEqual(first.returncode, 0)
        original = {p.name: p.read_bytes() for p in self.backups.iterdir()}
        second = run_verifier("verify", *self.base_args())
        self.assertEqual(second.returncode, 2)
        self.assertIn("refusing overwrite", second.stderr)
        self.assertEqual({p.name: p.read_bytes() for p in self.backups.iterdir()}, original)
        third = run_verifier("verify", *self.base_args(), "--label", "second20260101T000000Z")
        self.assertEqual(third.returncode, 0)
        self.assertEqual(len(list(self.backups.iterdir())), 4)


    def test_root_coordinator_worker_privilege_drop_paths(self) -> None:
        # Fixture mocks only verify code paths; they do NOT prove native UID
        # isolation, which requires operator verification on the native host.
        module = load_module()
        before = module.preflight_source(self.task_db, None)
        owner_uid, owner_gid = before["source"].uid, before["source"].gid
        owner_dir = module.make_private_dir(self.restore_tmp, "tasks.", uid=owner_uid, gid=owner_gid)
        try:
            calls: list[tuple[str, object]] = []

            class ChildExit(Exception):
                pass

            def fake_setuid(uid):
                calls.append(("setuid", uid))

            def fake_setgid(gid):
                calls.append(("setgid", gid))

            def fake_setgroups(groups):
                calls.append(("setgroups", tuple(groups)))

            with mock.patch.object(module.os, "geteuid", return_value=0), \
                 mock.patch.object(module.os, "fork", return_value=0), \
                 mock.patch.object(module.os, "setgroups", side_effect=fake_setgroups), \
                 mock.patch.object(module.os, "setgid", side_effect=fake_setgid), \
                 mock.patch.object(module.os, "setuid", side_effect=fake_setuid), \
                 mock.patch.object(module.os, "_exit", side_effect=ChildExit):
                with self.assertRaises(ChildExit):
                    module.run_owner_worker(self.task_db, owner_dir, before, time.monotonic() + 10, "tasks")
            self.assertEqual(("setgroups", ()), calls[0])
            self.assertEqual(("setgid", owner_gid), calls[1])
            self.assertEqual(("setuid", owner_uid), calls[2])
            snapshot = owner_dir / "snapshot.sqlite3"
            self.assertTrue(snapshot.is_file())
            self.assertEqual(snapshot.stat().st_uid, owner_uid)

            result_path = owner_dir / "worker-result.json"
            result_path.unlink(missing_ok=True)
            snapshot.unlink(missing_ok=True)
            result = {
                "effective_uid": owner_uid,
                "effective_gid": owner_gid,
                "source_owner_uid": owner_uid,
                "concurrent_live_activity": False,
                "snapshot": "snapshot.sqlite3",
            }
            result_path.write_text(json.dumps(result))
            with mock.patch.object(module.os, "geteuid", return_value=0), \
                 mock.patch.object(module.os, "fork", return_value=4242), \
                 mock.patch.object(module.os, "waitpid", return_value=(4242, 0)):
                self.assertEqual(
                    module.run_owner_worker(self.task_db, owner_dir, before, time.monotonic() + 10, "tasks"),
                    result,
                )
            result["effective_uid"] = 0
            result_path.write_text(json.dumps(result))
            with mock.patch.object(module.os, "geteuid", return_value=0), \
                 mock.patch.object(module.os, "fork", return_value=4243), \
                 mock.patch.object(module.os, "waitpid", return_value=(4243, 0)):
                with self.assertRaisesRegex(module.Abort, "UID mismatch"):
                    module.run_owner_worker(self.task_db, owner_dir, before, time.monotonic() + 10, "tasks")
        finally:
            import shutil

            shutil.rmtree(owner_dir)

    def test_root_execution_rejects_symlink_ancestors(self) -> None:
        module = load_module()
        alias = self.root / "reviewed-alias"
        alias.symlink_to(self.restore_tmp)
        candidate = alias / "dr-backup-verify.py"
        candidate.write_bytes(SCRIPT.read_bytes())
        with mock.patch.object(module.os, "geteuid", return_value=0):
            with self.assertRaisesRegex(module.Abort, "symlink"):
                module.assert_safe_execution_context(str(candidate))


    def test_stage_parent_traversal_and_worker_diagnostics(self) -> None:
        import contextlib
        import io
        import shutil

        module = load_module()
        before = module.preflight_source(self.task_db, None)
        owner_uid, owner_gid = before["source"].uid, before["source"].gid
        stage_dir = module.make_private_dir(self.restore_tmp, "moto-dr-stage.", mode=0o711)
        try:
            stage_mode = stage_dir.stat().st_mode & 0o777
            self.assertEqual(stage_mode, 0o711)
            self.assertTrue(stage_mode & 0o001)
            self.assertFalse(stage_mode & 0o006)
            owner_dir = module.make_private_dir(stage_dir, "tasks.", uid=owner_uid, gid=owner_gid)
            try:
                self.assertEqual(owner_dir.stat().st_mode & 0o777, 0o700)
                self.assertEqual(owner_dir.stat().st_uid, owner_uid)
            finally:
                shutil.rmtree(owner_dir)

            with self.assertRaisesRegex(module.Abort, "operation=source_identity_precheck errno=13"):
                module.worker_step(
                    "source_identity_precheck",
                    lambda: (_ for _ in ()).throw(PermissionError(13, "Permission denied")),
                )

            class ChildExit(Exception):
                pass

            def failing_worker(*_args, **_kwargs):
                raise module.Abort(2, "operation=online_backup errno=13 reason=Permission denied")

            buf = io.StringIO()
            with mock.patch.object(module.os, "geteuid", return_value=0), \
                 mock.patch.object(module.os, "fork", return_value=0), \
                 mock.patch.object(module.os, "setgroups"), \
                 mock.patch.object(module.os, "setgid"), \
                 mock.patch.object(module.os, "setuid"), \
                 mock.patch.object(module.os, "_exit", side_effect=ChildExit), \
                 mock.patch.object(module, "worker_snapshot", side_effect=failing_worker), \
                 contextlib.redirect_stderr(buf):
                with self.assertRaises(ChildExit):
                    module.run_owner_worker(self.task_db, stage_dir, before, time.monotonic() + 10, "tasks")
            diag = buf.getvalue()
            self.assertIn("WORKER_DIAGNOSTIC", diag)
            self.assertIn("operation=online_backup", diag)
            self.assertIn("errno=13", diag)
            self.assertNotIn(str(self.root), diag)
        finally:
            shutil.rmtree(stage_dir)


JOBS_SECRET_MARKER = "SENSITIVE-JOB-INSTRUCTION-DO-NOT-PRINT-7b4e9c"


class DrBackupVerifyJobsFixtures(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-dr-verify-jobs-test.")
        self.root = Path(self.tmp.name)
        self.backups = self.tmp_root("backups", mode=0o700)
        self.stage = self.tmp_root("stage", mode=0o700)
        self.task_db = self.root / "tasks.sqlite3"
        self.ai_db = self.root / "usage.sqlite3"
        self.jobs_db = self.root / "jobs.sqlite3"
        self.task_conn = fixture_db_with_wal(self.task_db, task=True)
        self.ai_conn = fixture_db_with_wal(self.ai_db, task=False)
        fd = os.open(str(self.jobs_db), os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
        os.close(fd)
        self.jobs_conn = sqlite3.connect(self.jobs_db)
        self.jobs_conn.execute("PRAGMA journal_mode = WAL")
        self.jobs_conn.execute("PRAGMA wal_autocheckpoint = 0")
        self.jobs_conn.execute("PRAGMA user_version = 1")
        self.jobs_conn.execute("CREATE TABLE jobs (id TEXT PRIMARY KEY, instructions_json TEXT NOT NULL)")
        self.jobs_conn.execute("INSERT INTO jobs VALUES ('j1', ?)", (JOBS_SECRET_MARKER,))
        self.jobs_conn.commit()

    def tearDown(self) -> None:
        self.task_conn.close()
        self.ai_conn.close()
        self.jobs_conn.close()
        self.tmp.cleanup()

    def tmp_root(self, name: str, *, mode: int = 0o700) -> Path:
        path = self.root / name
        path.mkdir(mode=mode)
        os.chmod(path, mode)
        return path

    def base_args(self, label: str) -> list[str]:
        return [
            "--task-db", str(self.task_db),
            "--ai-db", str(self.ai_db),
            "--jobs-db", str(self.jobs_db),
            "--expected-task-schema", "1",
            "--expected-ai-schema", "1",
            "--expected-jobs-schema", "1",
            "--backup-dir", str(self.backups),
            "--stage-tmp-root", str(self.stage),
            "--label", label,
        ]

    def snapshot_live_files(self) -> dict[str, object]:
        result: dict[str, object] = {}
        for db in (self.task_db, self.ai_db, self.jobs_db):
            for path in [db, Path(str(db) + "-wal"), Path(str(db) + "-shm")]:
                if path.exists():
                    st = path.lstat()
                    result[path.name] = (st.st_mode, st.st_uid, st.st_gid, st.st_ino)
        return result

    def test_jobs_online_backup_integrity_isolated_restore_and_no_secret_output(self) -> None:
        self.assertTrue(Path(str(self.jobs_db) + "-wal").stat().st_size > 0)
        before = self.snapshot_live_files()
        result = run_verifier("verify", *self.base_args("jobs20260101T000000Z"))
        self.assertEqual(result.returncode, 0, f"{result.stdout}\n{result.stderr}")
        self.assertEqual(self.snapshot_live_files(), before)
        report = json.loads(result.stdout)
        self.assertEqual(len(report["databases"]), 3)
        jobs = report["databases"][2]
        self.assertEqual(jobs["database"], "jobs")
        self.assertEqual(jobs["backup_mode"], "0600")
        self.assertEqual(jobs["private_staged_snapshot"], "verified_then_cleaned")
        self.assertEqual(jobs["isolated_restore"], "verified_then_removed")
        self.assertTrue(jobs["backup_worker_ran_as_db_owner"])
        self.assertEqual(jobs["source_readonly_connection"], "mode=ro&query_only=ON")
        self.assertTrue(jobs["source_identity_preserved"])
        self.assertEqual(jobs["metadata"]["integrity_check"], "ok")
        self.assertEqual(jobs["metadata"]["foreign_key_check"], "empty")
        self.assertEqual(jobs["metadata"]["user_version"], 1)
        self.assertEqual(jobs["metadata"]["row_counts"]["jobs"], 1)
        self.assertEqual(len(jobs["sha256"]), 64)
        self.assertEqual(list(self.stage.iterdir()), [])
        backup_files = sorted(p.name for p in self.backups.iterdir())
        self.assertEqual(
            backup_files,
            [
                "ai-usage-jobs20260101T000000Z.sqlite3",
                "jobs-jobs20260101T000000Z.sqlite3",
                "tasks-jobs20260101T000000Z.sqlite3",
            ],
        )
        for p in self.backups.iterdir():
            self.assertEqual(p.stat().st_mode & 0o777, 0o600)
            self.assertEqual(p.stat().st_uid, 0 if os.geteuid() == 0 else os.geteuid())
        combined = result.stdout + result.stderr
        for marker in (SECRET_MARKER, AI_SECRET_MARKER, JOBS_SECRET_MARKER):
            self.assertNotIn(marker, combined)

    def test_jobs_wrong_schema_and_existing_backup_abort_without_overwriting_prior(self) -> None:
        first = run_verifier("verify", *self.base_args("jobs20260101T000000Z"))
        self.assertEqual(first.returncode, 0, f"{first.stdout}\n{first.stderr}")
        prior = {p.name: p.read_bytes() for p in self.backups.iterdir()}
        before = self.snapshot_live_files()

        wrong_dir = self.tmp_root("wrong-schema-backups", mode=0o700)
        wrong_schema = run_verifier(
            "verify", *self.base_args("jobs20260101T000001Z"),
            "--expected-jobs-schema", "2", "--backup-dir", str(wrong_dir)
        )
        self.assertEqual(wrong_schema.returncode, 3)
        self.assertIn("schema version 1 != expected 2", wrong_schema.stderr)
        self.assertFalse(any(p.name.startswith("jobs-") for p in wrong_dir.iterdir()))
        self.assertEqual({p.name: p.read_bytes() for p in self.backups.iterdir()}, prior)
        self.assertEqual(self.snapshot_live_files(), before)

        existing = run_verifier("verify", *self.base_args("jobs20260101T000000Z"))
        self.assertEqual(existing.returncode, 2)
        self.assertIn("backup already exists", existing.stderr)
        self.assertEqual({p.name: p.read_bytes() for p in self.backups.iterdir()}, prior)
        self.assertEqual(self.snapshot_live_files(), before)
        for marker in (SECRET_MARKER, AI_SECRET_MARKER, JOBS_SECRET_MARKER):
            self.assertNotIn(marker, existing.stdout + existing.stderr)

    def test_jobs_only_verifies_jobs_without_requiring_task_or_ai_databases(self) -> None:
        result = run_verifier(
            "verify", "--jobs-only",
            "--jobs-db", str(self.jobs_db),
            "--expected-jobs-schema", "1",
            "--backup-dir", str(self.backups),
            "--stage-tmp-root", str(self.stage),
            "--label", "jobsonly20260101T000000Z",
        )
        self.assertEqual(result.returncode, 0, f"{result.stdout}\n{result.stderr}")
        report = json.loads(result.stdout)
        self.assertEqual([entry["database"] for entry in report["databases"]], ["jobs"])
        self.assertEqual(
            [p.name for p in self.backups.iterdir()], ["jobs-jobsonly20260101T000000Z.sqlite3"]
        )
        self.assertNotIn(JOBS_SECRET_MARKER, result.stdout + result.stderr)
        missing_jobs = run_verifier("verify", "--jobs-only")
        self.assertEqual(missing_jobs.returncode, 2)
        self.assertIn("--jobs-only requires --jobs-db", missing_jobs.stderr)

    def test_jobs_bounded_timeout_and_unsafe_backup_storage_abort_cleanly(self) -> None:
        unsafe = self.tmp_root("unsafe-backups", mode=0o755)
        result = run_verifier(
            "verify", *self.base_args("jobs20260101T000002Z"), "--backup-dir", str(unsafe)
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("mode", result.stderr)
        self.assertEqual(list(unsafe.iterdir()), [])

        timed = run_verifier(
            "verify", *self.base_args("jobs20260101T000003Z"), "--timeout-secs", "0.000001"
        )
        self.assertEqual(timed.returncode, 4)
        self.assertEqual(list(self.stage.iterdir()), [])
        self.assertNotIn(JOBS_SECRET_MARKER, timed.stdout + timed.stderr)


if __name__ == "__main__":
    unittest.main()
