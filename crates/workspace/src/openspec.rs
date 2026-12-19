//! Read-only discovery and parsing of OpenSpec changes in discovered workspaces.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    OpenSpecArtifactAvailability, OpenSpecChange, OpenSpecChangeState, OpenSpecSnapshot,
    OpenSpecWorkspaceAssociation, OpenSpecWorkspaceKind,
};

use crate::discovery::{ProjectDiscoveryConfig, collect_projects};
use crate::environment::detect_current_environment;
use crate::limits::{
    DEFAULT_OPENSPEC_MAX_CHANGES, DEFAULT_OPENSPEC_MAX_FILE_BYTES, DEFAULT_OPENSPEC_TIMEOUT_MS,
};

const MAX_SPEC_ENTRIES_PER_CHANGE: usize = 64;
const MAX_DIRECTORY_VISITED_MARGIN: usize = 256;

/// Configuration controlling bounded OpenSpec collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSpecCollectionConfig {
    /// Maximum change directories processed per snapshot.
    pub max_changes: usize,
    /// Maximum bytes read from a change `tasks.md`.
    pub max_file_bytes: usize,
    /// Total time budget for OpenSpec collection, including project discovery.
    pub timeout: Duration,
}

impl Default for OpenSpecCollectionConfig {
    fn default() -> Self {
        Self {
            max_changes: DEFAULT_OPENSPEC_MAX_CHANGES,
            max_file_bytes: DEFAULT_OPENSPEC_MAX_FILE_BYTES,
            timeout: Duration::from_millis(DEFAULT_OPENSPEC_TIMEOUT_MS),
        }
    }
}

impl OpenSpecCollectionConfig {
    /// Build an explicit OpenSpec collection configuration.
    #[must_use]
    pub fn new(max_changes: usize, max_file_bytes: usize, timeout: Duration) -> Self {
        Self {
            max_changes,
            max_file_bytes,
            timeout,
        }
    }
}

/// Error returned when OpenSpec collection cannot produce a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSpecCollectionError {
    message: String,
}

impl OpenSpecCollectionError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for OpenSpecCollectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OpenSpecCollectionError {}

#[derive(Debug, Clone)]
struct WorkspaceTarget {
    project_name: String,
    project_path: String,
    workspace_path: String,
    workspace_kind: OpenSpecWorkspaceKind,
    branch: Option<String>,
    detached_head: bool,
}

#[derive(Debug, Clone)]
struct ChangeInspection {
    change: OpenSpecChange,
    truncated: bool,
}

enum BoundedReadError {
    TooLarge,
    Unavailable,
}

/// Collect an OpenSpec outcome including a partial indicator for publishers.
pub fn collect_openspec_outcome(
    config: &OpenSpecCollectionConfig,
    project_discovery: &ProjectDiscoveryConfig,
) -> Result<crate::CollectionOutcome<OpenSpecSnapshot>, OpenSpecCollectionError> {
    let snapshot = collect_openspec(config, project_discovery)?;
    let partial = snapshot.truncated;
    Ok(crate::CollectionOutcome { snapshot, partial })
}

/// Collect an OpenSpec outcome at an explicit collection time.
pub fn collect_openspec_outcome_at(
    config: &OpenSpecCollectionConfig,
    project_discovery: &ProjectDiscoveryConfig,
    now_unix_ms: u64,
) -> Result<crate::CollectionOutcome<OpenSpecSnapshot>, OpenSpecCollectionError> {
    let snapshot = collect_openspec_at(config, project_discovery, now_unix_ms)?;
    let partial = snapshot.truncated;
    Ok(crate::CollectionOutcome { snapshot, partial })
}

/// Collect an OpenSpec snapshot using the current system time.
pub fn collect_openspec(
    config: &OpenSpecCollectionConfig,
    project_discovery: &ProjectDiscoveryConfig,
) -> Result<OpenSpecSnapshot, OpenSpecCollectionError> {
    let now_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    collect_openspec_at(config, project_discovery, now_unix_ms)
}

/// Collect an OpenSpec snapshot at an explicit time, for deterministic tests.
pub fn collect_openspec_at(
    config: &OpenSpecCollectionConfig,
    project_discovery: &ProjectDiscoveryConfig,
    now_unix_ms: u64,
) -> Result<OpenSpecSnapshot, OpenSpecCollectionError> {
    let started = Instant::now();
    let deadline = started.checked_add(config.timeout).unwrap_or(started);

    if project_discovery.roots.is_empty() {
        return Ok(OpenSpecSnapshot {
            collected_at_unix_ms: now_unix_ms,
            environment: detect_current_environment(),
            changes: Vec::new(),
            truncated: false,
        });
    }

    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Ok(OpenSpecSnapshot {
            collected_at_unix_ms: now_unix_ms,
            environment: detect_current_environment(),
            changes: Vec::new(),
            truncated: true,
        });
    }

    let mut nested_discovery = project_discovery.clone();
    nested_discovery.limits.timeout = nested_discovery.limits.timeout.min(remaining);
    let projects = collect_projects(&nested_discovery).map_err(|error| {
        OpenSpecCollectionError::new(format!(
            "project discovery for OpenSpec collection failed: {error}"
        ))
    })?;

    let canonical_roots = canonical_roots(&project_discovery.roots);
    let mut truncated = projects.truncated;
    let mut processed_changes = 0_usize;
    let mut changes = Vec::new();
    let mut archived_changes: BTreeMap<ArchivedDedupKey, OpenSpecChange> = BTreeMap::new();

    let workspaces = build_workspaces(&projects.projects);
    for (index, workspace) in workspaces.iter().enumerate() {
        if Instant::now() >= deadline {
            if index < workspaces.len() {
                truncated = true;
            }
            break;
        }
        if processed_changes >= config.max_changes {
            if index < workspaces.len() {
                truncated = true;
            }
            break;
        }

        let Some(canonical_workspace) =
            workspace_is_authorized(&workspace.workspace_path, &canonical_roots)
        else {
            continue;
        };

        let remaining = config.max_changes.saturating_sub(processed_changes);
        let (found, workspace_truncated) =
            scan_workspace(workspace, &canonical_workspace, config, deadline, remaining);
        truncated |= workspace_truncated;
        processed_changes = processed_changes.saturating_add(found.len());

        for change in found {
            if change.state == OpenSpecChangeState::Archived {
                let key = ArchivedDedupKey::from_change(&change);
                match archived_changes.get(&key) {
                    Some(existing) if !is_better_representative(&change, existing) => {}
                    _ => {
                        archived_changes.insert(key, change);
                    }
                }
            } else {
                changes.push(change);
            }
        }

        if Instant::now() >= deadline {
            if index + 1 < workspaces.len() {
                truncated = true;
            }
            break;
        }
    }

    changes.extend(archived_changes.into_values());
    changes.sort_by(|left, right| {
        left.workspace
            .project_path
            .cmp(&right.workspace.project_path)
            .then_with(|| {
                left.workspace
                    .workspace_path
                    .cmp(&right.workspace.workspace_path)
            })
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| state_rank(left.state).cmp(&state_rank(right.state)))
            .then_with(|| left.total_tasks.cmp(&right.total_tasks))
            .then_with(|| left.completed_tasks.cmp(&right.completed_tasks))
    });

    Ok(OpenSpecSnapshot {
        collected_at_unix_ms: now_unix_ms,
        environment: detect_current_environment(),
        changes,
        truncated,
    })
}

fn build_workspaces(projects: &[moto_dev_center_core::DiscoveredProject]) -> Vec<WorkspaceTarget> {
    let mut workspaces = Vec::new();
    for project in projects {
        workspaces.push(WorkspaceTarget {
            project_name: project.name.clone(),
            project_path: project.path.clone(),
            workspace_path: project.path.clone(),
            workspace_kind: OpenSpecWorkspaceKind::MainWorktree,
            branch: project.branch.clone(),
            detached_head: project.detached_head,
        });

        let mut linked: Vec<_> = project.worktrees.iter().collect();
        linked.sort_by(|left, right| left.path.cmp(&right.path));
        for worktree in linked {
            workspaces.push(WorkspaceTarget {
                project_name: project.name.clone(),
                project_path: project.path.clone(),
                workspace_path: worktree.path.clone(),
                workspace_kind: OpenSpecWorkspaceKind::LinkedWorktree,
                branch: worktree.branch.clone(),
                detached_head: worktree.detached_head,
            });
        }
    }
    workspaces
}

fn canonical_roots(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut canonical: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .filter(|root| root.is_dir())
        .collect();
    canonical.sort();
    canonical.dedup();
    canonical
}

fn workspace_is_authorized(workspace_path: &str, canonical_roots: &[PathBuf]) -> Option<PathBuf> {
    let canonical = fs::canonicalize(workspace_path).ok()?;
    if !canonical.is_dir()
        || !canonical_roots
            .iter()
            .any(|root| canonical.starts_with(root))
    {
        return None;
    }
    Some(canonical)
}

fn scan_workspace(
    workspace: &WorkspaceTarget,
    canonical_workspace: &Path,
    config: &OpenSpecCollectionConfig,
    deadline: Instant,
    max_changes: usize,
) -> (Vec<OpenSpecChange>, bool) {
    let openspec_dir = canonical_workspace.join("openspec");
    let Some(canonical_openspec) = safe_directory(&openspec_dir, canonical_workspace) else {
        return (Vec::new(), false);
    };
    let changes_dir = canonical_openspec.join("changes");
    let Some(canonical_changes) = safe_directory(&changes_dir, canonical_workspace) else {
        return (Vec::new(), false);
    };

    let mut changes = Vec::new();
    let mut truncated = false;

    let (active_dirs, active_truncated) =
        list_change_directories(&canonical_changes, Some("archive"), max_changes);
    truncated |= active_truncated;

    for (change_dir, name) in active_dirs {
        if Instant::now() >= deadline {
            truncated = true;
            break;
        }
        if let Some(inspected) = inspect_change(
            &change_dir,
            &name,
            false,
            workspace,
            canonical_workspace,
            config,
        ) {
            truncated |= inspected.truncated;
            changes.push(inspected.change);
        }
    }

    if !truncated && changes.len() < max_changes {
        let archive_dir = canonical_changes.join("archive");
        if let Some(canonical_archive) = safe_directory(&archive_dir, canonical_changes.as_path()) {
            let remaining = max_changes.saturating_sub(changes.len());
            let (archived_dirs, archive_truncated) =
                list_change_directories(&canonical_archive, None, remaining);
            truncated |= archive_truncated;

            for (change_dir, name) in archived_dirs {
                if Instant::now() >= deadline {
                    truncated = true;
                    break;
                }
                if let Some(inspected) = inspect_change(
                    &change_dir,
                    &name,
                    true,
                    workspace,
                    canonical_workspace,
                    config,
                ) {
                    truncated |= inspected.truncated;
                    changes.push(inspected.change);
                }
            }
        }
    } else if !truncated {
        // The active changes filled the remaining budget. Detect whether any
        // archived changes would have been skipped so truncation is truthful.
        let archive_dir = canonical_changes.join("archive");
        if let Some(canonical_archive) = safe_directory(&archive_dir, canonical_changes.as_path()) {
            let (archived_dirs, archive_truncated) =
                list_change_directories(&canonical_archive, None, 0);
            if !archived_dirs.is_empty() || archive_truncated {
                truncated = true;
            }
        }
    }

    (changes, truncated)
}

fn list_change_directories(
    directory: &Path,
    excluded_name: Option<&str>,
    max_needed: usize,
) -> (Vec<(PathBuf, String)>, bool) {
    let Ok(entries) = fs::read_dir(directory) else {
        return (Vec::new(), false);
    };

    let visited_cap = max_needed
        .saturating_mul(8)
        .saturating_add(MAX_DIRECTORY_VISITED_MARGIN);
    let mut visited = 0_usize;
    let mut truncated = false;
    let mut directories = Vec::new();

    for entry in entries {
        if visited >= visited_cap {
            truncated = true;
            break;
        }
        visited = visited.saturating_add(1);
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        if name.starts_with('.') || excluded_name == Some(name.as_str()) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            continue;
        }
        directories.push((path, name));
    }

    directories.sort_by(|left, right| left.1.cmp(&right.1));
    if directories.len() > max_needed {
        directories.truncate(max_needed);
        truncated = true;
    }
    (directories, truncated)
}

fn inspect_change(
    change_dir: &Path,
    name: &str,
    archived: bool,
    workspace: &WorkspaceTarget,
    canonical_workspace: &Path,
    config: &OpenSpecCollectionConfig,
) -> Option<ChangeInspection> {
    let metadata = fs::symlink_metadata(change_dir).ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return None;
    }
    let canonical_change = fs::canonicalize(change_dir).ok()?;
    if !canonical_change.starts_with(canonical_workspace) {
        return None;
    }

    let proposal_path = canonical_change.join("proposal.md");
    let design_path = canonical_change.join("design.md");
    let tasks_path = canonical_change.join("tasks.md");
    let specs_path = canonical_change.join("specs");

    let proposal = is_regular_non_symlink_file(&proposal_path);
    let design = is_regular_non_symlink_file(&design_path);
    let tasks_present = is_regular_non_symlink_file(&tasks_path);
    let (specs, specs_truncated) = probe_specs_artifact(&specs_path, canonical_workspace);

    let mut truncated = specs_truncated;
    let (tasks, total_tasks, completed_tasks) = if tasks_present {
        match read_bounded_file(&tasks_path, canonical_workspace, config.max_file_bytes) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => {
                    let (total, completed) = count_task_checkboxes(&text);
                    (true, total, completed)
                }
                Err(_) => {
                    tracing::debug!("skipping invalid UTF-8 OpenSpec task file");
                    (false, 0, 0)
                }
            },
            Err(BoundedReadError::TooLarge) => {
                truncated = true;
                (false, 0, 0)
            }
            Err(BoundedReadError::Unavailable) => (false, 0, 0),
        }
    } else {
        (false, 0, 0)
    };

    let progress_percent = progress_percent(completed_tasks, total_tasks);
    let state = derive_state(archived, total_tasks, completed_tasks);

    Some(ChangeInspection {
        change: OpenSpecChange {
            name: name.to_owned(),
            state,
            artifacts: OpenSpecArtifactAvailability {
                proposal,
                design,
                specs,
                tasks,
            },
            total_tasks,
            completed_tasks,
            progress_percent,
            workspace: OpenSpecWorkspaceAssociation {
                project_name: workspace.project_name.clone(),
                project_path: workspace.project_path.clone(),
                workspace_path: workspace.workspace_path.clone(),
                workspace_kind: workspace.workspace_kind,
                branch: workspace.branch.clone(),
                detached_head: workspace.detached_head,
            },
        },
        truncated,
    })
}

fn safe_directory(path: &Path, authorized_root: &Path) -> Option<PathBuf> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return None;
    }
    let canonical = fs::canonicalize(path).ok()?;
    if canonical.starts_with(authorized_root) {
        Some(canonical)
    } else {
        None
    }
}

fn is_regular_non_symlink_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| !metadata.file_type().is_symlink() && metadata.is_file())
        .unwrap_or(false)
}

fn probe_specs_artifact(specs_dir: &Path, authorized_root: &Path) -> (bool, bool) {
    let Some(canonical_specs) = safe_directory(specs_dir, authorized_root) else {
        return (false, false);
    };
    let Ok(entries) = fs::read_dir(&canonical_specs) else {
        return (false, false);
    };

    let mut visited = 0_usize;
    let mut found = false;
    let mut truncated = false;
    for entry in entries {
        if visited >= MAX_SPEC_ENTRIES_PER_CHANGE {
            truncated = true;
            break;
        }
        visited = visited.saturating_add(1);
        let Ok(entry) = entry else {
            continue;
        };
        let child = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&child) else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            continue;
        }
        let spec_file = child.join("spec.md");
        if !is_regular_non_symlink_file(&spec_file) {
            continue;
        }
        if let Ok(canonical_file) = fs::canonicalize(&spec_file) {
            if canonical_file.starts_with(authorized_root) {
                found = true;
                break;
            }
        }
    }
    (found, truncated)
}

fn read_bounded_file(
    path: &Path,
    authorized_root: &Path,
    max_bytes: usize,
) -> Result<Vec<u8>, BoundedReadError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| BoundedReadError::Unavailable)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(BoundedReadError::Unavailable);
    }
    if metadata.len() > max_bytes as u64 {
        return Err(BoundedReadError::TooLarge);
    }
    let canonical = fs::canonicalize(path).map_err(|_| BoundedReadError::Unavailable)?;
    if !canonical.starts_with(authorized_root) {
        return Err(BoundedReadError::Unavailable);
    }
    let file = File::open(&canonical).map_err(|_| BoundedReadError::Unavailable)?;
    let mut bytes = Vec::with_capacity((metadata.len() as usize).min(max_bytes));
    let mut limited = file.take((max_bytes as u64).saturating_add(1));
    limited
        .read_to_end(&mut bytes)
        .map_err(|_| BoundedReadError::Unavailable)?;
    if bytes.len() > max_bytes {
        return Err(BoundedReadError::TooLarge);
    }
    Ok(bytes)
}

fn count_task_checkboxes(text: &str) -> (u32, u32) {
    let mut total = 0_u32;
    let mut completed = 0_u32;
    for line in text.lines() {
        if let Some(is_completed) = parse_task_checkbox_line(line) {
            total = total.saturating_add(1);
            if is_completed {
                completed = completed.saturating_add(1);
            }
        }
    }
    (total, completed)
}

fn parse_task_checkbox_line(line: &str) -> Option<bool> {
    let trimmed = line.trim_start_matches([' ', '\t']);
    let rest = if let Some(after_marker) = trimmed
        .strip_prefix('-')
        .or_else(|| trimmed.strip_prefix('*'))
        .or_else(|| trimmed.strip_prefix('+'))
    {
        if !after_marker.starts_with([' ', '\t']) {
            return None;
        }
        after_marker.trim_start_matches([' ', '\t'])
    } else {
        let digits_end = trimmed
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(trimmed.len());
        if digits_end == 0 {
            return None;
        }
        let after_digits = &trimmed[digits_end..];
        let after_delimiter = after_digits
            .strip_prefix('.')
            .or_else(|| after_digits.strip_prefix(')'))?;
        if !after_delimiter.starts_with([' ', '\t']) {
            return None;
        }
        after_delimiter.trim_start_matches([' ', '\t'])
    };

    let mut characters = rest.chars();
    if characters.next()? != '[' {
        return None;
    }
    let marker = characters.next()?;
    if !matches!(marker, ' ' | 'x' | 'X') {
        return None;
    }
    if characters.next()? != ']' {
        return None;
    }
    match characters.next() {
        None => Some(marker != ' '),
        Some(character) if character.is_whitespace() => Some(marker != ' '),
        _ => None,
    }
}

fn progress_percent(completed: u32, total: u32) -> u8 {
    if total == 0 {
        return 0;
    }
    let percent = (u64::from(completed) * 100) / u64::from(total);
    u8::try_from(percent).unwrap_or(100).min(100)
}

fn derive_state(archived: bool, total: u32, completed: u32) -> OpenSpecChangeState {
    if archived {
        OpenSpecChangeState::Archived
    } else if total == 0 || completed == 0 {
        OpenSpecChangeState::Planning
    } else if completed >= total {
        OpenSpecChangeState::TasksComplete
    } else {
        OpenSpecChangeState::Implementation
    }
}

fn state_rank(state: OpenSpecChangeState) -> u8 {
    match state {
        OpenSpecChangeState::Planning => 0,
        OpenSpecChangeState::Implementation => 1,
        OpenSpecChangeState::TasksComplete => 2,
        OpenSpecChangeState::Archived => 3,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ArchivedDedupKey {
    project_path: String,
    name: String,
    proposal: bool,
    design: bool,
    specs: bool,
    tasks: bool,
    total_tasks: u32,
    completed_tasks: u32,
}

impl ArchivedDedupKey {
    fn from_change(change: &OpenSpecChange) -> Self {
        Self {
            project_path: change.workspace.project_path.clone(),
            name: change.name.clone(),
            proposal: change.artifacts.proposal,
            design: change.artifacts.design,
            specs: change.artifacts.specs,
            tasks: change.artifacts.tasks,
            total_tasks: change.total_tasks,
            completed_tasks: change.completed_tasks,
        }
    }
}

fn is_better_representative(candidate: &OpenSpecChange, existing: &OpenSpecChange) -> bool {
    let candidate_priority = workspace_priority(candidate.workspace.workspace_kind);
    let existing_priority = workspace_priority(existing.workspace.workspace_kind);
    candidate_priority < existing_priority
        || (candidate_priority == existing_priority
            && candidate.workspace.workspace_path < existing.workspace.workspace_path)
}

fn workspace_priority(kind: OpenSpecWorkspaceKind) -> u8 {
    match kind {
        OpenSpecWorkspaceKind::MainWorktree => 0,
        OpenSpecWorkspaceKind::LinkedWorktree => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempWorkspace {
        path: PathBuf,
    }

    impl TempWorkspace {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "moto-openspec-unit-{}-{}-{}",
                std::process::id(),
                id,
                label
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp workspace");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempWorkspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_file(path: &Path, contents: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent directory");
        }
        fs::write(path, contents).expect("write fixture file");
    }

    fn workspace_target(path: &Path) -> WorkspaceTarget {
        WorkspaceTarget {
            project_name: "fixture".to_owned(),
            project_path: path.to_string_lossy().into_owned(),
            workspace_path: path.to_string_lossy().into_owned(),
            workspace_kind: OpenSpecWorkspaceKind::MainWorktree,
            branch: Some("main".to_owned()),
            detached_head: false,
        }
    }

    fn scan_fixture(
        workspace: &Path,
        config: &OpenSpecCollectionConfig,
    ) -> (Vec<OpenSpecChange>, bool) {
        let canonical = fs::canonicalize(workspace).expect("canonical workspace");
        let target = workspace_target(&canonical);
        scan_workspace(
            &target,
            &canonical,
            config,
            Instant::now() + Duration::from_secs(5),
            config.max_changes,
        )
    }

    #[test]
    fn counts_markdown_task_checkboxes_accurately() {
        let text = "# Tasks\n\
- [ ] one\n\
- [x] two\n\
  * [X] three\n\
1. [ ] four\n\
2) [x] five\n\
- [ ]\n\
- [x]no-space\n\
- [y] bad\n\
[ ] no bullet\n\
- [] bad\n\
- [ ] parent\n\
  \t- [X] indented\n";
        let (total, completed) = count_task_checkboxes(text);
        assert_eq!(total, 8);
        assert_eq!(completed, 4);
        assert_eq!(progress_percent(completed, total), 50);
        assert_eq!(progress_percent(0, 0), 0);
        assert_eq!(progress_percent(2, 3), 66);
        assert_eq!(progress_percent(3, 3), 100);
    }

    #[test]
    fn scans_active_and_archived_changes_with_states_and_artifacts() {
        let workspace = TempWorkspace::new("states");
        let changes = workspace.path().join("openspec/changes");
        write_file(
            &changes.join("add-plan/proposal.md"),
            b"private proposal content\n",
        );
        write_file(&changes.join("add-plan/design.md"), b"private design\n");
        write_file(
            &changes.join("add-plan/tasks.md"),
            b"# Tasks\n\n- [ ] one\n- [ ] two\n",
        );
        write_file(
            &changes.join("partial/specs/feature/spec.md"),
            b"# secret specification\n",
        );
        write_file(
            &changes.join("partial/tasks.md"),
            b"# Tasks\n- [ ] one\n- [x] two\n- [X] three\n- [ ] four\n",
        );
        write_file(
            &changes.join("complete/tasks.md"),
            b"# Tasks\n- [x] one\n- [X] two\n",
        );
        write_file(
            &changes.join("archive/2026-01-01-old/tasks.md"),
            b"# Tasks\n- [x] old\n- [ ] remaining\n",
        );

        let (found, truncated) =
            scan_fixture(workspace.path(), &OpenSpecCollectionConfig::default());
        assert!(!truncated);
        assert_eq!(found.len(), 4);

        let plan = found
            .iter()
            .find(|change| change.name == "add-plan")
            .unwrap();
        assert_eq!(plan.state, OpenSpecChangeState::Planning);
        assert!(plan.artifacts.proposal);
        assert!(plan.artifacts.design);
        assert!(!plan.artifacts.specs);
        assert!(plan.artifacts.tasks);
        assert_eq!(plan.total_tasks, 2);
        assert_eq!(plan.completed_tasks, 0);
        assert_eq!(plan.progress_percent, 0);

        let partial = found
            .iter()
            .find(|change| change.name == "partial")
            .unwrap();
        assert_eq!(partial.state, OpenSpecChangeState::Implementation);
        assert!(partial.artifacts.specs);
        assert_eq!(partial.total_tasks, 4);
        assert_eq!(partial.completed_tasks, 2);
        assert_eq!(partial.progress_percent, 50);

        let complete = found
            .iter()
            .find(|change| change.name == "complete")
            .unwrap();
        assert_eq!(complete.state, OpenSpecChangeState::TasksComplete);
        assert_eq!(complete.progress_percent, 100);

        let archived = found
            .iter()
            .find(|change| change.name == "2026-01-01-old")
            .unwrap();
        assert_eq!(archived.state, OpenSpecChangeState::Archived);
        assert_eq!(archived.total_tasks, 2);
        assert_eq!(archived.completed_tasks, 1);

        let serialized = serde_json::to_string(&found).expect("changes serialize");
        assert!(!serialized.contains("private proposal content"));
        assert!(!serialized.contains("secret specification"));
        assert!(!serialized.contains("one\n- ["));
    }

    #[test]
    fn handles_missing_zero_malformed_and_oversized_task_files() {
        let workspace = TempWorkspace::new("tasks-edges");
        let changes = workspace.path().join("openspec/changes");
        write_file(&changes.join("missing/proposal.md"), b"proposal\n");
        write_file(
            &changes.join("zero/tasks.md"),
            b"# Tasks\n\nNo checkboxes here.\n",
        );
        fs::create_dir_all(changes.join("invalid")).expect("create invalid dir");
        fs::write(changes.join("invalid/tasks.md"), [0xff, 0xfe, 0xfd])
            .expect("write invalid utf8");
        write_file(
            &changes.join("oversized/tasks.md"),
            b"# Tasks\n- [ ] one\n- [ ] two\n- [x] three\n",
        );

        let config = OpenSpecCollectionConfig::new(50, 32, Duration::from_secs(5));
        let (found, truncated) = scan_fixture(workspace.path(), &config);
        assert!(truncated);
        assert_eq!(found.len(), 4);

        let missing = found
            .iter()
            .find(|change| change.name == "missing")
            .unwrap();
        assert!(!missing.artifacts.tasks);
        assert_eq!(missing.total_tasks, 0);
        assert_eq!(missing.progress_percent, 0);
        assert_eq!(missing.state, OpenSpecChangeState::Planning);

        let zero = found.iter().find(|change| change.name == "zero").unwrap();
        assert!(zero.artifacts.tasks);
        assert_eq!(zero.total_tasks, 0);
        assert_eq!(zero.progress_percent, 0);
        assert_eq!(zero.state, OpenSpecChangeState::Planning);

        let invalid = found
            .iter()
            .find(|change| change.name == "invalid")
            .unwrap();
        assert!(!invalid.artifacts.tasks);
        assert_eq!(invalid.total_tasks, 0);

        let oversized = found
            .iter()
            .find(|change| change.name == "oversized")
            .unwrap();
        assert!(!oversized.artifacts.tasks);
        assert_eq!(oversized.total_tasks, 0);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_and_leaves_workspace_unchanged() {
        use std::os::unix::fs::symlink;

        let workspace = TempWorkspace::new("symlinks");
        let outside = TempWorkspace::new("outside");
        write_file(
            &outside.path().join("add-escape/tasks.md"),
            b"- [x] escaped\n",
        );
        let changes = workspace.path().join("openspec/changes");
        write_file(&changes.join("valid/tasks.md"), b"- [ ] valid\n");
        symlink(outside.path().join("add-escape"), changes.join("escape"))
            .expect("create escaping symlink");

        let valid = changes.join("valid");
        write_file(&valid.join("proposal.md"), b"private proposal\n");
        fs::create_dir_all(valid.join("specs/real")).expect("create specs");
        write_file(&valid.join("specs/real/spec.md"), b"# secret spec\n");
        symlink(
            outside.path().join("add-escape/tasks.md"),
            valid.join("linked-tasks.md"),
        )
        .expect("create artifact symlink");

        let before = snapshot_tree(workspace.path());
        let (found, truncated) =
            scan_fixture(workspace.path(), &OpenSpecCollectionConfig::default());
        let after = snapshot_tree(workspace.path());
        assert_eq!(before, after);
        assert!(!truncated);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "valid");
        assert_eq!(found[0].total_tasks, 1);
        assert_eq!(found[0].completed_tasks, 0);
    }

    #[test]
    fn enforces_change_budget_and_reports_truncation() {
        let workspace = TempWorkspace::new("budget");
        let changes = workspace.path().join("openspec/changes");
        for name in ["a", "b", "c"] {
            write_file(&changes.join(format!("{name}/proposal.md")), b"proposal\n");
        }
        let config = OpenSpecCollectionConfig::new(2, 1024, Duration::from_secs(5));
        let (found, truncated) = scan_fixture(workspace.path(), &config);
        assert!(truncated);
        assert_eq!(found.len(), 2);
        assert_eq!(
            found
                .iter()
                .map(|change| change.name.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        fn visit(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            let mut entries: Vec<_> = fs::read_dir(dir)
                .expect("read directory")
                .map(|entry| entry.expect("directory entry"))
                .collect();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let path = entry.path();
                let relative = path
                    .strip_prefix(base)
                    .expect("relative path")
                    .to_path_buf();
                let metadata = fs::symlink_metadata(&path).expect("metadata");
                if metadata.file_type().is_symlink() {
                    let target = fs::read_link(&path).expect("read link");
                    out.insert(
                        relative,
                        format!("symlink:{}", target.display()).into_bytes(),
                    );
                } else if metadata.is_dir() {
                    out.insert(relative, b"<dir>".to_vec());
                    visit(base, &path, out);
                } else {
                    out.insert(relative, fs::read(&path).expect("read file"));
                }
            }
        }
        let mut out = BTreeMap::new();
        visit(root, root, &mut out);
        out
    }
}
