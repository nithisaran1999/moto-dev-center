//! Test-only temporary repository fixtures.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-discovery-fixture-{}-{}-{}",
            std::process::id(),
            id,
            label
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp fixture dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn init_repo_at(path: &Path) {
    fs::create_dir_all(path).expect("create repo dir");
    run_git(path, &["init", "-b", "main"]);
    run_git(path, &["config", "user.name", "Moto Test"]);
    run_git(path, &["config", "user.email", "moto-test@example.invalid"]);
    fs::write(path.join("README.md"), "base\n").expect("write fixture file");
    run_git(path, &["add", "README.md"]);
    run_git(path, &["commit", "-m", "initial"]);
}

pub fn run_git(path: &Path, args: &[&str]) {
    let status = git_command(path, args)
        .status()
        .expect("run git fixture command");
    assert!(
        status.success(),
        "git {:?} failed in {}",
        args,
        path.display()
    );
}

pub fn run_git_allow_failure(path: &Path, args: &[&str]) -> bool {
    git_command(path, args)
        .status()
        .expect("run git fixture command")
        .success()
}

fn git_command(path: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(path)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("HOME", path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

pub fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(path, contents).expect("write fixture file");
}

pub fn set_remote(path: &Path, name: &str, url: &str) {
    run_git(path, &["remote", "add", name, url]);
}

pub fn make_dirty(path: &Path) {
    write_file(&path.join("README.md"), "dirty\n");
    write_file(&path.join("untracked.txt"), "new\n");
}

pub fn make_staged(path: &Path) {
    write_file(&path.join("README.md"), "staged\n");
    run_git(path, &["add", "README.md"]);
}

pub fn detach_head(path: &Path) {
    run_git(path, &["checkout", "--detach", "HEAD"]);
}

pub fn make_conflict(path: &Path) {
    run_git(path, &["checkout", "-b", "other"]);
    write_file(&path.join("README.md"), "theirs\n");
    run_git(path, &["commit", "-am", "theirs"]);
    run_git(path, &["checkout", "main"]);
    write_file(&path.join("README.md"), "ours\n");
    run_git(path, &["commit", "-am", "ours"]);
    assert!(
        !run_git_allow_failure(path, &["merge", "other"]),
        "fixture merge should conflict"
    );
}

pub fn add_worktree(repo: &Path, worktree_path: &Path, branch: &str) {
    if let Some(parent) = worktree_path.parent() {
        fs::create_dir_all(parent).expect("create worktree parent");
    }
    run_git(
        repo,
        &[
            "worktree",
            "add",
            "-b",
            branch,
            worktree_path.to_str().expect("utf8 temp path"),
        ],
    );
}

/// Capture all paths and file contents under `root` for read-only assertions.
pub fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("read directory for snapshot")
            .map(|entry| entry.expect("read directory entry"))
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(base)
                .expect("snapshot path is under root")
                .to_path_buf();
            let metadata = fs::symlink_metadata(&path).expect("snapshot metadata");
            if metadata.file_type().is_symlink() {
                let target = fs::read_link(&path).expect("read symlink");
                out.insert(
                    relative,
                    format!("symlink:{}", target.display()).into_bytes(),
                );
            } else if metadata.is_dir() {
                out.insert(relative, b"<dir>".to_vec());
                visit(base, &path, out);
            } else {
                out.insert(relative, fs::read(&path).expect("read snapshot file"));
            }
        }
    }

    let mut snapshot = BTreeMap::new();
    visit(root, root, &mut snapshot);
    snapshot
}
