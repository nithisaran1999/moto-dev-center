mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use moto_dev_center_collector::{
    DiscoveryLimits, OpenSpecCollectionConfig, ProjectDiscoveryConfig, collect_openspec_at,
    detect_current_environment,
};
use moto_dev_center_core::{OpenSpecChangeState, OpenSpecWorkspaceKind};
use support::{TempDir, add_worktree, detach_head, init_repo_at, write_file};

fn project_config(roots: Vec<PathBuf>) -> ProjectDiscoveryConfig {
    ProjectDiscoveryConfig::new(roots, Vec::new(), DiscoveryLimits::default())
}

fn openspec_config() -> OpenSpecCollectionConfig {
    OpenSpecCollectionConfig::default()
}

fn write_tasks(workspace: &Path, relative: &str, contents: &str) {
    write_file(&workspace.join(relative), contents);
}

fn canonical_string(path: &Path) -> String {
    std::fs::canonicalize(path)
        .expect("canonicalize fixture path")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn associates_main_linked_and_detached_worktree_changes_and_sorts() {
    let root = TempDir::new("openspec-association");
    let main = root.child("main");
    init_repo_at(&main);
    let linked = root.child("linked");
    add_worktree(&main, &linked, "feat-tracker");
    let detached = root.child("detached");
    add_worktree(&main, &detached, "feat-detached");
    detach_head(&detached);

    write_tasks(
        &main,
        "openspec/changes/main-change/tasks.md",
        "# Tasks\n- [x] one\n- [ ] two\n- [ ] three\n",
    );
    write_tasks(
        &linked,
        "openspec/changes/linked-change/tasks.md",
        "# Tasks\n- [x] one\n- [x] two\n",
    );
    write_tasks(
        &detached,
        "openspec/changes/detached-change/tasks.md",
        "# Tasks\n- [ ] one\n",
    );

    let now = 1_700_000_000_000_u64;
    let snapshot = collect_openspec_at(
        &openspec_config(),
        &project_config(vec![root.path().to_path_buf()]),
        now,
    )
    .expect("openspec collection succeeds");

    assert_eq!(snapshot.collected_at_unix_ms, now);
    assert_eq!(snapshot.environment, detect_current_environment());
    assert!(!snapshot.truncated);
    assert_eq!(snapshot.changes.len(), 3);

    let canonical_main = canonical_string(&main);
    let canonical_linked = canonical_string(&linked);
    let canonical_detached = canonical_string(&detached);

    let main_change = snapshot
        .changes
        .iter()
        .find(|change| change.name == "main-change")
        .expect("main change present");
    assert_eq!(main_change.state, OpenSpecChangeState::Implementation);
    assert_eq!(main_change.total_tasks, 3);
    assert_eq!(main_change.completed_tasks, 1);
    assert_eq!(main_change.progress_percent, 33);
    assert_eq!(main_change.workspace.project_name, "main");
    assert_eq!(main_change.workspace.project_path, canonical_main);
    assert_eq!(main_change.workspace.workspace_path, canonical_main);
    assert_eq!(
        main_change.workspace.workspace_kind,
        OpenSpecWorkspaceKind::MainWorktree
    );
    assert_eq!(main_change.workspace.branch.as_deref(), Some("main"));
    assert!(!main_change.workspace.detached_head);

    let linked_change = snapshot
        .changes
        .iter()
        .find(|change| change.name == "linked-change")
        .expect("linked change present");
    assert_eq!(linked_change.state, OpenSpecChangeState::TasksComplete);
    assert_eq!(linked_change.workspace.project_path, canonical_main);
    assert_eq!(linked_change.workspace.workspace_path, canonical_linked);
    assert_eq!(
        linked_change.workspace.workspace_kind,
        OpenSpecWorkspaceKind::LinkedWorktree
    );
    assert_eq!(
        linked_change.workspace.branch.as_deref(),
        Some("feat-tracker")
    );
    assert!(!linked_change.workspace.detached_head);

    let detached_change = snapshot
        .changes
        .iter()
        .find(|change| change.name == "detached-change")
        .expect("detached change present");
    assert_eq!(detached_change.workspace.workspace_path, canonical_detached);
    assert_eq!(
        detached_change.workspace.workspace_kind,
        OpenSpecWorkspaceKind::LinkedWorktree
    );
    assert_eq!(detached_change.workspace.branch, None);
    assert!(detached_change.workspace.detached_head);

    for pair in snapshot.changes.windows(2) {
        let left = &pair[0];
        let right = &pair[1];
        assert!(
            (
                &left.workspace.project_path,
                &left.workspace.workspace_path,
                &left.name
            ) <= (
                &right.workspace.project_path,
                &right.workspace.workspace_path,
                &right.name
            )
        );
    }
}

#[test]
fn deduplicates_identical_archived_changes_and_preserves_active_and_divergent_entries() {
    let root = TempDir::new("openspec-dedup");
    let main = root.child("main");
    init_repo_at(&main);
    let linked = root.child("linked");
    add_worktree(&main, &linked, "feat-dedup");

    let identical = "# Tasks\n- [x] one\n- [ ] two\n";
    for workspace in [&main, &linked] {
        write_tasks(
            workspace,
            "openspec/changes/archive/2026-01-01-old/tasks.md",
            identical,
        );
        write_tasks(
            workspace,
            "openspec/changes/shared-active/tasks.md",
            "# Tasks\n- [x] one\n- [ ] two\n",
        );
    }
    write_tasks(
        &main,
        "openspec/changes/archive/2026-01-02-diverge/tasks.md",
        "# Tasks\n- [x] one\n- [ ] two\n",
    );
    write_tasks(
        &linked,
        "openspec/changes/archive/2026-01-02-diverge/tasks.md",
        "# Tasks\n- [ ] one\n- [ ] two\n",
    );
    write_tasks(
        &linked,
        "openspec/changes/archive/2026-01-03-linked-only/tasks.md",
        "# Tasks\n- [x] one\n",
    );

    let snapshot = collect_openspec_at(
        &openspec_config(),
        &project_config(vec![root.path().to_path_buf()]),
        1_700_000_000_000,
    )
    .expect("openspec collection succeeds");

    assert_eq!(snapshot.changes.len(), 6);

    let canonical_main = canonical_string(&main);
    let canonical_linked = canonical_string(&linked);

    let identical_entries: Vec<_> = snapshot
        .changes
        .iter()
        .filter(|change| change.name == "2026-01-01-old")
        .collect();
    assert_eq!(identical_entries.len(), 1);
    assert_eq!(identical_entries[0].state, OpenSpecChangeState::Archived);
    assert_eq!(
        identical_entries[0].workspace.workspace_path,
        canonical_main
    );
    assert_eq!(
        identical_entries[0].workspace.workspace_kind,
        OpenSpecWorkspaceKind::MainWorktree
    );

    let divergent: Vec<_> = snapshot
        .changes
        .iter()
        .filter(|change| change.name == "2026-01-02-diverge")
        .collect();
    assert_eq!(divergent.len(), 2);
    assert!(divergent.iter().any(|change| {
        change.workspace.workspace_path == canonical_main && change.completed_tasks == 1
    }));
    assert!(divergent.iter().any(|change| {
        change.workspace.workspace_path == canonical_linked && change.completed_tasks == 0
    }));

    let linked_only: Vec<_> = snapshot
        .changes
        .iter()
        .filter(|change| change.name == "2026-01-03-linked-only")
        .collect();
    assert_eq!(linked_only.len(), 1);
    assert_eq!(linked_only[0].workspace.workspace_path, canonical_linked);
    assert_eq!(
        linked_only[0].workspace.workspace_kind,
        OpenSpecWorkspaceKind::LinkedWorktree
    );

    let active: Vec<_> = snapshot
        .changes
        .iter()
        .filter(|change| change.name == "shared-active")
        .collect();
    assert_eq!(active.len(), 2);
    assert!(
        active
            .iter()
            .any(|change| change.workspace.workspace_path == canonical_main)
    );
    assert!(
        active
            .iter()
            .any(|change| change.workspace.workspace_path == canonical_linked)
    );
    assert!(
        active
            .iter()
            .all(|change| change.state == OpenSpecChangeState::Implementation)
    );
}

#[test]
fn empty_workspaces_are_valid_and_bounds_trigger_truncation() {
    let empty = collect_openspec_at(
        &openspec_config(),
        &project_config(Vec::new()),
        1_700_000_000_000,
    )
    .expect("empty roots succeeds");
    assert!(empty.changes.is_empty());
    assert!(!empty.truncated);
    assert_eq!(empty.environment, detect_current_environment());

    let root = TempDir::new("openspec-bounds");
    let main = root.child("main");
    init_repo_at(&main);
    let linked = root.child("linked");
    add_worktree(&main, &linked, "feat-bounds");

    for name in ["a", "b"] {
        write_tasks(
            &main,
            &format!("openspec/changes/{name}/proposal.md"),
            "proposal\n",
        );
    }
    write_tasks(&linked, "openspec/changes/c/proposal.md", "proposal\n");

    let limited = collect_openspec_at(
        &OpenSpecCollectionConfig::new(2, 4096, Duration::from_secs(5)),
        &project_config(vec![root.path().to_path_buf()]),
        1_700_000_000_000,
    )
    .expect("bounded collection succeeds");
    assert!(limited.truncated);
    assert_eq!(limited.changes.len(), 2);
    assert_eq!(
        limited
            .changes
            .iter()
            .map(|change| change.name.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );

    let empty_repo_root = TempDir::new("openspec-no-changes");
    let repo = empty_repo_root.child("plain");
    init_repo_at(&repo);
    let plain = collect_openspec_at(
        &openspec_config(),
        &project_config(vec![empty_repo_root.path().to_path_buf()]),
        1_700_000_000_000,
    )
    .expect("workspace without openspec succeeds");
    assert!(plain.changes.is_empty());
    assert!(!plain.truncated);
}
