#!/usr/bin/env python3
"""Isolated manual workspace-operator acceptance using a reviewed release binary.

Uses only Python 3 stdlib, temporary fixture Git repositories, and an explicit
moto-workspace-operator path from a packaged release (never PATH, Cargo, jq,
sudo, or a real workspace). The fixture is removed automatically.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import NoReturn

DEFAULT_RELEASE_DIR = "/opt/moto-dev-center/current"
OPERATOR_NAME = "moto-workspace-operator"
HEX64 = re.compile(r"^[0-9a-f]{64}$")
GIT_BIN: str | None = None
FIXTURE_PREFIX = "moto-workspace-operator-native."


def fail(message: str) -> NoReturn:
    raise SystemExit(f"FAIL: {message}")


def sanitized_git_env() -> dict[str, str]:
    """Minimal environment: drop GIT_DIR/GIT_WORK_TREE/includes/helpers/prompts."""
    return {
        "PATH": "/usr/bin:/bin",
        "HOME": "/nonexistent",
        "LC_ALL": "C",
        "LANG": "C",
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_CONFIG_SYSTEM": os.devnull,
        "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_TERMINAL_PROMPT": "0",
        "GIT_PAGER": "cat",
        "PAGER": "cat",
    }


def run_git(cwd: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    if GIT_BIN is None:
        fail("git executable was not resolved before fixture setup")
    result = subprocess.run(
        [
            GIT_BIN,
            "-C",
            str(cwd),
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.progress=false",
            *args,
        ],
        text=True,
        capture_output=True,
        env=sanitized_git_env(),
        check=False,
    )
    if check and result.returncode != 0:
        fail(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result


def git_stdout(cwd: Path, *args: str) -> str:
    return run_git(cwd, *args).stdout.strip()


def git_ref_exists(cwd: Path, ref: str) -> bool:
    return run_git(cwd, "show-ref", "--verify", "--quiet", ref, check=False).returncode == 0


def operator_call(operator: Path, args: list[str], expected_code: int) -> dict[str, object]:
    result = subprocess.run(
        [str(operator), *args, "--json"],
        text=True,
        capture_output=True,
        env=sanitized_git_env(),
        check=False,
    )
    if result.returncode != expected_code:
        fail(
            f"operator {' '.join(args)} returned {result.returncode}, "
            f"expected {expected_code}\nstdout: {result.stdout}\nstderr: {result.stderr}"
        )
    try:
        parsed = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        fail(f"operator output was not valid JSON: {error}\nstdout: {result.stdout}")
    if not isinstance(parsed, dict):
        fail("operator JSON output was not an object")
    return parsed


def blocker_codes(payload: dict[str, object]) -> list[str]:
    blockers = payload.get("blockers")
    if not isinstance(blockers, list):
        fail("operator response missing blockers list")
    return [
        blocker.get("code")
        for blocker in blockers
        if isinstance(blocker, dict) and isinstance(blocker.get("code"), str)
    ]


def verify_release_binary(release_dir_arg: str | None, operator_arg: str | None) -> tuple[Path, str]:
    release_dir: Path | None = None
    if release_dir_arg is not None or operator_arg is None:
        raw_release = release_dir_arg or DEFAULT_RELEASE_DIR
        if not raw_release.startswith("/"):
            fail("--release-dir must be an absolute path")
        release_dir = Path(raw_release)
        if not release_dir.exists() or not release_dir.is_dir():
            fail(
                f"reviewed release directory is missing: {release_dir}\n"
                "Package/install a release or pass --release-dir / --operator-bin explicitly; "
                "the operator binary is not resolved from PATH."
            )
        resolved_release = release_dir.resolve(strict=True)
        manifest_path = resolved_release / "release.json"
        if not manifest_path.is_file() or manifest_path.is_symlink():
            fail(f"release manifest missing or not a regular file: {manifest_path}")
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            fail(f"release manifest is invalid JSON: {error}")
        if not isinstance(manifest, dict):
            fail("release manifest is not a JSON object")
        if manifest.get("has_workspace_operator") is not True:
            fail("release manifest does not declare has_workspace_operator=true")
        components = manifest.get("components")
        if not isinstance(components, list) or "workspace_operator" not in components:
            fail("release manifest components does not include workspace_operator")
        packaged_operator = resolved_release / "bin" / OPERATOR_NAME
        if packaged_operator.is_symlink() or not packaged_operator.is_file():
            fail(f"packaged operator binary missing or symlinked: {packaged_operator}")
        checksums_path = resolved_release / "SHA256SUMS"
        if not checksums_path.is_file() or checksums_path.is_symlink():
            fail(f"release SHA256SUMS missing or invalid: {checksums_path}")
        expected_digest = None
        for line in checksums_path.read_text(encoding="utf-8").splitlines():
            parts = line.split(maxsplit=1)
            if len(parts) == 2 and parts[1].lstrip("*").strip() == f"bin/{OPERATOR_NAME}":
                expected_digest = parts[0].lower()
                break
        if expected_digest is None or not HEX64.match(expected_digest):
            fail("SHA256SUMS does not contain a valid bin/moto-workspace-operator entry")
        actual_digest = hashlib.sha256(packaged_operator.read_bytes()).hexdigest()
        if actual_digest != expected_digest:
            fail("packaged moto-workspace-operator checksum does not match SHA256SUMS")
        if operator_arg is not None:
            explicit = Path(operator_arg)
            if not operator_arg.startswith("/") or explicit.resolve(strict=False) != packaged_operator:
                fail("--operator-bin must match the release binary when --release-dir is used")
            operator_path = explicit
        else:
            operator_path = release_dir / "bin" / OPERATOR_NAME
        context = f"release {resolved_release} (manifest/checksum verified)"
    else:
        if not operator_arg.startswith("/"):
            fail("--operator-bin must be an absolute path; the script never resolves it from PATH")
        operator_path = Path(operator_arg)
        context = "explicit --operator-bin (release manifest/checksum not checked)"

    if operator_path.name != OPERATOR_NAME:
        fail(f"unexpected operator binary name: {operator_path.name}")
    if operator_path.is_symlink() or not operator_path.is_file():
        fail(f"operator binary missing, symlinked, or not a regular file: {operator_path}")
    if not os.access(operator_path, os.X_OK):
        fail(f"operator binary is not executable: {operator_path}")
    if operator_path.stat().st_mode & 0o002:
        fail(f"operator binary must not be world-writable: {operator_path}")
    return operator_path, context


def setup_fixture(root: Path) -> dict[str, object]:
    project = root / "projects" / "acceptance"
    worktrees = root / "projects" / "worktrees"
    other_worktrees = root / "projects" / "worktrees-other"
    project.mkdir(parents=True)
    worktrees.mkdir(parents=True)
    other_worktrees.mkdir(parents=True)

    run_git(project, "init", "-q", "-b", "main")
    run_git(project, "config", "user.name", "Fixture Owner")
    run_git(project, "config", "user.email", "fixture@example.test")
    (project / "README.md").write_text("fixture repository\n", encoding="utf-8")
    run_git(project, "add", "README.md")
    run_git(project, "commit", "-q", "-m", "fixture initial")

    existing_branch = "fixture/existing"
    existing_path = worktrees / "fixture-existing"
    run_git(project, "worktree", "add", "-q", "-b", existing_branch, str(existing_path), "main")
    (existing_path / "sentinel.txt").write_text("existing worktree sentinel\n", encoding="utf-8")
    run_git(existing_path, "add", "sentinel.txt")
    run_git(existing_path, "commit", "-q", "-m", "fixture existing worktree")

    return {
        "project": project,
        "worktrees": worktrees,
        "other_worktrees": other_worktrees,
        "existing_branch": existing_branch,
        "existing_path": existing_path,
        "base": git_stdout(project, "rev-parse", "HEAD"),
        "main_ref": git_stdout(project, "rev-parse", "refs/heads/main"),
        "existing_ref": git_stdout(project, "rev-parse", f"refs/heads/{existing_branch}"),
        "existing_tree": git_stdout(existing_path, "rev-parse", "HEAD"),
        "readme": (project / "README.md").read_text(encoding="utf-8"),
    }


def run_acceptance(operator: Path, root: Path) -> None:
    fixture = setup_fixture(root)
    project = fixture["project"]
    worktrees = fixture["worktrees"]
    other_worktrees = fixture["other_worktrees"]
    existing_branch = fixture["existing_branch"]
    existing_path = fixture["existing_path"]
    base = fixture["base"]
    main_ref = fixture["main_ref"]
    existing_ref = fixture["existing_ref"]
    existing_tree = fixture["existing_tree"]
    readme = fixture["readme"]
    assert all(
        isinstance(item, (str, Path))
        for item in [
            project,
            worktrees,
            other_worktrees,
            existing_branch,
            existing_path,
            base,
            main_ref,
            existing_ref,
            existing_tree,
            readme,
        ]
    )
    project = Path(project)
    worktrees = Path(worktrees)
    other_worktrees = Path(other_worktrees)
    existing_path = Path(existing_path)
    branch = "acceptance/demo"
    target = worktrees / "acceptance-demo"

    def preview(worktree_root: Path, new_branch: str, project_path: Path = project) -> tuple[int, dict[str, object]]:
        result = subprocess.run(
            [
                str(operator),
                "preview",
                "--project-path",
                str(project_path),
                "--worktree-root",
                str(worktree_root),
                "--base-branch",
                "main",
                "--new-branch",
                new_branch,
                "--json",
            ],
            text=True,
            capture_output=True,
            env=sanitized_git_env(),
            check=False,
        )
        try:
            parsed = json.loads(result.stdout)
        except json.JSONDecodeError as error:
            fail(f"preview output was not JSON: {error}\n{result.stdout}\n{result.stderr}")
        if not isinstance(parsed, dict):
            fail("preview JSON output was not an object")
        return result.returncode, parsed

    # 1. Read-only preview.
    code, plan_response = preview(worktrees, branch)
    if code != 0:
        fail(f"valid preview failed with code {code}: {plan_response}")
    plan = plan_response.get("plan")
    if not isinstance(plan, dict) or plan_response.get("blockers"):
        fail("valid preview did not return a plan without blockers")
    if (
        plan.get("project_path") != str(project)
        or plan.get("worktree_root") != str(worktrees)
        or plan.get("worktree_path") != str(target)
        or plan.get("base_branch") != "main"
        or plan.get("base_commit") != base
        or plan.get("new_branch") != branch
        or not isinstance(plan.get("fingerprint"), str)
        or not HEX64.match(plan["fingerprint"])
    ):
        fail("preview plan fields or fingerprint did not match fixture expectations")
    fingerprint = plan["fingerprint"]
    if target.exists():
        fail("read-only preview created the target directory")
    if git_ref_exists(project, f"refs/heads/{branch}"):
        fail("read-only preview created the branch ref")
    if git_stdout(project, "status", "--porcelain") != "":
        fail("read-only preview changed primary repository status")
    print(f"PASS read-only preview fingerprint={fingerprint}")

    # 2. Explicit fingerprint confirmation.
    base_args = [
        "create",
        "--project-path",
        str(project),
        "--worktree-root",
        str(worktrees),
        "--base-branch",
        "main",
        "--new-branch",
        branch,
    ]
    missing_confirm = operator_call(
        operator,
        [*base_args, "--expected-fingerprint", fingerprint],
        2,
    )
    if missing_confirm.get("outcome") != "rejected" or "confirmation_required" not in blocker_codes(missing_confirm):
        fail("missing --confirm was not rejected with confirmation_required")
    wrong_fp = operator_call(
        operator,
        [*base_args, "--expected-fingerprint", "0" * 64, "--confirm"],
        2,
    )
    if wrong_fp.get("outcome") != "rejected" or "plan_mismatch" not in blocker_codes(wrong_fp):
        fail("wrong fingerprint was not rejected with plan_mismatch")
    if target.exists() or git_ref_exists(project, f"refs/heads/{branch}"):
        fail("rejected confirmation mutated the repository")
    print("PASS explicit fingerprint confirmation")

    # 3. Successful creation and existing repository/branch preservation.
    created = operator_call(
        operator,
        [*base_args, "--expected-fingerprint", fingerprint, "--confirm"],
        0,
    )
    if created.get("outcome") != "succeeded" or created.get("blockers"):
        fail("confirmed creation did not succeed cleanly")
    created_plan = created.get("plan")
    if not isinstance(created_plan, dict) or created_plan.get("worktree_path") != str(target):
        fail("confirmed creation did not return the expected plan")
    if not target.is_dir():
        fail("created worktree directory is missing")
    if git_stdout(target, "branch", "--show-current") != branch:
        fail("created worktree is not on the requested branch")
    if git_stdout(target, "rev-parse", "HEAD") != base:
        fail("created branch HEAD does not equal the pinned base commit")
    if (
        git_stdout(project, "rev-parse", "refs/heads/main") != main_ref
        or git_stdout(project, "branch", "--show-current") != "main"
        or git_stdout(project, "rev-parse", f"refs/heads/{existing_branch}") != existing_ref
        or git_stdout(existing_path, "rev-parse", "HEAD") != existing_tree
        or not (existing_path / "sentinel.txt").is_file()
        or git_stdout(project, "status", "--porcelain") != ""
        or (project / "README.md").read_text(encoding="utf-8") != readme
    ):
        fail("existing repository/branch/worktree state was not preserved")
    print("PASS successful creation and existing repository/branch preservation")

    # 4. Duplicate branch rejection.
    dup_code, duplicate = preview(other_worktrees, branch)
    if dup_code != 2 or "branch_exists" not in blocker_codes(duplicate):
        fail("duplicate branch was not rejected with branch_exists")
    if (other_worktrees / "acceptance-demo").exists():
        fail("duplicate branch rejection created a target directory")
    if git_stdout(project, "rev-parse", f"refs/heads/{branch}") != base:
        fail("duplicate branch rejection changed the existing branch")
    print("PASS duplicate branch rejection")

    # 5. Stale fingerprint rejection.
    stale_branch = "acceptance/stale"
    stale_target = worktrees / "acceptance-stale"
    stale_code, stale_preview = preview(worktrees, stale_branch)
    if stale_code != 0 or not isinstance(stale_preview.get("plan"), dict):
        fail("stale-fingerprint setup preview failed")
    stale_fp = stale_preview["plan"].get("fingerprint")
    if not isinstance(stale_fp, str):
        fail("stale preview missing fingerprint")
    (project / "advance.txt").write_text("base advanced\n", encoding="utf-8")
    run_git(project, "add", "advance.txt")
    run_git(project, "commit", "-q", "-m", "advance main for stale fingerprint test")
    stale = operator_call(
        operator,
        [
            "create",
            "--project-path",
            str(project),
            "--worktree-root",
            str(worktrees),
            "--base-branch",
            "main",
            "--new-branch",
            stale_branch,
            "--expected-fingerprint",
            stale_fp,
            "--confirm",
        ],
        2,
    )
    if stale.get("outcome") != "rejected" or "plan_mismatch" not in blocker_codes(stale):
        fail("stale fingerprint was not rejected with plan_mismatch")
    if stale_target.exists() or git_ref_exists(project, f"refs/heads/{stale_branch}"):
        fail("stale fingerprint rejection created branch or worktree")
    if (
        git_stdout(project, "rev-parse", f"refs/heads/{existing_branch}") != existing_ref
        or git_stdout(existing_path, "rev-parse", "HEAD") != existing_tree
    ):
        fail("stale fingerprint rejection modified existing worktree/branch")
    print("PASS stale fingerprint rejection")

    # 6. Protected branch and unsafe path rejection.
    symlink_root = root / "symlink-worktrees"
    symlink_root.symlink_to(worktrees, target_is_directory=True)
    cases = [
        ("protected branch", worktrees, "main", project, "protected_branch"),
        ("broad worktree root", Path("/tmp"), "acceptance/unsafe-root", project, "outside_root"),
        ("symlink worktree root", symlink_root, "acceptance/unsafe-symlink", project, "symlink_path"),
        (
            "non-canonical project path",
            worktrees,
            "acceptance/unsafe-path",
            project.parent / ".." / "acceptance",
            "invalid_project",
        ),
    ]
    for label, root_path, new_branch, project_path, expected_blocker in cases:
        case_code, case_response = preview(root_path, new_branch, project_path)
        if case_code != 2 or expected_blocker not in blocker_codes(case_response):
            fail(f"{label} was not rejected with {expected_blocker}: {case_response}")
    if any(
        path.exists()
        for path in [
            worktrees / "acceptance-unsafe-root",
            worktrees / "acceptance-unsafe-symlink",
            worktrees / "acceptance-unsafe-path",
            worktrees / "main",
        ]
    ):
        fail("unsafe/protected input created an artifact")
    print("PASS protected branch and unsafe path rejection")

    # 7. Workspace owner's normal Git workflow compatibility.
    note = target / "owner-note.txt"
    note.write_text("owner workflow note\n", encoding="utf-8")
    if git_stdout(target, "status", "--porcelain") != "?? owner-note.txt":
        fail("owner edit was not visible normally in created worktree")
    run_git(target, "add", "owner-note.txt")
    run_git(target, "commit", "-q", "-m", "owner workflow commit")
    if (
        git_stdout(target, "log", "-1", "--format=%s") != "owner workflow commit"
        or git_stdout(target, "branch", "--show-current") != branch
        or git_stdout(target, "status", "--porcelain") != ""
        or git_stdout(project, "rev-parse", "refs/heads/main")
        == git_stdout(target, "rev-parse", "HEAD")
        or git_stdout(project, "rev-parse", f"refs/heads/{existing_branch}") != existing_ref
        or git_stdout(existing_path, "rev-parse", "HEAD") != existing_tree
    ):
        fail("owner Git workflow compatibility or existing state preservation failed")
    print("PASS workspace owner Git workflow compatibility")


def create_fixture_root() -> tuple[Path, Path]:
    temp_parent = Path(tempfile.gettempdir()).resolve(strict=True)
    if temp_parent == Path("/") or not temp_parent.is_dir() or temp_parent.is_symlink():
        fail("temporary directory parent is unsafe")
    root = Path(tempfile.mkdtemp(prefix=FIXTURE_PREFIX, dir=str(temp_parent)))
    try:
        before = os.lstat(root)
        if (
            not stat.S_ISDIR(before.st_mode)
            or stat.S_ISLNK(before.st_mode)
            or before.st_uid != os.geteuid()
        ):
            fail("temporary fixture directory is not owner-only or is a symlink")
        os.chmod(root, 0o700)
        after = os.lstat(root)
        if (
            not stat.S_ISDIR(after.st_mode)
            or stat.S_ISLNK(after.st_mode)
            or after.st_uid != os.geteuid()
            or stat.S_IMODE(after.st_mode) != 0o700
        ):
            fail("temporary fixture directory failed owner-only 0700 validation")
        if root.parent.resolve(strict=True) != temp_parent:
            fail("temporary fixture directory escaped the temporary parent")
    except BaseException:
        cleanup_fixture(root, temp_parent, os.geteuid())
        raise
    return root, temp_parent


def cleanup_fixture(root: Path, temp_parent: Path, owner_uid: int) -> str | None:
    """Remove only the validated owner-owned 0700 fixture root created by this run."""
    try:
        st = os.lstat(root)
    except FileNotFoundError:
        return None
    except OSError as error:
        return f"cannot inspect fixture root for cleanup: {error}"
    if (
        not stat.S_ISDIR(st.st_mode)
        or stat.S_ISLNK(st.st_mode)
        or st.st_uid != owner_uid
        or st.st_uid != os.geteuid()
        or root == temp_parent
        or not root.name.startswith(FIXTURE_PREFIX)
    ):
        return f"refusing guarded cleanup of unexpected fixture path: {root}"
    try:
        if root.is_symlink() or root.parent.resolve(strict=True) != temp_parent:
            return f"refusing guarded cleanup outside temporary parent: {root}"
        shutil.rmtree(root)
    except OSError as error:
        return f"guarded fixture cleanup failed for {root}: {error}"
    return None


def main() -> int:
    parser = argparse.ArgumentParser(
        description=(
            "Run fixture-only acceptance for the reviewed release moto-workspace-operator "
            "using Python 3 and temporary Git repositories (no sudo/jq/Cargo/PATH lookup)."
        )
    )
    parser.add_argument(
        "--release-dir",
        default=None,
        help=(
            f"installed/current release directory containing bin/{OPERATOR_NAME}, release.json, "
            f"and SHA256SUMS (default: {DEFAULT_RELEASE_DIR})"
        ),
    )
    parser.add_argument(
        "--operator-bin",
        default=None,
        help=(
            f"explicit absolute binary path if not validating a release directory; "
            f"never resolved from PATH"
        ),
    )
    args = parser.parse_args()

    if os.geteuid() == 0 or os.getuid() != os.geteuid():
        fail("run as the existing non-root workspace owner; root, sudo, and setuid are refused")
    global GIT_BIN
    discovered_git = shutil.which("git")
    if not discovered_git or not Path(discovered_git).is_absolute():
        fail("git is required on the host as an absolute executable path")
    if not os.access(discovered_git, os.X_OK):
        fail("resolved git executable is not executable")
    GIT_BIN = discovered_git
    operator, source = verify_release_binary(args.release_dir, args.operator_bin)
    print(f"OPERATOR_BIN={operator}")
    print(f"OPERATOR_SOURCE={source}")
    print(f"GIT_BIN={GIT_BIN}")

    owner_uid = os.geteuid()
    root, temp_parent = create_fixture_root()
    exit_code = 0
    try:
        print(f"FIXTURE_ROOT={root}")
        run_acceptance(operator, root)
        print("ALL_NATIVE_ACCEPTANCE_CHECKS_PASSED")
        print("Fixture repositories were temporary and are removed on exit; no deployment or real workspace was used.")
    except SystemExit as error:
        exit_code = error.code if isinstance(error.code, int) else 1
        raise
    finally:
        cleanup_error = cleanup_fixture(root, temp_parent, owner_uid)
        if cleanup_error is not None:
            print(f"FAIL: {cleanup_error}", file=sys.stderr)
            if exit_code == 0:
                raise SystemExit(1)
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
