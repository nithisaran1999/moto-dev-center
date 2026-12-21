//! Dedicated owner-only SQLite persistence for manually managed tasks.

use std::fs::{self, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use moto_dev_center_core::{
    LifecycleTaskRecord, MAX_LIFECYCLE_TASK_ASSOCIATIONS, Task, TaskArchivedFilter, TaskListQuery,
    TaskPriority, TaskSortField, TaskStatus,
};
use rusqlite::types::Value;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, TransactionBehavior, params, params_from_iter,
};

const DATABASE_FILE: &str = "tasks.sqlite3";
const SIDECAR_SUFFIXES: [&str; 2] = ["-wal", "-shm"];
pub const SCHEMA_VERSION: i64 = 1;
const DEFAULT_BUSY_TIMEOUT_MS: u64 = 5000;

const TASK_COLUMNS: &str = "id, title, description, status, priority, due_date, project_path, worktree_path, openspec_change_name, openspec_workspace_path, revision, created_at_unix_ms, updated_at_unix_ms, archived_at_unix_ms";

struct Migration {
    version: i64,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    sql: "
        CREATE TABLE tasks (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            description TEXT NOT NULL,
            status TEXT NOT NULL CHECK(status IN ('backlog','todo','in_progress','review','done')),
            priority TEXT NOT NULL CHECK(priority IN ('low','medium','high','urgent')),
            due_date TEXT,
            project_path TEXT,
            worktree_path TEXT,
            openspec_change_name TEXT,
            openspec_workspace_path TEXT,
            revision INTEGER NOT NULL CHECK(revision > 0),
            created_at_unix_ms INTEGER NOT NULL,
            updated_at_unix_ms INTEGER NOT NULL,
            archived_at_unix_ms INTEGER,
            CHECK ((openspec_change_name IS NULL) = (openspec_workspace_path IS NULL)),
            CHECK (worktree_path IS NULL OR project_path IS NOT NULL)
        );
        CREATE INDEX idx_tasks_archived_status ON tasks(archived_at_unix_ms, status);
        CREATE INDEX idx_tasks_updated_at ON tasks(updated_at_unix_ms);
        CREATE INDEX idx_tasks_project_path ON tasks(project_path);
        CREATE INDEX idx_tasks_worktree_path ON tasks(worktree_path);
    ",
}];

/// Store error categories. Messages are internal/sanitized and never echo row data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    NotFound,
    RevisionConflict(Box<Task>),
    StateConflict(Box<Task>),
    Validation(String),
    Busy,
    Database,
    SchemaIncompatible,
    UnsafeStorage(String),
}

impl StoreError {
    fn map_db_error(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::SqliteFailure(code, _)
                if matches!(
                    code.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                ) =>
            {
                Self::Busy
            }
            _ => Self::Database,
        }
    }
}

/// Data for a new task after API-level validation/normalization.
#[derive(Debug, Clone)]
pub struct NewTask {
    pub title: String,
    pub description: String,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub due_date: Option<String>,
    pub project_path: Option<String>,
    pub worktree_path: Option<String>,
    pub openspec_change_name: Option<String>,
    pub openspec_workspace_path: Option<String>,
}

/// Mutable task field updates. `None` leaves a field unchanged; nested `Some(None)` clears it.
#[derive(Debug, Clone, Default)]
pub struct TaskUpdate {
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Option<String>>,
    pub project_path: Option<Option<String>>,
    pub worktree_path: Option<Option<String>>,
    pub openspec_change: Option<Option<(String, String)>>,
}

/// Shared cloneable handle to the dedicated SQLite task database.
#[derive(Clone)]
pub struct TaskStore {
    connection: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for TaskStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TaskStore")
    }
}

impl TaskStore {
    /// Validate storage permissions, open the database, and run migrations.
    pub fn open(state_dir: &Path) -> Result<Self, StoreError> {
        Self::open_with_busy_timeout(state_dir, Duration::from_millis(DEFAULT_BUSY_TIMEOUT_MS))
    }

    pub(crate) fn open_with_busy_timeout(
        state_dir: &Path,
        busy_timeout: Duration,
    ) -> Result<Self, StoreError> {
        validate_state_directory(state_dir)?;
        let db_path = state_dir.join(DATABASE_FILE);
        let existing_sidecars = validate_or_prepare_database_files(state_dir, &db_path)?;

        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut connection =
            Connection::open_with_flags(&db_path, flags).map_err(StoreError::map_db_error)?;

        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(StoreError::map_db_error)?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(StoreError::SchemaIncompatible);
        }
        connection
            .busy_timeout(busy_timeout)
            .map_err(StoreError::map_db_error)?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
            )
            .map_err(StoreError::map_db_error)?;
        ensure_sidecar_permissions(state_dir, &db_path, &existing_sidecars)?;
        run_migrations(&mut connection)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    fn lock_connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>, StoreError> {
        self.connection.lock().map_err(|_| StoreError::Database)
    }

    /// Create a new task with revision 1.
    pub fn create(&self, new_task: NewTask, now_unix_ms: i64) -> Result<Task, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        let id: String = transaction
            .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
            .map_err(StoreError::map_db_error)?;
        transaction
            .execute(
                "INSERT INTO tasks (
                    id, title, description, status, priority, due_date,
                    project_path, worktree_path, openspec_change_name, openspec_workspace_path,
                    revision, created_at_unix_ms, updated_at_unix_ms, archived_at_unix_ms
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1,?11,?11,NULL)",
                params![
                    id,
                    new_task.title,
                    new_task.description,
                    new_task.status.as_str(),
                    new_task.priority.as_str(),
                    new_task.due_date,
                    new_task.project_path,
                    new_task.worktree_path,
                    new_task.openspec_change_name,
                    new_task.openspec_workspace_path,
                    now_unix_ms,
                ],
            )
            .map_err(StoreError::map_db_error)?;
        let task = select_task(&transaction, &id)
            .map_err(StoreError::map_db_error)?
            .ok_or(StoreError::Database)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(task)
    }

    /// Fetch a task by identifier.
    pub fn get(&self, id: &str) -> Result<Option<Task>, StoreError> {
        let connection = self.lock_connection()?;
        select_task(&connection, id).map_err(StoreError::map_db_error)
    }

    /// List tasks using validated filters, deterministic ordering, and pagination.
    pub fn list(&self, query: &TaskListQuery) -> Result<(Vec<Task>, u64), StoreError> {
        let connection = self.lock_connection()?;
        let mut filters: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();

        match query.archived {
            TaskArchivedFilter::Exclude => filters.push("archived_at_unix_ms IS NULL".to_owned()),
            TaskArchivedFilter::Include => {}
            TaskArchivedFilter::Only => filters.push("archived_at_unix_ms IS NOT NULL".to_owned()),
        }
        if let Some(search) = &query.search {
            let pattern = format!("%{}%", escape_like(&search.to_lowercase()));
            filters.push(
                "(lower(title) LIKE ? ESCAPE '\\' OR lower(description) LIKE ? ESCAPE '\\')"
                    .to_owned(),
            );
            values.push(Value::Text(pattern.clone()));
            values.push(Value::Text(pattern));
        }
        if !query.statuses.is_empty() {
            let placeholders = vec!["?"; query.statuses.len()].join(",");
            filters.push(format!("status IN ({placeholders})"));
            for status in &query.statuses {
                values.push(Value::Text(status.as_str().to_owned()));
            }
        }
        if !query.priorities.is_empty() {
            let placeholders = vec!["?"; query.priorities.len()].join(",");
            filters.push(format!("priority IN ({placeholders})"));
            for priority in &query.priorities {
                values.push(Value::Text(priority.as_str().to_owned()));
            }
        }
        if let Some(project_path) = &query.project_path {
            filters.push("project_path = ?".to_owned());
            values.push(Value::Text(project_path.clone()));
        }
        if let Some(worktree_path) = &query.worktree_path {
            filters.push("worktree_path = ?".to_owned());
            values.push(Value::Text(worktree_path.clone()));
        }
        let where_clause = if filters.is_empty() {
            "1 = 1".to_owned()
        } else {
            filters.join(" AND ")
        };

        let count_sql = format!("SELECT COUNT(*) FROM tasks WHERE {where_clause}");
        let total: i64 = connection
            .query_row(&count_sql, params_from_iter(values.iter()), |row| {
                row.get(0)
            })
            .map_err(StoreError::map_db_error)?;
        let order_expression = sort_expression(query.sort);
        let direction = if query.descending { "DESC" } else { "ASC" };
        let order_clause = match query.sort {
            TaskSortField::DueDate => {
                format!("ORDER BY (due_date IS NULL) ASC, due_date {direction}, id ASC")
            }
            TaskSortField::Title => format!("ORDER BY title COLLATE NOCASE {direction}, id ASC"),
            _ => format!("ORDER BY {order_expression} {direction}, id ASC"),
        };
        let list_sql = format!(
            "SELECT {TASK_COLUMNS} FROM tasks WHERE {where_clause} {order_clause} LIMIT ? OFFSET ?"
        );
        let mut list_values = values;
        list_values.push(Value::Integer(i64::from(query.limit)));
        list_values.push(Value::Integer(i64::from(query.offset)));
        let mut statement = connection
            .prepare(&list_sql)
            .map_err(StoreError::map_db_error)?;
        let rows = statement
            .query_map(params_from_iter(list_values.iter()), row_to_task)
            .map_err(StoreError::map_db_error)?;
        let mut tasks = Vec::new();
        for row in rows {
            tasks.push(row.map_err(StoreError::map_db_error)?);
        }
        Ok((tasks, total.max(0) as u64))
    }

    /// Read bounded task association metadata without content fields for lifecycle assessment.
    pub(crate) fn list_lifecycle_associations(
        &self,
        limit: usize,
    ) -> Result<(Vec<LifecycleTaskRecord>, bool), StoreError> {
        let bounded_limit = limit.clamp(1, MAX_LIFECYCLE_TASK_ASSOCIATIONS);
        let connection = self.lock_connection()?;
        let mut statement = connection
            .prepare(
                "SELECT id, status, project_path, worktree_path, archived_at_unix_ms
                 FROM tasks
                 WHERE (project_path IS NOT NULL OR worktree_path IS NOT NULL)
                   AND archived_at_unix_ms IS NULL
                 ORDER BY id ASC LIMIT ?",
            )
            .map_err(StoreError::map_db_error)?;
        let rows = statement
            .query_map(params![(bounded_limit.saturating_add(1)) as i64], |row| {
                let id: String = row.get(0)?;
                let status: String = row.get(1)?;
                let project_path: Option<String> = row.get(2)?;
                let worktree_path: Option<String> = row.get(3)?;
                let archived_at: Option<i64> = row.get(4)?;
                Ok((id, status, project_path, worktree_path, archived_at))
            })
            .map_err(StoreError::map_db_error)?;
        let mut records = Vec::new();
        let mut truncated = false;
        for row in rows {
            let (id, status, project_path, worktree_path, archived_at) =
                row.map_err(StoreError::map_db_error)?;
            let Some(status) = TaskStatus::parse(&status) else {
                return Err(StoreError::Database);
            };
            if records.len() >= bounded_limit {
                truncated = true;
                break;
            }
            records.push(LifecycleTaskRecord {
                id,
                status,
                project_path,
                worktree_path,
                archived: archived_at.is_some(),
            });
        }
        Ok((records, truncated))
    }

    /// Update mutable fields for an active task using optimistic concurrency.
    pub fn update(
        &self,
        id: &str,
        expected_revision: i64,
        update: TaskUpdate,
        now_unix_ms: i64,
    ) -> Result<Task, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        let Some(current) = select_task(&transaction, id).map_err(StoreError::map_db_error)? else {
            return Err(StoreError::NotFound);
        };
        if current.archived_at_unix_ms.is_some() {
            return Err(StoreError::StateConflict(Box::new(current)));
        }
        if current.revision != expected_revision {
            return Err(StoreError::RevisionConflict(Box::new(current)));
        }
        let mut next = current.clone();
        if let Some(title) = update.title {
            next.title = title;
        }
        if let Some(description) = update.description {
            next.description = description.unwrap_or_default();
        }
        if let Some(priority) = update.priority {
            next.priority = priority;
        }
        if let Some(due_date) = update.due_date {
            next.due_date = due_date;
        }
        if let Some(project_path) = update.project_path {
            next.project_path = project_path;
        }
        if let Some(worktree_path) = update.worktree_path {
            next.worktree_path = worktree_path;
        }
        if let Some(openspec_change) = update.openspec_change {
            match openspec_change {
                Some((name, workspace_path)) => {
                    next.openspec_change_name = Some(name);
                    next.openspec_workspace_path = Some(workspace_path);
                }
                None => {
                    next.openspec_change_name = None;
                    next.openspec_workspace_path = None;
                }
            }
        }
        next.revision = current.revision + 1;
        next.updated_at_unix_ms = now_unix_ms;
        update_row(&transaction, &next, expected_revision)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(next)
    }

    /// Transition an active task to a different status.
    pub fn transition(
        &self,
        id: &str,
        target: TaskStatus,
        expected_revision: i64,
        now_unix_ms: i64,
    ) -> Result<Task, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        let Some(current) = select_task(&transaction, id).map_err(StoreError::map_db_error)? else {
            return Err(StoreError::NotFound);
        };
        if current.archived_at_unix_ms.is_some() {
            return Err(StoreError::StateConflict(Box::new(current)));
        }
        if current.revision != expected_revision {
            return Err(StoreError::RevisionConflict(Box::new(current)));
        }
        if current.status == target {
            return Err(StoreError::Validation(
                "task already has the requested status".to_owned(),
            ));
        }
        let mut next = current;
        next.status = target;
        next.revision += 1;
        next.updated_at_unix_ms = now_unix_ms;
        update_row(&transaction, &next, expected_revision)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(next)
    }

    /// Soft-archive an active task.
    pub fn archive(
        &self,
        id: &str,
        expected_revision: i64,
        now_unix_ms: i64,
    ) -> Result<Task, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        let Some(current) = select_task(&transaction, id).map_err(StoreError::map_db_error)? else {
            return Err(StoreError::NotFound);
        };
        if current.archived_at_unix_ms.is_some() {
            return Err(StoreError::StateConflict(Box::new(current)));
        }
        if current.revision != expected_revision {
            return Err(StoreError::RevisionConflict(Box::new(current)));
        }
        let mut next = current;
        next.archived_at_unix_ms = Some(now_unix_ms);
        next.revision += 1;
        next.updated_at_unix_ms = now_unix_ms;
        update_row(&transaction, &next, expected_revision)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(next)
    }

    /// Restore an archived task, preserving its prior status.
    pub fn restore(
        &self,
        id: &str,
        expected_revision: i64,
        now_unix_ms: i64,
    ) -> Result<Task, StoreError> {
        let mut connection = self.lock_connection()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::map_db_error)?;
        let Some(current) = select_task(&transaction, id).map_err(StoreError::map_db_error)? else {
            return Err(StoreError::NotFound);
        };
        if current.archived_at_unix_ms.is_none() {
            return Err(StoreError::StateConflict(Box::new(current)));
        }
        if current.revision != expected_revision {
            return Err(StoreError::RevisionConflict(Box::new(current)));
        }
        let mut next = current;
        next.archived_at_unix_ms = None;
        next.revision += 1;
        next.updated_at_unix_ms = now_unix_ms;
        update_row(&transaction, &next, expected_revision)?;
        transaction.commit().map_err(StoreError::map_db_error)?;
        Ok(next)
    }
}

fn select_task(connection: &Connection, id: &str) -> rusqlite::Result<Option<Task>> {
    connection
        .query_row(
            &format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = ?1"),
            params![id],
            row_to_task,
        )
        .optional()
}

fn update_row(
    connection: &Connection,
    task: &Task,
    expected_revision: i64,
) -> Result<(), StoreError> {
    let changed = connection
        .execute(
            "UPDATE tasks SET
                title = ?1, description = ?2, status = ?3, priority = ?4, due_date = ?5,
                project_path = ?6, worktree_path = ?7, openspec_change_name = ?8,
                openspec_workspace_path = ?9, revision = ?10, updated_at_unix_ms = ?11,
                archived_at_unix_ms = ?12
             WHERE id = ?13 AND revision = ?14",
            params![
                task.title,
                task.description,
                task.status.as_str(),
                task.priority.as_str(),
                task.due_date,
                task.project_path,
                task.worktree_path,
                task.openspec_change_name,
                task.openspec_workspace_path,
                task.revision,
                task.updated_at_unix_ms,
                task.archived_at_unix_ms,
                task.id,
                expected_revision,
            ],
        )
        .map_err(StoreError::map_db_error)?;
    if changed != 1 {
        return Err(StoreError::Database);
    }
    Ok(())
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    let status_raw: String = row.get(3)?;
    let priority_raw: String = row.get(4)?;
    let status = TaskStatus::parse(&status_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid task status",
            )),
        )
    })?;
    let priority = TaskPriority::parse(&priority_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            4,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "invalid task priority",
            )),
        )
    })?;
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        status,
        priority,
        due_date: row.get(5)?,
        project_path: row.get(6)?,
        worktree_path: row.get(7)?,
        openspec_change_name: row.get(8)?,
        openspec_workspace_path: row.get(9)?,
        revision: row.get(10)?,
        created_at_unix_ms: row.get(11)?,
        updated_at_unix_ms: row.get(12)?,
        archived_at_unix_ms: row.get(13)?,
    })
}

fn sort_expression(sort: TaskSortField) -> &'static str {
    match sort {
        TaskSortField::CreatedAt => "created_at_unix_ms",
        TaskSortField::UpdatedAt => "updated_at_unix_ms",
        TaskSortField::DueDate => "due_date",
        TaskSortField::Priority => {
            "CASE priority WHEN 'low' THEN 1 WHEN 'medium' THEN 2 WHEN 'high' THEN 3 WHEN 'urgent' THEN 4 ELSE 5 END"
        }
        TaskSortField::Title => "title COLLATE NOCASE",
    }
}

fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(character, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

pub(crate) fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn validate_state_directory(state_dir: &Path) -> Result<(), StoreError> {
    if !state_dir.is_absolute() {
        return Err(StoreError::UnsafeStorage(
            "task state directory must be absolute".to_owned(),
        ));
    }
    if state_dir == Path::new("/")
        || state_dir.starts_with("/home")
        || state_dir.starts_with("/srv/pi")
    {
        return Err(StoreError::UnsafeStorage(
            "task state directory must be outside home, repository, and shared Pi paths".to_owned(),
        ));
    }
    let metadata = fs::symlink_metadata(state_dir).map_err(|_| {
        StoreError::UnsafeStorage("task state directory is missing or unreadable".to_owned())
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(StoreError::UnsafeStorage(
            "task state directory must be a real non-symlink directory".to_owned(),
        ));
    }
    let effective_uid = unsafe { libc::geteuid() };
    if metadata.uid() != effective_uid {
        return Err(StoreError::UnsafeStorage(
            "task state directory owner does not match the API user".to_owned(),
        ));
    }
    if metadata.permissions().mode() & 0o7777 != 0o700 {
        return Err(StoreError::UnsafeStorage(
            "task state directory must have owner-only mode 0700".to_owned(),
        ));
    }
    Ok(())
}

fn validate_or_prepare_database_files(
    state_dir: &Path,
    db_path: &Path,
) -> Result<[bool; 2], StoreError> {
    let effective_uid = unsafe { libc::geteuid() };
    let mut existed = [false; 2];
    for (index, suffix) in SIDECAR_SUFFIXES.iter().enumerate() {
        let path = state_dir.join(format!("{DATABASE_FILE}{suffix}"));
        if fs::symlink_metadata(&path).is_ok() {
            validate_database_file(&path, effective_uid)?;
            existed[index] = true;
        }
    }
    if fs::symlink_metadata(db_path).is_ok() {
        validate_database_file(db_path, effective_uid)?;
    } else {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(db_path)
            .map_err(|_| {
                StoreError::UnsafeStorage("task database could not be created safely".to_owned())
            })?;
        drop(file);
        validate_database_file(db_path, effective_uid)?;
    }
    Ok(existed)
}

fn validate_database_file(path: &Path, effective_uid: u32) -> Result<(), StoreError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| StoreError::UnsafeStorage("task database file is unreadable".to_owned()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(StoreError::UnsafeStorage(
            "task database must be a regular non-symlink file".to_owned(),
        ));
    }
    if metadata.uid() != effective_uid {
        return Err(StoreError::UnsafeStorage(
            "task database owner does not match the API user".to_owned(),
        ));
    }
    if metadata.permissions().mode() & 0o7777 != 0o600 {
        return Err(StoreError::UnsafeStorage(
            "task database must have owner-only mode 0600".to_owned(),
        ));
    }
    Ok(())
}

fn ensure_sidecar_permissions(
    state_dir: &Path,
    _db_path: &Path,
    existed_before: &[bool; 2],
) -> Result<(), StoreError> {
    let effective_uid = unsafe { libc::geteuid() };
    for (index, suffix) in SIDECAR_SUFFIXES.iter().enumerate() {
        let path = state_dir.join(format!("{DATABASE_FILE}{suffix}"));
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.uid() != effective_uid
        {
            return Err(StoreError::UnsafeStorage(
                "task database sidecar file is unsafe".to_owned(),
            ));
        }
        if !existed_before[index] {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(|_| {
                StoreError::UnsafeStorage("task database sidecar permissions failed".to_owned())
            })?;
        }
        validate_database_file(&path, effective_uid)?;
    }
    Ok(())
}

fn run_migrations(connection: &mut Connection) -> Result<(), StoreError> {
    run_migrations_with(connection, MIGRATIONS, SCHEMA_VERSION)
}

fn run_migrations_with(
    connection: &mut Connection,
    migrations: &[Migration],
    supported_version: i64,
) -> Result<(), StoreError> {
    let current: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(StoreError::map_db_error)?;
    if current > supported_version || current < 0 {
        return Err(StoreError::SchemaIncompatible);
    }
    if current == supported_version {
        return Ok(());
    }
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(StoreError::map_db_error)?;
    for migration in migrations {
        if migration.version <= current {
            continue;
        }
        if migration.version > supported_version {
            return Err(StoreError::SchemaIncompatible);
        }
        transaction
            .execute_batch(migration.sql)
            .map_err(StoreError::map_db_error)?;
        transaction
            .pragma_update(None, "user_version", migration.version)
            .map_err(StoreError::map_db_error)?;
    }
    let final_version: i64 = transaction
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(StoreError::map_db_error)?;
    if final_version != supported_version {
        return Err(StoreError::Database);
    }
    transaction.commit().map_err(StoreError::map_db_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    fn temp_state_dir(label: &str) -> PathBuf {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "moto-task-store-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    fn sample_new(title: &str) -> NewTask {
        NewTask {
            title: title.to_owned(),
            description: "description".to_owned(),
            status: TaskStatus::Backlog,
            priority: TaskPriority::Medium,
            due_date: None,
            project_path: None,
            worktree_path: None,
            openspec_change_name: None,
            openspec_workspace_path: None,
        }
    }

    #[test]
    fn open_validates_directory_and_rejects_unsafe_paths() {
        let dir = temp_state_dir("unsafe");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            TaskStore::open(&dir),
            Err(StoreError::UnsafeStorage(_))
        ));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(TaskStore::open(Path::new("relative/path")).is_err());
        assert!(TaskStore::open(Path::new("/home/tasks")).is_err());
        assert!(TaskStore::open(Path::new("/srv/pi/tasks")).is_err());

        let link = temp_state_dir("link").join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(matches!(
            TaskStore::open(&link),
            Err(StoreError::UnsafeStorage(_))
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn crud_lifecycle_concurrency_filters_and_retention() {
        let dir = temp_state_dir("crud");
        let store = TaskStore::open(&dir).unwrap();
        let created = store.create(sample_new("First task"), 1000).unwrap();
        assert_eq!(created.revision, 1);
        assert_eq!(created.created_at_unix_ms, 1000);
        assert_eq!(created.updated_at_unix_ms, 1000);

        let update = TaskUpdate {
            title: Some("Updated".to_owned()),
            priority: Some(TaskPriority::Urgent),
            ..TaskUpdate::default()
        };
        let updated = store.update(&created.id, 1, update, 2000).unwrap();
        assert_eq!(updated.title, "Updated");
        assert_eq!(updated.revision, 2);
        assert!(matches!(
            store.update(&created.id, 1, TaskUpdate::default(), 3000),
            Err(StoreError::RevisionConflict(_))
        ));

        let transitioned = store
            .transition(&created.id, TaskStatus::InProgress, 2, 3000)
            .unwrap();
        assert_eq!(transitioned.status, TaskStatus::InProgress);
        assert_eq!(transitioned.revision, 3);
        assert!(matches!(
            store.transition(&created.id, TaskStatus::InProgress, 3, 4000),
            Err(StoreError::Validation(_))
        ));

        let archived = store.archive(&created.id, 3, 5000).unwrap();
        assert_eq!(archived.revision, 4);
        assert_eq!(archived.archived_at_unix_ms, Some(5000));
        assert!(matches!(
            store.update(&created.id, 4, TaskUpdate::default(), 6000),
            Err(StoreError::StateConflict(_))
        ));

        let active = store.list(&TaskListQuery::default()).unwrap();
        assert_eq!(active.0.len(), 0);
        let only = TaskListQuery {
            archived: TaskArchivedFilter::Only,
            ..TaskListQuery::default()
        };
        let archived_list = store.list(&only).unwrap();
        assert_eq!(archived_list.0.len(), 1);

        let restored = store.restore(&created.id, 4, 7000).unwrap();
        assert_eq!(restored.archived_at_unix_ms, None);
        assert_eq!(restored.status, TaskStatus::InProgress);
        assert_eq!(restored.revision, 5);

        let query = TaskListQuery {
            search: Some("updat".to_owned()),
            priorities: vec![TaskPriority::Urgent],
            ..TaskListQuery::default()
        };
        let (items, total) = store.list(&query).unwrap();
        assert_eq!(total, 1);
        assert_eq!(items.len(), 1);
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrations_preserve_rows_fail_atomically_and_reject_newer_schema() {
        let mut connection = Connection::open_in_memory().unwrap();
        assert_eq!(query_path_version(&connection), 0);
        let v1 = Migration {
            version: 1,
            sql: "CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT NOT NULL);",
        };
        let v2 = Migration {
            version: 2,
            sql: "ALTER TABLE tasks ADD COLUMN priority TEXT NOT NULL DEFAULT 'medium';",
        };
        run_migrations_with(&mut connection, &[v1], 1).unwrap();
        connection
            .execute("INSERT INTO tasks (id, title) VALUES ('a', 'kept')", [])
            .unwrap();
        let mut upgrade = Connection::open_in_memory().unwrap();
        run_migrations_with(
            &mut upgrade,
            &[Migration {
                version: 1,
                sql: "CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT NOT NULL);",
            }],
            1,
        )
        .unwrap();
        upgrade
            .execute("INSERT INTO tasks (id, title) VALUES ('a', 'kept')", [])
            .unwrap();
        run_migrations_with(&mut upgrade, &[v2], 2).unwrap();
        let title: String = upgrade
            .query_row("SELECT title FROM tasks WHERE id = 'a'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "kept");
        assert_eq!(query_path_version(&upgrade), 2);

        let mut failing = Connection::open_in_memory().unwrap();
        let result = run_migrations_with(
            &mut failing,
            &[Migration {
                version: 1,
                sql: "CREATE TABLE tasks (id TEXT PRIMARY KEY); INSERT INTO missing VALUES (1);",
            }],
            1,
        );
        assert!(result.is_err());
        assert_eq!(query_path_version(&failing), 0);
        let table_count: i64 = failing
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='tasks'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table_count, 0);

        let mut newer = Connection::open_in_memory().unwrap();
        newer.execute_batch("PRAGMA user_version = 99;").unwrap();
        assert!(matches!(
            run_migrations_with(&mut newer, MIGRATIONS, SCHEMA_VERSION),
            Err(StoreError::SchemaIncompatible)
        ));
    }

    fn query_path_version(connection: &Connection) -> i64 {
        connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn busy_timeout_maps_to_structured_busy_error() {
        let dir = temp_state_dir("busy");
        let store = TaskStore::open_with_busy_timeout(&dir, Duration::from_millis(50)).unwrap();
        let db_path = dir.join(DATABASE_FILE);
        let blocker = Connection::open(&db_path).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE;").unwrap();
        let result = store.create(sample_new("Blocked"), 1000);
        assert!(matches!(result, Err(StoreError::Busy)));
        blocker.execute_batch("ROLLBACK;").unwrap();
        drop(blocker);
        drop(store);

        // WAL readers do not block on a writer, so use a rollback-journal
        // exclusive lock to prove lifecycle reads also map lock failures.
        let blocker = Connection::open(&db_path).unwrap();
        blocker
            .execute_batch("PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE;")
            .unwrap();
        let connection = Connection::open(&db_path).unwrap();
        connection.busy_timeout(Duration::from_millis(50)).unwrap();
        let read_store = TaskStore {
            connection: Arc::new(Mutex::new(connection)),
        };
        assert!(matches!(
            read_store.list_lifecycle_associations(10),
            Err(StoreError::Busy)
        ));
        drop(read_store);
        blocker.execute_batch("ROLLBACK;").unwrap();
        drop(blocker);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lifecycle_associations_are_bounded_content_free_and_read_only() {
        let dir = temp_state_dir("lifecycle-associations");
        let store = TaskStore::open(&dir).unwrap();
        let mut first = sample_new("Sensitive first title");
        first.project_path = Some("/tmp/project".to_owned());
        first.worktree_path = Some("/tmp/worktree".to_owned());
        let first = store.create(first, 1_000).unwrap();
        let mut archived = sample_new("Archived title");
        archived.project_path = Some("/tmp/project".to_owned());
        let archived = store.create(archived, 1_001).unwrap();
        store.archive(&archived.id, 1, 1_002).unwrap();
        let mut third = sample_new("Sensitive third title");
        third.project_path = Some("/tmp/other-project".to_owned());
        let third = store.create(third, 1_003).unwrap();

        let before = fs::read(dir.join(DATABASE_FILE)).unwrap();
        let (bounded, truncated) = store.list_lifecycle_associations(1).unwrap();
        assert!(truncated);
        assert_eq!(bounded.len(), 1);
        let (records, truncated) = store.list_lifecycle_associations(10).unwrap();
        assert!(!truncated);
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|record| !record.archived));
        assert!(records.iter().any(|record| record.id == first.id));
        assert!(records.iter().any(|record| record.id == third.id));
        assert!(records.iter().all(|record| record.id != archived.id));
        assert_eq!(fs::read(dir.join(DATABASE_FILE)).unwrap(), before);
        let projected = format!("{records:?}");
        assert!(!projected.contains("Sensitive"));
        assert!(!projected.contains("description"));
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archived_tasks_are_not_purged_by_reopen() {
        let dir = temp_state_dir("retention");
        let store = TaskStore::open(&dir).unwrap();
        let created = store.create(sample_new("Retained"), 1000).unwrap();
        let archived = store.archive(&created.id, 1, 123_456_789).unwrap();
        drop(store);
        let reopened = TaskStore::open(&dir).unwrap();
        let found = reopened.get(&archived.id).unwrap().unwrap();
        assert_eq!(found.archived_at_unix_ms, Some(123_456_789));
        let _ = fs::remove_dir_all(&dir);
    }
}
