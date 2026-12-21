//! Read-only discovery of local Git repositories and linked worktrees.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gix::bstr::ByteSlice;
use gix::dir::entry::{Kind as DirEntryKind, Property as DirEntryProperty};
use gix::status::UntrackedFiles;
use gix::status::index_worktree::Item as StatusItem;
use gix::status::index_worktree::iter::Summary;
use moto_dev_center_core::{
    DiscoveredProject, IntegrationBranchSource, MAX_LIFECYCLE_UNPUSHED_COMMITS,
    ProjectDiscoverySnapshot, ProjectWorktree, RemoteInfo, RemoteProvider, WorkingTreeStatus,
    WorktreeLifecycle, WorktreeMergeState, WorktreeUnpushedState, bounded_reason,
    validate_ref_like,
};

use crate::environment::detect_current_environment;
use crate::limits::DiscoveryLimits;

const MAX_GIT_POINTER_BYTES: u64 = 4096;
const MAX_WORKMUX_CONFIG_BYTES: u64 = 16_384;
const PRUNED_DIRECTORIES: &[&str] = &["node_modules", "target", ".git"];

/// Explicit validated per-project integration branch override.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationBranchOverride {
    /// Canonical absolute project main-worktree path.
    pub project_path: PathBuf,
    /// Branch name or local ref name.
    pub branch: String,
}

/// Parse optional comma-separated `absolute-project-path=branch` overrides.
pub fn parse_integration_branch_overrides(
    raw: Option<&str>,
) -> Result<Vec<IntegrationBranchOverride>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    if raw.contains('\0') {
        return Err("integration branch configuration must not contain NUL".to_owned());
    }
    let mut overrides: Vec<IntegrationBranchOverride> = Vec::new();
    for entry in raw.split(',') {
        let entry = entry.trim();
        if entry.is_empty() {
            return Err(
                "integration branch configuration must not contain empty entries".to_owned(),
            );
        }
        let Some((path_raw, branch_raw)) = entry.split_once('=') else {
            return Err("integration branch entries must use <absolute-path>=<branch>".to_owned());
        };
        let path = PathBuf::from(path_raw.trim());
        let branch = branch_raw.trim();
        if !path.is_absolute() || path_raw.contains('\0') {
            return Err("integration branch project paths must be absolute".to_owned());
        }
        validate_ref_like(branch, "integration_branch").map_err(|error| error.to_string())?;
        if overrides
            .iter()
            .any(|existing| existing.project_path == path)
        {
            return Err("duplicate integration branch override path".to_owned());
        }
        overrides.push(IntegrationBranchOverride {
            project_path: path,
            branch: branch.to_owned(),
        });
    }
    Ok(overrides)
}

/// Configuration controlling project discovery.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectDiscoveryConfig {
    /// Explicitly configured roots to scan.
    pub roots: Vec<PathBuf>,
    /// Additional self-hosted GitLab host identifiers.
    pub gitlab_hosts: Vec<String>,
    /// Bounded discovery limits.
    pub limits: DiscoveryLimits,
    /// Optional validated per-project integration branch overrides.
    pub integration_branches: Vec<IntegrationBranchOverride>,
}

impl ProjectDiscoveryConfig {
    /// Build a discovery configuration from explicit values.
    #[must_use]
    pub fn new(roots: Vec<PathBuf>, gitlab_hosts: Vec<String>, limits: DiscoveryLimits) -> Self {
        Self {
            roots,
            gitlab_hosts,
            limits,
            integration_branches: Vec::new(),
        }
    }

    /// Attach explicit validated integration branch overrides.
    #[must_use]
    pub fn with_integration_branches(mut self, overrides: Vec<IntegrationBranchOverride>) -> Self {
        self.integration_branches = overrides;
        self
    }
}

/// Error returned when project discovery cannot produce a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryError {
    message: String,
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DiscoveryError {}

/// Collect a project discovery outcome including a partial indicator for publishers.
pub fn collect_projects_outcome(
    config: &ProjectDiscoveryConfig,
) -> Result<crate::CollectionOutcome<ProjectDiscoverySnapshot>, DiscoveryError> {
    let snapshot = collect_projects(config)?;
    let partial = snapshot.truncated;
    Ok(crate::CollectionOutcome { snapshot, partial })
}

/// Collect a project discovery outcome stamped with an explicit collection time.
pub fn collect_projects_outcome_at(
    config: &ProjectDiscoveryConfig,
    now_unix_ms: u64,
) -> Result<crate::CollectionOutcome<ProjectDiscoverySnapshot>, DiscoveryError> {
    let mut outcome = collect_projects_outcome(config)?;
    outcome.snapshot.collected_at_unix_ms = now_unix_ms;
    Ok(outcome)
}

/// Collect a project discovery snapshot using only read-only filesystem and Git inspection.
pub fn collect_projects(
    config: &ProjectDiscoveryConfig,
) -> Result<ProjectDiscoverySnapshot, DiscoveryError> {
    let started = Instant::now();
    let decoded = inspect_requested_roots(config, started)?;
    let collected_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    Ok(ProjectDiscoverySnapshot {
        collected_at_unix_ms,
        environment: detect_current_environment(),
        projects: decoded.projects,
        truncated: decoded.truncated,
    })
}

struct RootScan {
    projects: Vec<DiscoveredProject>,
    truncated: bool,
}

fn inspect_requested_roots(
    config: &ProjectDiscoveryConfig,
    started: Instant,
) -> Result<RootScan, DiscoveryError> {
    if config.roots.is_empty() {
        return Ok(RootScan {
            projects: Vec::new(),
            truncated: false,
        });
    }

    let mut roots = Vec::new();
    for configured in &config.roots {
        match fs::canonicalize(configured) {
            Ok(canonical) if canonical.is_dir() && !roots.contains(&canonical) => {
                roots.push(canonical);
            }
            _ => {
                tracing::warn!(
                    root = %configured.display(),
                    "skipping unavailable or inaccessible project root"
                );
            }
        }
    }
    roots.sort();
    if roots.is_empty() {
        return Ok(RootScan {
            projects: Vec::new(),
            truncated: false,
        });
    }

    let scan = scan_for_candidates(&roots, &config.limits, started)?;
    let mut groups: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    for candidate in scan.candidates {
        if let Some((common_dir, main_path)) = resolve_git_candidate(&candidate, &roots) {
            groups.entry(common_dir).or_insert(main_path);
        }
    }

    let mut truncated = scan.truncated;
    let mut projects = Vec::new();
    let mut ordered: Vec<(PathBuf, PathBuf)> = groups.into_iter().collect();
    ordered.sort_by(|a, b| a.1.cmp(&b.1));

    for (common_dir, main_path) in ordered {
        if deadline_reached(started, &config.limits) {
            truncated = true;
            break;
        }
        if projects.len() >= config.limits.max_projects {
            truncated = true;
            break;
        }
        match inspect_project(&main_path, &common_dir, &roots, config, started) {
            Ok((project, project_truncated)) => {
                truncated |= project_truncated;
                projects.push(project);
            }
            Err(error) => {
                tracing::debug!(
                    path = %main_path.display(),
                    error = %error,
                    "skipping repository that could not be inspected"
                );
            }
        }
    }
    projects.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(RootScan {
        projects,
        truncated,
    })
}

struct CandidateScan {
    candidates: Vec<PathBuf>,
    truncated: bool,
}

fn scan_for_candidates(
    roots: &[PathBuf],
    limits: &DiscoveryLimits,
    started: Instant,
) -> Result<CandidateScan, DiscoveryError> {
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    for root in roots.iter().rev() {
        queue.push_back((root.clone(), 0));
    }

    let mut visited_entries = 0_usize;
    let mut candidates = Vec::new();
    let mut truncated = false;

    while let Some((dir, depth)) = queue.pop_front() {
        if deadline_reached(started, limits) {
            truncated = true;
            break;
        }
        if visited_entries >= limits.max_entries {
            truncated = true;
            break;
        }
        visited_entries += 1;
        if depth > limits.max_depth {
            truncated = true;
            continue;
        }

        if has_git_marker(&dir) {
            candidates.push(dir);
            continue;
        }

        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        let mut children = Vec::new();
        for entry in entries {
            if deadline_reached(started, limits) {
                truncated = true;
                break;
            }
            if visited_entries >= limits.max_entries {
                truncated = true;
                break;
            }
            visited_entries += 1;
            let Ok(entry) = entry else {
                continue;
            };
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if PRUNED_DIRECTORIES.contains(&name) || name.starts_with('.') {
                continue;
            }
            children.push(path);
        }
        children.sort();

        if depth == limits.max_depth {
            if !children.is_empty() {
                truncated = true;
            }
            continue;
        }
        for child in children.into_iter().rev() {
            queue.push_back((child, depth + 1));
        }
        if truncated && deadline_reached(started, limits) {
            break;
        }
    }

    Ok(CandidateScan {
        candidates,
        truncated,
    })
}

fn has_git_marker(dir: &Path) -> bool {
    let marker = dir.join(".git");
    match fs::symlink_metadata(&marker) {
        Ok(metadata) if !metadata.file_type().is_symlink() => {
            metadata.is_dir() || metadata.is_file()
        }
        _ => false,
    }
}

fn resolve_git_candidate(candidate: &Path, roots: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    let worktree = fs::canonicalize(candidate).ok()?;
    if !path_within_roots(&worktree, roots) {
        return None;
    }
    let marker = worktree.join(".git");
    let metadata = fs::symlink_metadata(&marker).ok()?;
    if metadata.file_type().is_symlink() {
        return None;
    }

    if metadata.is_dir() {
        let git_dir = fs::canonicalize(&marker).ok()?;
        if !path_within_roots(&git_dir, roots) {
            return None;
        }
        let common_dir = git_dir;
        let main_path = common_dir.parent()?.to_path_buf();
        let main_path = fs::canonicalize(main_path).ok()?;
        if !path_within_roots(&main_path, roots) || main_path != worktree {
            return None;
        }
        return Some((common_dir, main_path));
    }

    if !metadata.is_file() {
        return None;
    }
    let contents = read_small_file(&marker)?;
    let first_line = contents.lines().next()?;
    let pointer = first_line.strip_prefix("gitdir:")?.trim();
    if pointer.is_empty() {
        return None;
    }
    let git_dir_candidate = if Path::new(pointer).is_absolute() {
        PathBuf::from(pointer)
    } else {
        worktree.join(pointer)
    };
    let git_dir = fs::canonicalize(git_dir_candidate).ok()?;
    if !path_within_roots(&git_dir, roots) || !git_dir.is_dir() {
        return None;
    }

    let common_dir_candidate = git_dir.join("commondir");
    let common_dir = if common_dir_candidate.is_file() {
        let raw = read_small_file(&common_dir_candidate)?;
        let raw = raw.trim();
        let relative = Path::new(raw);
        let resolved = if relative.is_absolute() {
            relative.to_path_buf()
        } else {
            git_dir.join(relative)
        };
        fs::canonicalize(resolved).ok()?
    } else {
        git_dir
    };
    if !path_within_roots(&common_dir, roots) || !common_dir.is_dir() {
        return None;
    }
    if common_dir.file_name().and_then(|name| name.to_str()) != Some(".git") {
        return None;
    }
    let main_path = fs::canonicalize(common_dir.parent()?).ok()?;
    if !path_within_roots(&main_path, roots) || !main_path.is_dir() {
        return None;
    }
    Some((common_dir, main_path))
}

fn read_small_file(path: &Path) -> Option<String> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if metadata.file_type().is_symlink() || metadata.len() > MAX_GIT_POINTER_BYTES {
        return None;
    }
    fs::read(path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

fn inspect_project(
    main_path: &Path,
    common_dir: &Path,
    roots: &[PathBuf],
    config: &ProjectDiscoveryConfig,
    started: Instant,
) -> Result<(DiscoveredProject, bool), String> {
    let repo = open_read_only(main_path)?;
    let actual_common = fs::canonicalize(repo.common_dir()).map_err(|error| error.to_string())?;
    if actual_common != common_dir {
        return Err("repository common directory changed during discovery".to_owned());
    }
    let head = inspect_head(&repo)?;
    let working_tree = inspect_working_tree(&repo)?;
    let remote = inspect_remote(&repo, &config.gitlab_hosts);

    let mut worktrees = Vec::new();
    let proxies = repo
        .worktrees()
        .map_err(|error| format!("failed to enumerate worktrees: {error}"))?;
    let mut worktree_paths = Vec::new();
    for proxy in proxies {
        let Ok(base) = proxy.base() else {
            continue;
        };
        let Ok(canonical_base) = fs::canonicalize(&base) else {
            continue;
        };
        let Ok(canonical_git_dir) = fs::canonicalize(proxy.git_dir()) else {
            continue;
        };
        if path_within_roots(&canonical_base, roots)
            && path_within_roots(&canonical_git_dir, roots)
            && canonical_base != main_path
        {
            worktree_paths.push(canonical_base);
        }
    }
    worktree_paths.sort();
    worktree_paths.dedup();

    let integration = resolve_integration_branch(
        &repo,
        main_path,
        head.branch.as_deref(),
        &config.integration_branches,
    );

    let mut worktrees_truncated = false;
    for worktree_path in worktree_paths {
        if deadline_reached(started, &config.limits) {
            worktrees_truncated = true;
            break;
        }
        match inspect_linked_worktree(&worktree_path, &integration, started, &config.limits) {
            Ok(worktree) => worktrees.push(worktree),
            Err(error) => {
                worktrees_truncated = true;
                tracing::debug!(
                    path = %worktree_path.display(),
                    error = %error,
                    "skipping linked worktree that could not be inspected"
                );
            }
        }
    }

    let name = main_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "project".to_owned());

    Ok((
        DiscoveredProject {
            name,
            path: main_path.to_string_lossy().into_owned(),
            branch: head.branch,
            detached_head: head.detached,
            head_commit: head.commit,
            working_tree,
            remote,
            worktrees,
        },
        worktrees_truncated,
    ))
}

struct HeadInfo {
    branch: Option<String>,
    detached: bool,
    commit: String,
}

fn inspect_head(repo: &gix::Repository) -> Result<HeadInfo, String> {
    let head = repo.head().map_err(|error| error.to_string())?;
    let detached = head.is_detached();
    let branch = if detached {
        None
    } else {
        head.referent_name().map(|name| {
            let bytes = name.as_bstr();
            let bytes = bytes.strip_prefix(b"refs/heads/").unwrap_or(bytes.as_ref());
            String::from_utf8_lossy(bytes).into_owned()
        })
    };
    let commit = repo
        .head_commit()
        .map_err(|error| format!("HEAD is not resolvable: {error}"))?
        .id
        .to_string();
    Ok(HeadInfo {
        branch,
        detached,
        commit,
    })
}

fn inspect_linked_worktree(
    path: &Path,
    integration: &IntegrationResolution,
    started: Instant,
    limits: &DiscoveryLimits,
) -> Result<ProjectWorktree, String> {
    let repo = open_read_only(path)?;
    let head = inspect_head(&repo)?;
    let working_tree = inspect_working_tree(&repo)?;
    let lifecycle = inspect_lifecycle(&repo, &head, integration, path, started, limits);
    Ok(ProjectWorktree {
        path: path.to_string_lossy().into_owned(),
        branch: head.branch,
        detached_head: head.detached,
        head_commit: Some(head.commit),
        working_tree,
        lifecycle: Some(lifecycle),
    })
}

#[derive(Debug, Clone)]
struct IntegrationResolution {
    branch: Option<String>,
    source: IntegrationBranchSource,
    reason: Option<String>,
    ref_name: Option<String>,
}

fn resolve_integration_branch(
    repo: &gix::Repository,
    main_path: &Path,
    main_branch: Option<&str>,
    overrides: &[IntegrationBranchOverride],
) -> IntegrationResolution {
    let mut workmux_reason: Option<String> = None;
    for entry in overrides {
        let matches = entry.project_path == main_path
            || fs::canonicalize(&entry.project_path)
                .ok()
                .is_some_and(|canonical| canonical == main_path);
        if matches {
            if validate_ref_like(&entry.branch, "integration_branch").is_ok() {
                return IntegrationResolution {
                    branch: Some(entry.branch.clone()),
                    source: IntegrationBranchSource::ExplicitOverride,
                    reason: None,
                    ref_name: None,
                };
            }
            workmux_reason = Some("explicit integration branch override is invalid".to_owned());
        }
    }

    match read_workmux_base_branch(main_path) {
        Ok(Some(branch)) => {
            if validate_ref_like(&branch, "integration_branch").is_ok() {
                return IntegrationResolution {
                    branch: Some(branch),
                    source: IntegrationBranchSource::WorkmuxBaseBranch,
                    reason: None,
                    ref_name: None,
                };
            }
            workmux_reason = Some("workmux base_branch is not a valid branch name".to_owned());
        }
        Ok(None) => {}
        Err(reason) => workmux_reason = Some(reason),
    }

    if let Ok(Some(reference)) = repo.try_find_reference("refs/remotes/origin/HEAD") {
        if let gix::refs::TargetRef::Symbolic(target) = reference.target() {
            let full = target.as_bstr().to_string();
            if let Some(short) = full
                .strip_prefix("refs/remotes/origin/")
                .or_else(|| full.strip_prefix("refs/remotes/"))
            {
                if validate_ref_like(short, "integration_branch").is_ok() {
                    return IntegrationResolution {
                        branch: Some(short.to_owned()),
                        source: IntegrationBranchSource::OriginHead,
                        reason: None,
                        ref_name: Some(full),
                    };
                }
            }
        }
    }

    if let Some(branch) = main_branch {
        if validate_ref_like(branch, "integration_branch").is_ok() {
            return IntegrationResolution {
                branch: Some(branch.to_owned()),
                source: IntegrationBranchSource::MainWorktreeBranch,
                reason: None,
                ref_name: None,
            };
        }
    }

    IntegrationResolution {
        branch: None,
        source: IntegrationBranchSource::Unresolved,
        reason: Some(bounded_reason(workmux_reason.unwrap_or_else(|| {
            "no project-specific integration branch could be resolved".to_owned()
        }))),
        ref_name: None,
    }
}

fn read_workmux_base_branch(main_path: &Path) -> Result<Option<String>, String> {
    let path = main_path.join(".workmux.yaml");
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(None),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("workmux configuration is not a regular file".to_owned());
    }
    if metadata.len() > MAX_WORKMUX_CONFIG_BYTES {
        return Err("workmux configuration exceeds size bound".to_owned());
    }
    let mut options = OpenOptions::new();
    options.read(true).custom_flags(libc::O_NOFOLLOW);
    let file = options
        .open(&path)
        .map_err(|_| "workmux configuration is unreadable".to_owned())?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_WORKMUX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "workmux configuration is unreadable".to_owned())?;
    if bytes.len() as u64 > MAX_WORKMUX_CONFIG_BYTES {
        return Err("workmux configuration exceeds size bound".to_owned());
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| "workmux configuration is not valid UTF-8".to_owned())?;
    let mut found: Option<String> = None;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((key, raw_value)) = line.split_once(':') else {
            continue;
        };
        if key.trim() != "base_branch" {
            continue;
        }
        let value = strip_yaml_scalar(raw_value);
        if value.is_empty() || validate_ref_like(value, "base_branch").is_err() {
            return Err("workmux base_branch is invalid".to_owned());
        }
        if found.as_deref().is_some_and(|existing| existing != value) {
            return Err("workmux base_branch is ambiguous".to_owned());
        }
        found = Some(value.to_owned());
    }
    Ok(found)
}

fn strip_yaml_scalar(raw: &str) -> &str {
    let mut value = raw.trim();
    if let Some((before_comment, _)) = value.split_once(" #") {
        value = before_comment.trim();
    }
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        value = &value[1..value.len() - 1];
    }
    value
}

fn resolve_integration_tip(
    repo: &gix::Repository,
    integration: &IntegrationResolution,
) -> Result<gix::ObjectId, String> {
    let branch = integration
        .branch
        .as_deref()
        .ok_or_else(|| "integration branch unresolved".to_owned())?;
    let candidates: Vec<String> = if let Some(full) = &integration.ref_name {
        vec![full.clone()]
    } else if branch.starts_with("refs/") {
        vec![branch.to_owned()]
    } else {
        vec![
            format!("refs/heads/{branch}"),
            format!("refs/remotes/{branch}"),
            format!("refs/remotes/origin/{branch}"),
        ]
    };
    for name in candidates {
        let Ok(Some(mut reference)) = repo.try_find_reference(name.as_str()) else {
            continue;
        };
        if let Ok(commit) = reference.peel_to_commit() {
            return Ok(commit.id);
        }
    }
    Err("integration branch ref not found locally".to_owned())
}

fn inspect_lifecycle(
    repo: &gix::Repository,
    head: &HeadInfo,
    integration: &IntegrationResolution,
    path: &Path,
    started: Instant,
    limits: &DiscoveryLimits,
) -> WorktreeLifecycle {
    let integration_branch = integration.branch.clone();
    let integration_branch_source = integration.source;
    let mut integration_branch_reason = integration.reason.clone();
    let head_id = repo.head_id().ok().map(|id| id.detach());
    let mut merge_state = WorktreeMergeState::Unknown;
    let mut merge_reason: Option<String> = None;
    let shallow = repo.is_shallow();

    if integration.branch.is_none() {
        merge_reason = Some(bounded_reason(
            integration_branch_reason
                .clone()
                .unwrap_or_else(|| "integration branch unresolved".to_owned()),
        ));
    } else if shallow {
        merge_reason =
            Some("shallow repository history is insufficient for merge comparison".to_owned());
    } else if deadline_reached(started, limits) {
        merge_reason = Some("discovery time budget exhausted before merge comparison".to_owned());
    } else {
        match resolve_integration_tip(repo, integration) {
            Err(reason) => {
                integration_branch_reason = Some(bounded_reason(&reason));
                merge_reason = Some(bounded_reason(&reason));
            }
            Ok(integration_tip) => match head_id {
                Some(head_id) if head_id == integration_tip => {
                    merge_state = WorktreeMergeState::Merged;
                }
                Some(head_id) => {
                    match is_ancestor_bounded(repo, head_id, integration_tip, started, limits) {
                        Ok(true) => {
                            merge_state = WorktreeMergeState::Merged;
                        }
                        Ok(false) => {
                            merge_state = WorktreeMergeState::Unmerged;
                            merge_reason = Some(
                            "worktree HEAD is not reachable from the integration branch tip in local history; squash or cherry-picked changes require manual verification"
                                .to_owned(),
                        );
                        }
                        Err(reason) => {
                            merge_reason = Some(bounded_reason(reason));
                        }
                    }
                }
                None => {
                    merge_reason =
                        Some("worktree HEAD is not resolvable for merge comparison".to_owned());
                }
            },
        }
    }

    let mut unpushed_state = WorktreeUnpushedState::Unknown;
    let mut unpushed_commits = None;
    let mut unpushed_commits_truncated = false;
    let mut upstream_ref = None;
    let unpushed_reason: Option<String>;
    if head.detached || head.branch.is_none() {
        unpushed_reason = Some("detached HEAD has no configured upstream branch".to_owned());
    } else if shallow {
        unpushed_reason =
            Some("shallow repository history is insufficient for unpushed comparison".to_owned());
    } else if deadline_reached(started, limits) {
        unpushed_reason =
            Some("discovery time budget exhausted before unpushed comparison".to_owned());
    } else {
        match resolve_upstream_tracking_ref(repo, head.branch.as_deref().unwrap_or_default()) {
            Err(reason) => unpushed_reason = Some(bounded_reason(reason)),
            Ok(None) => {
                unpushed_reason = Some("no configured local upstream tracking ref".to_owned())
            }
            Ok(Some(name)) => {
                upstream_ref = Some(name.clone());
                match resolve_ref_tip(repo, &name) {
                    Err(reason) => unpushed_reason = Some(bounded_reason(reason)),
                    Ok(upstream_tip) => match head_id {
                        None => {
                            unpushed_reason = Some("worktree HEAD is not resolvable".to_owned())
                        }
                        Some(head_id) if head_id == upstream_tip => {
                            unpushed_state = WorktreeUnpushedState::None;
                            unpushed_reason = None;
                        }
                        Some(head_id) => {
                            match count_ahead_commits(repo, head_id, upstream_tip, started, limits)
                            {
                                Ok((0, _)) => {
                                    unpushed_state = WorktreeUnpushedState::None;
                                    unpushed_reason = None;
                                }
                                Ok((count, truncated)) => {
                                    unpushed_state = WorktreeUnpushedState::Some;
                                    unpushed_commits = Some(count);
                                    unpushed_commits_truncated = truncated;
                                    unpushed_reason = truncated.then(|| {
                                    format!("unpushed commit count reached bound of {MAX_LIFECYCLE_UNPUSHED_COMMITS}")
                                });
                                }
                                Err(reason) => unpushed_reason = Some(bounded_reason(reason)),
                            }
                        }
                    },
                }
            }
        }
    }

    let (last_observed_activity_unix_ms, activity_reason) = inspect_activity(repo, path, head);

    WorktreeLifecycle {
        integration_branch,
        integration_branch_source,
        integration_branch_reason,
        merge_state,
        merge_reason,
        unpushed_state,
        unpushed_commits,
        unpushed_commits_truncated,
        upstream_ref,
        unpushed_reason,
        last_observed_activity_unix_ms,
        activity_reason,
    }
}

fn resolve_upstream_tracking_ref(
    repo: &gix::Repository,
    branch: &str,
) -> Result<Option<String>, String> {
    if branch.is_empty() {
        return Ok(None);
    }
    let full = gix::refs::FullName::try_from(format!("refs/heads/{branch}"))
        .map_err(|_| "branch name is invalid for upstream lookup".to_owned())?;
    if let Some(Ok(name)) =
        repo.branch_remote_tracking_ref_name(full.as_ref(), gix::remote::Direction::Fetch)
    {
        return Ok(Some(name.as_bstr().to_string()));
    }
    let config = repo.config_snapshot();
    let remote_key = format!("branch.{branch}.remote");
    let merge_key = format!("branch.{branch}.merge");
    let Some(remote) = config.string(remote_key.as_str()) else {
        return Ok(None);
    };
    let Some(merge) = config.string(merge_key.as_str()) else {
        return Ok(None);
    };
    let remote = remote.to_string();
    let merge = merge.to_string();
    let Some(branch_on_remote) = merge.strip_prefix("refs/heads/") else {
        return Ok(None);
    };
    let candidate = if remote == "." {
        format!("refs/heads/{branch_on_remote}")
    } else {
        format!("refs/remotes/{remote}/{branch_on_remote}")
    };
    if validate_ref_like(&candidate, "upstream_ref").is_ok() {
        Ok(Some(candidate))
    } else {
        Ok(None)
    }
}

fn resolve_ref_tip(repo: &gix::Repository, name: &str) -> Result<gix::ObjectId, String> {
    let Some(mut reference) = repo
        .try_find_reference(name)
        .map_err(|_| "upstream ref lookup failed".to_owned())?
    else {
        return Err("configured local upstream ref is missing".to_owned());
    };
    reference
        .peel_to_commit()
        .map(|commit| commit.id)
        .map_err(|_| "upstream ref does not resolve to a commit".to_owned())
}

fn is_ancestor_bounded(
    repo: &gix::Repository,
    ancestor: gix::ObjectId,
    descendant: gix::ObjectId,
    started: Instant,
    limits: &DiscoveryLimits,
) -> Result<bool, String> {
    const MAX_ANCESTRY_COMMITS: u32 = 4096;
    let walk = repo
        .rev_walk([descendant])
        .use_commit_graph(true)
        .all()
        .map_err(|_| "integration branch ancestry walk failed".to_owned())?;
    let mut inspected = 0_u32;
    for item in walk {
        if deadline_reached(started, limits) {
            return Err("discovery time budget exhausted during merge comparison".to_owned());
        }
        let info = item.map_err(|_| "integration branch ancestry walk failed".to_owned())?;
        if info.id == ancestor {
            return Ok(true);
        }
        inspected = inspected.saturating_add(1);
        if inspected >= MAX_ANCESTRY_COMMITS {
            return Err(format!(
                "integration branch ancestry check exceeded bound of {MAX_ANCESTRY_COMMITS} commits"
            ));
        }
    }
    Ok(false)
}

fn count_ahead_commits(
    repo: &gix::Repository,
    head_id: gix::ObjectId,
    upstream_tip: gix::ObjectId,
    started: Instant,
    limits: &DiscoveryLimits,
) -> Result<(u32, bool), String> {
    let walk = repo
        .rev_walk([head_id])
        .with_hidden([upstream_tip])
        .all()
        .map_err(|_| "unpushed commit walk failed".to_owned())?;
    let mut count = 0_u32;
    let mut truncated = false;
    for item in walk {
        if deadline_reached(started, limits) {
            return Err("discovery time budget exhausted during unpushed comparison".to_owned());
        }
        if item.is_err() {
            return Err("unpushed commit walk failed".to_owned());
        }
        if count >= MAX_LIFECYCLE_UNPUSHED_COMMITS {
            truncated = true;
            break;
        }
        count = count.saturating_add(1);
        if count >= MAX_LIFECYCLE_UNPUSHED_COMMITS {
            truncated = true;
            break;
        }
    }
    // Distinguish exactly-at-bound from more-than-bound conservatively: at
    // bound we report the count as truncated evidence rather than guessing.
    Ok((count, truncated))
}

fn inspect_activity(
    repo: &gix::Repository,
    path: &Path,
    _head: &HeadInfo,
) -> (Option<u64>, Option<String>) {
    let mut timestamps: Vec<u64> = Vec::new();
    if let Ok(commit) = repo.head_commit() {
        if let Ok(time) = commit.time() {
            if time.seconds > 0 {
                timestamps.push((time.seconds as u64).saturating_mul(1000));
            }
        }
    }
    let mut candidates: Vec<PathBuf> = vec![path.to_path_buf()];
    if let Some(workdir) = repo.workdir() {
        candidates.push(workdir.to_path_buf());
    }
    let git_dir = repo.git_dir().to_path_buf();
    candidates.push(git_dir.clone());
    candidates.push(git_dir.join("HEAD"));
    candidates.push(git_dir.join("index"));
    for candidate in candidates {
        if let Ok(modified) =
            fs::symlink_metadata(&candidate).and_then(|metadata| metadata.modified())
        {
            if let Ok(duration) = modified.duration_since(UNIX_EPOCH) {
                let millis = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
                if millis > 0 {
                    timestamps.push(millis);
                }
            }
        }
    }
    match timestamps.into_iter().max() {
        Some(timestamp) => (Some(timestamp), None),
        None => (
            None,
            Some("no reliable worktree activity timestamp was available".to_owned()),
        ),
    }
}

fn open_read_only(path: &Path) -> Result<gix::Repository, String> {
    let options = gix::open::Options::isolated().config_overrides([
        "core.autocrlf=false",
        "core.safecrlf=false",
        "core.fsmonitor=false",
        "core.untrackedCache=false",
    ]);
    let mut repo = gix::open_opts(path, options).map_err(|error| error.to_string())?;
    if repo.is_bare() || repo.workdir().is_none() {
        return Err("bare repository has no working tree".to_owned());
    }
    {
        let mut snapshot = repo.config_snapshot_mut();
        let filter_sections: Vec<_> = snapshot
            .sections_and_ids_by_name("filter")
            .into_iter()
            .flatten()
            .map(|(_, id)| id)
            .collect();
        for id in filter_sections {
            snapshot.remove_section_by_id(id);
        }
    }
    Ok(repo)
}

fn inspect_working_tree(repo: &gix::Repository) -> Result<WorkingTreeStatus, String> {
    let index = repo.index_or_empty().map_err(|error| error.to_string())?;
    let mut conflicted = 0_u32;
    let mut conflicting_paths: HashSet<Vec<u8>> = HashSet::new();
    for entry in index.entries() {
        if entry.stage_raw() != 0 {
            let path = entry.path(&index);
            if conflicting_paths.insert(path.as_bytes().to_vec()) {
                conflicted = conflicted.saturating_add(1);
            }
        }
    }

    let head_tree_id = repo
        .head_tree_id()
        .map_err(|error| format!("HEAD tree is not resolvable: {error}"))?;
    let mut staged = 0_u32;
    repo.tree_index_status(
        &head_tree_id,
        &index,
        None,
        gix::status::tree_index::TrackRenames::Disabled,
        |_, _, _| {
            staged = staged.saturating_add(1);
            Ok::<_, std::convert::Infallible>(std::ops::ControlFlow::Continue(()))
        },
    )
    .map_err(|error| format!("failed to inspect index status: {error}"))?;

    let mut unstaged = 0_u32;
    let mut untracked = 0_u32;
    let platform = repo
        .status(gix::progress::Discard)
        .map_err(|error| format!("failed to initialize status inspection: {error}"))?
        .untracked_files(UntrackedFiles::Files)
        .index_worktree_submodules(None)
        .index_worktree_rewrites(None)
        .index_worktree_options_mut(|options| {
            options.thread_limit = Some(1);
        });
    let iter = platform
        .into_index_worktree_iter(Vec::new())
        .map_err(|error| format!("failed to inspect working tree status: {error}"))?;
    for item in iter {
        let item = item.map_err(|error| format!("working tree status failed: {error}"))?;
        match item.summary() {
            Some(Summary::Added) => {
                // Git does not report empty directories as untracked, and file-level
                // counting (`--untracked-files=all`) counts each untracked file once.
                let is_untracked_entry = match &item {
                    StatusItem::DirectoryContents { entry, .. } => {
                        entry.property != Some(DirEntryProperty::EmptyDirectory)
                            && !matches!(entry.disk_kind, Some(DirEntryKind::Directory))
                    }
                    _ => true,
                };
                if is_untracked_entry {
                    untracked = untracked.saturating_add(1);
                }
            }
            Some(Summary::Removed | Summary::Modified | Summary::TypeChange) => {
                unstaged = unstaged.saturating_add(1);
            }
            Some(Summary::Renamed | Summary::Copied) => {
                unstaged = unstaged.saturating_add(1);
            }
            Some(Summary::Conflict) => {
                if conflicted == 0 {
                    conflicted = 1;
                }
            }
            Some(Summary::IntentToAdd) | None => {}
        }
    }

    let has_conflicts = conflicted > 0;
    Ok(WorkingTreeStatus {
        clean: staged == 0 && unstaged == 0 && untracked == 0 && !has_conflicts,
        staged,
        unstaged,
        untracked,
        conflicted,
        has_conflicts,
    })
}

fn inspect_remote(repo: &gix::Repository, gitlab_hosts: &[String]) -> RemoteInfo {
    let remote_names: Vec<String> = repo
        .remote_names()
        .into_iter()
        .map(|name| name.to_string())
        .collect();
    let selected = remote_names
        .iter()
        .find(|name| name.as_str() == "origin")
        .or_else(|| remote_names.first());
    let Some(selected) = selected else {
        return RemoteInfo {
            provider: RemoteProvider::Unknown,
            sanitized_url: None,
        };
    };
    let snapshot = repo.config_snapshot();
    let key = format!("remote.{selected}.url");
    let Some(url) = snapshot.string(key.as_str()) else {
        return RemoteInfo {
            provider: RemoteProvider::Unknown,
            sanitized_url: None,
        };
    };
    let raw = url.to_string();
    classify_remote_url(&raw, gitlab_hosts)
}

/// Classify and sanitize a remote URL without exposing credentials.
#[must_use]
pub fn classify_remote_url(raw: &str, gitlab_hosts: &[String]) -> RemoteInfo {
    let unknown = RemoteInfo {
        provider: RemoteProvider::Unknown,
        sanitized_url: None,
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return unknown;
    }

    let (hostport, path) = if let Some((scheme, rest)) = raw.split_once("://") {
        if scheme.eq_ignore_ascii_case("file") {
            return unknown;
        }
        let rest = strip_query_and_fragment(rest);
        let (authority, path) = match rest.split_once('/') {
            Some((authority, path)) => (authority, path),
            None => (rest, ""),
        };
        let hostport = match authority.rsplit_once('@') {
            Some((_, hostport)) => hostport,
            None => authority,
        };
        (hostport.to_owned(), path.to_owned())
    } else if raw.starts_with(['/', '.', '~']) {
        return unknown;
    } else {
        let first_slash = raw.find(['/', '\\']).unwrap_or(raw.len());
        let host_start = raw[..first_slash]
            .rfind('@')
            .map_or(0, |position| position + 1);
        let Some(relative_colon) = raw[host_start..].find(':') else {
            return unknown;
        };
        let colon = host_start + relative_colon;
        let hostport = &raw[host_start..colon];
        let rest = &raw[colon + 1..];
        if hostport.is_empty() || hostport.contains(['/', '\\', '@']) || rest.starts_with('\\') {
            return unknown;
        }
        let path = strip_query_and_fragment(rest);
        (hostport.to_owned(), path.to_owned())
    };

    let hostport = normalize_hostport(&hostport);
    if hostport.is_empty()
        || hostport.chars().any(char::is_whitespace)
        || hostport.contains(['/', '\\', '@', '?', '#'])
    {
        return unknown;
    }
    let path = normalize_repo_path(&path);
    let sanitized = if path.is_empty() {
        hostport.clone()
    } else {
        format!("{hostport}/{path}")
    };

    let host = host_without_port(&hostport);
    let provider = if host == "github.com" {
        RemoteProvider::Github
    } else if host == "gitlab.com" || is_configured_gitlab(&hostport, &host, gitlab_hosts) {
        RemoteProvider::Gitlab
    } else {
        RemoteProvider::Other
    };

    RemoteInfo {
        provider,
        sanitized_url: Some(sanitized),
    }
}

fn strip_query_and_fragment(value: &str) -> &str {
    let end = value.find(['?', '#']).unwrap_or(value.len());
    &value[..end]
}

fn normalize_hostport(hostport: &str) -> String {
    let mut hostport = hostport.trim().to_ascii_lowercase();
    for default_port in [":80", ":443"] {
        if hostport.ends_with(default_port) && !hostport.starts_with('[') {
            hostport.truncate(hostport.len() - default_port.len());
            break;
        }
    }
    hostport
}

fn normalize_repo_path(path: &str) -> String {
    let path = strip_query_and_fragment(path);
    let mut path = path.trim_matches('/').trim_end_matches('/').to_owned();
    if let Some(stripped) = path.strip_suffix(".git") {
        path = stripped.trim_end_matches('/').to_owned();
    }
    path
}

fn host_without_port(hostport: &str) -> String {
    if let Some(rest) = hostport.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return format!("[{}]", &rest[..end]);
        }
    }
    if let Some((host, port)) = hostport.rsplit_once(':') {
        if !port.is_empty() && port.chars().all(|ch| ch.is_ascii_digit()) {
            return host.to_owned();
        }
    }
    hostport.to_owned()
}

fn is_configured_gitlab(hostport: &str, host: &str, gitlab_hosts: &[String]) -> bool {
    gitlab_hosts.iter().any(|configured| {
        let configured = configured.trim().to_ascii_lowercase();
        if configured.contains(':') {
            configured == hostport
        } else {
            configured == host
        }
    })
}

fn path_within_roots(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

fn deadline_reached(started: Instant, limits: &DiscoveryLimits) -> bool {
    started.elapsed() >= limits.timeout
}

#[cfg(test)]
mod tests {
    use super::*;
    use moto_dev_center_core::RemoteProvider;
    use std::time::Duration;

    #[test]
    fn sanitizes_https_credentials_and_identifies_github() {
        let info = classify_remote_url(
            "https://user:super-secret-token@github.com/Example/Repo.git?token=abc#frag",
            &[],
        );
        assert_eq!(info.provider, RemoteProvider::Github);
        assert_eq!(
            info.sanitized_url.as_deref(),
            Some("github.com/Example/Repo")
        );
        let rendered = serde_json::to_string(&info).expect("remote serializes");
        assert!(!rendered.contains("secret"));
        assert!(!rendered.contains("token"));
        assert!(!rendered.contains("user"));
    }

    #[test]
    fn sanitizes_ssh_and_scp_like_remotes_and_identifies_gitlab() {
        for raw in [
            "ssh://git@github.com/org/repo.git",
            "git@github.com:org/repo.git",
        ] {
            let info = classify_remote_url(raw, &[]);
            assert_eq!(info.provider, RemoteProvider::Github);
            assert_eq!(info.sanitized_url.as_deref(), Some("github.com/org/repo"));
        }
        let gitlab = classify_remote_url("https://token@gitlab.com/group/project.git", &[]);
        assert_eq!(gitlab.provider, RemoteProvider::Gitlab);
        assert_eq!(
            gitlab.sanitized_url.as_deref(),
            Some("gitlab.com/group/project")
        );
    }

    #[test]
    fn recognizes_configured_self_hosted_gitlab_and_other_hosts() {
        let hosts = vec![
            "gitlab.internal:8443".to_owned(),
            "code.example.com".to_owned(),
        ];
        let self_hosted =
            classify_remote_url("https://token@gitlab.internal:8443/team/repo.git", &hosts);
        assert_eq!(self_hosted.provider, RemoteProvider::Gitlab);
        assert_eq!(
            self_hosted.sanitized_url.as_deref(),
            Some("gitlab.internal:8443/team/repo")
        );
        let no_port = classify_remote_url("git@code.example.com:team/repo.git", &hosts);
        assert_eq!(no_port.provider, RemoteProvider::Gitlab);

        let other = classify_remote_url("https://example.org/team/repo.git", &hosts);
        assert_eq!(other.provider, RemoteProvider::Other);
        assert_eq!(
            other.sanitized_url.as_deref(),
            Some("example.org/team/repo")
        );
    }

    #[test]
    fn scp_like_remotes_with_userinfo_do_not_leak_credentials() {
        let info = classify_remote_url("user:super-secret@code.example.com:team/repo.git", &[]);
        assert_eq!(info.provider, RemoteProvider::Other);
        assert_eq!(
            info.sanitized_url.as_deref(),
            Some("code.example.com/team/repo")
        );
        let rendered = serde_json::to_string(&info).expect("serializes");
        assert!(!rendered.contains("secret"));
        assert!(!rendered.contains("user"));
    }

    #[test]
    fn local_or_missing_remotes_are_unknown_without_url() {
        for raw in [
            "",
            "/srv/git/repo.git",
            "./local",
            "file:///srv/git/repo.git",
            "not a url",
        ] {
            let info = classify_remote_url(raw, &[]);
            assert_eq!(info.provider, RemoteProvider::Unknown);
            assert_eq!(info.sanitized_url, None);
        }
    }

    #[test]
    fn empty_configuration_returns_empty_projects() {
        let snapshot = collect_projects(&ProjectDiscoveryConfig::default()).expect("collects");
        assert!(snapshot.projects.is_empty());
        assert!(!snapshot.truncated);
        assert!(snapshot.collected_at_unix_ms > 0);
    }

    #[test]
    fn missing_roots_are_skipped() {
        let config = ProjectDiscoveryConfig::new(
            vec![PathBuf::from("/definitely/not/a/moto/project/root")],
            Vec::new(),
            DiscoveryLimits::default(),
        );
        let snapshot = collect_projects(&config).expect("collects");
        assert!(snapshot.projects.is_empty());
        assert!(!snapshot.truncated);
    }

    #[test]
    fn deadline_and_limits_are_enforced() {
        let limits = DiscoveryLimits {
            max_depth: 1,
            max_entries: 1,
            max_projects: 1,
            timeout: Duration::from_millis(1),
        };
        let config = ProjectDiscoveryConfig::new(vec![std::env::temp_dir()], Vec::new(), limits);
        let snapshot = collect_projects(&config).expect("collects");
        assert!(snapshot.projects.len() <= 1);
    }
}
