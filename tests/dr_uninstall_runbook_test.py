#!/usr/bin/env python3
"""Regression coverage for the uninstall/state-preservation runbook safety helpers."""

from __future__ import annotations

import os
import pathlib
import re
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
RUNBOOK = ROOT / "docs" / "dr-uninstall-state-preservation-runbook.md"


def bash_blocks(text: str) -> list[str]:
    blocks: list[str] = []
    cur: list[str] = []
    inside = False
    for line in text.splitlines():
        if line.startswith("```bash"):
            inside, cur = True, []
        elif inside and line.startswith("```"):
            blocks.append("\n".join(cur))
            inside = False
        elif inside:
            cur.append(line)
    return blocks


def helper_definitions(text: str) -> str:
    block = bash_blocks(text)[0]
    start = block.index("FIVE_UNITS=(")
    end = block.index("# Owner-UID read-only logical digest")
    return block[start:end]


def run_bash(script: str, bin_dir: pathlib.Path) -> subprocess.CompletedProcess[str]:
    env = dict(os.environ)
    env["PATH"] = f"{bin_dir}:{env.get('PATH', '')}"
    return subprocess.run(
        ["bash", "-o", "pipefail", "-c", f"set -euo pipefail\n{script}"],
        env=env,
        text=True,
        capture_output=True,
        timeout=30,
        check=False,
    )


class DrUninstallRunbookTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.text = RUNBOOK.read_text()
        cls.helpers = helper_definitions(cls.text)
        cls.blocks = bash_blocks(cls.text)

    def make_bin(self, root: pathlib.Path, *, stat_mode: str, systemctl_mode: str) -> pathlib.Path:
        bin_dir = root / "bin"
        bin_dir.mkdir(exist_ok=True)
        sudo = bin_dir / "sudo"
        sudo.write_text(
            f"""#!/usr/bin/env bash
if [ "$1" = "stat" ]; then
  case "{stat_mode}" in
    ok) shift; exec /usr/bin/stat "$@" ;;
    enoent) echo "stat: cannot statx '$3': No such file or directory" >&2; exit 1 ;;
    eacces) echo "stat: cannot statx '$3': Permission denied" >&2; exit 1 ;;
    sudo_error) echo "sudo: authentication failure" >&2; exit 1 ;;
  esac
fi
exec "$@"
"""
        )
        sudo.chmod(0o755)
        systemctl = bin_dir / "systemctl"
        systemctl.write_text(
            f"""#!/usr/bin/env bash
prop="$1"; unit="$2"
case "{systemctl_mode}" in
  active)
    [ "$prop" = is-enabled ] && {{ echo enabled; exit 0; }}
    [ "$prop" = is-active ] && {{ echo active; exit 0; }}
    ;;
  removed)
    [ "$prop" = is-enabled ] && {{ echo not-found >&2; exit 4; }}
    [ "$prop" = is-active ] && {{ echo inactive; exit 3; }}
    ;;
  enoent)
    [ "$prop" = is-enabled ] && {{ echo "No such file or directory" >&2; exit 1; }}
    [ "$prop" = is-active ] && {{ echo inactive; exit 3; }}
    ;;
  bus_error)
    echo "Failed to connect to bus: Permission denied" >&2; exit 1 ;;
esac
exit 99
"""
        )
        systemctl.chmod(0o755)
        return bin_dir

    def test_stat_checked_enoent_continues_but_permission_errors_fail_closed(self) -> None:
        with tempfile.TemporaryDirectory(prefix="moto-dr-runbook-stat.") as d:
            root = pathlib.Path(d)
            existing = root / "present"
            existing.write_text("x")
            missing = root / "absent"

            for stat_mode, expected_rc, expected_out in (
                ("ok", 0, "present"),
                ("enoent", 0, f"{missing} ABSENT"),
            ):
                bin_dir = self.make_bin(root, stat_mode=stat_mode, systemctl_mode="active")
                script = self.helpers + f'\nstat_checked "{existing if stat_mode == "ok" else missing}"\necho CONTINUED\n'
                res = run_bash(script, bin_dir)
                self.assertEqual(res.returncode, expected_rc, res.stderr)
                self.assertIn(expected_out, res.stdout)
                self.assertIn("CONTINUED", res.stdout)

            for stat_mode in ("eacces", "sudo_error"):
                bin_dir = self.make_bin(root, stat_mode=stat_mode, systemctl_mode="active")
                script = self.helpers + f'\nstat_checked "{existing}"\necho CONTINUED\n'
                res = run_bash(script, bin_dir)
                self.assertNotEqual(res.returncode, 0)
                self.assertIn("STAT_ERROR:", res.stderr)
                self.assertNotIn("CONTINUED", res.stdout)
                self.assertNotIn("ABSENT", res.stdout)

    def test_systemctl_state_and_active_removed_assertions(self) -> None:
        with tempfile.TemporaryDirectory(prefix="moto-dr-runbook-svc.") as d:
            root = pathlib.Path(d)
            for svc_mode, active_rc, removed_rc in (
                ("active", 0, 2),
                ("removed", 2, 0),
                ("enoent", 2, 0),
                ("bus_error", 2, 2),
            ):
                state_loop_rc = 1 if svc_mode == "bus_error" else 0
                bin_dir = self.make_bin(root, stat_mode="ok", systemctl_mode=svc_mode)
                script = self.helpers + """
for unit in "${FIVE_UNITS[@]}"; do
  state_en="$(systemctl_state "$unit" is-enabled)"
  state_act="$(systemctl_state "$unit" is-active)"
  printf '%s %s %s\\n' "$unit" "$state_en" "$state_act"
done
"""
                res = run_bash(script, bin_dir)
                self.assertEqual(res.returncode, state_loop_rc, (svc_mode, res.stdout, res.stderr))
                self.assertNotIn("unknown", res.stdout + res.stderr)
                if svc_mode == "active":
                    self.assertEqual(len(re.findall(r" enabled active$", res.stdout, re.M)), 5)
                elif svc_mode in ("removed", "enoent"):
                    self.assertEqual(len(re.findall(r" not-found inactive$", res.stdout, re.M)), 5)

                for assertion, expected_rc in (("assert_service_active", active_rc), ("assert_service_removed", removed_rc)):
                    a_res = run_bash(self.helpers + f'\n{assertion} moto-dev-center-api.service\n', bin_dir)
                    self.assertEqual(a_res.returncode == 0, expected_rc == 0, (svc_mode, assertion, a_res.stderr))

    def test_runbook_structure_five_service_gates_and_recovery_safety(self) -> None:
        self.assertTrue(all("set -euo pipefail" in block for block in self.blocks))
        self.assertIn('deploy_prod() { sudo env MOTO_HUMAN_USER=moto "$REPO/deploy/scripts/deploy-production.sh" "$@"; }', self.text)
        self.assertNotIn("echo unknown", self.text)
        self.assertNotIn("deploy_prod uninstall --purge-release-root", self.text)
        self.assertNotIn("deploy_prod uninstall --remove-accounts", self.text)
        self.assertIn("Task `4.3` is **deferred/unverified**", self.text)

        # Five active asserted before the drill AND after final reinstallation + approved Docker reactivation.
        self.assertEqual(self.text.count('for unit in "${FIVE_UNITS[@]}"; do'), 4)
        self.assertEqual(self.text.count('assert_service_active "$unit"'), 2)
        self.assertIn("Pre-drill gate: assert ALL FIVE services are enabled/active before any mutation.", self.text)
        self.assertIn("Post-reactivation checks:** assert **all five services enabled/active**", self.text)
        self.assertIn("assert_service_removed \"$unit\"", self.text)

        # Persistent database preservation vs legitimate AI writes / runtime recreation.
        self.assertIn("main file `/var/lib/moto-dev-center-tasks/tasks.sqlite3` must keep its inode", self.text)
        self.assertIn("`row_count >=` the Stage 0 baseline", self.text)
        self.assertIn("Runtime sockets and bridges (legitimate recreation)", self.text)
        self.assertIn("Never leave production services stopped because of a harmless assertion failure", self.text)
        self.assertIn('deploy_prod install --release "$RELEASE"', self.text)


if __name__ == "__main__":
    unittest.main()
