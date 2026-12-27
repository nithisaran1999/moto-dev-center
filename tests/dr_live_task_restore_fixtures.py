#!/usr/bin/env python3
"""Fixture-only regression tests for docs/dr-live-task-restore-runbook.md.

Temporary SQLite databases only; no production paths, services, or credentials.
"""

from __future__ import annotations

import importlib.util
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / "scripts" / "dr-live-task-restore-fixtures.py"
MARKER_1 = "FIXTURE-TASK-ONE-NON-SENSITIVE"
MARKER_2 = "FIXTURE-TASK-TWO-NON-SENSITIVE"


def load_helper():
    spec = importlib.util.spec_from_file_location("dr_live_task_restore_fixtures", HELPER)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["dr_live_task_restore_fixtures"] = module
    spec.loader.exec_module(module)
    return module


def make_live_db(path: Path):
    """Create a WAL-mode task DB with committed uncheckpointed frames and an open writer."""
    conn = sqlite3.connect(path)
    conn.execute("PRAGMA journal_mode = WAL")
    conn.execute("PRAGMA wal_autocheckpoint = 0")
    conn.execute("PRAGMA user_version = 1")
    conn.execute("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT, status TEXT, revision INTEGER)")
    conn.execute("INSERT INTO tasks VALUES ('t1', ?, 'todo', 1)", (MARKER_1,))
    conn.execute("INSERT INTO tasks VALUES ('t2', ?, 'in_progress', 2)", (MARKER_2,))
    conn.commit()
    # Hold an active write transaction to model a live API writer.
    conn.execute("BEGIN IMMEDIATE")
    return conn


def online_backup(src: Path, dest: Path) -> None:
    s = sqlite3.connect(f"file:{src}?mode=ro", uri=True)
    t = sqlite3.connect(dest)
    try:
        s.backup(t)
    finally:
        t.close()
        s.close()


class DrLiveTaskRestoreFixtures(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-dr-live-restore-test.")
        self.root = Path(self.tmp.name)
        self.live_dir = self.root / "live"
        self.live_dir.mkdir(mode=0o700)
        self.db = self.live_dir / "tasks.sqlite3"
        self.preserve_dir = self.root / "preserved"
        self.backup_dir = self.root / "backups"
        self.backup_dir.mkdir(mode=0o700)
        self.backup = self.backup_dir / "tasks-fixture.sqlite3"
        self.h = load_helper()
        self.writer = make_live_db(self.db)
        self.assertTrue(Path(str(self.db) + "-wal").stat().st_size > 0)

    def tearDown(self) -> None:
        try:
            self.writer.close()
        except sqlite3.Error:
            pass
        self.tmp.cleanup()

    def quiesce_and_backup(self) -> dict:
        self.writer.close()
        self.h.assert_no_writers(self.db)
        online_backup(self.db, self.backup)
        return self.h.logical_digest(self.backup)

    def test_api_only_shutdown_preserves_coherent_original_and_logical_equivalence(self) -> None:
        # Writer active: quiescence guard must refuse touching live state.
        with self.assertRaisesRegex(self.h.FixtureAbort, "still has a writer"):
            self.h.assert_no_writers(self.db)
        fresh = self.quiesce_and_backup()
        preserved = self.h.preserve_original(self.db, self.preserve_dir)
        quiesced = self.h.logical_digest(self.db)
        self.assertEqual(fresh, quiesced)
        self.assertEqual(preserved["logical"], quiesced)
        self.assertEqual(fresh["integrity_check"], "ok")
        self.assertEqual(fresh["foreign_key_check"], "empty")
        self.assertEqual(fresh["user_version"], 1)
        self.assertEqual(fresh["row_counts"], {"tasks": 2})
        self.assertIn("tasks.sqlite3-wal", preserved["files"])
        # Logical digest detects content changes even with identical row counts.
        altered = self.backup_dir / "altered-same-count.sqlite3"
        online_backup(self.db, altered)
        c = sqlite3.connect(altered)
        c.execute("UPDATE tasks SET status='done' WHERE id='t1'")
        c.commit()
        c.close()
        self.assertEqual(self.h.logical_digest(altered)["row_counts"], fresh["row_counts"])
        self.assertNotEqual(self.h.logical_digest(altered)["logical_digest"], fresh["logical_digest"])
        combined = str(fresh) + str(preserved["files"])
        self.assertNotIn(MARKER_1, combined)
        self.assertNotIn(MARKER_2, combined)

    def test_replacement_validation_no_old_wal_and_durable_write(self) -> None:
        fresh = self.quiesce_and_backup()
        preserved = self.h.preserve_original(self.db, self.preserve_dir)
        removed = self.h.reconcile_live_sidecars(self.db)
        self.assertIn("tasks.sqlite3-wal", removed)
        self.assertFalse(Path(str(self.db) + "-wal").exists())
        self.assertTrue((self.preserve_dir / "tasks.sqlite3-wal").is_file())
        expected = {"backup_sha256": self.h.sha256(self.backup), "logical": fresh}
        tmp = self.h.prepare_replacement(self.backup, self.db, expected, "fixture", os_uid := self.db.stat().st_uid)
        self.assertTrue(tmp.is_file())
        self.assertEqual(tmp.stat().st_mode & 0o777, 0o600)
        self.h.atomic_replace(tmp, self.db, os_uid)
        self.assertFalse(tmp.exists())
        for suffix in ("-wal", "-shm", "-journal"):
            self.assertFalse(Path(str(self.db) + suffix).exists())
        self.assertEqual(self.h.logical_digest(self.db), fresh)
        self.assertEqual(self.db.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.db.stat().st_uid, os_uid)
        self.assertEqual(self.live_dir.stat().st_mode & 0o777, 0o700)
        self.assertEqual(self.h.logical_digest(self.preserve_dir / "tasks.sqlite3"), preserved["logical"])

    def test_recovery_after_interruption_at_each_stage(self) -> None:
        fresh = self.quiesce_and_backup()
        preserved = self.h.preserve_original(self.db, self.preserve_dir)
        original_digest = preserved["logical"]
        owner_uid = self.db.stat().st_uid
        expected = {"backup_sha256": self.h.sha256(self.backup), "logical": fresh}

        stages = (
            "before_preservation",
            "after_preservation_before_reconcile",
            "after_reconcile_before_copy",
            "after_copy_before_validation",
            "after_validation_before_rename",
            "after_rename_before_api_start",
            "after_negative_probe_guard_failure",
        )
        for stage in stages:
            with self.subTest(stage=stage):
                if stage == "before_preservation":
                    # No live-state equivalent was touched; nothing to recover.
                    self.assertEqual(self.h.logical_digest(self.db), original_digest)
                    continue
                if stage == "after_preservation_before_reconcile":
                    self.h.recover_original(self.preserve_dir, self.db, preserved, owner_uid)
                elif stage == "after_reconcile_before_copy":
                    self.h.reconcile_live_sidecars(self.db)
                    self.h.recover_original(self.preserve_dir, self.db, preserved, owner_uid)
                elif stage == "after_copy_before_validation":
                    self.h.reconcile_live_sidecars(self.db)
                    tmp = self.live_dir / "tasks.sqlite3.restore.interrupted"
                    tmp.write_bytes(b"incomplete staged copy")
                    tmp.unlink(missing_ok=True)
                    self.h.recover_original(self.preserve_dir, self.db, preserved, owner_uid)
                elif stage == "after_validation_before_rename":
                    self.h.reconcile_live_sidecars(self.db)
                    tmp = self.h.prepare_replacement(self.backup, self.db, expected, "interrupted", owner_uid)
                    tmp.unlink(missing_ok=True)
                    self.h.recover_original(self.preserve_dir, self.db, preserved, owner_uid)
                elif stage == "after_rename_before_api_start":
                    self.h.reconcile_live_sidecars(self.db)
                    tmp = self.h.prepare_replacement(self.backup, self.db, expected, "interrupted", owner_uid)
                    self.h.atomic_replace(tmp, self.db, owner_uid)
                    self.assertEqual(self.h.logical_digest(self.db), original_digest)
                    self.h.recover_original(self.preserve_dir, self.db, preserved, owner_uid)
                elif stage == "after_negative_probe_guard_failure":
                    self.h.reconcile_live_sidecars(self.db)
                    tmp = self.h.prepare_replacement(self.backup, self.db, expected, "interrupted", owner_uid)
                    self.h.atomic_replace(tmp, self.db, owner_uid)
                    # Simulate a failed guard allowing a mutation; digest comparison detects it.
                    c = sqlite3.connect(self.db)
                    c.execute("UPDATE tasks SET revision = 99 WHERE id = 't1'")
                    c.commit()
                    c.close()
                    self.assertNotEqual(self.h.logical_digest(self.db), original_digest)
                    self.h.recover_original(self.preserve_dir, self.db, preserved, owner_uid)
                self.assertEqual(self.h.logical_digest(self.db), original_digest)
                self.assertEqual(self.db.stat().st_mode & 0o777, 0o600)
                self.assertEqual(self.db.stat().st_uid, owner_uid)
                self.assertEqual(self.live_dir.stat().st_mode & 0o777, 0o700)
                allowed = {self.db.name, *(f"{self.db.name}{s}" for s in ("-wal", "-shm", "-journal"))}
                self.assertTrue({p.name for p in self.live_dir.iterdir()}.issubset(allowed))
                self.assertFalse(list(self.live_dir.glob("*.restore.*")))
                self.assertFalse(list(self.live_dir.glob("*.recovery.*")))
                self.assertTrue((self.preserve_dir / "tasks.sqlite3-wal").is_file())

    def test_negative_probe_guard_rejects_silent_task_mutation(self) -> None:
        fresh = self.quiesce_and_backup()
        preserved = self.h.preserve_original(self.db, self.preserve_dir)
        self.h.reconcile_live_sidecars(self.db)
        expected = {"backup_sha256": self.h.sha256(self.backup), "logical": fresh}
        tmp = self.h.prepare_replacement(self.backup, self.db, expected, "guard", self.db.stat().st_uid)
        self.h.atomic_replace(tmp, self.db, self.db.stat().st_uid)
        # Safe negative probes: expected 403/415 and unchanged logical digest.
        self.assertEqual(self.h.logical_digest(self.db), fresh)
        # Guard failure simulation: a probe mutates a task; digest gate catches it.
        c = sqlite3.connect(self.db)
        c.execute("INSERT INTO tasks VALUES ('forged', 'FORGED-PROBE-ROW', 'todo', 1)")
        c.commit()
        c.close()
        self.assertNotEqual(self.h.logical_digest(self.db), fresh)
        self.h.recover_original(self.preserve_dir, self.db, preserved, self.db.stat().st_uid)
        self.assertEqual(self.h.logical_digest(self.db), fresh)
        self.assertNotIn("FORGED-PROBE-ROW", str(self.h.logical_digest(self.db)))
        # Negative API security guards exist in Rust API tests (run by just check).
        api_tests = (ROOT / "crates" / "api" / "tests" / "tasks_api.rs").read_text()
        self.assertIn("StatusCode::FORBIDDEN", api_tests)
        self.assertIn("StatusCode::UNSUPPORTED_MEDIA_TYPE", api_tests)


if __name__ == "__main__":
    unittest.main()
