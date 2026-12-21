mod support;

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use moto_dev_center_collector::{DiscoveryLimits, ProjectDiscoveryConfig, collect_projects};
use moto_dev_center_core::{CollectionEnvironment, RemoteProvider};
use support::{
    TempDir, add_worktree, detach_head, init_repo_at, make_conflict, make_dirty, make_staged,
    run_git, set_remote, snapshot_tree, write_file,
};

fn config_for(roots: Vec<PathBuf>) -> ProjectDiscoveryConfig {
    ProjectDiscoveryConfig::new(roots, Vec::new(), DiscoveryLimits::default())
}

fn discover(roots: Vec<PathBuf>) -> moto_dev_center_core::ProjectDiscoverySnapshot {
    collect_projects(&config_for(roots)).expect("discovery succeeds")
}

#[test]
fn discovers_clean_dirty_detached_and_conflicted_projects() {
    let root = TempDir::new("states");
    let clean = root.child("clean");
    init_repo_at(&clean);

    let dirty = root.child("dirty");
    init_repo_at(&dirty);
    make_dirty(&dirty);

    let staged = root.child("staged");
    init_repo_at(&staged);
    make_staged(&staged);

    let detached = root.child("detached");
    init_repo_at(&detached);
    detach_head(&detached);

    let conflicted = root.child("conflicted");
    init_repo_at(&conflicted);
    make_conflict(&conflicted);

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert!(!snapshot.truncated);
    assert_eq!(snapshot.environment, CollectionEnvironment::Container);
    assert_eq!(snapshot.projects.len(), 5);

    let project = |path: &Path| {
        snapshot
            .projects
            .iter()
            .find(|project| project.path == path.to_string_lossy())
            .unwrap_or_else(|| panic!("project {} missing", path.display()))
    };

    let clean_project = project(&clean);
    assert_eq!(clean_project.name, "clean");
    assert_eq!(clean_project.branch.as_deref(), Some("main"));
    assert!(!clean_project.detached_head);
    assert_eq!(clean_project.head_commit.len(), 40);
    assert!(clean_project.working_tree.clean);
    assert!(!clean_project.working_tree.has_conflicts);
    assert_eq!(clean_project.remote.provider, RemoteProvider::Unknown);
    assert_eq!(clean_project.remote.sanitized_url, None);

    let dirty_project = project(&dirty);
    assert!(!dirty_project.working_tree.clean);
    assert!(dirty_project.working_tree.unstaged >= 1);
    assert_eq!(dirty_project.working_tree.untracked, 1);

    let staged_project = project(&staged);
    assert!(!staged_project.working_tree.clean);
    assert_eq!(staged_project.working_tree.staged, 1);
    assert_eq!(staged_project.working_tree.unstaged, 0);

    let detached_project = project(&detached);
    assert!(detached_project.detached_head);
    assert_eq!(detached_project.branch, None);
    assert_eq!(detached_project.head_commit.len(), 40);

    let conflicted_project = project(&conflicted);
    assert!(conflicted_project.working_tree.has_conflicts);
    assert!(conflicted_project.working_tree.conflicted >= 1);
    assert!(!conflicted_project.working_tree.clean);
}

#[test]
fn invalid_and_inaccessible_repositories_do_not_stop_discovery() {
    let root = TempDir::new("broken");
    let valid = root.child("valid");
    init_repo_at(&valid);
    let broken = root.child("broken");
    fs::create_dir_all(broken.join(".git")).expect("create broken git dir");
    write_file(&broken.join(".git/HEAD"), "not a valid head\n");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert_eq!(snapshot.projects.len(), 1);
    assert_eq!(snapshot.projects[0].path, valid.to_string_lossy());
}

#[test]
fn linked_worktrees_are_nested_and_deduplicated() {
    let root = TempDir::new("worktrees");
    let main = root.child("main");
    init_repo_at(&main);
    let worktree = root.child("linked");
    add_worktree(&main, &worktree, "feature");

    let snapshot = discover(vec![root.path().to_path_buf(), main.clone()]);
    assert_eq!(snapshot.projects.len(), 1);
    let project = &snapshot.projects[0];
    assert_eq!(project.path, main.to_string_lossy());
    assert_eq!(project.worktrees.len(), 1);
    let linked = &project.worktrees[0];
    assert_eq!(linked.path, worktree.to_string_lossy());
    assert_eq!(linked.branch.as_deref(), Some("feature"));
    assert!(linked.working_tree.clean);
}

#[test]
fn worktree_metadata_outside_roots_is_skipped() {
    let main_root = TempDir::new("main-outside");
    let main = main_root.child("main");
    init_repo_at(&main);
    let linked_root = TempDir::new("linked-root");
    let worktree = linked_root.child("linked");
    add_worktree(&main, &worktree, "feature");

    let snapshot = discover(vec![linked_root.path().to_path_buf()]);
    assert!(snapshot.projects.is_empty());
}

#[test]
fn symlinks_outside_roots_are_not_followed() {
    let outside = TempDir::new("outside");
    let outside_repo = outside.child("repo");
    init_repo_at(&outside_repo);
    let root = TempDir::new("symlink-root");
    symlink(&outside_repo, root.child("escape")).expect("create symlink");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert!(snapshot.projects.is_empty());
}

#[test]
fn missing_root_is_skipped() {
    let snapshot = discover(vec![PathBuf::from("/definitely/not/a/moto/project/root")]);
    assert!(snapshot.projects.is_empty());
    assert!(!snapshot.truncated);
}

#[test]
fn bounds_and_truncation_are_reported() {
    let root = TempDir::new("bounds");
    init_repo_at(&root.child("one"));
    init_repo_at(&root.child("two"));
    init_repo_at(&root.child("nested/three"));

    let config = ProjectDiscoveryConfig::new(
        vec![root.path().to_path_buf()],
        Vec::new(),
        DiscoveryLimits {
            max_depth: 4,
            max_entries: 100,
            max_projects: 1,
            timeout: Duration::from_secs(5),
        },
    );
    let snapshot = collect_projects(&config).expect("collects");
    assert_eq!(snapshot.projects.len(), 1);
    assert!(snapshot.truncated);

    let shallow = ProjectDiscoveryConfig::new(
        vec![root.path().to_path_buf()],
        Vec::new(),
        DiscoveryLimits {
            max_depth: 1,
            max_entries: 100,
            max_projects: 10,
            timeout: Duration::from_secs(5),
        },
    );
    let snapshot = collect_projects(&shallow).expect("collects");
    assert_eq!(snapshot.projects.len(), 2);
    assert!(snapshot.truncated);

    let expired = ProjectDiscoveryConfig::new(
        vec![root.path().to_path_buf()],
        Vec::new(),
        DiscoveryLimits {
            max_depth: 4,
            max_entries: 100,
            max_projects: 10,
            timeout: Duration::ZERO,
        },
    );
    let snapshot = collect_projects(&expired).expect("collects");
    assert!(snapshot.truncated);
}

#[test]
fn identifies_remote_providers_and_sanitizes_credentials() {
    let root = TempDir::new("remotes");
    let github = root.child("github");
    init_repo_at(&github);
    set_remote(
        &github,
        "origin",
        "https://user:secret-token@github.com/example/repo.git?token=abc#frag",
    );

    let gitlab = root.child("gitlab");
    init_repo_at(&gitlab);
    set_remote(&gitlab, "origin", "git@gitlab.com:group/repo.git");

    let self_hosted = root.child("self-hosted");
    init_repo_at(&self_hosted);
    set_remote(
        &self_hosted,
        "origin",
        "ssh://token@gitlab.internal:8443/team/repo.git",
    );

    let other = root.child("other");
    init_repo_at(&other);
    set_remote(&other, "origin", "https://example.org/team/repo.git");

    let local = root.child("local");
    init_repo_at(&local);
    set_remote(&local, "origin", "/srv/git/local.git");

    let config = ProjectDiscoveryConfig::new(
        vec![root.path().to_path_buf()],
        vec!["gitlab.internal:8443".to_owned()],
        DiscoveryLimits::default(),
    );
    let snapshot = collect_projects(&config).expect("collects");
    assert_eq!(snapshot.projects.len(), 5);
    let project = |name: &str| {
        snapshot
            .projects
            .iter()
            .find(|project| project.name == name)
            .unwrap()
    };

    let github_project = project("github");
    assert_eq!(github_project.remote.provider, RemoteProvider::Github);
    assert_eq!(
        github_project.remote.sanitized_url.as_deref(),
        Some("github.com/example/repo")
    );
    assert!(
        !serde_json::to_string(&github_project.remote)
            .unwrap()
            .contains("secret")
    );
    assert!(
        !serde_json::to_string(&github_project.remote)
            .unwrap()
            .contains("token")
    );

    assert_eq!(project("gitlab").remote.provider, RemoteProvider::Gitlab);
    assert_eq!(
        project("gitlab").remote.sanitized_url.as_deref(),
        Some("gitlab.com/group/repo")
    );
    assert_eq!(
        project("self-hosted").remote.provider,
        RemoteProvider::Gitlab
    );
    assert_eq!(
        project("self-hosted").remote.sanitized_url.as_deref(),
        Some("gitlab.internal:8443/team/repo")
    );
    assert_eq!(project("other").remote.provider, RemoteProvider::Other);
    assert_eq!(project("local").remote.provider, RemoteProvider::Unknown);
    assert_eq!(project("local").remote.sanitized_url, None);
}

#[test]
fn inspection_is_read_only_and_does_not_run_configured_helpers() {
    let root = TempDir::new("read-only");
    let repo = root.child("repo");
    init_repo_at(&repo);
    make_dirty(&repo);
    let marker = root.child("helper-ran");
    let command = format!(
        "sh -c 'touch {}'",
        marker.to_string_lossy().replace('\'', "'\\''")
    );
    run_git(&repo, &["config", "filter.evil.process", &command]);
    run_git(&repo, &["config", "filter.evil.clean", &command]);
    write_file(&repo.join(".gitattributes"), "*.md filter=evil\n");
    run_git(&repo, &["add", ".gitattributes"]);
    run_git(&repo, &["commit", "-m", "add attributes"]);

    let index_path = repo.join(".git/index");
    let config_path = repo.join(".git/config");
    let head_path = repo.join(".git/HEAD");
    let readme_path = repo.join("README.md");
    let index_before = fs::read(&index_path).expect("read index");
    let config_before = fs::read(&config_path).expect("read config");
    let head_before = fs::read(&head_path).expect("read HEAD");
    let readme_before = fs::read(&readme_path).expect("read README");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert_eq!(snapshot.projects.len(), 1);
    assert!(!marker.exists(), "external filter helper must not run");
    assert_eq!(fs::read(&index_path).unwrap(), index_before);
    assert_eq!(fs::read(&config_path).unwrap(), config_before);
    assert_eq!(fs::read(&head_path).unwrap(), head_before);
    assert_eq!(fs::read(&readme_path).unwrap(), readme_before);
}

#[test]
fn duplicate_directories_are_reported_once() {
    let root = TempDir::new("duplicates");
    let repo = root.child("repo");
    init_repo_at(&repo);

    let snapshot = discover(vec![
        root.path().to_path_buf(),
        repo.clone(),
        root.path().to_path_buf(),
    ]);
    assert_eq!(snapshot.projects.len(), 1);
    let paths: HashSet<_> = snapshot.projects.iter().map(|p| p.path.clone()).collect();
    assert_eq!(paths.len(), 1);
}

#[test]
fn empty_directories_and_ignored_files_do_not_count_as_untracked() {
    let root = TempDir::new("ignore-and-empty");
    let repo = root.child("repo");
    init_repo_at(&repo);
    write_file(&repo.join(".gitignore"), "ignored.txt\nignored-dir/\n");
    run_git(&repo, &["add", ".gitignore"]);
    run_git(&repo, &["commit", "-m", "ignore rules"]);
    write_file(&repo.join(".git/info/exclude"), "info-excluded.txt\n");

    write_file(&repo.join("ignored.txt"), "ignored\n");
    write_file(&repo.join("ignored-dir/nested.txt"), "ignored\n");
    write_file(&repo.join("info-excluded.txt"), "ignored\n");
    fs::create_dir_all(repo.join("empty")).expect("create empty dir");
    fs::create_dir_all(repo.join("nested/empty")).expect("create nested empty dir");

    write_file(&repo.join("one.txt"), "one\n");
    write_file(&repo.join("dir/two.txt"), "two\n");
    write_file(&repo.join("dir/sub/three.txt"), "three\n");

    let clean = root.child("clean");
    init_repo_at(&clean);
    write_file(&clean.join(".git/info/exclude"), "ignored.txt\n");
    write_file(&clean.join("ignored.txt"), "ignored\n");
    fs::create_dir_all(clean.join("empty")).expect("create clean empty dir");
    fs::create_dir_all(clean.join("nested/empty")).expect("create clean nested empty dir");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert_eq!(snapshot.projects.len(), 2);
    let project = |name: &str| {
        snapshot
            .projects
            .iter()
            .find(|project| project.name == name)
            .unwrap_or_else(|| panic!("project {name} missing"))
    };

    let repo_project = project("repo");
    assert!(!repo_project.working_tree.clean);
    assert_eq!(repo_project.working_tree.untracked, 3);
    assert_eq!(repo_project.working_tree.staged, 0);
    assert_eq!(repo_project.working_tree.unstaged, 0);

    let clean_project = project("clean");
    assert!(clean_project.working_tree.clean);
    assert_eq!(clean_project.working_tree.untracked, 0);
}

#[test]
fn linked_worktree_status_is_independent_and_counts_untracked_files() {
    let root = TempDir::new("worktree-status");
    let main = root.child("main");
    init_repo_at(&main);
    write_file(&main.join(".gitignore"), "ignored/\nignored.txt\n");
    run_git(&main, &["add", ".gitignore"]);
    run_git(&main, &["commit", "-m", "ignore rules"]);
    let linked = root.child("linked");
    add_worktree(&main, &linked, "feature");

    fs::create_dir_all(main.join("empty")).expect("create main empty dir");
    write_file(&main.join("ignored.txt"), "ignored\n");

    write_file(&linked.join("one.txt"), "one\n");
    write_file(&linked.join("dir/two.txt"), "two\n");
    write_file(&linked.join("ignored.txt"), "ignored\n");
    write_file(&linked.join("ignored/nested.txt"), "ignored\n");
    fs::create_dir_all(linked.join("empty")).expect("create linked empty dir");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert_eq!(snapshot.projects.len(), 1);
    let project = &snapshot.projects[0];
    assert_eq!(project.path, main.to_string_lossy());
    assert!(project.working_tree.clean);
    assert_eq!(project.working_tree.untracked, 0);
    assert_eq!(project.worktrees.len(), 1);
    let worktree = &project.worktrees[0];
    assert_eq!(worktree.path, linked.to_string_lossy());
    assert!(!worktree.working_tree.clean);
    assert_eq!(worktree.working_tree.untracked, 2);
}

#[test]
fn inspection_does_not_modify_repository_tree_or_create_fetch_head() {
    let root = TempDir::new("read-only-tree");
    let repo = root.child("repo");
    init_repo_at(&repo);
    make_dirty(&repo);
    fs::create_dir_all(repo.join("empty")).expect("create empty dir");
    write_file(&repo.join(".git/FETCH_HEAD"), "fetch metadata\n");

    let before = snapshot_tree(root.path());
    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert_eq!(snapshot.projects.len(), 1);
    let after = snapshot_tree(root.path());

    assert_eq!(
        after, before,
        "collector inspection must not change the repository tree"
    );
    assert!(
        !repo.join("FETCH_HEAD").exists(),
        "collector must not create a FETCH_HEAD in the worktree root"
    );
    assert_eq!(
        fs::read(repo.join(".git/FETCH_HEAD")).expect("existing git metadata remains"),
        b"fetch metadata\n"
    );
}

#[test]
fn existing_worktree_fetch_head_is_counted_and_preserved() {
    let root = TempDir::new("fetch-head");
    let repo = root.child("repo");
    init_repo_at(&repo);
    write_file(&repo.join("FETCH_HEAD"), "existing artifact\n");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert_eq!(snapshot.projects.len(), 1);
    let project = &snapshot.projects[0];
    assert!(!project.working_tree.clean);
    assert_eq!(project.working_tree.untracked, 1);
    assert_eq!(
        fs::read(repo.join("FETCH_HEAD")).expect("FETCH_HEAD is preserved"),
        b"existing artifact\n"
    );
}

fn find_project<'a>(
    snapshot: &'a moto_dev_center_core::ProjectDiscoverySnapshot,
    path: &Path,
) -> &'a moto_dev_center_core::DiscoveredProject {
    snapshot
        .projects
        .iter()
        .find(|project| project.path == path.to_string_lossy())
        .unwrap_or_else(|| panic!("project {} missing", path.display()))
}

fn find_worktree<'a>(
    project: &'a moto_dev_center_core::DiscoveredProject,
    path: &Path,
) -> &'a moto_dev_center_core::ProjectWorktree {
    project
        .worktrees
        .iter()
        .find(|worktree| worktree.path == path.to_string_lossy())
        .unwrap_or_else(|| panic!("worktree {} missing", path.display()))
}

fn commit_file(path: &Path, name: &str, contents: &str, message: &str) {
    write_file(&path.join(name), contents);
    run_git(path, &["add", name]);
    run_git(path, &["commit", "-m", message]);
}

#[test]
fn worktree_lifecycle_reports_merge_unpushed_dirty_detached_and_squash_states() {
    let root = TempDir::new("lifecycle-states");
    let main = root.child("main");
    init_repo_at(&main);
    set_remote(&main, "origin", "https://example.org/example/repo.git");

    let merged = root.child("merged");
    add_worktree(&main, &merged, "merged-branch");
    commit_file(&merged, "merged.txt", "merged\n", "merged feature");
    run_git(&main, &["merge", "merged-branch"]);

    let unmerged = root.child("unmerged");
    add_worktree(&main, &unmerged, "unmerged-branch");
    commit_file(&unmerged, "unmerged.txt", "unmerged\n", "unmerged feature");

    let unpushed = root.child("unpushed");
    add_worktree(&main, &unpushed, "unpushed-branch");
    run_git(
        &main,
        &[
            "update-ref",
            "refs/remotes/origin/unpushed-branch",
            &git_rev(&main, "HEAD"),
        ],
    );
    run_git(
        &unpushed,
        &["config", "branch.unpushed-branch.remote", "origin"],
    );
    run_git(
        &unpushed,
        &[
            "config",
            "branch.unpushed-branch.merge",
            "refs/heads/unpushed-branch",
        ],
    );
    commit_file(&unpushed, "unpushed.txt", "unpushed\n", "unpushed feature");

    let dirty = root.child("dirty");
    add_worktree(&main, &dirty, "dirty-branch");
    commit_file(&dirty, "dirty-base.txt", "base\n", "dirty base");
    make_dirty(&dirty);

    let detached = root.child("detached");
    add_worktree(&main, &detached, "detached-branch");
    commit_file(&detached, "detached.txt", "detached\n", "detached feature");
    detach_head(&detached);

    let squash = root.child("squash");
    add_worktree(&main, &squash, "squash-branch");
    commit_file(&squash, "squash.txt", "squash\n", "squash feature");
    run_git(&main, &["merge", "--squash", "squash-branch"]);
    run_git(&main, &["commit", "-m", "squash merge"]);

    let snapshot = discover(vec![root.path().to_path_buf()]);
    let project = find_project(&snapshot, &main);

    let merged_tree = find_worktree(project, &merged);
    let merged_lifecycle = merged_tree.lifecycle.as_ref().expect("lifecycle");
    assert_eq!(merged_lifecycle.integration_branch.as_deref(), Some("main"));
    assert_eq!(
        merged_lifecycle.integration_branch_source,
        moto_dev_center_core::IntegrationBranchSource::MainWorktreeBranch
    );
    assert_eq!(
        merged_lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Merged
    );
    assert_eq!(
        merged_lifecycle.unpushed_state,
        moto_dev_center_core::WorktreeUnpushedState::Unknown
    );
    assert!(merged_lifecycle.unpushed_reason.is_some());
    assert!(merged_lifecycle.validate().is_ok());

    let unmerged_lifecycle = find_worktree(project, &unmerged)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        unmerged_lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Unmerged
    );

    let unpushed_lifecycle = find_worktree(project, &unpushed)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        unpushed_lifecycle.unpushed_state,
        moto_dev_center_core::WorktreeUnpushedState::Some
    );
    assert_eq!(unpushed_lifecycle.unpushed_commits, Some(1));
    assert_eq!(
        unpushed_lifecycle.upstream_ref.as_deref(),
        Some("refs/remotes/origin/unpushed-branch")
    );

    let dirty_tree = find_worktree(project, &dirty);
    assert!(!dirty_tree.working_tree.clean);
    assert!(dirty_tree.working_tree.untracked >= 1);

    let detached_tree = find_worktree(project, &detached);
    assert!(detached_tree.detached_head);
    let detached_lifecycle = detached_tree.lifecycle.as_ref().expect("lifecycle");
    assert_eq!(
        detached_lifecycle.unpushed_state,
        moto_dev_center_core::WorktreeUnpushedState::Unknown
    );
    assert!(detached_lifecycle.unpushed_reason.is_some());

    let squash_lifecycle = find_worktree(project, &squash)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        squash_lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Unmerged
    );
    assert!(
        squash_lifecycle
            .merge_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("squash"))
    );
}

fn git_rev(path: &Path, spec: &str) -> String {
    let output = std::process::Command::new("git")
        .current_dir(path)
        .args(["rev-parse", spec])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("run git rev-parse");
    assert!(output.status.success(), "git rev-parse {spec} failed");
    String::from_utf8(output.stdout)
        .expect("utf8 rev")
        .trim()
        .to_owned()
}

#[test]
fn worktree_lifecycle_uses_project_specific_integration_branch_and_override() {
    let root = TempDir::new("lifecycle-integration");
    let main = root.child("main");
    init_repo_at(&main);
    run_git(&main, &["branch", "develop"]);
    commit_file(
        &main,
        ".workmux.yaml",
        "base_branch: develop\n",
        "add workmux config",
    );
    let feature = root.child("feature");
    fs::create_dir_all(feature.parent().unwrap()).unwrap();
    run_git(
        &main,
        &[
            "worktree",
            "add",
            "-b",
            "feature",
            feature.to_str().unwrap(),
            "develop",
        ],
    );
    commit_file(&feature, "feature.txt", "feature\n", "feature commit");
    run_git(&main, &["checkout", "develop"]);
    run_git(&main, &["merge", "feature"]);
    run_git(&main, &["checkout", "main"]);

    let snapshot = discover(vec![root.path().to_path_buf()]);
    let project = find_project(&snapshot, &main);
    let lifecycle = find_worktree(project, &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(lifecycle.integration_branch.as_deref(), Some("develop"));
    assert_eq!(
        lifecycle.integration_branch_source,
        moto_dev_center_core::IntegrationBranchSource::WorkmuxBaseBranch
    );
    assert_eq!(
        lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Merged
    );

    let override_config = ProjectDiscoveryConfig::new(
        vec![root.path().to_path_buf()],
        Vec::new(),
        DiscoveryLimits::default(),
    )
    .with_integration_branches(vec![moto_dev_center_collector::IntegrationBranchOverride {
        project_path: main.clone(),
        branch: "main".to_owned(),
    }]);
    let overridden = collect_projects(&override_config).expect("collects");
    let overridden_project = find_project(&overridden, &main);
    let overridden_lifecycle = find_worktree(overridden_project, &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        overridden_lifecycle.integration_branch.as_deref(),
        Some("main")
    );
    assert_eq!(
        overridden_lifecycle.integration_branch_source,
        moto_dev_center_core::IntegrationBranchSource::ExplicitOverride
    );
    assert_eq!(
        overridden_lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Unmerged
    );
}

#[test]
fn worktree_lifecycle_handles_origin_head_symlink_workmux_and_missing_refs_conservatively() {
    let root = TempDir::new("lifecycle-fallback");
    let main = root.child("main");
    init_repo_at(&main);
    run_git(&main, &["branch", "develop"]);
    run_git(
        &main,
        &[
            "update-ref",
            "refs/remotes/origin/develop",
            &git_rev(&main, "HEAD"),
        ],
    );
    run_git(
        &main,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/develop",
        ],
    );
    let feature = root.child("feature");
    add_worktree(&main, &feature, "feature");
    commit_file(&feature, "feature.txt", "feature\n", "feature commit");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    let lifecycle = find_worktree(find_project(&snapshot, &main), &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(lifecycle.integration_branch.as_deref(), Some("develop"));
    assert_eq!(
        lifecycle.integration_branch_source,
        moto_dev_center_core::IntegrationBranchSource::OriginHead
    );
    assert_eq!(
        lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Unmerged
    );

    let outside = root.child("outside.yaml");
    write_file(&outside, "base_branch: develop\n");
    run_git(&main, &["branch", "-D", "develop"]);
    fs::remove_file(main.join(".git/refs/remotes/origin/HEAD")).expect("remove origin HEAD");
    symlink(&outside, main.join(".workmux.yaml")).expect("symlink workmux");
    let snapshot = discover(vec![root.path().to_path_buf()]);
    let lifecycle = find_worktree(find_project(&snapshot, &main), &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        lifecycle.integration_branch_source,
        moto_dev_center_core::IntegrationBranchSource::MainWorktreeBranch
    );
    assert_eq!(lifecycle.integration_branch.as_deref(), Some("main"));

    let config = ProjectDiscoveryConfig::new(
        vec![root.path().to_path_buf()],
        Vec::new(),
        DiscoveryLimits::default(),
    )
    .with_integration_branches(vec![moto_dev_center_collector::IntegrationBranchOverride {
        project_path: main.clone(),
        branch: "missing-integration".to_owned(),
    }]);
    let missing = collect_projects(&config).expect("collects");
    let lifecycle = find_worktree(find_project(&missing, &main), &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        lifecycle.integration_branch.as_deref(),
        Some("missing-integration")
    );
    assert_eq!(
        lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Unknown
    );
    assert!(
        lifecycle
            .merge_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("not found"))
    );
}

#[test]
fn worktree_lifecycle_reports_shallow_history_unknown_and_preserves_refs() {
    let root = TempDir::new("lifecycle-shallow");
    let main = root.child("main");
    init_repo_at(&main);
    let feature = root.child("feature");
    add_worktree(&main, &feature, "feature");
    commit_file(&feature, "feature.txt", "feature\n", "feature commit");
    commit_file(&main, "main.txt", "main\n", "main commit");
    fs::write(
        main.join(".git/shallow"),
        format!("{}\n", git_rev(&main, "HEAD")),
    )
    .unwrap();

    let before = snapshot_tree(root.path());
    let snapshot = discover(vec![root.path().to_path_buf()]);
    let after = snapshot_tree(root.path());
    assert_eq!(
        after, before,
        "lifecycle inspection must not mutate repository metadata"
    );
    let lifecycle = find_worktree(find_project(&snapshot, &main), &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        lifecycle.merge_state,
        moto_dev_center_core::WorktreeMergeState::Unknown
    );
    assert_eq!(
        lifecycle.unpushed_state,
        moto_dev_center_core::WorktreeUnpushedState::Unknown
    );
    assert!(
        lifecycle
            .merge_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("shallow"))
    );
}

#[test]
fn worktree_lifecycle_handles_malformed_and_oversized_workmux_configuration() {
    let root = TempDir::new("lifecycle-workmux-safety");
    let main = root.child("main");
    init_repo_at(&main);
    run_git(&main, &["branch", "develop"]);
    let feature = root.child("feature");
    add_worktree(&main, &feature, "feature");

    for contents in [
        "base_branch: 'not a valid branch'\n",
        "base_branch: develop\nbase_branch: main\n",
        &format!("# {}\nbase_branch: develop\n", "x".repeat(20_000)),
    ] {
        write_file(&main.join(".workmux.yaml"), contents);
        let snapshot = discover(vec![root.path().to_path_buf()]);
        let lifecycle = find_worktree(find_project(&snapshot, &main), &feature)
            .lifecycle
            .as_ref()
            .expect("lifecycle");
        assert_eq!(
            lifecycle.integration_branch_source,
            moto_dev_center_core::IntegrationBranchSource::MainWorktreeBranch
        );
        assert_eq!(lifecycle.integration_branch.as_deref(), Some("main"));
    }

    write_file(&main.join(".workmux.yaml"), "base_branch: develop\n");
    let snapshot = discover(vec![root.path().to_path_buf()]);
    let lifecycle = find_worktree(find_project(&snapshot, &main), &feature)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(lifecycle.integration_branch.as_deref(), Some("develop"));
}

#[test]
fn linked_worktree_lifecycle_preserves_conflicts_and_upstream_states() {
    let root = TempDir::new("lifecycle-conflict-upstream");
    let main = root.child("main");
    init_repo_at(&main);
    set_remote(&main, "origin", "https://example.org/example/repo.git");
    let feature = root.child("feature");
    add_worktree(&main, &feature, "feature");
    run_git(&feature, &["checkout", "-b", "other"]);
    write_file(&feature.join("README.md"), "theirs\n");
    run_git(&feature, &["commit", "-am", "theirs"]);
    run_git(&feature, &["checkout", "feature"]);
    write_file(&feature.join("README.md"), "ours\n");
    run_git(&feature, &["commit", "-am", "ours"]);
    assert!(!support::run_git_allow_failure(
        &feature,
        &["merge", "other"]
    ));

    let pushed = root.child("pushed");
    add_worktree(&main, &pushed, "pushed");
    run_git(
        &main,
        &[
            "update-ref",
            "refs/remotes/origin/pushed",
            &git_rev(&pushed, "HEAD"),
        ],
    );
    run_git(&pushed, &["config", "branch.pushed.remote", "origin"]);
    run_git(
        &pushed,
        &["config", "branch.pushed.merge", "refs/heads/pushed"],
    );

    let snapshot = discover(vec![root.path().to_path_buf()]);
    let project = find_project(&snapshot, &main);
    let conflicted = find_worktree(project, &feature);
    assert!(conflicted.working_tree.has_conflicts);
    assert!(conflicted.working_tree.conflicted > 0);
    assert!(!conflicted.working_tree.clean);
    let pushed_lifecycle = find_worktree(project, &pushed)
        .lifecycle
        .as_ref()
        .expect("lifecycle");
    assert_eq!(
        pushed_lifecycle.unpushed_state,
        moto_dev_center_core::WorktreeUnpushedState::None
    );
    assert_eq!(pushed_lifecycle.unpushed_commits, None);
}

#[test]
fn one_broken_linked_worktree_does_not_hide_other_worktrees() {
    let root = TempDir::new("lifecycle-worktree-isolation");
    let main = root.child("main");
    init_repo_at(&main);
    let good = root.child("good");
    let broken = root.child("broken");
    add_worktree(&main, &good, "good");
    add_worktree(&main, &broken, "broken");
    let pointer = fs::read_to_string(broken.join(".git")).expect("read gitdir pointer");
    let gitdir = pointer
        .trim()
        .strip_prefix("gitdir:")
        .expect("gitdir prefix")
        .trim();
    fs::write(Path::new(gitdir).join("HEAD"), "not a valid head\n").expect("break HEAD");

    let snapshot = discover(vec![root.path().to_path_buf()]);
    assert!(snapshot.truncated);
    let project = find_project(&snapshot, &main);
    assert_eq!(project.worktrees.len(), 1);
    assert_eq!(project.worktrees[0].path, good.to_string_lossy());
    assert!(project.worktrees[0].lifecycle.is_some());
}
