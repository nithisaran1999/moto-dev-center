//! Typed task HTTP API, canonical-origin write guard, association resolution, and
//! dedicated owner-only task service state.

pub mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, Request, State};
use axum::http::header::{CONTENT_TYPE, ORIGIN};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use moto_dev_center_core::{
    AssociationResolution, AssociationResolutionState, CreateTaskRequest, EditTaskRequest,
    LifecycleTaskRecord, MAX_LIFECYCLE_TASK_ASSOCIATIONS, OpenSpecChangeRef, OpenSpecSnapshot,
    OpenSpecStatusResponse, ProjectDiscoverySnapshot, ProjectsStatusResponse, RevisionRequest,
    SnapshotFreshness, TASK_DEFAULT_LIMIT, TASK_MAX_BODY_BYTES, TASK_MAX_LIMIT, TASK_MAX_OFFSET,
    TASKS_ENABLED_ENV, TASKS_STATE_DIR_ENV, TASKS_TRUSTED_ORIGIN_ENV, Task, TaskArchivedFilter,
    TaskAssociations, TaskListQuery, TaskListResponse, TaskPriority, TaskSortField, TaskStatus,
    TaskView, TransitionTaskRequest, normalize_description, normalize_origin, normalize_reference,
    normalize_search, normalize_title, origin_header_matches, validate_due_date,
};
use serde::Serialize;

use crate::AppState;
use store::{NewTask, StoreError, TaskStore, TaskUpdate, now_unix_ms};

/// Raw task-configuration environment values.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TasksConfig {
    pub enabled_raw: Option<String>,
    pub state_dir_raw: Option<String>,
    pub trusted_origin_raw: Option<String>,
}

impl TasksConfig {
    pub fn from_env() -> Self {
        Self {
            enabled_raw: std::env::var(TASKS_ENABLED_ENV).ok(),
            state_dir_raw: std::env::var(TASKS_STATE_DIR_ENV).ok(),
            trusted_origin_raw: std::env::var(TASKS_TRUSTED_ORIGIN_ENV).ok(),
        }
    }

    pub fn from_values(
        enabled: Option<&str>,
        state_dir: Option<&str>,
        trusted_origin: Option<&str>,
    ) -> Self {
        Self {
            enabled_raw: enabled
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            state_dir_raw: state_dir
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            trusted_origin_raw: trusted_origin
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
        }
    }
}

#[derive(Debug, Clone)]
enum TaskServiceState {
    Disabled,
    Unavailable {
        code: &'static str,
        message: String,
    },
    Ready {
        store: TaskStore,
        trusted_origin: String,
    },
}

/// Cloneable task feature service holding the validated storage and canonical origin.
#[derive(Debug, Clone)]
pub struct TaskService {
    inner: Arc<TaskServiceState>,
}

impl TaskService {
    pub fn disabled() -> Self {
        Self {
            inner: Arc::new(TaskServiceState::Disabled),
        }
    }

    /// Resolve task configuration and fail closed without affecting unrelated endpoints.
    pub fn from_config(config: &TasksConfig) -> Self {
        let enabled = match config.enabled_raw.as_deref() {
            None => false,
            Some(raw) if raw.eq_ignore_ascii_case("false") => false,
            Some(raw) if raw.eq_ignore_ascii_case("true") => true,
            Some(_) => {
                return Self::unavailable(
                    "task_configuration_invalid",
                    "Task enablement configuration is invalid",
                );
            }
        };
        if !enabled {
            return Self::disabled();
        }
        let Some(state_dir_raw) = config.state_dir_raw.as_deref() else {
            return Self::unavailable(
                "task_configuration_invalid",
                "Task state directory is not configured",
            );
        };
        if state_dir_raw.contains('\0') {
            return Self::unavailable(
                "task_configuration_invalid",
                "Task state directory configuration is invalid",
            );
        }
        let Some(origin_raw) = config.trusted_origin_raw.as_deref() else {
            return Self::unavailable(
                "task_origin_configuration_invalid",
                "Trusted task origin is not configured",
            );
        };
        let trusted_origin = match normalize_origin(origin_raw) {
            Ok(origin) => origin,
            Err(_) => {
                return Self::unavailable(
                    "task_origin_configuration_invalid",
                    "Trusted task origin configuration is invalid",
                );
            }
        };
        let state_dir = PathBuf::from(state_dir_raw);
        match TaskStore::open(&state_dir) {
            Ok(store) => Self {
                inner: Arc::new(TaskServiceState::Ready {
                    store,
                    trusted_origin,
                }),
            },
            Err(StoreError::SchemaIncompatible) => Self::unavailable(
                "task_storage_schema_incompatible",
                "Task storage schema is newer than this release supports",
            ),
            Err(_) => Self::unavailable(
                "task_storage_unavailable",
                "Task storage is unavailable or rejected by validation",
            ),
        }
    }

    fn unavailable(code: &'static str, message: &str) -> Self {
        Self {
            inner: Arc::new(TaskServiceState::Unavailable {
                code,
                message: message.to_owned(),
            }),
        }
    }

    fn ready(&self) -> Result<(TaskStore, String), TaskError> {
        match self.inner.as_ref() {
            TaskServiceState::Disabled => Err(TaskError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "tasks_disabled",
                "Task management is disabled by default",
            )),
            TaskServiceState::Unavailable { code, message } => Err(TaskError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                code,
                message.clone(),
            )),
            TaskServiceState::Ready {
                store,
                trusted_origin,
            } => Ok((store.clone(), trusted_origin.clone())),
        }
    }

    pub(crate) fn read_lifecycle_associations(
        &self,
    ) -> Result<LifecycleTaskData, LifecycleTaskError> {
        match self.inner.as_ref() {
            TaskServiceState::Disabled => Err(LifecycleTaskError::Disabled),
            TaskServiceState::Unavailable { code, .. } => {
                if *code == "task_storage_schema_incompatible" {
                    Err(LifecycleTaskError::Incompatible)
                } else {
                    Err(LifecycleTaskError::Unavailable)
                }
            }
            TaskServiceState::Ready { store, .. } => {
                let store = store.clone();
                match store.list_lifecycle_associations(MAX_LIFECYCLE_TASK_ASSOCIATIONS) {
                    Ok((records, truncated)) => Ok(LifecycleTaskData { records, truncated }),
                    Err(store::StoreError::SchemaIncompatible) => {
                        Err(LifecycleTaskError::Incompatible)
                    }
                    Err(_) => Err(LifecycleTaskError::Unavailable),
                }
            }
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.inner.as_ref(), TaskServiceState::Ready { .. })
    }

    pub fn state_code(&self) -> &'static str {
        match self.inner.as_ref() {
            TaskServiceState::Disabled => "disabled",
            TaskServiceState::Unavailable { code, .. } => code,
            TaskServiceState::Ready { .. } => "enabled",
        }
    }
}

/// Read-only task lifecycle lookup error categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LifecycleTaskError {
    Disabled,
    Unavailable,
    Incompatible,
}

impl LifecycleTaskError {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Disabled => {
                "Task management is disabled by default; task associations cannot be verified"
            }
            Self::Unavailable => {
                "Task storage is unavailable or failed validation; task associations cannot be verified"
            }
            Self::Incompatible => {
                "Task storage schema is incompatible; task associations cannot be verified"
            }
        }
    }
}

/// Read-only task association data for lifecycle assessment.
pub(crate) struct LifecycleTaskData {
    pub(crate) records: Vec<LifecycleTaskRecord>,
    pub(crate) truncated: bool,
}

/// Structured task API error body.
#[derive(Debug, Clone, Serialize)]
struct TaskErrorDetail {
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct TaskErrorBody {
    error: TaskErrorDetail,
    #[serde(skip_serializing_if = "Option::is_none")]
    current: Option<TaskView>,
}

#[derive(Debug, Clone)]
struct TaskError {
    status: StatusCode,
    code: &'static str,
    message: String,
    field: Option<String>,
    current: Option<Box<TaskView>>,
}

impl TaskError {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            field: None,
            current: None,
        }
    }

    fn validation(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "task_validation_error", message).with_field(field)
    }

    fn with_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }

    fn with_current(mut self, current: TaskView) -> Self {
        self.current = Some(Box::new(current));
        self
    }

    fn storage_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "task_storage_unavailable",
            "Task storage is temporarily unavailable",
        )
    }
}

impl IntoResponse for TaskError {
    fn into_response(self) -> Response {
        let body = TaskErrorBody {
            error: TaskErrorDetail {
                code: self.code.to_owned(),
                message: self.message,
                field: self.field,
            },
            current: self.current.map(|current| *current),
        };
        (self.status, Json(body)).into_response()
    }
}

/// Task routes and route-local body bound/mutation guard.
pub(crate) fn router(tasks: TaskService) -> Router<AppState> {
    Router::new()
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", get(get_task).patch(edit_task))
        .route("/api/tasks/{id}/transition", post(transition_task))
        .route("/api/tasks/{id}/archive", post(archive_task))
        .route("/api/tasks/{id}/restore", post(restore_task))
        .layer(DefaultBodyLimit::max(TASK_MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(tasks, task_mutation_guard))
}

async fn task_mutation_guard(
    State(tasks): State<TaskService>,
    request: Request,
    next: Next,
) -> Response {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return next.run(request).await;
    }
    let (_, trusted_origin) = match tasks.ready() {
        Ok(ready) => ready,
        Err(error) => return error.into_response(),
    };
    if let Err(error) = validate_origin_headers(request.headers(), &trusted_origin) {
        return error.into_response();
    }
    if let Err(error) = validate_json_content_type(request.headers()) {
        return error.into_response();
    }
    next.run(request).await
}

fn validate_origin_headers(headers: &HeaderMap, trusted_origin: &str) -> Result<(), TaskError> {
    let origins: Vec<_> = headers.get_all(ORIGIN).iter().collect();
    if origins.len() != 1 {
        return Err(TaskError::new(
            StatusCode::FORBIDDEN,
            "task_origin_rejected",
            "Exactly one same-origin Origin header is required",
        ));
    }
    let origin = origins[0].to_str().map_err(|_| {
        TaskError::new(
            StatusCode::FORBIDDEN,
            "task_origin_rejected",
            "Origin header is malformed",
        )
    })?;
    if !origin_header_matches(origin, trusted_origin) {
        return Err(TaskError::new(
            StatusCode::FORBIDDEN,
            "task_origin_rejected",
            "Origin header does not match the configured trusted canonical origin",
        ));
    }
    Ok(())
}

fn validate_json_content_type(headers: &HeaderMap) -> Result<(), TaskError> {
    let content_types: Vec<_> = headers.get_all(CONTENT_TYPE).iter().collect();
    if content_types.len() != 1 {
        return Err(TaskError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "task_content_type_rejected",
            "Task mutations require application/json",
        ));
    }
    let value = content_types[0].to_str().map_err(|_| {
        TaskError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "task_content_type_rejected",
            "Task mutations require application/json",
        )
    })?;
    let media_type = value.split(';').next().unwrap_or("").trim();
    if !media_type.eq_ignore_ascii_case("application/json") {
        return Err(TaskError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "task_content_type_rejected",
            "Task mutations require application/json",
        ));
    }
    Ok(())
}

fn parse_json_body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, TaskError> {
    match body {
        Ok(Json(value)) => Ok(value),
        Err(rejection) => {
            let original_status = rejection.status();
            let (status, code) = if original_status == StatusCode::PAYLOAD_TOO_LARGE {
                (StatusCode::PAYLOAD_TOO_LARGE, "task_payload_too_large")
            } else if original_status == StatusCode::UNSUPPORTED_MEDIA_TYPE {
                (
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "task_content_type_rejected",
                )
            } else {
                (StatusCode::BAD_REQUEST, "task_validation_error")
            };
            Err(TaskError::new(status, code, "Invalid task request body"))
        }
    }
}

#[derive(Clone)]
struct AssociationContext {
    project_snapshot: Option<ProjectDiscoverySnapshot>,
    project_freshness: SnapshotFreshness,
    openspec_snapshot: Option<OpenSpecSnapshot>,
    openspec_freshness: SnapshotFreshness,
}

impl AssociationContext {
    fn from_statuses(projects: &ProjectsStatusResponse, openspec: &OpenSpecStatusResponse) -> Self {
        Self {
            project_snapshot: projects.snapshot.clone(),
            project_freshness: projects.freshness,
            openspec_snapshot: openspec.snapshot.clone(),
            openspec_freshness: openspec.freshness,
        }
    }
}

async fn association_context(state: &AppState, now: SystemTime) -> AssociationContext {
    let projects = state.projects.status_at(now).await;
    let openspec = state.openspec.status_at(now).await;
    AssociationContext::from_statuses(&projects, &openspec)
}

fn resolution_state(
    found: bool,
    snapshot_available: bool,
    freshness: SnapshotFreshness,
) -> AssociationResolutionState {
    if !snapshot_available || freshness == SnapshotFreshness::Unavailable {
        return AssociationResolutionState::ContextUnavailable;
    }
    if !found {
        return AssociationResolutionState::Missing;
    }
    if freshness == SnapshotFreshness::Fresh {
        AssociationResolutionState::Resolved
    } else {
        AssociationResolutionState::Stale
    }
}

fn resolve_task_view(task: Task, context: &AssociationContext) -> TaskView {
    let project = task.project_path.as_ref().map(|project_path| {
        let found = context.project_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot
                .projects
                .iter()
                .any(|project| project.path == *project_path)
        });
        AssociationResolution {
            state: resolution_state(
                found,
                context.project_snapshot.is_some(),
                context.project_freshness,
            ),
            snapshot_freshness: Some(context.project_freshness),
        }
    });
    let worktree = task.worktree_path.as_ref().map(|worktree_path| {
        let found = context.project_snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.projects.iter().any(|project| {
                task.project_path
                    .as_ref()
                    .is_none_or(|project_path| project.path == *project_path)
                    && project
                        .worktrees
                        .iter()
                        .any(|worktree| worktree.path == *worktree_path)
            })
        });
        AssociationResolution {
            state: resolution_state(
                found,
                context.project_snapshot.is_some(),
                context.project_freshness,
            ),
            snapshot_freshness: Some(context.project_freshness),
        }
    });
    let openspec_change = match (
        task.openspec_change_name.as_ref(),
        task.openspec_workspace_path.as_ref(),
    ) {
        (Some(name), Some(workspace_path)) => {
            let found = context.openspec_snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.changes.iter().any(|change| {
                    change.name == *name && change.workspace.workspace_path == *workspace_path
                })
            });
            Some(AssociationResolution {
                state: resolution_state(
                    found,
                    context.openspec_snapshot.is_some(),
                    context.openspec_freshness,
                ),
                snapshot_freshness: Some(context.openspec_freshness),
            })
        }
        _ => None,
    };
    TaskView {
        task,
        associations: TaskAssociations {
            project,
            worktree,
            openspec_change,
        },
    }
}

async fn resolve_current_view(state: &AppState, task: Task) -> TaskView {
    let context = association_context(state, SystemTime::now()).await;
    resolve_task_view(task, &context)
}

async fn run_store<F, T>(operation: F) -> Result<T, TaskError>
where
    F: FnOnce() -> Result<T, StoreError> + Send + 'static,
    T: Send + 'static,
{
    let result = tokio::task::spawn_blocking(operation)
        .await
        .map_err(|_| TaskError::storage_unavailable())?;
    result.map_err(|error| match error {
        StoreError::NotFound => TaskError::new(
            StatusCode::NOT_FOUND,
            "task_not_found",
            "Task was not found",
        ),
        other => {
            // Conflict/validation mapping without needing async resolution is handled below.
            store_error_without_current(other)
        }
    })
}

fn store_error_without_current(error: StoreError) -> TaskError {
    match error {
        StoreError::NotFound => TaskError::new(
            StatusCode::NOT_FOUND,
            "task_not_found",
            "Task was not found",
        ),
        StoreError::RevisionConflict(_) => TaskError::new(
            StatusCode::CONFLICT,
            "task_revision_conflict",
            "Task was modified by another request; review the current state",
        ),
        StoreError::StateConflict(_) => TaskError::new(
            StatusCode::CONFLICT,
            "task_state_conflict",
            "Task state does not allow the requested operation",
        ),
        StoreError::Validation(message) => {
            TaskError::new(StatusCode::BAD_REQUEST, "task_validation_error", message)
        }
        StoreError::Busy => TaskError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "task_storage_unavailable",
            "Task storage is busy; retry the request",
        ),
        StoreError::Database | StoreError::UnsafeStorage(_) => TaskError::storage_unavailable(),
        StoreError::SchemaIncompatible => TaskError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "task_storage_schema_incompatible",
            "Task storage schema is newer than this release supports",
        ),
    }
}

async fn run_store_with_current<T, F>(state: &AppState, operation: F) -> Result<T, TaskError>
where
    F: FnOnce() -> Result<T, StoreError> + Send + 'static,
    T: Send + 'static,
{
    let result = tokio::task::spawn_blocking(operation)
        .await
        .map_err(|_| TaskError::storage_unavailable())?;
    match result {
        Ok(value) => Ok(value),
        Err(StoreError::RevisionConflict(current)) => {
            let view = resolve_current_view(state, *current).await;
            Err(TaskError::new(
                StatusCode::CONFLICT,
                "task_revision_conflict",
                "Task was modified by another request; review the current state",
            )
            .with_current(view))
        }
        Err(StoreError::StateConflict(current)) => {
            let view = resolve_current_view(state, *current).await;
            Err(TaskError::new(
                StatusCode::CONFLICT,
                "task_state_conflict",
                "Task state does not allow the requested operation",
            )
            .with_current(view))
        }
        Err(other) => Err(store_error_without_current(other)),
    }
}

fn normalize_openspec_ref(reference: &OpenSpecChangeRef) -> Result<(String, String), TaskError> {
    let name = normalize_reference(Some(&reference.name), "openspec_change.name")
        .map_err(|message| TaskError::validation("openspec_change.name", message))?
        .ok_or_else(|| {
            TaskError::validation("openspec_change.name", "OpenSpec change name is required")
        })?;
    let workspace_path = normalize_reference(
        Some(&reference.workspace_path),
        "openspec_change.workspace_path",
    )
    .map_err(|message| TaskError::validation("openspec_change.workspace_path", message))?
    .ok_or_else(|| {
        TaskError::validation(
            "openspec_change.workspace_path",
            "OpenSpec workspace path is required",
        )
    })?;
    Ok((name, workspace_path))
}

async fn validate_associations(
    state: &AppState,
    project_path: Option<&str>,
    worktree_path: Option<&str>,
    openspec_change: Option<(&str, &str)>,
) -> Result<(), TaskError> {
    let now = SystemTime::now();
    let projects = state.projects.status_at(now).await;
    let openspec = state.openspec.status_at(now).await;

    if worktree_path.is_some() && project_path.is_none() {
        return Err(TaskError::validation(
            "worktree_path",
            "A worktree association requires a project association",
        ));
    }
    if let Some(project_path) = project_path {
        let Some(snapshot) = projects.snapshot.as_ref() else {
            return Err(TaskError::validation(
                "project_path",
                "Project context is currently unavailable; cannot verify association",
            ));
        };
        let Some(project) = snapshot
            .projects
            .iter()
            .find(|project| project.path == project_path)
        else {
            return Err(TaskError::validation(
                "project_path",
                "Project is not in the current discovered project snapshot",
            ));
        };
        if let Some(worktree_path) = worktree_path {
            if !project
                .worktrees
                .iter()
                .any(|worktree| worktree.path == worktree_path)
            {
                return Err(TaskError::validation(
                    "worktree_path",
                    "Worktree is not a discovered linked worktree of the selected project",
                ));
            }
        }
    }
    if let Some((name, workspace_path)) = openspec_change {
        let Some(snapshot) = openspec.snapshot.as_ref() else {
            return Err(TaskError::validation(
                "openspec_change",
                "OpenSpec context is currently unavailable; cannot verify link",
            ));
        };
        let Some(change) = snapshot.changes.iter().find(|change| {
            change.name == name && change.workspace.workspace_path == workspace_path
        }) else {
            return Err(TaskError::validation(
                "openspec_change",
                "OpenSpec change and workspace are not in the current snapshot",
            ));
        };
        if let Some(project_path) = project_path {
            if change.workspace.project_path != project_path {
                return Err(TaskError::validation(
                    "openspec_change",
                    "Linked OpenSpec change does not belong to the associated project",
                ));
            }
        }
        if let Some(worktree_path) = worktree_path {
            if change.workspace.workspace_path != worktree_path {
                return Err(TaskError::validation(
                    "openspec_change",
                    "Linked OpenSpec change does not belong to the associated worktree",
                ));
            }
        }
    }
    Ok(())
}

async fn list_tasks(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Json<TaskListResponse>, TaskError> {
    let query = parse_task_query(raw.as_deref())?;
    let limit = query.limit;
    let offset = query.offset;
    let (store, _) = state.tasks.ready()?;
    let (tasks, total) = run_store(move || store.list(&query)).await?;
    let context = association_context(&state, SystemTime::now()).await;
    let items = tasks
        .into_iter()
        .map(|task| resolve_task_view(task, &context))
        .collect();
    Ok(Json(TaskListResponse {
        items,
        total,
        limit,
        offset,
    }))
}

async fn get_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<TaskView>, TaskError> {
    let (store, _) = state.tasks.ready()?;
    let id_clone = id.clone();
    let task = run_store(move || store.get(&id_clone))
        .await?
        .ok_or_else(|| {
            TaskError::new(
                StatusCode::NOT_FOUND,
                "task_not_found",
                "Task was not found",
            )
        })?;
    Ok(Json(resolve_current_view(&state, task).await))
}

async fn create_task(
    State(state): State<AppState>,
    body: Result<Json<CreateTaskRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<TaskView>), TaskError> {
    let request = parse_json_body(body)?;
    let (store, _) = state.tasks.ready()?;
    let title = normalize_title(&request.title)
        .map_err(|message| TaskError::validation("title", message))?;
    let description = normalize_description(request.description.as_deref())
        .map_err(|message| TaskError::validation("description", message))?;
    let due_date = validate_due_date(request.due_date.as_deref())
        .map_err(|message| TaskError::validation("due_date", message))?;
    let project_path = normalize_reference(request.project_path.as_deref(), "project_path")
        .map_err(|message| TaskError::validation("project_path", message))?;
    let worktree_path = normalize_reference(request.worktree_path.as_deref(), "worktree_path")
        .map_err(|message| TaskError::validation("worktree_path", message))?;
    let openspec_ref = match request.openspec_change.as_ref() {
        Some(reference) => Some(normalize_openspec_ref(reference)?),
        None => None,
    };
    validate_associations(
        &state,
        project_path.as_deref(),
        worktree_path.as_deref(),
        openspec_ref
            .as_ref()
            .map(|(name, workspace)| (name.as_str(), workspace.as_str())),
    )
    .await?;
    let new_task = NewTask {
        title,
        description,
        status: request.status.unwrap_or(TaskStatus::Backlog),
        priority: request.priority.unwrap_or(TaskPriority::Medium),
        due_date,
        project_path,
        worktree_path,
        openspec_change_name: openspec_ref.as_ref().map(|(name, _)| name.clone()),
        openspec_workspace_path: openspec_ref.map(|(_, workspace)| workspace),
    };
    let now = now_unix_ms();
    let task = run_store_with_current(&state, move || store.create(new_task, now)).await?;
    Ok((
        StatusCode::CREATED,
        Json(resolve_current_view(&state, task).await),
    ))
}

async fn edit_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Result<Json<EditTaskRequest>, JsonRejection>,
) -> Result<Json<TaskView>, TaskError> {
    let request = parse_json_body(body)?;
    let (store, _) = state.tasks.ready()?;
    if request.expected_revision <= 0 {
        return Err(TaskError::validation(
            "expected_revision",
            "expected_revision must be a positive task revision",
        ));
    }
    let id_for_get = id.clone();
    let store_for_get = store.clone();
    let current = run_store(move || store_for_get.get(&id_for_get))
        .await?
        .ok_or_else(|| {
            TaskError::new(
                StatusCode::NOT_FOUND,
                "task_not_found",
                "Task was not found",
            )
        })?;
    if current.archived_at_unix_ms.is_some() {
        let view = resolve_current_view(&state, current).await;
        return Err(TaskError::new(
            StatusCode::CONFLICT,
            "task_state_conflict",
            "Archived tasks must be restored before editing",
        )
        .with_current(view));
    }
    if current.revision != request.expected_revision {
        let view = resolve_current_view(&state, current).await;
        return Err(TaskError::new(
            StatusCode::CONFLICT,
            "task_revision_conflict",
            "Task was modified by another request; review the current state",
        )
        .with_current(view));
    }

    let mut update = TaskUpdate::default();
    let mut candidate = current;
    if let Some(title) = request.title {
        let normalized =
            normalize_title(&title).map_err(|message| TaskError::validation("title", message))?;
        update.title = Some(normalized.clone());
        candidate.title = normalized;
    }
    if let Some(description) = request.description {
        let normalized = normalize_description(description.as_deref())
            .map_err(|message| TaskError::validation("description", message))?;
        update.description = Some(Some(normalized.clone()));
        candidate.description = normalized;
    }
    if let Some(priority) = request.priority {
        update.priority = Some(priority);
        candidate.priority = priority;
    }
    if let Some(due_date) = request.due_date {
        let normalized = validate_due_date(due_date.as_deref())
            .map_err(|message| TaskError::validation("due_date", message))?;
        update.due_date = Some(normalized.clone());
        candidate.due_date = normalized;
    }
    if let Some(project_path) = request.project_path {
        let normalized = normalize_reference(project_path.as_deref(), "project_path")
            .map_err(|message| TaskError::validation("project_path", message))?;
        update.project_path = Some(normalized.clone());
        candidate.project_path = normalized;
    }
    if let Some(worktree_path) = request.worktree_path {
        let normalized = normalize_reference(worktree_path.as_deref(), "worktree_path")
            .map_err(|message| TaskError::validation("worktree_path", message))?;
        update.worktree_path = Some(normalized.clone());
        candidate.worktree_path = normalized;
    }
    if let Some(openspec_change) = request.openspec_change {
        match openspec_change {
            Some(reference) => {
                let (name, workspace_path) = normalize_openspec_ref(&reference)?;
                update.openspec_change = Some(Some((name.clone(), workspace_path.clone())));
                candidate.openspec_change_name = Some(name);
                candidate.openspec_workspace_path = Some(workspace_path);
            }
            None => {
                update.openspec_change = Some(None);
                candidate.openspec_change_name = None;
                candidate.openspec_workspace_path = None;
            }
        }
    }

    validate_associations(
        &state,
        candidate.project_path.as_deref(),
        candidate.worktree_path.as_deref(),
        match (
            candidate.openspec_change_name.as_deref(),
            candidate.openspec_workspace_path.as_deref(),
        ) {
            (Some(name), Some(workspace)) => Some((name, workspace)),
            _ => None,
        },
    )
    .await?;

    let expected = request.expected_revision;
    let now = now_unix_ms();
    let updated =
        run_store_with_current(&state, move || store.update(&id, expected, update, now)).await?;
    Ok(Json(resolve_current_view(&state, updated).await))
}

async fn transition_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Result<Json<TransitionTaskRequest>, JsonRejection>,
) -> Result<Json<TaskView>, TaskError> {
    let request = parse_json_body(body)?;
    let (store, _) = state.tasks.ready()?;
    if request.expected_revision <= 0 {
        return Err(TaskError::validation(
            "expected_revision",
            "expected_revision must be a positive task revision",
        ));
    }
    let expected = request.expected_revision;
    let target = request.status;
    let now = now_unix_ms();
    let task = run_store_with_current(&state, move || store.transition(&id, target, expected, now))
        .await?;
    Ok(Json(resolve_current_view(&state, task).await))
}

async fn archive_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Result<Json<RevisionRequest>, JsonRejection>,
) -> Result<Json<TaskView>, TaskError> {
    let request = parse_json_body(body)?;
    let (store, _) = state.tasks.ready()?;
    if request.expected_revision <= 0 {
        return Err(TaskError::validation(
            "expected_revision",
            "expected_revision must be a positive task revision",
        ));
    }
    let expected = request.expected_revision;
    let now = now_unix_ms();
    let task = run_store_with_current(&state, move || store.archive(&id, expected, now)).await?;
    Ok(Json(resolve_current_view(&state, task).await))
}

async fn restore_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
    body: Result<Json<RevisionRequest>, JsonRejection>,
) -> Result<Json<TaskView>, TaskError> {
    let request = parse_json_body(body)?;
    let (store, _) = state.tasks.ready()?;
    if request.expected_revision <= 0 {
        return Err(TaskError::validation(
            "expected_revision",
            "expected_revision must be a positive task revision",
        ));
    }
    let expected = request.expected_revision;
    let now = now_unix_ms();
    let task = run_store_with_current(&state, move || store.restore(&id, expected, now)).await?;
    Ok(Json(resolve_current_view(&state, task).await))
}

fn parse_task_query(raw: Option<&str>) -> Result<TaskListQuery, TaskError> {
    let mut params: HashMap<String, String> = HashMap::new();
    if let Some(raw) = raw {
        for pair in raw.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = percent_decode(raw_key)
                .map_err(|message| TaskError::validation("query", message))?;
            let value = percent_decode(raw_value)
                .map_err(|message| TaskError::validation(&key, message))?;
            if !matches!(
                key.as_str(),
                "q" | "status"
                    | "priority"
                    | "project"
                    | "worktree"
                    | "archived"
                    | "sort"
                    | "order"
                    | "limit"
                    | "offset"
            ) {
                return Err(TaskError::validation(
                    "query",
                    "unsupported query parameter",
                ));
            }
            if params.contains_key(&key) {
                return Err(TaskError::validation(&key, "duplicate query parameter"));
            }
            if key.chars().any(char::is_control) || value.chars().any(char::is_control) {
                return Err(TaskError::validation(
                    &key,
                    "control characters are not allowed",
                ));
            }
            params.insert(key, value);
        }
    }

    let mut query = TaskListQuery::default();
    if let Some(search) = params.get("q") {
        query.search = normalize_search(Some(search))
            .map_err(|message| TaskError::validation("q", message))?;
    }
    if let Some(raw_statuses) = params.get("status") {
        if raw_statuses.trim().is_empty() {
            return Err(TaskError::validation(
                "status",
                "status filter must not be empty",
            ));
        }
        let mut statuses = Vec::new();
        for part in raw_statuses.split(',') {
            let parsed = TaskStatus::parse(part.trim())
                .ok_or_else(|| TaskError::validation("status", "unsupported status filter"))?;
            if !statuses.contains(&parsed) {
                statuses.push(parsed);
            }
        }
        query.statuses = statuses;
    }
    if let Some(raw_priorities) = params.get("priority") {
        if raw_priorities.trim().is_empty() {
            return Err(TaskError::validation(
                "priority",
                "priority filter must not be empty",
            ));
        }
        let mut priorities = Vec::new();
        for part in raw_priorities.split(',') {
            let parsed = TaskPriority::parse(part.trim())
                .ok_or_else(|| TaskError::validation("priority", "unsupported priority filter"))?;
            if !priorities.contains(&parsed) {
                priorities.push(parsed);
            }
        }
        query.priorities = priorities;
    }
    if let Some(raw_project) = params.get("project") {
        let value = normalize_reference(Some(raw_project), "project")
            .map_err(|message| TaskError::validation("project", message))?
            .ok_or_else(|| TaskError::validation("project", "project filter must not be empty"))?;
        query.project_path = Some(value);
    }
    if let Some(raw_worktree) = params.get("worktree") {
        let value = normalize_reference(Some(raw_worktree), "worktree")
            .map_err(|message| TaskError::validation("worktree", message))?
            .ok_or_else(|| {
                TaskError::validation("worktree", "worktree filter must not be empty")
            })?;
        query.worktree_path = Some(value);
    }
    if let Some(raw_archived) = params.get("archived") {
        query.archived = match raw_archived.as_str() {
            "exclude" => TaskArchivedFilter::Exclude,
            "include" => TaskArchivedFilter::Include,
            "only" => TaskArchivedFilter::Only,
            _ => {
                return Err(TaskError::validation(
                    "archived",
                    "unsupported archived filter",
                ));
            }
        };
    }
    if let Some(raw_sort) = params.get("sort") {
        query.sort = match raw_sort.as_str() {
            "created_at" => TaskSortField::CreatedAt,
            "updated_at" => TaskSortField::UpdatedAt,
            "due_date" => TaskSortField::DueDate,
            "priority" => TaskSortField::Priority,
            "title" => TaskSortField::Title,
            _ => return Err(TaskError::validation("sort", "unsupported sort field")),
        };
    }
    if let Some(raw_order) = params.get("order") {
        query.descending = match raw_order.as_str() {
            "asc" => false,
            "desc" => true,
            _ => return Err(TaskError::validation("order", "order must be asc or desc")),
        };
    }
    if let Some(raw_limit) = params.get("limit") {
        let parsed: u32 = raw_limit
            .parse()
            .map_err(|_| TaskError::validation("limit", "limit must be a positive integer"))?;
        if parsed == 0 || parsed > TASK_MAX_LIMIT {
            return Err(TaskError::validation(
                "limit",
                format!("limit must be between 1 and {TASK_MAX_LIMIT}"),
            ));
        }
        query.limit = parsed;
    } else {
        query.limit = TASK_DEFAULT_LIMIT;
    }
    if let Some(raw_offset) = params.get("offset") {
        let parsed: u32 = raw_offset.parse().map_err(|_| {
            TaskError::validation("offset", "offset must be a non-negative integer")
        })?;
        if parsed > TASK_MAX_OFFSET {
            return Err(TaskError::validation(
                "offset",
                format!("offset must be at most {TASK_MAX_OFFSET}"),
            ));
        }
        query.offset = parsed;
    }
    Ok(query)
}

fn percent_decode(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err("malformed percent-encoding".to_owned());
                }
                let high = hex_value(bytes[index + 1])
                    .ok_or_else(|| "malformed percent-encoding".to_owned())?;
                let low = hex_value(bytes[index + 2])
                    .ok_or_else(|| "malformed percent-encoding".to_owned())?;
                decoded.push((high << 4) | low);
                index += 3;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).map_err(|_| "query contains invalid UTF-8".to_owned())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod lifecycle_task_tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moto-lifecycle-task-service-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[test]
    fn disabled_and_misconfigured_task_services_never_open_storage() {
        let root = temp_dir("disabled");
        let missing = root.join("must-not-be-created");
        let disabled = TaskService::from_config(&TasksConfig::from_values(
            Some("false"),
            Some(missing.to_str().unwrap()),
            Some("http://localhost:5173"),
        ));
        assert!(matches!(
            disabled.read_lifecycle_associations(),
            Err(LifecycleTaskError::Disabled)
        ));
        assert!(!missing.exists());

        let invalid = TaskService::from_config(&TasksConfig::from_values(
            Some("true"),
            Some(missing.to_str().unwrap()),
            None,
        ));
        assert!(matches!(
            invalid.read_lifecycle_associations(),
            Err(LifecycleTaskError::Unavailable)
        ));
        assert!(!missing.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unsafe_unavailable_and_newer_schema_task_storage_fail_closed() {
        let unsafe_dir = temp_dir("unsafe");
        fs::set_permissions(&unsafe_dir, fs::Permissions::from_mode(0o755)).unwrap();
        let service = TaskService::from_config(&TasksConfig::from_values(
            Some("true"),
            unsafe_dir.to_str(),
            Some("http://localhost:5173"),
        ));
        assert!(matches!(
            service.read_lifecycle_associations(),
            Err(LifecycleTaskError::Unavailable)
        ));
        assert!(!unsafe_dir.join("tasks.sqlite3").exists());
        fs::remove_dir_all(unsafe_dir).unwrap();

        let newer_dir = temp_dir("newer");
        let database = newer_dir.join("tasks.sqlite3");
        let connection = rusqlite::Connection::open(&database).unwrap();
        connection
            .execute_batch("PRAGMA user_version = 99;")
            .unwrap();
        drop(connection);
        fs::set_permissions(&database, fs::Permissions::from_mode(0o600)).unwrap();
        let before = fs::read(&database).unwrap();
        let service = TaskService::from_config(&TasksConfig::from_values(
            Some("true"),
            newer_dir.to_str(),
            Some("http://localhost:5173"),
        ));
        assert!(matches!(
            service.read_lifecycle_associations(),
            Err(LifecycleTaskError::Incompatible)
        ));
        assert_eq!(fs::read(&database).unwrap(), before);
        fs::remove_dir_all(newer_dir).unwrap();
    }

    #[test]
    fn ready_task_service_returns_bounded_association_context() {
        let dir = temp_dir("ready");
        let service = TaskService::from_config(&TasksConfig::from_values(
            Some("true"),
            dir.to_str(),
            Some("http://localhost:5173"),
        ));
        let data = service
            .read_lifecycle_associations()
            .expect("ready service reads lifecycle associations");
        assert!(data.records.is_empty());
        assert!(!data.truncated);
        fs::remove_dir_all(dir).unwrap();
    }
}
