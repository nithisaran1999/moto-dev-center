//! Shared task-management domain contracts, validation, and origin helpers.

use serde::{Deserialize, Deserializer, Serialize};

/// Environment variable enabling task management.
pub const TASKS_ENABLED_ENV: &str = "MOTO_TASKS_ENABLED";
/// Environment variable selecting the API-owned task state directory.
pub const TASKS_STATE_DIR_ENV: &str = "MOTO_TASKS_STATE_DIR";
/// Environment variable configuring the single trusted canonical browser origin.
pub const TASKS_TRUSTED_ORIGIN_ENV: &str = "MOTO_TASKS_TRUSTED_ORIGIN";

/// Maximum title length in Unicode scalar values.
pub const TASK_TITLE_MAX_CHARS: usize = 200;
/// Maximum description length in Unicode scalar values.
pub const TASK_DESCRIPTION_MAX_CHARS: usize = 10_000;
/// Maximum search query length in Unicode scalar values.
pub const TASK_SEARCH_MAX_CHARS: usize = 200;
/// Maximum path or OpenSpec reference length in characters.
pub const TASK_REFERENCE_MAX_CHARS: usize = 4096;
/// Maximum accepted JSON mutation body size in bytes.
pub const TASK_MAX_BODY_BYTES: usize = 64 * 1024;
/// Default task list page size.
pub const TASK_DEFAULT_LIMIT: u32 = 50;
/// Maximum task list page size.
pub const TASK_MAX_LIMIT: u32 = 200;
/// Maximum accepted pagination offset.
pub const TASK_MAX_OFFSET: u32 = 1_000_000;

/// Task workflow status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
}

impl TaskStatus {
    pub const ALL: [Self; 5] = [
        Self::Backlog,
        Self::Todo,
        Self::InProgress,
        Self::Review,
        Self::Done,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "backlog" => Some(Self::Backlog),
            "todo" => Some(Self::Todo),
            "in_progress" => Some(Self::InProgress),
            "review" => Some(Self::Review),
            "done" => Some(Self::Done),
            _ => None,
        }
    }
}

/// Task priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    Medium,
    High,
    Urgent,
}

impl TaskPriority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Urgent];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "urgent" => Some(Self::Urgent),
            _ => None,
        }
    }
}

/// Archived selection filter for task listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskArchivedFilter {
    Exclude,
    Include,
    Only,
}

/// Sort fields accepted by task listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSortField {
    CreatedAt,
    UpdatedAt,
    DueDate,
    Priority,
    Title,
}

/// Resolution state of a stored association against current snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssociationResolutionState {
    Resolved,
    Stale,
    Missing,
    ContextUnavailable,
}

/// One resolved association metadata summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssociationResolution {
    pub state: AssociationResolutionState,
    pub snapshot_freshness: Option<crate::collector::SnapshotFreshness>,
}

/// Resolved association summaries attached to a task response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAssociations {
    pub project: Option<AssociationResolution>,
    pub worktree: Option<AssociationResolution>,
    pub openspec_change: Option<AssociationResolution>,
}

/// Stored manual task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub due_date: Option<String>,
    pub project_path: Option<String>,
    pub worktree_path: Option<String>,
    pub openspec_change_name: Option<String>,
    pub openspec_workspace_path: Option<String>,
    pub revision: i64,
    pub created_at_unix_ms: i64,
    pub updated_at_unix_ms: i64,
    pub archived_at_unix_ms: Option<i64>,
}

/// Task response including resolved association states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskView {
    #[serde(flatten)]
    pub task: Task,
    pub associations: TaskAssociations,
}

/// Paginated task list response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListResponse {
    pub items: Vec<TaskView>,
    pub total: u64,
    pub limit: u32,
    pub offset: u32,
}

/// Optional OpenSpec change link input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenSpecChangeRef {
    pub name: String,
    pub workspace_path: String,
}

/// Request body for creating a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateTaskRequest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub project_path: Option<String>,
    #[serde(default)]
    pub worktree_path: Option<String>,
    #[serde(default)]
    pub openspec_change: Option<OpenSpecChangeRef>,
}

fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Request body for editing mutable task fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditTaskRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub due_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub project_path: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub worktree_path: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub openspec_change: Option<Option<OpenSpecChangeRef>>,
    pub expected_revision: i64,
}

/// Request body for explicit status transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitionTaskRequest {
    pub status: TaskStatus,
    pub expected_revision: i64,
}

/// Request body for archive and restore operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionRequest {
    pub expected_revision: i64,
}

/// Parsed task list query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskListQuery {
    pub search: Option<String>,
    pub statuses: Vec<TaskStatus>,
    pub priorities: Vec<TaskPriority>,
    pub project_path: Option<String>,
    pub worktree_path: Option<String>,
    pub archived: TaskArchivedFilter,
    pub sort: TaskSortField,
    pub descending: bool,
    pub limit: u32,
    pub offset: u32,
}

impl Default for TaskListQuery {
    fn default() -> Self {
        Self {
            search: None,
            statuses: Vec::new(),
            priorities: Vec::new(),
            project_path: None,
            worktree_path: None,
            archived: TaskArchivedFilter::Exclude,
            sort: TaskSortField::UpdatedAt,
            descending: true,
            limit: TASK_DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

/// Validate and normalize a task title.
pub fn normalize_title(value: &str) -> Result<String, String> {
    if value.chars().any(char::is_control) {
        return Err("title must not contain control characters".to_owned());
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("title must not be empty".to_owned());
    }
    if trimmed.chars().count() > TASK_TITLE_MAX_CHARS {
        return Err(format!(
            "title must be at most {TASK_TITLE_MAX_CHARS} characters"
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate and normalize a task description.
pub fn normalize_description(value: Option<&str>) -> Result<String, String> {
    let text = value.unwrap_or("");
    if text.chars().count() > TASK_DESCRIPTION_MAX_CHARS {
        return Err(format!(
            "description must be at most {TASK_DESCRIPTION_MAX_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("description contains unsupported control characters".to_owned());
    }
    Ok(text.to_owned())
}

/// Validate an optional calendar due date in `YYYY-MM-DD` form.
pub fn validate_due_date(value: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let value = raw.trim();
    if value.len() != 10
        || !value.as_bytes()[4].eq(&b'-')
        || !value.as_bytes()[7].eq(&b'-')
        || !value
            .bytes()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return Err("due_date must be a valid YYYY-MM-DD date".to_owned());
    }
    let year: u32 = value[0..4].parse().map_err(|_| "invalid due_date year")?;
    let month: u32 = value[5..7].parse().map_err(|_| "invalid due_date month")?;
    let day: u32 = value[8..10].parse().map_err(|_| "invalid due_date day")?;
    if year == 0 || !(1..=12).contains(&month) {
        return Err("due_date is not a valid calendar date".to_owned());
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    if day == 0 || day > max_day {
        return Err("due_date is not a valid calendar date".to_owned());
    }
    Ok(Some(value.to_owned()))
}

/// Validate and normalize an optional reference path or identifier.
pub fn normalize_reference(value: Option<&str>, field: &str) -> Result<Option<String>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > TASK_REFERENCE_MAX_CHARS {
        return Err(format!(
            "{field} must be at most {TASK_REFERENCE_MAX_CHARS} characters"
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(format!("{field} must not contain control characters"));
    }
    Ok(Some(trimmed.to_owned()))
}

/// Normalize a single canonical HTTP(S) origin.
///
/// Rejects wildcards, multiple values, paths, queries, fragments, userinfo,
/// whitespace, control characters, and non-HTTP(S) schemes.
pub fn normalize_origin(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("origin must not be empty".to_owned());
    }
    if value.chars().any(|character| {
        character.is_whitespace()
            || character.is_control()
            || matches!(character, ',' | '*' | '@' | '?' | '#')
    }) {
        return Err("origin contains unsupported characters".to_owned());
    }
    let Some((scheme_raw, rest)) = value.split_once("://") else {
        return Err("origin must include http:// or https://".to_owned());
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("origin scheme must be http or https".to_owned());
    }
    if rest.is_empty() || rest.contains('/') {
        return Err("origin must not include a path".to_owned());
    }
    let (host_raw, port_raw) = if let Some(remaining) = rest.strip_prefix('[') {
        let Some((host, suffix)) = remaining.split_once(']') else {
            return Err("malformed IPv6 origin host".to_owned());
        };
        if host.is_empty() || !host.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
            return Err("malformed IPv6 origin host".to_owned());
        }
        let port = if suffix.is_empty() {
            None
        } else if let Some(port) = suffix.strip_prefix(':') {
            Some(port)
        } else {
            return Err("malformed origin authority".to_owned());
        };
        (format!("[{host}]"), port)
    } else {
        match rest.split_once(':') {
            Some((host, port)) => {
                if host.is_empty() || port.is_empty() || port.contains(':') {
                    return Err("malformed origin authority".to_owned());
                }
                (host.to_owned(), Some(port))
            }
            None => (rest.to_owned(), None),
        }
    };
    let host = host_raw.to_ascii_lowercase();
    if host.is_empty()
        || host
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':')))
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return Err("origin host is invalid".to_owned());
    }
    let port = match port_raw {
        Some(port) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err("origin port is invalid".to_owned());
            }
            let parsed: u16 = port
                .parse()
                .map_err(|_| "origin port is out of range".to_owned())?;
            if parsed == 0 {
                return Err("origin port is invalid".to_owned());
            }
            if (scheme == "http" && parsed == 80) || (scheme == "https" && parsed == 443) {
                None
            } else {
                Some(parsed)
            }
        }
        None => None,
    };
    let mut normalized = format!("{scheme}://{host}");
    if let Some(port) = port {
        normalized.push(':');
        normalized.push_str(&port.to_string());
    }
    Ok(normalized)
}

/// Check whether an Origin header value exactly matches a normalized canonical origin.
pub fn origin_header_matches(header_value: &str, canonical_origin: &str) -> bool {
    if header_value.contains(',') {
        return false;
    }
    normalize_origin(header_value).is_ok_and(|value| value == canonical_origin)
}

/// Validate a search query string.
pub fn normalize_search(value: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    if raw.chars().any(char::is_control) {
        return Err("search query must not contain control characters".to_owned());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > TASK_SEARCH_MAX_CHARS {
        return Err(format!(
            "search query must be at most {TASK_SEARCH_MAX_CHARS} characters"
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_enums_use_expected_literal_values() {
        for status in TaskStatus::ALL {
            assert_eq!(TaskStatus::parse(status.as_str()), Some(status));
        }
        for priority in TaskPriority::ALL {
            assert_eq!(TaskPriority::parse(priority.as_str()), Some(priority));
        }
    }

    #[test]
    fn title_description_and_due_date_validation() {
        assert_eq!(normalize_title("  Task  ").unwrap(), "Task");
        assert!(normalize_title("   ").is_err());
        assert!(normalize_title("bad\nline").is_err());
        assert!(normalize_title(&"a".repeat(TASK_TITLE_MAX_CHARS + 1)).is_err());
        assert!(normalize_description(Some("line\nnext\ttab")).is_ok());
        assert!(normalize_description(Some("bad\u{0000}")).is_err());
        assert_eq!(
            validate_due_date(Some("2024-02-29")).unwrap(),
            Some("2024-02-29".to_owned())
        );
        assert!(validate_due_date(Some("2023-02-29")).is_err());
        assert!(validate_due_date(Some("2024-13-01")).is_err());
        assert!(validate_due_date(Some("2024-1-01")).is_err());
    }

    #[test]
    fn reference_and_search_validation() {
        assert_eq!(
            normalize_reference(Some(" /tmp/project "), "project_path").unwrap(),
            Some("/tmp/project".to_owned())
        );
        assert_eq!(
            normalize_reference(Some("  "), "project_path").unwrap(),
            None
        );
        assert!(normalize_reference(Some("bad\u{0001}"), "project_path").is_err());
        assert_eq!(
            normalize_search(Some(" task ")).unwrap(),
            Some("task".to_owned())
        );
        assert!(normalize_search(Some(&"x".repeat(TASK_SEARCH_MAX_CHARS + 1))).is_err());
        assert!(normalize_search(Some("bad\n")).is_err());
    }

    #[test]
    fn canonical_origin_validation_and_matching() {
        assert_eq!(
            normalize_origin("HTTPS://Example.TEST:443").unwrap(),
            "https://example.test"
        );
        assert_eq!(
            normalize_origin("http://localhost:5173").unwrap(),
            "http://localhost:5173"
        );
        for bad in [
            "",
            "example.test",
            "ftp://example.test",
            "https://example.test/path",
            "https://*.example.test",
            "https://a.test, https://b.test",
            "https://user@example.test",
            "https://example.test?x=1",
            "https://example.test#frag",
            "https://example.test:0",
            "https://example.test:notaport",
        ] {
            assert!(
                normalize_origin(bad).is_err(),
                "expected rejection for {bad:?}"
            );
        }
        let canonical = normalize_origin("https://tasks.example.test").unwrap();
        assert!(origin_header_matches(
            "https://tasks.example.test",
            &canonical
        ));
        assert!(origin_header_matches(
            "https://tasks.example.test:443",
            &canonical
        ));
        assert!(!origin_header_matches("null", &canonical));
        assert!(!origin_header_matches(
            "https://other.example.test",
            &canonical
        ));
        assert!(!origin_header_matches(
            "https://tasks.example.test, https://other.example.test",
            &canonical
        ));
    }
}
