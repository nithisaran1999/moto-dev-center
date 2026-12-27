#!/usr/bin/env python3
"""Regression tests for scripts/dr-live-task-restore-acceptance.py diagnostics and staging."""

from __future__ import annotations

import errno
import importlib.util
import io
import json
import os
import sqlite3
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
HARNESS = ROOT / "scripts" / "dr-live-task-restore-acceptance.py"


def load_harness():
    spec = importlib.util.spec_from_file_location("dr_live_task_restore_acceptance", HARNESS)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["dr_live_task_restore_acceptance"] = module
    spec.loader.exec_module(module)
    return module


class DrLiveTaskRestoreAcceptanceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-dr-acceptance-test.")
        self.root = Path(self.tmp.name)
        self.h = load_harness()
        self.uid, self.gid = os.geteuid(), os.getegid()

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_owner_diagnostics_include_operation_uid_gid_errno_exit(self) -> None:
        buf = io.StringIO()
        with redirect_stderr(buf):
            with self.assertRaisesRegex(self.h.Stop, "owner fixture operation failed"):
                self.h.as_owner(
                    self.uid, self.gid, "owner_online_backup",
                    lambda: (_ for _ in ()).throw(PermissionError(errno.EACCES, "Permission denied")),
                )
        diag_line = next(line for line in buf.getvalue().splitlines() if line.startswith("OWNER_DIAGNOSTIC: "))
        diag = json.loads(diag_line[len("OWNER_DIAGNOSTIC: "):])
        self.assertEqual(diag["operation"], "owner_online_backup")
        self.assertEqual(diag["uid"], self.uid)
        self.assertEqual(diag["gid"], self.gid)
        self.assertEqual(diag["errno"], errno.EACCES)
        self.assertEqual(diag["exit"], 2)
        self.assertEqual(diag["detail"], "PermissionError")
        self.assertNotIn(str(self.root), diag_line)

    def test_owner_backup_stages_in_private_dir_not_protected_storage(self) -> None:
        task_dir = self.root / "tasks"
        owner_tmp = self.root / "owner-tmp"
        backup_dir = self.root / "backups"
        for d in (task_dir, owner_tmp, backup_dir):
            d.mkdir(mode=0o700)
        db = task_dir / "tasks.sqlite3"
        c = sqlite3.connect(db)
        c.execute("PRAGMA user_version = 1")
        c.execute("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT)")
        c.execute("INSERT INTO tasks VALUES ('t1', 'FIXTURE-NON-SENSITIVE')")
        c.commit()
        c.close()
        os.chmod(db, 0o600)
        record_file = self.root / "recorded.json"
        real_run = self.h.run

        def spy_run(args: list[str], **kwargs):
            with record_file.open("w", encoding="utf-8") as fh:
                json.dump(args, fh)
            return real_run(args, **kwargs)

        backup = backup_dir / "tasks-fixture.sqlite3"
        with mock.patch.object(self.h, "run", side_effect=spy_run):
            meta = self.h.make_fresh_backup(
                Path(sys.executable), db, backup, "fixture", backup_dir, owner_tmp, self.uid, self.gid
            )
        recorded = json.loads(record_file.read_text())
        code_arg = recorded[recorded.index("-c") + 1]
        self.assertIn(str(owner_tmp / backup.name), code_arg)
        self.assertNotIn(str(backup), code_arg)
        self.assertTrue(backup.is_file())
        self.assertEqual(backup.stat().st_mode & 0o777, 0o600)
        self.assertEqual(meta["row_counts"], {"tasks": 1})
        self.assertEqual(list(owner_tmp.iterdir()), [])
        evidence = json.loads((backup_dir / "dr-evidence-fixture.json").read_text())
        self.assertEqual(evidence["databases"][0]["sha256"], self.h.sha256(backup))
        self.assertEqual((backup_dir / "dr-evidence-fixture.json").stat().st_mode & 0o777, 0o600)

    def test_acceptance_argument_is_helper(self) -> None:
        parser_done = []
        with mock.patch.object(sys, "argv", ["acceptance", "--help"]), \
             redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO()), self.assertRaises(SystemExit):
            try:
                self.h.main(["--help"])
            except SystemExit as exc:
                parser_done.append(exc.code)
                raise
        self.assertEqual(parser_done, [0])
        # --reviewed-verifier must no longer be the accepted helper argument.
        with redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO()), self.assertRaises(SystemExit):
            self.h.main(["--reviewed-verifier", "/tmp/x.py"])

    def test_success_case_has_no_unboundlocalerror_and_diagnostics_are_sanitized(self) -> None:
        """Reproduces native UnboundLocalError (safe_rep) with a fake RESTORE_OK helper."""
        import hashlib

        with tempfile.TemporaryDirectory(prefix="fake-helper.") as d:
            fake = Path(d) / "fake-helper.py"
            fake.write_text(
                'import json\n'
                'print(json.dumps({"result":"RESTORE_OK","coordinator_uid":0,'
                '"fixture_mode":False,"fixture_isolation":True,"fixture_root":"native",'
                '"systemctl_source":"fixture_fake_only","privilege_drop_enabled":True,'
                '"mutation_boundary_reached":True,"recovery_performed":False,'
                '"api_started_after_verification":True}))\n'
            )
            pin = hashlib.sha256(fake.read_bytes()).hexdigest()
            real_lstat = Path.lstat

            class FakeStat:
                def __init__(self, st, *, mode):
                    self.st_mode = mode
                    self.st_uid = 0
                    self.st_gid = st.st_gid

            def fake_lstat(self):
                st = real_lstat(self)
                if str(self) == d:
                    return FakeStat(st, mode=(st.st_mode & ~0o022) | 0o040000)
                if Path(self).parent == Path(d):
                    return FakeStat(st, mode=(st.st_mode & ~0o022) | 0o100000)
                return st

            out, err = io.StringIO(), io.StringIO()
            with mock.patch.object(self.h.os, "geteuid", return_value=0), \
                 mock.patch.object(Path, "lstat", fake_lstat), \
                 mock.patch.object(self.h.os, "setgroups"), \
                 mock.patch.object(self.h.os, "setgid"), \
                 mock.patch.object(self.h.os, "setuid"), \
                 mock.patch.object(self.h.os, "chown"), \
                 redirect_stdout(out), redirect_stderr(err):
                code = self.h.main(["--helper", str(fake), "--pin", pin,
                                    "--python-bin", sys.executable, "--owner-user", "nobody",
                                    "--tmp-root", "/tmp", "--timeout-secs", "30"])
            self.assertNotEqual(code, 0)
            self.assertIn("NATIVE_LIVE_RESTORE_ACCEPTANCE_FAILED: success case digest mismatch", err.getvalue())
            self.assertNotIn("UnboundLocalError", err.getvalue())
            self.assertNotIn("UNEXPECTED_DIAGNOSTIC", err.getvalue())

            # Non-zero success-case reports use the initialized safe_rep summary.
            failing = Path(d) / "failing-helper.py"
            failing.write_text(
                'import json, sys\n'
                'print(json.dumps({"result": "RESTORE_ERROR", "stages": [], '
                '"error": {"code": 2, "stage": "preflight", "reason": "injected"}}))\n'
                'sys.exit(2)\n'
            )
            failing.chmod(0o500)
            err1 = io.StringIO()
            with mock.patch.object(self.h.os, "geteuid", return_value=0), \
                 mock.patch.object(Path, "lstat", fake_lstat), \
                 mock.patch.object(self.h.os, "setgroups"), \
                 mock.patch.object(self.h.os, "setgid"), \
                 mock.patch.object(self.h.os, "setuid"), \
                 mock.patch.object(self.h.os, "chown"), \
                 redirect_stderr(err1), redirect_stdout(io.StringIO()):
                code1 = self.h.main(["--helper", str(failing), "--pin",
                                     hashlib.sha256(failing.read_bytes()).hexdigest(),
                                     "--python-bin", sys.executable, "--owner-user", "nobody",
                                     "--tmp-root", "/tmp", "--timeout-secs", "30"])
            self.assertEqual(code1, 2)
            self.assertIn("success case failed:", err1.getvalue())
            self.assertIn('"stage": "preflight"', err1.getvalue())
            self.assertNotIn("UnboundLocalError", err1.getvalue())
            self.assertNotIn("UNEXPECTED_DIAGNOSTIC", err1.getvalue())

            # Sanitized unexpected-exception diagnostics include script, function, line, exception.
            err2 = io.StringIO()
            with mock.patch.object(self.h.os, "geteuid", return_value=0), \
                 mock.patch.object(Path, "lstat", fake_lstat), \
                 mock.patch.object(self.h.os, "chown"), \
                 mock.patch.object(self.h, "as_owner", side_effect=RuntimeError("simulated")), \
                 redirect_stderr(err2):
                code2 = self.h.main(["--helper", str(fake), "--pin", pin,
                                     "--python-bin", sys.executable, "--owner-user", "nobody",
                                     "--tmp-root", "/tmp", "--timeout-secs", "30"])
            self.assertEqual(code2, 2)
            diag_line = next(line for line in err2.getvalue().splitlines()
                             if line.startswith("UNEXPECTED_DIAGNOSTIC: "))
            diag = json.loads(diag_line[len("UNEXPECTED_DIAGNOSTIC: "):])
            self.assertEqual(diag["script"], "dr-live-task-restore-acceptance.py")
            self.assertEqual(diag["exception"], "RuntimeError")
            self.assertTrue(any(frame["function"] == "main" and isinstance(frame["line"], int)
                                for frame in diag["frames"]))
            self.assertTrue(all(not frame["script"].startswith("/") for frame in diag["frames"]))
            self.assertNotIn(str(self.root), diag_line)
            self.assertNotIn(str(d), diag_line)

    def test_identity_checks_distinguish_pre_boundary_and_post_boundary(self) -> None:
        """api_stop pre-boundary keeps valid original WAL/SHM; replacement rejects stale sidecars."""
        db = self.root / "tasks.sqlite3"
        db.write_bytes(b"original-db")
        wal = Path(str(db) + "-wal")
        shm = Path(str(db) + "-shm")
        wal.write_bytes(b"original-wal")
        shm.write_bytes(b"original-shm")
        os.chmod(db, 0o600)
        os.chmod(wal, 0o600)
        os.chmod(shm, 0o600)
        before = self.h.snapshot_identities(db)
        self.assertIsNotNone(before[""])
        self.assertIsNotNone(before["-wal"])
        self.assertIsNotNone(before["-shm"])
        self.assertIsNone(before["-journal"])

        # In-place SQLite quiescence may update SHM content while keeping file identities.
        shm.write_bytes(b"quiesced-shm")
        self.h.assert_original_state_preserved(db, before, self.uid, self.gid, "api_stop")

        # Pre-boundary failure that deletes a valid original sidecar is a helper defect.
        wal_backup = wal.read_bytes()
        wal.unlink()
        with self.assertRaisesRegex(self.h.Stop, "valid original tasks.sqlite3-wal not preserved before boundary"):
            self.h.assert_original_state_preserved(db, before, self.uid, self.gid, "api_stop")
        wal.write_bytes(wal_backup)
        os.chmod(wal, 0o600)

        # SQLite may recreate WAL/SHM inodes on reopen while preserving the original DB inode.
        for side, content in ((wal, b"recreated-wal"), (shm, b"recreated-shm")):
            side.unlink()
            side.write_bytes(content)
            os.chmod(side, 0o600)
        self.h.assert_original_state_preserved(db, before, self.uid, self.gid, "api_stop")

        # Replacement installs a new DB inode.
        replacement = self.root / "replacement.sqlite3"
        replacement.write_bytes(b"recovered-db")
        os.chmod(replacement, 0o600)
        os.replace(replacement, db)
        with self.assertRaisesRegex(self.h.Stop, "original database identity changed before boundary"):
            self.h.assert_original_state_preserved(db, before, self.uid, self.gid, "api_stop")

        # Clean post-boundary recovery: new DB inode and NEW owner-only sidecars are valid.
        self.h.assert_replaced_state(db, before, self.uid, self.gid, "atomic_replace")

        # Stale original sidecar inodes are rejected even with owner-only permissions.
        stale_before = {**before, "-wal": self.h.file_identity(wal), "-shm": self.h.file_identity(shm)}
        with self.assertRaisesRegex(self.h.Stop, "stale sidecar attached after replacement: tasks.sqlite3-wal"):
            self.h.assert_replaced_state(db, stale_before, self.uid, self.gid, "atomic_replace")

        # A rollback journal after replacement is never valid.
        journal = Path(str(db) + "-journal")
        journal.write_bytes(b"journal")
        os.chmod(journal, 0o600)
        with self.assertRaisesRegex(self.h.Stop, "rollback journal attached after replacement"):
            self.h.assert_replaced_state(db, before, self.uid, self.gid, "atomic_replace")

    def test_acceptance_identity_assertions_against_actual_helper_all_cases(self) -> None:
        """End-to-end drift check: api_stop preserves originals; post-boundary never reattaches stale sidecars."""
        import importlib.util

        helper_test_path = ROOT / "tests" / "dr_live_task_restore_helper_test.py"
        spec = importlib.util.spec_from_file_location("dr_live_task_restore_helper_test_e2e", helper_test_path)
        assert spec is not None and spec.loader is not None
        ht = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(ht)
        case = ht.DrLiveTaskRestoreHelperTests("test_failure_at_every_mutation_boundary")
        case.setUp()
        try:
            for idx, stage in enumerate(["success", *ht.FAIL_STAGES]):
                with self.subTest(stage=stage):
                    label = f"identity{idx:02d}"
                    case.create_live_db()
                    fresh = case.prepare_fresh(label)
                    expected = fresh if stage == "success" else ht.logical_digest(case.db)
                    identities = self.h.snapshot_identities(case.db)
                    case.log.write_text("")
                    case.control_file.unlink(missing_ok=True)
                    extra = [] if stage == "success" else ["--fail-at", stage]
                    code, rep = case.run_helper(label, *extra)
                    self.assertEqual(code == 0, stage == "success")
                    if stage in ht.PRE_BOUNDARY:
                        self.h.assert_original_state_preserved(case.db, identities, case.uid, case.gid, stage)
                    else:
                        self.h.assert_replaced_state(case.db, identities, case.uid, case.gid, stage)
                    self.assertEqual(ht.logical_digest(case.db), expected)
                    del fresh
        finally:
            case.tearDown()


if __name__ == "__main__":
    unittest.main()
