mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use moto_dev_center_collector::{
    AgentMonitoringConfig, DiscoveryLimits, ProjectDiscoveryConfig, collect_agents_at,
};
use moto_dev_center_core::{
    AgentIntegrationKind, AgentIntegrationStatus, AgentState, AgentWorkspaceMatch,
    CollectionEnvironment,
};
use serde_json::json;
use support::{TempDir, add_worktree, detach_head, init_repo_at, snapshot_tree};

fn project_config(roots: Vec<PathBuf>) -> ProjectDiscoveryConfig {
    ProjectDiscoveryConfig::new(roots, Vec::new(), DiscoveryLimits::default())
}

fn restricted_dir(label: &str) -> (TempDir, PathBuf) {
    let root = TempDir::new(label);
    let dir = root.child("status");
    fs::create_dir_all(&dir).expect("create status dir");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("restrict status dir");
    (root, dir)
}

fn config_for(dir: &Path) -> AgentMonitoringConfig {
    AgentMonitoringConfig::new(
        Some(dir.to_path_buf()),
        Duration::from_secs(30),
        Duration::from_secs(3600),
        200,
        4096,
        Duration::from_millis(250),
    )
}

#[allow(clippy::too_many_arguments)]
fn write_record(
    dir: &Path,
    file_name: &str,
    agent_type: &str,
    session_id: &str,
    workspace_path: &str,
    state: &str,
    status_ms: u64,
    heartbeat_ms: u64,
) {
    let record = json!({
        "schema_version": 1,
        "agent_type": agent_type,
        "session_id": session_id,
        "workspace_path": workspace_path,
        "state": state,
        "status_updated_at_unix_ms": status_ms,
        "heartbeat_unix_ms": heartbeat_ms,
    });
    fs::write(dir.join(file_name), record.to_string()).expect("write record");
}

fn canonical(path: &Path) -> String {
    fs::canonicalize(path)
        .expect("canonicalize fixture path")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn disabled_default_and_unavailable_integrations_are_truthful() {
    let now = 1_700_000_000_000_u64;
    let projects = project_config(Vec::new());
    let disabled = collect_agents_at(&AgentMonitoringConfig::default(), &projects, now)
        .expect("disabled collection succeeds");
    assert_eq!(disabled.environment, CollectionEnvironment::Container);
    assert!(disabled.agents.is_empty());
    assert!(!disabled.truncated);
    assert_eq!(
        disabled.integrations[0].kind,
        AgentIntegrationKind::PiProjectStatusBridge
    );
    assert_eq!(
        disabled.integrations[0].status,
        AgentIntegrationStatus::Disabled
    );
    assert_eq!(
        disabled.integrations[1].kind,
        AgentIntegrationKind::WorkmuxNativeStatus
    );
    assert_eq!(
        disabled.integrations[1].status,
        AgentIntegrationStatus::Unsupported
    );

    let missing_root = TempDir::new("missing-agent-dir");
    let missing = config_for(&missing_root.child("not-there"));
    let snapshot = collect_agents_at(&missing, &projects, now).expect("missing dir is unavailable");
    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Unavailable
    );
    assert!(snapshot.agents.is_empty());

    let insecure_root = TempDir::new("insecure-agent-dir");
    let insecure = insecure_root.child("status");
    fs::create_dir_all(&insecure).expect("create insecure dir");
    fs::set_permissions(&insecure, fs::Permissions::from_mode(0o755)).expect("set insecure mode");
    let snapshot = collect_agents_at(&config_for(&insecure), &projects, now)
        .expect("insecure dir unavailable");
    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Unavailable
    );

    let (link_root, real_dir) = restricted_dir("real-agent-dir");
    let link_path = link_root.child("linked-status");
    symlink(&real_dir, &link_path).expect("create symlink dir");
    let snapshot = collect_agents_at(&config_for(&link_path), &projects, now)
        .expect("symlink dir unavailable");
    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Unavailable
    );
}

#[test]
fn derives_all_states_staleness_boundaries_and_retention() {
    let (status_root, status_dir) = restricted_dir("states");
    let now = 1_700_000_000_000_u64;
    let workspace = "/tmp/unmatched-workspace";

    write_record(
        &status_dir,
        "working.json",
        "pi",
        "s-working",
        workspace,
        "working",
        now - 10_000,
        now - 10_000,
    );
    write_record(
        &status_dir,
        "idle-boundary.json",
        "pi",
        "s-idle-boundary",
        workspace,
        "idle",
        now - 30_000,
        now - 30_000,
    );
    write_record(
        &status_dir,
        "waiting-stale.json",
        "pi",
        "s-waiting-stale",
        workspace,
        "waiting",
        now - 40_000,
        now - 31_000,
    );
    write_record(
        &status_dir,
        "completed.json",
        "pi",
        "s-completed",
        workspace,
        "completed",
        now - 100_000,
        now - 100_000,
    );
    write_record(
        &status_dir,
        "error.json",
        "pi",
        "s-error",
        workspace,
        "error",
        now - 120_000,
        now - 120_000,
    );
    write_record(
        &status_dir,
        "unknown.json",
        "pi",
        "s-unknown",
        workspace,
        "unknown",
        now - 10_000,
        now - 10_000,
    );
    write_record(
        &status_dir,
        "expired.json",
        "pi",
        "s-expired",
        workspace,
        "working",
        now - 3_600_001,
        now - 3_600_001,
    );

    let snapshot = collect_agents_at(&config_for(&status_dir), &project_config(Vec::new()), now)
        .expect("states collect");
    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Active
    );
    assert_eq!(snapshot.stale_after_seconds, 30);
    assert_eq!(snapshot.retention_seconds, 3600);
    assert!(!snapshot.truncated);

    let state_for = |session: &str| {
        snapshot
            .agents
            .iter()
            .find(|agent| agent.session_id == session)
            .unwrap_or_else(|| panic!("missing {session}"))
    };

    assert_eq!(state_for("s-working").state, AgentState::Working);
    assert_eq!(
        state_for("s-idle-boundary").state,
        AgentState::Idle,
        "age equal to stale threshold is still fresh"
    );
    let stale = state_for("s-waiting-stale");
    assert_eq!(stale.state, AgentState::Stale);
    assert_eq!(stale.reported_state, AgentState::Waiting);
    assert_eq!(state_for("s-completed").state, AgentState::Completed);
    assert_eq!(state_for("s-error").state, AgentState::Error);
    assert_eq!(state_for("s-unknown").state, AgentState::Unknown);
    assert!(
        snapshot
            .agents
            .iter()
            .all(|agent| agent.session_id != "s-expired")
    );
    assert!(status_root.path().exists());

    let serialized = serde_json::to_string(&snapshot).expect("snapshot serializes");
    assert!(!serialized.contains("prompt"));
    assert!(!serialized.contains("secret"));
}

#[test]
fn associates_multiple_agents_exactly_with_projects_and_worktrees() {
    let (status_root, status_dir) = restricted_dir("association-status");
    let repo_root = TempDir::new("association-repos");
    let main_a = repo_root.child("repo-a");
    init_repo_at(&main_a);
    let worktree_a = repo_root.child("repo-a-worktree");
    add_worktree(&main_a, &worktree_a, "feature");
    let main_b = repo_root.child("repo-b");
    init_repo_at(&main_b);
    detach_head(&main_b);
    fs::create_dir_all(repo_root.child("repo-a-sibling")).expect("create prefix sibling dir");

    let now = 1_700_000_000_000_u64;
    write_record(
        &status_dir,
        "a-main.json",
        "pi",
        "s-main-a",
        &canonical(&main_a),
        "working",
        now,
        now,
    );
    write_record(
        &status_dir,
        "a-wt.json",
        "pi",
        "s-wt-a",
        &canonical(&worktree_a),
        "idle",
        now,
        now,
    );
    write_record(
        &status_dir,
        "b-main.json",
        "pi",
        "s-main-b",
        &canonical(&main_b),
        "waiting",
        now,
        now,
    );
    let nested_unmatched = format!("{}/subdirectory", canonical(&main_a));
    write_record(
        &status_dir,
        "nested.json",
        "pi",
        "s-nested",
        &nested_unmatched,
        "idle",
        now,
        now,
    );
    let sibling_unmatched = canonical(&repo_root.child("repo-a-sibling"));
    write_record(
        &status_dir,
        "sibling.json",
        "pi",
        "s-sibling",
        &sibling_unmatched,
        "idle",
        now,
        now,
    );

    let projects = project_config(vec![repo_root.path().to_path_buf()]);
    let snapshot =
        collect_agents_at(&config_for(&status_dir), &projects, now).expect("association collects");
    assert_eq!(snapshot.agents.len(), 5);
    let agent = |session: &str| {
        snapshot
            .agents
            .iter()
            .find(|agent| agent.session_id == session)
            .unwrap_or_else(|| panic!("missing {session}"))
    };

    let main_assoc = &agent("s-main-a").workspace;
    assert_eq!(main_assoc.match_kind, AgentWorkspaceMatch::Project);
    assert_eq!(main_assoc.project_name.as_deref(), Some("repo-a"));
    assert_eq!(
        main_assoc.project_path.as_deref(),
        Some(canonical(&main_a).as_str())
    );
    assert_eq!(main_assoc.worktree_path, None);
    assert_eq!(main_assoc.branch.as_deref(), Some("main"));

    let worktree_assoc = &agent("s-wt-a").workspace;
    assert_eq!(worktree_assoc.match_kind, AgentWorkspaceMatch::Worktree);
    assert_eq!(worktree_assoc.project_name.as_deref(), Some("repo-a"));
    assert_eq!(
        worktree_assoc.worktree_path.as_deref(),
        Some(canonical(&worktree_a).as_str())
    );
    assert_eq!(worktree_assoc.branch.as_deref(), Some("feature"));

    let detached = &agent("s-main-b").workspace;
    assert_eq!(detached.match_kind, AgentWorkspaceMatch::Project);
    assert_eq!(detached.project_name.as_deref(), Some("repo-b"));
    assert_eq!(detached.branch, None, "detached HEAD reports no branch");

    for session in ["s-nested", "s-sibling"] {
        let unmatched = &agent(session).workspace;
        assert_eq!(unmatched.match_kind, AgentWorkspaceMatch::Unmatched);
        assert_eq!(unmatched.project_name, None);
        assert_eq!(unmatched.project_path, None);
        assert_eq!(unmatched.worktree_path, None);
        assert_eq!(unmatched.branch, None);
    }
    assert!(status_root.path().exists());
}

#[test]
fn rejects_malformed_oversized_unknown_fields_symlinks_nested_and_dedupes() {
    let (status_root, status_dir) = restricted_dir("validation");
    let outside = TempDir::new("outside-agent-record");
    let now = 1_700_000_000_000_u64;
    let workspace = "/tmp/workspace";

    fs::write(status_dir.join("malformed.json"), "{not-json").expect("write malformed");
    fs::write(
        status_dir.join("unknown-field.json"),
        json!({
            "schema_version": 1,
            "agent_type": "pi",
            "session_id": "s-extra",
            "workspace_path": workspace,
            "state": "working",
            "status_updated_at_unix_ms": now,
            "heartbeat_unix_ms": now,
            "prompt": "do-not-expose-secret"
        })
        .to_string(),
    )
    .expect("write extra field");
    fs::write(
        status_dir.join("oversized.json"),
        json!({
            "schema_version": 1,
            "agent_type": "pi",
            "session_id": "s-oversized",
            "workspace_path": format!("/tmp/{}", "x".repeat(2000)),
            "state": "working",
            "status_updated_at_unix_ms": now,
            "heartbeat_unix_ms": now,
        })
        .to_string(),
    )
    .expect("write oversized");

    let valid_outside = outside.child("linked.json");
    write_record(
        outside.path(),
        "linked.json",
        "pi",
        "s-symlink",
        workspace,
        "working",
        now,
        now,
    );
    symlink(&valid_outside, status_dir.join("symlink.json")).expect("create symlink");

    let nested = status_dir.join("nested");
    fs::create_dir_all(&nested).expect("create nested dir");
    write_record(
        &nested,
        "nested.json",
        "pi",
        "s-nested-dir",
        workspace,
        "working",
        now,
        now,
    );

    write_record(
        &status_dir,
        "a-older.json",
        "pi",
        "s-dup",
        workspace,
        "working",
        now - 2_000,
        now - 2_000,
    );
    write_record(
        &status_dir,
        "b-newer.json",
        "pi",
        "s-dup",
        workspace,
        "idle",
        now - 500,
        now - 500,
    );
    write_record(
        &status_dir,
        "unknown-state.json",
        "pi",
        "s-bogus-state",
        workspace,
        "cosmic",
        now,
        now,
    );
    write_record(
        &status_dir,
        "unsupported-agent.json",
        "mystery",
        "s-mystery",
        workspace,
        "working",
        now,
        now,
    );

    let config = AgentMonitoringConfig::new(
        Some(status_dir.clone()),
        Duration::from_secs(30),
        Duration::from_secs(3600),
        200,
        1024,
        Duration::from_millis(250),
    );
    let before = snapshot_tree(&status_dir);
    let snapshot =
        collect_agents_at(&config, &project_config(Vec::new()), now).expect("validation collects");
    assert_eq!(
        snapshot_tree(&status_dir),
        before,
        "reads must be read-only"
    );

    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Active
    );
    assert!(
        snapshot.truncated,
        "oversized file must mark snapshot truncated"
    );
    let sessions: Vec<_> = snapshot
        .agents
        .iter()
        .map(|agent| agent.session_id.as_str())
        .collect();
    assert!(sessions.contains(&"s-dup"));
    assert!(sessions.contains(&"s-bogus-state"));
    assert!(sessions.contains(&"s-mystery"));
    assert!(!sessions.contains(&"s-extra"));
    assert!(!sessions.contains(&"s-oversized"));
    assert!(!sessions.contains(&"s-symlink"));
    assert!(!sessions.contains(&"s-nested-dir"));

    let dup = snapshot
        .agents
        .iter()
        .find(|agent| agent.session_id == "s-dup")
        .expect("deduped record");
    assert_eq!(dup.state, AgentState::Idle);
    assert_eq!(dup.heartbeat_unix_ms, now - 500);
    assert_eq!(
        snapshot
            .agents
            .iter()
            .find(|agent| agent.session_id == "s-bogus-state")
            .expect("bogus state present")
            .state,
        AgentState::Unknown
    );
    assert_eq!(
        snapshot
            .agents
            .iter()
            .find(|agent| agent.session_id == "s-mystery")
            .expect("unsupported agent present")
            .state,
        AgentState::Unknown
    );

    let serialized = serde_json::to_string(&snapshot).expect("snapshot serializes");
    assert!(!serialized.contains("do-not-expose-secret"));
    assert!(!serialized.contains("s-extra"));
    assert!(status_root.path().exists());
}

#[test]
fn record_count_and_time_bounds_truncate_safely() {
    let (_status_root, status_dir) = restricted_dir("bounds");
    let now = 1_700_000_000_000_u64;
    write_record(
        &status_dir,
        "a.json",
        "pi",
        "s-a",
        "/tmp/workspace",
        "idle",
        now,
        now,
    );
    write_record(
        &status_dir,
        "b.json",
        "pi",
        "s-b",
        "/tmp/workspace",
        "idle",
        now,
        now,
    );

    let limited = AgentMonitoringConfig::new(
        Some(status_dir.clone()),
        Duration::from_secs(30),
        Duration::from_secs(3600),
        1,
        4096,
        Duration::from_millis(250),
    );
    let snapshot = collect_agents_at(&limited, &project_config(Vec::new()), now)
        .expect("record-bound collection");
    assert_eq!(snapshot.agents.len(), 1);
    assert!(snapshot.truncated);

    let expired = AgentMonitoringConfig::new(
        Some(status_dir),
        Duration::from_secs(30),
        Duration::from_secs(3600),
        200,
        4096,
        Duration::ZERO,
    );
    let snapshot =
        collect_agents_at(&expired, &project_config(Vec::new()), now).expect("time-bound collect");
    assert!(snapshot.agents.is_empty());
    assert!(snapshot.truncated);
}

#[test]
fn production_group_bridge_validates_directory_and_record_permissions() {
    let root = TempDir::new("group-bridge");
    let status_dir = root.child("status");
    fs::create_dir_all(&status_dir).expect("create status dir");
    fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o750)).ok();
    let current_gid = unsafe { libc::getegid() };

    let record = |state: &str, session: &str| {
        json!({
            "schema_version": 1,
            "agent_type": "pi",
            "session_id": session,
            "workspace_path": "/tmp/workspace",
            "state": state,
            "status_updated_at_unix_ms": 1_700_000_000_000_u64,
            "heartbeat_unix_ms": 1_700_000_000_000_u64,
        })
        .to_string()
    };
    let valid = status_dir.join("valid.json");
    fs::write(&valid, record("idle", "valid-session")).expect("write valid");
    fs::set_permissions(&valid, fs::Permissions::from_mode(0o640)).expect("valid mode");
    let wrong_mode = status_dir.join("wrong-mode.json");
    fs::write(&wrong_mode, record("working", "wrong-mode-session")).expect("write wrong mode");
    fs::set_permissions(&wrong_mode, fs::Permissions::from_mode(0o644)).expect("wrong mode");
    let link = status_dir.join("symlink.json");
    symlink(&valid, &link).expect("create symlink");

    let config = config_for(&status_dir).with_status_group_gid(Some(current_gid));
    let projects = project_config(Vec::new());
    let snapshot = collect_agents_at(&config, &projects, 1_700_000_000_000)
        .expect("group bridge collection succeeds");
    assert_eq!(
        snapshot.integrations[0].status,
        AgentIntegrationStatus::Active
    );
    assert_eq!(snapshot.agents.len(), 1);
    assert_eq!(snapshot.agents[0].session_id, "valid-session");

    let default_config = config_for(&status_dir);
    let default_snapshot = collect_agents_at(&default_config, &projects, 1_700_000_000_000)
        .expect("default collection succeeds");
    assert_eq!(
        default_snapshot.integrations[0].status,
        AgentIntegrationStatus::Unavailable
    );

    fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o755)).expect("world mode");
    let world_snapshot = collect_agents_at(&config, &projects, 1_700_000_000_000)
        .expect("world collection succeeds");
    assert_eq!(
        world_snapshot.integrations[0].status,
        AgentIntegrationStatus::Unavailable
    );

    fs::set_permissions(&status_dir, fs::Permissions::from_mode(0o750)).expect("restore mode");
    let wrong_gid = if current_gid == 65_534 {
        65_533
    } else {
        65_534
    };
    let mismatch = config_for(&status_dir).with_status_group_gid(Some(wrong_gid));
    let mismatch_snapshot = collect_agents_at(&mismatch, &projects, 1_700_000_000_000)
        .expect("group mismatch collection succeeds");
    assert_eq!(
        mismatch_snapshot.integrations[0].status,
        AgentIntegrationStatus::Unavailable
    );
}
