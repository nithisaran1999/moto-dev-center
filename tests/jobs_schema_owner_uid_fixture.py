"""Real distinct-UID regression for the private Jobs schema helper fixture.

Run explicitly as root on a native host with:
    sudo python3 -m unittest discover -s tests -p 'jobs_schema_owner_uid_fixture.py' -v

Only temporary synthetic files are used. No account, service, credential,
production path, repository permission, or deployment state is accessed or changed.
"""

from __future__ import annotations

import os
import pwd
import shutil
import sqlite3
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REVIEWED_HELPER = ROOT / "deploy" / "scripts" / "read-jobs-schema-version.py"
SECRET = "SYNTHETIC_SECRET_INSTRUCTION_NEVER_OUTPUT"
SKIP_REASON = (
    "real distinct-UID execution requires root; run: sudo python3 -m unittest "
    "discover -s tests -p 'jobs_schema_owner_uid_fixture.py' -v"
)


@unittest.skipIf(os.geteuid() != 0, SKIP_REASON)
class JobsSchemaOwnerUidFixture(unittest.TestCase):
    def setUp(self) -> None:
        self.python = shutil.which("python3")
        self.setpriv = shutil.which("setpriv")
        self.runuser = shutil.which("runuser")
        self.getent = shutil.which("getent")
        if not self.python or not self.setpriv or not self.runuser or not self.getent:
            self.skipTest("real distinct-UID regression requires python3, setpriv, runuser, and getent")
        username = os.environ.get("MOTO_JOBS_SCHEMA_TEST_USER", "nobody")
        try:
            account = pwd.getpwnam(username)
        except KeyError:
            self.skipTest(f"existing non-root fixture account is unavailable: {username}")
        if account.pw_uid == 0:
            self.fail("fixture account must be non-root")
        self.uid = account.pw_uid
        self.gid = account.pw_gid
        self.account_name = account.pw_name
        self.tmp = tempfile.TemporaryDirectory(prefix="moto-jobs-schema-owner-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        os.chown(self.root, self.uid, self.gid)
        os.chmod(self.root, 0o700)

        self.source_ancestor = self.root / "private-checkout"
        scripts = self.source_ancestor / "deploy" / "scripts"
        scripts.mkdir(parents=True)
        os.chmod(self.source_ancestor, 0o700)
        self.helper = scripts / "read-jobs-schema-version.py"
        shutil.copyfile(REVIEWED_HELPER, self.helper)
        os.chown(self.helper, 0, 0)
        os.chmod(self.helper, 0o500)

        self.state = self.root / "jobs-state"
        self.state.mkdir()
        os.chown(self.state, self.uid, self.gid)
        os.chmod(self.state, 0o700)
        self.db = self.state / "jobs.sqlite3"
        self.create_db(1)
        self.clean_env = {"PATH": "/usr/bin:/bin", "HOME": "/tmp", "LANG": "C"}

    def create_db(self, schema: int) -> None:
        connection = sqlite3.connect(self.db)
        try:
            connection.execute("PRAGMA journal_mode=WAL")
            connection.execute(f"PRAGMA user_version = {int(schema)}")
            connection.execute(
                "CREATE TABLE IF NOT EXISTS jobs (id TEXT PRIMARY KEY, instructions_json TEXT NOT NULL)"
            )
            connection.execute("DELETE FROM jobs")
            connection.execute("INSERT INTO jobs VALUES ('fixture', ?)", (SECRET,))
            connection.commit()
        finally:
            connection.close()
        for suffix in ("", "-wal", "-shm"):
            path = Path(f"{self.db}{suffix}")
            if path.exists():
                os.chown(path, self.uid, self.gid)
                os.chmod(path, 0o600)

    def resolve_owner_account(self) -> str:
        numeric = subprocess.run(
            [self.getent, "passwd", str(self.uid)],
            text=True,
            capture_output=True,
            timeout=15,
            check=False,
        )
        self.assertEqual(numeric.returncode, 0, numeric.stderr)
        numeric_entries = numeric.stdout.splitlines()
        self.assertEqual(len(numeric_entries), 1)
        fields = numeric_entries[0].split(":")
        self.assertGreaterEqual(len(fields), 3)
        account_name = fields[0]
        self.assertEqual(account_name, self.account_name)
        self.assertNotEqual(account_name, "root")
        self.assertEqual(fields[2], str(self.uid))
        reverse = subprocess.run(
            [self.getent, "passwd", account_name],
            text=True,
            capture_output=True,
            timeout=15,
            check=False,
        )
        self.assertEqual(reverse.returncode, 0, reverse.stderr)
        self.assertEqual(reverse.stdout.splitlines(), numeric_entries)
        return account_name

    def runner(self, tool: str) -> list[str]:
        if tool == "setpriv":
            return [
                self.setpriv,
                "--reuid",
                str(self.uid),
                "--regid",
                str(self.uid),
                "--clear-groups",
            ]
        if tool == "runuser":
            return [self.runuser, "--user", self.account_name, "--"]
        raise AssertionError(f"unknown fixture runner: {tool}")

    def run_owner(
        self, tool: str, args: list[str], *, stdin=None
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [*self.runner(tool), *args],
            stdin=stdin,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=self.clean_env,
            timeout=15,
            check=False,
        )

    def schema_args(self) -> list[str]:
        return ["--db", str(self.db), "--expected-uid", str(self.uid)]

    def run_fixed_schema_reader(self, tool: str) -> subprocess.CompletedProcess[str]:
        # The coordinator opens only reviewed helper source before dropping UID.
        with self.helper.open("rb") as source:
            return self.run_owner(
                tool,
                [self.python, "-I", "-", *self.schema_args()],
                stdin=source,
            )

    def assert_fixture_metadata_preserved(self) -> None:
        self.assertEqual(stat.S_IMODE(self.source_ancestor.stat().st_mode), 0o700)
        self.assertEqual(self.source_ancestor.stat().st_uid, 0)
        self.assertEqual(stat.S_IMODE(self.helper.stat().st_mode), 0o500)
        self.assertEqual(self.helper.stat().st_uid, 0)
        self.assertEqual(stat.S_IMODE(self.state.stat().st_mode), 0o700)
        self.assertEqual(self.state.stat().st_uid, self.uid)
        for suffix in ("", "-wal", "-shm"):
            path = Path(f"{self.db}{suffix}")
            if path.exists():
                self.assertFalse(path.is_symlink())
                self.assertTrue(path.is_file())
                self.assertEqual(path.stat().st_uid, self.uid)
                self.assertEqual(stat.S_IMODE(path.stat().st_mode), 0o600)

    def test_real_distinct_uid_preopened_source_with_setpriv_and_runuser(self) -> None:
        self.assertEqual(os.geteuid(), 0)
        self.assertNotEqual(self.uid, 0)
        with self.subTest(check="canonical forward/reverse owner account resolution"):
            self.assertEqual(self.resolve_owner_account(), self.account_name)
            self.assertNotEqual(self.account_name, f"#{self.uid}")
        for tool in ("setpriv", "runuser"):
            with self.subTest(tool=tool, check="actual worker identity"):
                identity = self.run_owner(
                    tool, [self.python, "-I", "-c", "import os; print(os.geteuid())"]
                )
                self.assertEqual(identity.returncode, 0, identity.stderr)
                self.assertEqual(identity.stdout, f"{self.uid}\n")
                self.assertEqual(identity.stderr, "")

            with self.subTest(tool=tool, check="old path execution is denied"):
                old = self.run_owner(
                    tool, [self.python, "-I", str(self.helper), *self.schema_args()]
                )
                self.assertNotEqual(old.returncode, 0)
                self.assertIn("Permission denied", old.stderr)
                self.assertNotIn(SECRET, old.stdout + old.stderr)

            with self.subTest(tool=tool, check="preopened stdin succeeds"):
                fixed = self.run_fixed_schema_reader(tool)
                self.assertEqual(fixed.returncode, 0, fixed.stdout + fixed.stderr)
                self.assertEqual(fixed.stdout, "1\n")
                self.assertEqual(fixed.stderr, "")
                self.assertNotIn(SECRET, fixed.stdout + fixed.stderr)
                self.assert_fixture_metadata_preserved()

        with self.subTest(check="missing helper fails before owner launch"):
            missing = self.source_ancestor / "missing-helper.py"
            with self.assertRaises(FileNotFoundError):
                with missing.open("rb"):
                    pass
            self.assert_fixture_metadata_preserved()

        self.create_db(9999999)
        for tool in ("setpriv", "runuser"):
            with self.subTest(tool=tool, check="invalid schema fails closed"):
                invalid = self.run_fixed_schema_reader(tool)
                self.assertEqual(invalid.returncode, 2)
                self.assertEqual(invalid.stdout, "")
                self.assertIn("unknown database schema version", invalid.stderr)
                self.assertNotIn(SECRET, invalid.stdout + invalid.stderr)
                self.assert_fixture_metadata_preserved()


if __name__ == "__main__":
    unittest.main()
