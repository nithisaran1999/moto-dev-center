//! Read-only discovery of local Git repositories and linked worktrees.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gix::bstr::ByteSlice;
use gix::dir::entry::{Kind as DirEntryKind, Property as DirEntryProperty};
use gix::status::UntrackedFiles;
use gix::status::index_worktree::Item as StatusItem;
use gix::status::index_worktree::iter::Summary;
use moto_dev_center_core::{
    DiscoveredProject, ProjectDiscoverySnapshot, ProjectWorktree, RemoteInfo, RemoteProvider,
    WorkingTreeStatus,
};

use crate::environment::detect_current_environment;
use crate::limits::DiscoveryLimits;

const MAX_GIT_POINTER_BYTES: u64 = 4096;
const PRUNED_DIRECTORIES: &[&str] = &["node_modules", "target", ".git"];

/// Configuration controlling project discovery.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectDiscoveryConfig {
    /// Explicitly configured roots to scan.
    pub roots: Vec<PathBuf>,
    /// Additional self-hosted GitLab host identifiers.
    pub gitlab_hosts: Vec<String>,
    /// Bounded discovery limits.
    pub limits: DiscoveryLimits,
}

impl ProjectDiscoveryConfig {
    /// Build a discovery configuration from explicit values.
    #[must_use]
    pub fn new(roots: Vec<PathBuf>, gitlab_hosts: Vec<String>, limits: DiscoveryLimits) -> Self {
        Self {
            roots,
            gitlab_hosts,
            limits,
        }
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
            Ok(project) => projects.push(project),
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
) -> Result<DiscoveredProject, String> {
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

    for worktree_path in worktree_paths {
        if deadline_reached(started, &config.limits) {
            break;
        }
        match inspect_linked_worktree(&worktree_path) {
            Ok(worktree) => worktrees.push(worktree),
            Err(error) => {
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

    Ok(DiscoveredProject {
        name,
        path: main_path.to_string_lossy().into_owned(),
        branch: head.branch,
        detached_head: head.detached,
        head_commit: head.commit,
        working_tree,
        remote,
        worktrees,
    })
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

fn inspect_linked_worktree(path: &Path) -> Result<ProjectWorktree, String> {
    let repo = open_read_only(path)?;
    let head = inspect_head(&repo)?;
    let working_tree = inspect_working_tree(&repo)?;
    Ok(ProjectWorktree {
        path: path.to_string_lossy().into_owned(),
        branch: head.branch,
        detached_head: head.detached,
        head_commit: Some(head.commit),
        working_tree,
    })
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
