//! Safe manual workspace-creation preflight, preview, confirmation, and fixed
//! non-force Git execution.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use moto_dev_center_core::operations::{
    Blocker, BlockerCode, DEFAULT_PROTECTED_BRANCHES, EXECUTION_TIMEOUT_MS, MAX_PROTECTED_BRANCHES,
    OPERATOR_SCHEMA_VERSION, OperationAction, OperationOutcome, OperatorOutcome, OperatorPlan,
    PreviewOutcome, bounded_message, branch_directory_name, operator_plan_fingerprint,
    validate_branch_name, validate_canonical_path, validate_commit_id, validate_fingerprint,
};

use crate::git::{GitOutput, GitRunner};

const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const MAX_HOOK_ENTRIES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorRequest {
    pub project_path: String,
    pub worktree_root: String,
    pub base_branch: String,
    pub new_branch: String,
    /// Additional protected branch names; `main` and `master` are always included.
    pub extra_protected_branches: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateRequest {
    pub request: OperatorRequest,
    pub expected_fingerprint: Option<String>,
    pub confirmed: bool,
}

#[derive(Debug, Clone)]
struct PrimaryHead {
    symbolic: Option<String>,
    commit: String,
}

#[derive(Debug, Clone)]
struct Preflight {
    plan: Option<OperatorPlan>,
    blockers: Vec<Blocker>,
    primary_head: Option<PrimaryHead>,
}

/// Run a strictly read-only preview. Never creates state, locks, refs, or files.
#[must_use]
pub fn preview_workspace(request: &OperatorRequest) -> PreviewOutcome {
    let preflight = build_preflight(request);
    PreviewOutcome {
        plan: preflight.plan,
        blockers: preflight.blockers,
    }
}

/// Revalidate, require an explicit fingerprint from preview and confirmation,
/// revalidate immediately before mutation, then execute fixed non-force Git.
#[must_use]
pub fn create_workspace(request: &CreateRequest) -> OperatorOutcome {
    let mut prechecks: Vec<Blocker> = Vec::new();
    if !request.confirmed {
        prechecks.push(Blocker::new(
            BlockerCode::ConfirmationRequired,
            "creation requires explicit --confirm after reviewing preview output",
        ));
    }
    match request.expected_fingerprint.as_deref() {
        None => prechecks.push(Blocker::new(
            BlockerCode::InvalidInput,
            "creation requires --expected-fingerprint from preview output",
        )),
        Some(value) => {
            if let Err(message) = validate_fingerprint(value) {
                prechecks.push(Blocker::new(BlockerCode::InvalidInput, message));
            }
        }
    }

    let first = build_preflight(&request.request);
    if !prechecks.is_empty() || !first.blockers.is_empty() {
        let mut blockers = first.blockers.clone();
        blockers.extend(prechecks);
        return rejected_outcome(
            first.plan,
            blockers,
            "creation rejected before any repository mutation; review blockers and preview again",
        );
    }
    let first_plan = first.plan.clone().expect("plan exists when no blockers");
    let expected = request
        .expected_fingerprint
        .as_deref()
        .expect("validated expected fingerprint");
    if first_plan.fingerprint != expected {
        return rejected_outcome(
            Some(first_plan),
            vec![Blocker::new(
                BlockerCode::PlanMismatch,
                "expected fingerprint does not match the current validated preview plan",
            )],
            "creation rejected before any repository mutation; run preview again and review the new plan",
        );
    }

    // Revalidate immediately before mutation. Any concurrent repository/path
    // state change after the preview or first validation blocks creation.
    let second = build_preflight(&request.request);
    if !second.blockers.is_empty() {
        return rejected_outcome(
            second.plan,
            second.blockers,
            "creation rejected before any repository mutation during final revalidation",
        );
    }
    let plan = second.plan.clone().expect("plan exists when no blockers");
    if plan.fingerprint != first_plan.fingerprint || plan.fingerprint != expected {
        return rejected_outcome(
            Some(plan),
            vec![Blocker::new(
                BlockerCode::PlanMismatch,
                "repository state changed after preview; run preview again before creation",
            )],
            "creation rejected before any repository mutation; run preview again and review the new plan",
        );
    }
    let primary_head = second
        .primary_head
        .clone()
        .expect("primary head exists when preflight succeeds");

    execute_creation(&plan, &primary_head)
}

fn rejected_outcome(
    plan: Option<OperatorPlan>,
    blockers: Vec<Blocker>,
    guidance: &str,
) -> OperatorOutcome {
    OperatorOutcome {
        action: OperationAction::CreateWorkspace,
        outcome: OperationOutcome::Rejected,
        plan,
        blockers,
        message: bounded_message(
            "workspace creation was rejected; no worktree or branch was created",
        ),
        recovery_guidance: Some(bounded_message(guidance)),
    }
}

fn execute_creation(plan: &OperatorPlan, before_head: &PrimaryHead) -> OperatorOutcome {
    let project = Path::new(&plan.project_path);
    let runner = match GitRunner::with_timeout_ms(EXECUTION_TIMEOUT_MS) {
        Ok(runner) => runner,
        Err(error) => {
            return failed_before_mutation(format!("fixed Git runner unavailable: {error}"));
        }
    };

    let mutation = runner.run(
        project,
        &[
            "worktree",
            "add",
            "--no-track",
            "-b",
            &plan.new_branch,
            &plan.worktree_path,
            &plan.base_commit,
        ],
    );
    let output = match mutation {
        Ok(output) => output,
        Err(error) => {
            let artifacts = creation_artifacts_exist(plan);
            return failure_outcome(plan, artifacts, format!("Git execution error: {error}"));
        }
    };

    if output.timed_out || !output.success {
        let artifacts = creation_artifacts_exist(plan);
        let reason = if output.timed_out {
            "Git worktree creation timed out".to_owned()
        } else {
            format!(
                "Git worktree creation failed{}",
                command_failure_detail(&output)
            )
        };
        return failure_outcome(plan, artifacts, reason);
    }

    // Verify postconditions through fresh fixed-argv read-only Git calls.
    match verify_created(plan, before_head) {
        Ok(()) => OperatorOutcome {
            action: OperationAction::CreateWorkspace,
            outcome: OperationOutcome::Succeeded,
            plan: Some(plan.clone()),
            blockers: Vec::new(),
            message: bounded_message(
                "worktree and branch created by manual operator CLI as the workspace owner",
            ),
            recovery_guidance: Some(bounded_message(
                "No Workmux, tmux, container, dependency, Pi, or agent was launched. Moto Dev Center will discover the worktree after its next read-only collector/workspace-metadata refresh; use normal owner Git/Workmux/DevContainer workflows manually.",
            )),
        },
        Err(message) => {
            let artifacts = creation_artifacts_exist(plan);
            failure_outcome(
                plan,
                artifacts,
                format!("postcondition verification failed: {message}"),
            )
        }
    }
}

fn failed_before_mutation(message: String) -> OperatorOutcome {
    OperatorOutcome {
        action: OperationAction::CreateWorkspace,
        outcome: OperationOutcome::Failed,
        plan: None,
        blockers: vec![Blocker::new(BlockerCode::InspectionFailed, message.clone())],
        message: bounded_message(&message),
        recovery_guidance: Some(bounded_message(
            "No repository mutation was attempted. Fix the environment issue and run preview again; the CLI never retries automatically.",
        )),
    }
}

fn failure_outcome(plan: &OperatorPlan, artifacts: bool, message: String) -> OperatorOutcome {
    let outcome = if artifacts {
        OperationOutcome::PartialFailure
    } else {
        OperationOutcome::Failed
    };
    let guidance = if artifacts {
        "Inspect manually with `git worktree list`, `git branch --list`, and the target path. The CLI did not retry, delete, or force anything. If both branch and worktree exist, leave or remove them deliberately as the repository owner after review."
    } else {
        "No branch or worktree is expected to exist. Inspect with `git worktree list` and `git branch --list` before retrying manually; the CLI does not retry, delete, or force anything."
    };
    OperatorOutcome {
        action: OperationAction::CreateWorkspace,
        outcome,
        plan: Some(plan.clone()),
        blockers: vec![Blocker::new(BlockerCode::InspectionFailed, message.clone())],
        message: bounded_message(&message),
        recovery_guidance: Some(bounded_message(guidance)),
    }
}

fn command_failure_detail(output: &GitOutput) -> String {
    let code = output.code.map_or_else(
        || "without exit code".to_owned(),
        |code| format!("with exit code {code}"),
    );
    let stderr = output.stderr_trimmed();
    if stderr.is_empty() {
        format!(" {code}")
    } else {
        let line = stderr.lines().next().unwrap_or("");
        format!(" {code}: {}", bounded_message(line))
    }
}

fn creation_artifacts_exist(plan: &OperatorPlan) -> bool {
    if fs::symlink_metadata(&plan.worktree_path).is_ok() {
        return true;
    }
    let project = Path::new(&plan.project_path);
    let loose_ref = project
        .join(".git")
        .join("refs")
        .join("heads")
        .join(&plan.new_branch);
    if fs::symlink_metadata(&loose_ref).is_ok() {
        return true;
    }
    match GitRunner::inspection() {
        Ok(runner) => runner
            .run(
                project,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{}", plan.new_branch),
                ],
            )
            .is_ok_and(|output| output.success),
        Err(_) => false,
    }
}

fn verify_created(plan: &OperatorPlan, before_head: &PrimaryHead) -> Result<(), String> {
    let project = Path::new(&plan.project_path);
    let target = Path::new(&plan.worktree_path);
    let target_meta =
        fs::symlink_metadata(target).map_err(|_| "created worktree path is missing".to_owned())?;
    if target_meta.file_type().is_symlink() || !target_meta.is_dir() {
        return Err("created worktree path is not a real directory".to_owned());
    }
    if target_meta.uid() != current_euid() {
        return Err("created worktree is not owned by the workspace owner".to_owned());
    }
    let canonical = fs::canonicalize(target)
        .map_err(|_| "created worktree path cannot be canonicalized".to_owned())?;
    if canonical != target {
        return Err("created worktree path is not canonical".to_owned());
    }

    let runner = GitRunner::inspection()?;
    let run_check = |project: &Path, args: &[&str]| -> Result<GitOutput, String> {
        let output = runner.run(project, args)?;
        if output.timed_out {
            return Err("Git verification timed out".to_owned());
        }
        if !output.success {
            return Err(format!(
                "Git verification command failed{}",
                command_failure_detail(&output)
            ));
        }
        Ok(output)
    };

    run_check(target, &["rev-parse", "--is-inside-work-tree"])?;
    let top = run_check(target, &["rev-parse", "--show-toplevel"])?;
    if top.stdout_trimmed() != plan.worktree_path {
        return Err("created worktree top-level path mismatch".to_owned());
    }
    let branch = run_check(target, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    if branch.stdout_trimmed() != plan.new_branch {
        return Err("created worktree is not on the requested branch".to_owned());
    }
    let head = run_check(target, &["rev-parse", "HEAD"])?;
    if head.stdout_trimmed() != plan.base_commit {
        return Err("created branch HEAD does not match the pinned base commit".to_owned());
    }
    let branch_ref = run_check(
        project,
        &[
            "rev-parse",
            "--verify",
            &format!("refs/heads/{}", plan.new_branch),
        ],
    )?;
    if branch_ref.stdout_trimmed() != plan.base_commit {
        return Err("created branch ref does not point at the pinned base commit".to_owned());
    }
    let base_ref = run_check(
        project,
        &[
            "rev-parse",
            "--verify",
            &format!("refs/heads/{}", plan.base_branch),
        ],
    )?;
    if base_ref.stdout_trimmed() != plan.base_commit {
        return Err("base branch changed concurrently during creation".to_owned());
    }
    let after_commit = run_check(project, &["rev-parse", "HEAD"])?;
    if after_commit.stdout_trimmed() != before_head.commit {
        return Err("primary repository HEAD changed during creation".to_owned());
    }
    let after_symbolic = optional_symbolic_ref(&runner, project)?;
    if after_symbolic != before_head.symbolic {
        return Err("primary repository checked-out branch changed during creation".to_owned());
    }
    Ok(())
}

fn optional_symbolic_ref(runner: &GitRunner, project: &Path) -> Result<Option<String>, String> {
    let output = runner.run(project, &["symbolic-ref", "--quiet", "HEAD"])?;
    if output.timed_out {
        return Err("Git symbolic-ref timed out".to_owned());
    }
    if output.success {
        let value = output.stdout_trimmed();
        if value.is_empty() || !value.starts_with("refs/heads/") {
            return Err("unexpected symbolic HEAD reference".to_owned());
        }
        Ok(Some(value.to_owned()))
    } else if output.code == Some(1) {
        Ok(None)
    } else {
        Err(format!(
            "Git symbolic-ref failed{}",
            command_failure_detail(&output)
        ))
    }
}

fn build_preflight(request: &OperatorRequest) -> Preflight {
    let uid = current_euid();
    let mut blockers: Vec<Blocker> = Vec::new();

    if uid == 0 || unsafe { libc::getuid() } != uid {
        blockers.push(Blocker::new(
            BlockerCode::UnsupportedIdentity,
            "operator CLI must run directly as the non-root workspace owner; root, sudo, and privilege transitions are refused",
        ));
        return Preflight {
            plan: None,
            blockers,
            primary_head: None,
        };
    }

    let (protected, new_branch_ok, base_ok) = validate_branch_inputs(request, &mut blockers);

    let project = validate_project_path(&request.project_path, uid, &mut blockers);
    let worktree_root = validate_worktree_root(&request.worktree_root, uid, &mut blockers);

    if let (Some(project), Some(root)) = (&project, &worktree_root)
        && (project == root || project.starts_with(root) || root.starts_with(project))
    {
        blockers.push(Blocker::new(
            BlockerCode::OutsideRoot,
            "worktree root must not equal or overlap the project working tree",
        ));
    }

    let target = if new_branch_ok && let Some(root) = &worktree_root {
        let name = branch_directory_name(&request.new_branch);
        if name.is_empty() || name.contains('/') {
            blockers.push(Blocker::new(
                BlockerCode::InvalidBranch,
                "new branch cannot be mapped to a safe worktree directory name",
            ));
            None
        } else {
            let path = root.join(&name);
            let path_text: Option<String> = match path.to_str() {
                Some(text) => Some(text.to_owned()),
                None => {
                    blockers.push(Blocker::new(
                        BlockerCode::InvalidInput,
                        "derived worktree path is not valid UTF-8",
                    ));
                    None
                }
            };
            if let Some(text) = path_text {
                if let Err(message) = validate_canonical_path(&text) {
                    blockers.push(Blocker::new(BlockerCode::InvalidInput, message));
                    None
                } else {
                    match fs::symlink_metadata(&path) {
                        Ok(meta) => {
                            if meta.file_type().is_symlink() {
                                blockers.push(Blocker::new(
                                    BlockerCode::SymlinkPath,
                                    "destination worktree path is a symlink",
                                ));
                            } else {
                                blockers.push(Blocker::new(
                                    BlockerCode::PathExists,
                                    "destination worktree path already exists",
                                ));
                            }
                            Some(text)
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(text),
                        Err(_) => {
                            blockers.push(Blocker::new(
                                BlockerCode::InspectionFailed,
                                "cannot inspect destination worktree path",
                            ));
                            None
                        }
                    }
                }
            } else {
                None
            }
        }
    } else {
        None
    };

    if let Some(project) = &project {
        inspect_repository_security(project, uid, &mut blockers);
    }

    let mut primary_head = None;
    let mut resolved_base = None;
    if blockers.is_empty()
        && let (Some(project), Some(root), Some(target), true, true) =
            (&project, &worktree_root, &target, base_ok, new_branch_ok)
        && let Some((head, base_commit)) = inspect_git_state(
            project,
            root,
            target,
            &request.base_branch,
            &request.new_branch,
            &protected,
            &mut blockers,
        )
    {
        primary_head = Some(head);
        resolved_base = Some(base_commit);
    }

    let plan = if blockers.is_empty()
        && let (Some(project), Some(root), Some(target), Some(base_commit)) =
            (&project, &worktree_root, &target, resolved_base)
    {
        let mut plan = OperatorPlan {
            schema_version: OPERATOR_SCHEMA_VERSION,
            action: OperationAction::CreateWorkspace,
            project_path: path_text(project),
            worktree_root: path_text(root),
            worktree_path: target.clone(),
            base_branch: request.base_branch.clone(),
            base_commit,
            new_branch: request.new_branch.clone(),
            protected_branches: protected.clone(),
            fingerprint: String::new(),
        };
        plan.fingerprint = operator_plan_fingerprint(&plan);
        Some(plan)
    } else {
        None
    };

    Preflight {
        plan,
        blockers,
        primary_head,
    }
}

fn validate_branch_inputs(
    request: &OperatorRequest,
    blockers: &mut Vec<Blocker>,
) -> (Vec<String>, bool, bool) {
    let base_ok = match validate_branch_name(&request.base_branch) {
        Ok(()) => true,
        Err(message) => {
            blockers.push(Blocker::new(BlockerCode::InvalidBaseBranch, message));
            false
        }
    };
    let new_ok = match validate_branch_name(&request.new_branch) {
        Ok(()) => true,
        Err(message) => {
            blockers.push(Blocker::new(BlockerCode::InvalidBranch, message));
            false
        }
    };

    let mut protected = BTreeSet::new();
    for value in DEFAULT_PROTECTED_BRANCHES.split(',') {
        protected.insert(value.to_owned());
    }
    for value in &request.extra_protected_branches {
        match validate_branch_name(value) {
            Ok(()) => {
                protected.insert(value.clone());
            }
            Err(message) => blockers.push(Blocker::new(BlockerCode::InvalidBranch, message)),
        }
    }
    if protected.len() > MAX_PROTECTED_BRANCHES {
        blockers.push(Blocker::new(
            BlockerCode::InvalidInput,
            "protected branch list exceeds the configured bound",
        ));
    }
    let protected: Vec<String> = protected.into_iter().collect();
    if new_ok && protected.iter().any(|branch| branch == &request.new_branch) {
        blockers.push(Blocker::new(
            BlockerCode::ProtectedBranch,
            "new branch name is protected and cannot be created as a workspace branch",
        ));
    }
    (protected, new_ok, base_ok)
}

fn current_euid() -> u32 {
    // SAFETY: geteuid has no preconditions and only reads process credentials.
    unsafe { libc::geteuid() }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn validate_project_path(raw: &str, uid: u32, blockers: &mut Vec<Blocker>) -> Option<PathBuf> {
    let path = validate_existing_directory(raw, uid, BlockerCode::InvalidProject, blockers)?;
    if is_forbidden_shared_root(&path) || path.starts_with("/srv/pi") || path.starts_with("/root") {
        blockers.push(Blocker::new(
            BlockerCode::InvalidProject,
            "project path is not an allowed workspace repository path",
        ));
        return None;
    }
    let dot_git = path.join(".git");
    match fs::symlink_metadata(&dot_git) {
        Ok(meta) if meta.file_type().is_symlink() => {
            blockers.push(Blocker::new(
                BlockerCode::SymlinkPath,
                "project .git must be a real internal directory, not a symlink",
            ));
            return None;
        }
        Ok(meta) if !meta.is_dir() => {
            blockers.push(Blocker::new(
                BlockerCode::InvalidProject,
                "project must be a main repository with an internal .git directory (linked worktrees and gitfiles are refused)",
            ));
            return None;
        }
        Ok(meta) => {
            if meta.uid() != uid {
                blockers.push(Blocker::new(
                    BlockerCode::InvalidProject,
                    "project .git directory must be owned by the current workspace owner",
                ));
                return None;
            }
            if meta.permissions().mode() & 0o002 != 0 {
                blockers.push(Blocker::new(
                    BlockerCode::InvalidProject,
                    "project .git directory must not be world-writable",
                ));
                return None;
            }
        }
        Err(_) => {
            blockers.push(Blocker::new(
                BlockerCode::InvalidProject,
                "project must be a main Git repository with a real internal .git directory",
            ));
            return None;
        }
    }
    match fs::canonicalize(&dot_git) {
        Ok(canonical) if canonical == dot_git => Some(path),
        _ => {
            blockers.push(Blocker::new(
                BlockerCode::SymlinkPath,
                "project .git must be a canonical non-symlink directory",
            ));
            None
        }
    }
}

fn validate_worktree_root(raw: &str, uid: u32, blockers: &mut Vec<Blocker>) -> Option<PathBuf> {
    if let Err(message) = validate_canonical_path(raw) {
        blockers.push(Blocker::new(BlockerCode::InvalidInput, message));
        return None;
    }
    let candidate = Path::new(raw);
    if is_forbidden_shared_root(candidate)
        || candidate.starts_with("/etc")
        || candidate.starts_with("/usr")
        || candidate.starts_with("/var")
        || candidate.starts_with("/run")
        || candidate.starts_with("/dev")
        || candidate.starts_with("/proc")
        || candidate.starts_with("/sys")
        || candidate.starts_with("/bin")
        || candidate.starts_with("/sbin")
        || candidate.starts_with("/boot")
        || candidate.starts_with("/root")
        || candidate.starts_with("/srv/pi")
        || is_direct_home_directory(candidate)
    {
        blockers.push(Blocker::new(
            BlockerCode::OutsideRoot,
            "worktree root must be a dedicated project workspace directory, not a broad home/system/runtime root",
        ));
        return None;
    }
    validate_existing_directory(raw, uid, BlockerCode::InvalidInput, blockers)
}

fn validate_existing_directory(
    raw: &str,
    uid: u32,
    invalid_code: BlockerCode,
    blockers: &mut Vec<Blocker>,
) -> Option<PathBuf> {
    if let Err(message) = validate_canonical_path(raw) {
        blockers.push(Blocker::new(invalid_code, message));
        return None;
    }
    let path = PathBuf::from(raw);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            blockers.push(Blocker::new(invalid_code, "directory does not exist"));
            return None;
        }
        Err(_) => {
            blockers.push(Blocker::new(
                BlockerCode::InspectionFailed,
                "cannot inspect directory metadata",
            ));
            return None;
        }
    };
    if meta.file_type().is_symlink() {
        blockers.push(Blocker::new(
            BlockerCode::SymlinkPath,
            "directory path must not be a symlink",
        ));
        return None;
    }
    if !meta.is_dir() {
        blockers.push(Blocker::new(invalid_code, "path is not a directory"));
        return None;
    }
    if meta.uid() != uid {
        blockers.push(Blocker::new(
            BlockerCode::UnsupportedIdentity,
            "directory must be owned by the current non-root workspace owner",
        ));
        return None;
    }
    if meta.permissions().mode() & 0o002 != 0 {
        blockers.push(Blocker::new(
            invalid_code,
            "directory must not be world-writable",
        ));
        return None;
    }
    match fs::canonicalize(&path) {
        Ok(canonical) if canonical == path => Some(path),
        _ => {
            blockers.push(Blocker::new(
                BlockerCode::SymlinkPath,
                "path must be canonical without symlink components",
            ));
            None
        }
    }
}

fn is_forbidden_shared_root(path: &Path) -> bool {
    matches!(
        path.to_str(),
        Some("/")
            | Some("/home")
            | Some("/tmp")
            | Some("/srv")
            | Some("/opt")
            | Some("/var")
            | Some("/run")
            | Some("/root")
    )
}

fn is_direct_home_directory(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return true;
    };
    let Some(rest) = text.strip_prefix("/home/") else {
        return false;
    };
    !rest.is_empty() && !rest.contains('/')
}

fn inspect_repository_security(project: &Path, uid: u32, blockers: &mut Vec<Blocker>) {
    let git_dir = project.join(".git");
    let head = git_dir.join("HEAD");
    match fs::symlink_metadata(&head) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
        _ => {
            blockers.push(Blocker::new(
                BlockerCode::MalformedWorktree,
                "project .git/HEAD is missing or not a regular file",
            ));
        }
    }

    let config = git_dir.join("config");
    match read_regular_bounded(&config, MAX_CONFIG_BYTES) {
        Ok(content) => {
            if let Err(message) = inspect_config_content(&content) {
                blockers.push(Blocker::new(BlockerCode::GitConfigUnsafe, message));
            }
        }
        Err(message) => blockers.push(Blocker::new(BlockerCode::GitConfigUnsafe, message)),
    }
    let worktree_config = git_dir.join("config.worktree");
    if fs::symlink_metadata(&worktree_config).is_ok() {
        blockers.push(Blocker::new(
            BlockerCode::GitConfigUnsafe,
            "repository config.worktree is not supported",
        ));
    }
    if let Err(message) = inspect_hooks(&git_dir.join("hooks")) {
        blockers.push(Blocker::new(BlockerCode::HooksUnsafe, message));
    }
    let _ = uid;
}

fn read_regular_bounded(path: &Path, limit: u64) -> Result<String, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|_| "repository config is missing or unreadable".to_owned())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("repository config must be a regular non-symlink file".to_owned());
    }
    if meta.len() > limit {
        return Err("repository config exceeds the bounded size limit".to_owned());
    }
    let file = File::open(path).map_err(|_| "repository config cannot be opened".to_owned())?;
    let mut content = String::new();
    file.take(limit + 1)
        .read_to_string(&mut content)
        .map_err(|_| "repository config is not readable UTF-8 text".to_owned())?;
    if content.len() as u64 > limit {
        return Err("repository config exceeds the bounded size limit".to_owned());
    }
    Ok(content)
}

fn inspect_config_content(content: &str) -> Result<(), String> {
    let mut section = String::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(end) = rest.find(']') else {
                return Err("repository config contains a malformed section header".to_owned());
            };
            let header = rest[..end].trim();
            section = header
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches('"')
                .to_ascii_lowercase();
            if matches!(
                section.as_str(),
                "include"
                    | "includeif"
                    | "filter"
                    | "submodule"
                    | "credential"
                    | "alias"
                    | "safe"
                    | "url"
                    | "http"
                    | "gpg"
                    | "mergetool"
                    | "difftool"
            ) {
                return Err(format!(
                    "repository config section [{section}] is not permitted for manual creation"
                ));
            }
            continue;
        }
        let key = line
            .split_once('=')
            .map_or(line, |(left, _)| left)
            .trim()
            .to_ascii_lowercase();
        let dangerous_key = matches!(
            key.as_str(),
            "hookspath"
                | "fsmonitor"
                | "sshcommand"
                | "askpass"
                | "gitproxy"
                | "attributesfile"
                | "worktreeconfig"
                | "directory"
                | "pager"
                | "editor"
                | "proxy"
                | "sslverify"
        );
        if dangerous_key
            || (section == "core" && matches!(key.as_str(), "hookspath" | "fsmonitor"))
            || (section == "extensions" && key == "worktreeconfig")
        {
            return Err(format!(
                "repository config key '{key}' is not permitted for manual creation"
            ));
        }
    }
    Ok(())
}

fn inspect_hooks(hooks: &Path) -> Result<(), String> {
    let meta = match fs::symlink_metadata(hooks) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("repository hooks directory cannot be inspected".to_owned()),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("repository hooks path must be a real directory".to_owned());
    }
    let entries =
        fs::read_dir(hooks).map_err(|_| "repository hooks directory is unreadable".to_owned())?;
    let mut count = 0_usize;
    for entry in entries {
        count += 1;
        if count > MAX_HOOK_ENTRIES {
            return Err("repository hooks directory exceeds the bounded entry limit".to_owned());
        }
        let entry = entry.map_err(|_| "repository hooks entry is unreadable".to_owned())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "repository hooks entry name is not UTF-8".to_owned())?;
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|_| "repository hooks entry metadata is unreadable".to_owned())?;
        let harmless_sample =
            name.ends_with(".sample") && meta.is_file() && !meta.file_type().is_symlink();
        if !harmless_sample {
            return Err(
                "repository hooks directory contains a non-sample or active entry; remove or review hooks before manual creation".to_owned(),
            );
        }
    }
    Ok(())
}

fn inspect_git_state(
    project: &Path,
    _root: &Path,
    target: &str,
    base_branch: &str,
    new_branch: &str,
    _protected: &[String],
    blockers: &mut Vec<Blocker>,
) -> Option<(PrimaryHead, String)> {
    let runner = match GitRunner::inspection() {
        Ok(runner) => runner,
        Err(message) => {
            blockers.push(Blocker::new(BlockerCode::InspectionFailed, message));
            return None;
        }
    };
    let run = |args: &[&str]| -> Result<GitOutput, Blocker> {
        let output = runner
            .run(project, args)
            .map_err(|message| Blocker::new(BlockerCode::InspectionFailed, message))?;
        if output.timed_out {
            return Err(Blocker::new(
                BlockerCode::InspectionFailed,
                "Git inspection timed out",
            ));
        }
        if output.truncated {
            return Err(Blocker::new(
                BlockerCode::InspectionTruncated,
                "Git inspection output exceeded the bounded limit",
            ));
        }
        Ok(output)
    };

    match run(&["rev-parse", "--is-inside-work-tree"]) {
        Ok(output) if output.success && output.stdout_trimmed() == "true" => {}
        Ok(_) => {
            blockers.push(Blocker::new(
                BlockerCode::InvalidProject,
                "project is not a Git work tree",
            ));
            return None;
        }
        Err(blocker) => {
            blockers.push(blocker);
            return None;
        }
    }
    match run(&["rev-parse", "--show-toplevel"]) {
        Ok(output) if output.success && output.stdout_trimmed() == project.to_string_lossy() => {}
        Ok(_) => {
            blockers.push(Blocker::new(
                BlockerCode::InvalidProject,
                "project top-level path does not match the canonical project path",
            ));
            return None;
        }
        Err(blocker) => {
            blockers.push(blocker);
            return None;
        }
    }

    let head_commit = match run(&["rev-parse", "HEAD"]) {
        Ok(output) if output.success && validate_commit_id(output.stdout_trimmed()).is_ok() => {
            output.stdout_trimmed().to_owned()
        }
        Ok(_) => {
            blockers.push(Blocker::new(
                BlockerCode::MalformedWorktree,
                "primary repository HEAD is not a valid commit",
            ));
            return None;
        }
        Err(blocker) => {
            blockers.push(blocker);
            return None;
        }
    };
    let symbolic = match optional_symbolic_ref(&runner, project) {
        Ok(value) => value,
        Err(message) => {
            blockers.push(Blocker::new(BlockerCode::InspectionFailed, message));
            return None;
        }
    };

    // Base branch commit resolution is also performed in plan construction;
    // run here to collect blockers before checking collisions.
    let base_commit = match run(&[
        "rev-parse",
        "--verify",
        "--quiet",
        &format!("refs/heads/{base_branch}^{{commit}}"),
    ]) {
        Ok(output) if output.success && validate_commit_id(output.stdout_trimmed()).is_ok() => {
            Some(output.stdout_trimmed().to_owned())
        }
        Ok(_) => {
            blockers.push(Blocker::new(
                BlockerCode::InvalidBaseBranch,
                "base branch must exist as a local branch with a commit",
            ));
            None
        }
        Err(blocker) => {
            blockers.push(blocker);
            None
        }
    };
    let base_commit = base_commit?;

    let _ = base_commit;

    match run(&[
        "show-ref",
        "--verify",
        "--quiet",
        &format!("refs/heads/{new_branch}"),
    ]) {
        Ok(output) if output.success => blockers.push(Blocker::new(
            BlockerCode::BranchExists,
            "new branch already exists locally",
        )),
        Ok(output) if output.code == Some(1) => {}
        Ok(_) => blockers.push(Blocker::new(
            BlockerCode::InspectionFailed,
            "local branch inspection failed",
        )),
        Err(blocker) => blockers.push(blocker),
    }

    match run(&["for-each-ref", "--format=%(refname)", "refs/remotes"]) {
        Ok(output) if output.success => {
            let mut remote_exists = false;
            for line in output.stdout.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("refs/remotes/")
                    && let Some((_remote, branch)) = rest.split_once('/')
                    && branch == new_branch
                {
                    remote_exists = true;
                    break;
                }
            }
            if remote_exists {
                blockers.push(Blocker::new(
                    BlockerCode::RemoteBranchExists,
                    "new branch name matches an existing remote-tracking branch",
                ));
            }
        }
        Ok(_) => blockers.push(Blocker::new(
            BlockerCode::InspectionFailed,
            "remote-tracking branch inspection failed",
        )),
        Err(blocker) => blockers.push(blocker),
    }

    match run(&["worktree", "list", "--porcelain"]) {
        Ok(output) if output.success => {
            let mut first = true;
            let mut malformed = false;
            let mut registered_target = false;
            for line in output.stdout.lines() {
                let Some(rest) = line.strip_prefix("worktree ") else {
                    continue;
                };
                let path_text = rest.trim();
                if validate_canonical_path(path_text).is_err() {
                    malformed = true;
                    break;
                }
                if first {
                    first = false;
                    if path_text != project.to_string_lossy() {
                        malformed = true;
                        break;
                    }
                }
                if path_text == target {
                    registered_target = true;
                }
            }
            if first || malformed {
                blockers.push(Blocker::new(
                    BlockerCode::MalformedWorktree,
                    "git worktree metadata is malformed or primary worktree path does not match",
                ));
            } else if registered_target {
                blockers.push(Blocker::new(
                    BlockerCode::PathExists,
                    "destination worktree path is already registered",
                ));
            }
        }
        Ok(_) => blockers.push(Blocker::new(
            BlockerCode::InspectionFailed,
            "git worktree metadata inspection failed",
        )),
        Err(blocker) => blockers.push(blocker),
    }

    Some((
        PrimaryHead {
            symbolic,
            commit: head_commit,
        },
        base_commit,
    ))
}
