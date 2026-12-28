"""Fixture tests for deploy/scripts/read-jobs-schema-version.py (temporary DBs only)."""

from __future__ import annotations

import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / "deploy" / "scripts" / "read-jobs-schema-version.py"


class ReadJobsSchemaVersionFixture(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-jobs-schema-")
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        os.chmod(self.dir, 0o700)
        self.db = self.dir / "jobs.sqlite3"

    def create_db(self, schema: int = 1) -> None:
        conn = sqlite3.connect(self.db)
        try:
            conn.execute("PRAGMA journal_mode=WAL")
            conn.execute(f"PRAGMA user_version = {int(schema)}")
            conn.execute("CREATE TABLE jobs (id TEXT PRIMARY KEY, instructions_json TEXT NOT NULL)")
            conn.execute("INSERT INTO jobs VALUES ('j1', 'SECRET_INSTRUCTION_CONTENT')")
            conn.commit()
        finally:
            conn.close()
        os.chmod(self.db, 0o600)
        for suffix in ("-wal", "-shm"):
            sidecar = Path(f"{self.db}{suffix}")
            if sidecar.exists():
                os.chmod(sidecar, 0o600)

    def run_helper(self, *extra: str, db: Path | None = None) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [
                sys.executable,
                "-I",
                str(HELPER),
                "--db",
                str(db or self.db),
                "--expected-uid",
                str(os.geteuid()),
                *extra,
            ],
            text=True,
            capture_output=True,
            timeout=15,
            check=False,
        )

    def run_helper_stdin(
        self, *extra: str, db: Path | None = None, helper: Path = HELPER
    ) -> subprocess.CompletedProcess[str]:
        with helper.open("rb") as source:
            return subprocess.run(
                [
                    sys.executable,
                    "-I",
                    "-",
                    "--db",
                    str(db or self.db),
                    "--expected-uid",
                    str(os.geteuid()),
                    *extra,
                ],
                stdin=source,
                text=True,
                capture_output=True,
                timeout=15,
                check=False,
            )

    def test_reads_only_user_version_with_owner_sidecars_and_no_row_output(self) -> None:
        self.create_db(1)
        proc = self.run_helper()
        self.assertEqual(proc.returncode, 0, f"{proc.stdout}\n{proc.stderr}")
        self.assertEqual(proc.stdout.strip(), "1")
        self.assertEqual(proc.stderr, "")
        self.assertNotIn("SECRET_INSTRUCTION_CONTENT", proc.stdout + proc.stderr)
        for suffix in ("", "-wal", "-shm"):
            path = Path(f"{self.db}{suffix}")
            if path.exists():
                self.assertEqual(path.stat().st_uid, os.geteuid())

    def test_reads_exact_integer_from_preopened_stdin_source(self) -> None:
        self.create_db(1)
        proc = self.run_helper_stdin()
        self.assertEqual(proc.returncode, 0, f"{proc.stdout}\n{proc.stderr}")
        self.assertEqual(proc.stdout, "1\n")
        self.assertEqual(proc.stderr, "")
        self.assertNotIn("SECRET_INSTRUCTION_CONTENT", proc.stdout + proc.stderr)

    def test_rejects_unsafe_stdin_source_and_schema(self) -> None:
        self.create_db(9999999)
        proc = self.run_helper_stdin()
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stdout, "")
        self.assertIn("unknown database schema version", proc.stderr)
        self.assertNotIn("SECRET_INSTRUCTION_CONTENT", proc.stderr)

        conn = sqlite3.connect(self.db)
        try:
            conn.execute("PRAGMA user_version = 1")
        finally:
            conn.close()
        unsafe_helper = self.dir / "unsafe-helper.py"
        unsafe_helper.write_bytes(HELPER.read_bytes())
        os.chmod(unsafe_helper, 0o666)
        proc = self.run_helper_stdin(helper=unsafe_helper)
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stdout, "")
        self.assertIn("group/world writable", proc.stderr)

        proc = subprocess.run(
            [
                sys.executable,
                "-I",
                "-",
                "--db",
                str(self.db),
                "--expected-uid",
                str(os.geteuid()),
            ],
            input=HELPER.read_text(),
            text=True,
            capture_output=True,
            timeout=15,
            check=False,
        )
        self.assertEqual(proc.returncode, 2)
        self.assertIn("regular file", proc.stderr)

    def test_rejects_symlink_database_and_sidecar(self) -> None:
        self.create_db(1)
        link = self.dir / "link.sqlite3"
        link.symlink_to(self.db)
        proc = self.run_helper(db=link)
        self.assertEqual(proc.returncode, 2)
        self.assertIn("symlinks", proc.stderr)
        self.assertNotIn("SECRET_INSTRUCTION_CONTENT", proc.stderr)

    def test_rejects_wrong_owner_mode_and_root_caller(self) -> None:
        self.create_db(1)
        os.chmod(self.db, 0o640)
        proc = self.run_helper()
        self.assertEqual(proc.returncode, 2)
        self.assertIn("0600", proc.stderr)
        os.chmod(self.db, 0o600)

        sys.dont_write_bytecode = True
        spec = __import__("importlib.util", fromlist=["spec_from_file_location"]).spec_from_file_location(
            "read_jobs_schema_version", HELPER
        )
        assert spec is not None and spec.loader is not None
        module = __import__("importlib.util", fromlist=["module_from_spec"]).module_from_spec(spec)
        sys.modules["read_jobs_schema_version"] = module
        spec.loader.exec_module(module)
        with mock.patch("os.geteuid", return_value=0):
            with mock.patch.dict(os.environ, {"PYTHONPATH": "/tmp/untrusted"}):
                with self.assertRaises(module.Abort):
                    module.assert_safe_execution_context(str(HELPER))
            with mock.patch.dict(os.environ, {}, clear=True):
                with self.assertRaises(module.Abort):
                    module.assert_safe_execution_context(str(HELPER))

    def test_rejects_unknown_or_invalid_schema_version(self) -> None:
        self.create_db(9999999)
        proc = self.run_helper()
        self.assertEqual(proc.returncode, 2)
        self.assertIn("unknown database schema version", proc.stderr)


if __name__ == "__main__":
    unittest.main()
