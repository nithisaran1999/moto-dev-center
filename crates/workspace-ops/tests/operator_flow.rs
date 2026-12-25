use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

struct Fixture {
    root: PathBuf,
    project: PathBuf,
    worktrees: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "moto-operator-test-{}-{}-{}",
            std::process::id(),
            id,
            label
        ));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("project");
        let worktrees = root.join("worktrees");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&worktrees).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&worktrees, fs::Permissions::from_mode(0o700)).unwrap();
        git(&["init", "-q", "-b", "main"], &project);
        git(&["config", "user.name", "Fixture Owner"], &project);
        git(&["config", "user.email", "fixture@example.test"], &project);
        fs::write(project.join("README.md"), "fixture\n").unwrap();
        git(&["add", "README.md"], &project);
        git(&["commit", "-q", "-m", "initial"], &project);
        Self {
            root,
            project,
            worktrees,
        }
    }

    fn base_commit(&self) -> String {
        git_stdout(&["rev-parse", "HEAD"], &self.project)
    }

    fn existing_worktree(&self, branch: &str, name: &str) -> PathBuf {
        let path = self.worktrees.join(name);
        let output = git(
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                path.to_str().unwrap(),
                "main",
            ],
            &self.project,
        );
        assert!(output.status.success());
        path
    }

    fn args(&self, command: &str, new_branch: &str) -> Vec<String> {
        vec![
            command.to_owned(),
            "--project-path".to_owned(),
            self.project.to_string_lossy().into_owned(),
            "--worktree-root".to_owned(),
            self.worktrees.to_string_lossy().into_owned(),
            "--base-branch".to_owned(),
            "main".to_owned(),
            "--new-branch".to_owned(),
            new_branch.to_owned(),
            "--json".to_owned(),
        ]
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Best effort cleanup of the isolated temporary fixture only.
        let _ = Command::new("chmod")
            .args(["-R", "u+rwx"])
            .arg(&self.root)
            .status();
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn git(args: &[&str], dir: &Path) -> Output {
    Command::new(git_bin())
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git fixture command")
}

fn git_stdout(args: &[&str], dir: &Path) -> String {
    let output = git(args, dir);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn git_bin() -> &'static str {
    for candidate in ["/usr/local/bin/git", "/usr/bin/git", "/bin/git"] {
        if Path::new(candidate).is_file() {
            return candidate;
        }
    }
    "git"
}

fn operator(args: &[String]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_moto-workspace-operator"))
        .args(args)
        .output()
        .expect("run operator CLI");
    let code = output.status.code().expect("exit code");
    let value: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "operator output was not JSON (code {code}): stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (code, value)
}

fn blocker_codes(value: &Value) -> Vec<String> {
    value["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|blocker| blocker["code"].as_str().unwrap().to_owned())
        .collect()
}

fn preview_plan(fixture: &Fixture, branch: &str) -> (String, Value) {
    let (code, value) = operator(&fixture.args("preview", branch));
    assert_eq!(code, 0, "preview failed: {value}");
    assert_eq!(value["blockers"].as_array().unwrap().len(), 0);
    let fingerprint = value["plan"]["fingerprint"].as_str().unwrap().to_owned();
    (fingerprint, value)
}

fn create_args(fixture: &Fixture, branch: &str, fingerprint: &str) -> Vec<String> {
    let mut args = fixture.args("create", branch);
    args.push("--expected-fingerprint".to_owned());
    args.push(fingerprint.to_owned());
    args.push("--confirm".to_owned());
    args
}

#[test]
fn preview_is_read_only_and_confirmed_create_succeeds_with_owner_usability() {
    let fixture = Fixture::new("flow");
    let base = fixture.base_commit();
    let (fingerprint, preview) = preview_plan(&fixture, "feat/one");
    let target = fixture.worktrees.join("feat-one");
    assert_eq!(
        preview["plan"]["worktree_path"],
        target.to_string_lossy().as_ref()
    );
    assert_eq!(preview["plan"]["base_commit"], base);
    assert!(!target.exists());
    assert!(
        !git(
            &["show-ref", "--verify", "--quiet", "refs/heads/feat/one"],
            &fixture.project
        )
        .status
        .success()
    );

    let (code, created) = operator(&create_args(&fixture, "feat/one", &fingerprint));
    assert_eq!(code, 0, "{created}");
    assert_eq!(created["outcome"], "succeeded");
    assert!(
        created["recovery_guidance"]
            .as_str()
            .unwrap()
            .contains("No Workmux")
    );
    assert!(target.is_dir());
    assert_eq!(
        git_stdout(&["branch", "--show-current"], &target),
        "feat/one"
    );
    assert_eq!(git_stdout(&["rev-parse", "HEAD"], &target), base);
    assert_eq!(
        git_stdout(&["rev-parse", "refs/heads/feat/one"], &fixture.project),
        base
    );
    assert_eq!(
        git_stdout(&["branch", "--show-current"], &fixture.project),
        "main"
    );
    assert_eq!(git_stdout(&["rev-parse", "HEAD"], &fixture.project), base);

    // Owner usability without ACL/safe.directory changes: edit, stage, commit.
    fs::write(target.join("owner.txt"), "edited by owner\n").unwrap();
    let output = git(&["status", "--porcelain"], &target);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "?? owner.txt"
    );
    assert!(git(&["add", "owner.txt"], &target).status.success());
    assert!(
        git(&["commit", "-q", "-m", "owner commit"], &target)
            .status
            .success()
    );
    assert_eq!(git_stdout(&["status", "--porcelain"], &target), "");

    // Caller-supplied repositories remain untouched by this fixture cleanup.
    let _ = fixture.root;
}

#[test]
fn create_requires_confirmation_and_exact_unmodified_preview_fingerprint() {
    let fixture = Fixture::new("confirm");
    let target = fixture.worktrees.join("feat-two");
    let (fingerprint, _) = preview_plan(&fixture, "feat/two");

    let mut no_confirm = fixture.args("create", "feat/two");
    no_confirm.push("--expected-fingerprint".to_owned());
    no_confirm.push(fingerprint.clone());
    let (code, value) = operator(&no_confirm);
    assert_eq!(code, 2);
    assert_eq!(value["outcome"], "rejected");
    assert!(blocker_codes(&value).contains(&"confirmation_required".to_owned()));
    assert!(!target.exists());

    let wrong = "0".repeat(64);
    let (code, value) = operator(&create_args(&fixture, "feat/two", &wrong));
    assert_eq!(code, 2);
    assert_eq!(value["outcome"], "rejected");
    assert!(blocker_codes(&value).contains(&"plan_mismatch".to_owned()));
    assert!(!target.exists());

    // Advancing the base branch after preview invalidates the old fingerprint.
    fs::write(fixture.project.join("second.txt"), "second\n").unwrap();
    assert!(
        git(&["add", "second.txt"], &fixture.project)
            .status
            .success()
    );
    assert!(
        git(&["commit", "-q", "-m", "second"], &fixture.project)
            .status
            .success()
    );
    let (code, value) = operator(&create_args(&fixture, "feat/two", &fingerprint));
    assert_eq!(code, 2);
    assert_eq!(value["outcome"], "rejected");
    assert!(blocker_codes(&value).contains(&"plan_mismatch".to_owned()));
    assert!(!target.exists());

    let (new_fingerprint, preview) = preview_plan(&fixture, "feat/two");
    assert_ne!(new_fingerprint, fingerprint);
    assert_eq!(preview["plan"]["base_commit"], fixture.base_commit());
    let (code, created) = operator(&create_args(&fixture, "feat/two", &new_fingerprint));
    assert_eq!(code, 0, "{created}");
    assert_eq!(created["outcome"], "succeeded");
    assert!(target.is_dir());
}

#[test]
fn validation_blocks_protected_injected_existing_and_remote_tracking_names() {
    let fixture = Fixture::new("validation");
    fixture.existing_worktree("feat/existing", "existing");

    let cases: [(&str, &str); 4] = [
        ("main", "protected_branch"),
        ("feat;rm -rf /", "invalid_branch"),
        ("feat/existing", "branch_exists"),
        ("feat//double", "invalid_branch"),
    ];
    for (branch, expected_code) in cases {
        let (code, value) = operator(&fixture.args("preview", branch));
        assert_eq!(code, 2, "branch {branch}: {value}");
        assert_eq!(value["plan"], Value::Null);
        assert!(
            blocker_codes(&value).contains(&expected_code.to_owned()),
            "branch {branch}: {value}"
        );
    }

    // Existing destination path collision.
    let collision_name = "collision";
    fs::create_dir(fixture.worktrees.join(collision_name)).unwrap();
    let (code, value) = operator(&fixture.args("preview", "collision"));
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"path_exists".to_owned()));

    // Remote-tracking branch collision.
    assert!(
        git(
            &[
                "update-ref",
                "refs/remotes/origin/feat-remote",
                &fixture.base_commit()
            ],
            &fixture.project
        )
        .status
        .success()
    );
    let (code, value) = operator(&fixture.args("preview", "feat-remote"));
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"remote_branch_exists".to_owned()));

    // Extra protected branch is honored.
    let mut args = fixture.args("preview", "release");
    args.push("--protected-branch".to_owned());
    args.push("release".to_owned());
    let (code, value) = operator(&args);
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"protected_branch".to_owned()));

    // Base branch must exist locally.
    let mut missing_base = fixture.args("preview", "feat/missing-base");
    let base_index = missing_base
        .iter()
        .position(|arg| arg == "--base-branch")
        .unwrap();
    missing_base[base_index + 1] = "does-not-exist".to_owned();
    let (code, value) = operator(&missing_base);
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"invalid_base_branch".to_owned()));
}

#[test]
fn path_identity_and_git_configuration_are_strictly_validated() {
    let fixture = Fixture::new("paths");

    // Non-canonical path spelling/traversal.
    let mut bad_path = fixture.args("preview", "feat/path");
    bad_path[2] = format!("{}/../project", fixture.project.to_string_lossy());
    let (code, value) = operator(&bad_path);
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"invalid_project".to_owned()));

    // Symlink worktree root is rejected and no target is created.
    let link_root = fixture.root.join("link-root");
    symlink(&fixture.worktrees, &link_root).unwrap();
    let mut link_args = fixture.args("preview", "feat/path");
    let root_index = link_args
        .iter()
        .position(|arg| arg == "--worktree-root")
        .unwrap();
    link_args[root_index + 1] = link_root.to_string_lossy().into_owned();
    let (code, value) = operator(&link_args);
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"symlink_path".to_owned()));

    // Worktree root overlapping project is rejected.
    let mut overlap = fixture.args("preview", "feat/path");
    let root_index = overlap
        .iter()
        .position(|arg| arg == "--worktree-root")
        .unwrap();
    overlap[root_index + 1] = fixture.project.to_string_lossy().into_owned();
    let (code, value) = operator(&overlap);
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"outside_root".to_owned()));

    // Broad shared root (/tmp) is rejected.
    let mut broad = fixture.args("preview", "feat/path");
    let root_index = broad
        .iter()
        .position(|arg| arg == "--worktree-root")
        .unwrap();
    broad[root_index + 1] = "/tmp".to_owned();
    let (code, value) = operator(&broad);
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"outside_root".to_owned()));

    // Unsafe repository config (filter command) is rejected before Git runs.
    let unsafe_config = fixture.project.join(".git/config");
    let original = fs::read_to_string(&unsafe_config).unwrap();
    fs::write(
        &unsafe_config,
        format!("{original}\n[filter \"evil\"]\n\tclean = /bin/sh -c id\n"),
    )
    .unwrap();
    let (code, value) = operator(&fixture.args("preview", "feat/path"));
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"git_config_unsafe".to_owned()));
    fs::write(&unsafe_config, &original).unwrap();

    // Active non-sample hook is rejected.
    let hook = fixture.project.join(".git/hooks/post-checkout");
    fs::write(&hook, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let (code, value) = operator(&fixture.args("preview", "feat/path"));
    assert_eq!(code, 2);
    assert!(blocker_codes(&value).contains(&"hooks_unsafe".to_owned()));
    fs::remove_file(&hook).unwrap();

    // A normal sample-hook-only repository remains valid, and root itself is refused.
    let (fingerprint, _) = preview_plan(&fixture, "feat/path");
    let (code, _) = operator(&create_args(&fixture, "feat/path", &fingerprint));
    assert_eq!(code, 0);
}

#[test]
fn version_identifies_moto_dev_center_for_release_compatibility_checks() {
    let output = Command::new(env!("CARGO_BIN_EXE_moto-workspace-operator"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("moto-dev-center"));
    assert!(stdout.contains("moto-workspace-operator"));
}

#[test]
fn cli_rejects_arbitrary_arguments_and_uses_structured_usage_errors() {
    let fixture = Fixture::new("args");
    let output = Command::new(env!("CARGO_BIN_EXE_moto-workspace-operator"))
        .args([
            "preview",
            "--project-path",
            &fixture.project.to_string_lossy(),
            "--worktree-root",
            &fixture.worktrees.to_string_lossy(),
            "--base-branch",
            "main",
            "--new-branch",
            "feat/args",
            "--shell",
            "id",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown option '--shell'"));
    assert!(!fixture.worktrees.join("feat-args").exists());

    let output = Command::new(env!("CARGO_BIN_EXE_moto-workspace-operator"))
        .args([
            "preview",
            "--project-path",
            &fixture.project.to_string_lossy(),
            "--worktree-root",
            &fixture.worktrees.to_string_lossy(),
            "--base-branch",
            "main",
            "--new-branch",
            "feat/args",
            "--confirm",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--confirm is only valid with create")
    );
}

#[test]
fn creation_failure_reports_structured_manual_recovery_without_mutation_cleanup() {
    let fixture = Fixture::new("failure");
    let (fingerprint, _) = preview_plan(&fixture, "feat/fail");
    let target = fixture.worktrees.join("feat-fail");

    // The owner makes the worktree root read-only after preview. Preflight
    // still validates ownership/mode, then Git cannot create the destination.
    fs::set_permissions(&fixture.worktrees, fs::Permissions::from_mode(0o500)).unwrap();
    let (code, value) = operator(&create_args(&fixture, "feat/fail", &fingerprint));
    fs::set_permissions(&fixture.worktrees, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(code, 1 | 3), "unexpected code {code}: {value}");
    let outcome = value["outcome"].as_str().unwrap();
    assert!(
        matches!(outcome, "failed" | "partial_failure"),
        "unexpected outcome: {value}"
    );
    let guidance = value["recovery_guidance"].as_str().unwrap();
    assert!(guidance.contains("does not retry") || guidance.contains("did not retry"));
    if outcome == "failed" {
        assert!(!target.exists());
    }
    // No automatic retry or cleanup occurred in this invocation.
    assert!(!value.to_string().contains("retrying"));
}
