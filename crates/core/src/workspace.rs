//! Shared contracts for the workspace metadata publisher bridge.

use serde::{Deserialize, Serialize};

use crate::collector::{
    AgentMonitoringSnapshot, OpenSpecSnapshot, ProjectDiscoverySnapshot, SnapshotFreshness,
};

/// Version of the published workspace metadata snapshot schema.
pub const WORKSPACE_METADATA_SCHEMA_VERSION: u32 = 1;
/// Default maximum publisher snapshot file size in bytes.
pub const DEFAULT_WORKSPACE_METADATA_MAX_FILE_BYTES: usize = 262_144;
/// Hard maximum accepted publisher snapshot file size in bytes.
pub const MAX_WORKSPACE_METADATA_MAX_FILE_BYTES: usize = 1_048_576;
/// Default age after which a publisher snapshot is stale, in seconds.
pub const DEFAULT_WORKSPACE_METADATA_STALE_AFTER_SECS: u64 = 30;
/// Default publisher refresh interval in seconds.
pub const DEFAULT_WORKSPACE_PUBLISH_INTERVAL_SECS: u64 = 5;
/// Minimum accepted publisher refresh interval in seconds.
pub const MIN_WORKSPACE_PUBLISH_INTERVAL_SECS: u64 = 1;
/// Maximum accepted publisher refresh interval in seconds.
pub const MAX_WORKSPACE_PUBLISH_INTERVAL_SECS: u64 = 300;

const MAX_PUBLISHER_VERSION_LEN: usize = 128;
const MAX_ERROR_LEN: usize = 256;

/// How workspace metadata was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMetadataSource {
    /// Workspace metadata bridge is not configured.
    Disabled,
    /// Existing direct collector development configuration.
    DirectDevelopment,
    /// Restricted publisher bridge.
    Bridge,
}

/// Identifies one published workspace metadata domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceDomainName {
    /// Git projects and linked worktrees.
    Projects,
    /// OpenSpec change progress.
    Openspec,
    /// Pi agent lifecycle metadata.
    Agents,
}

/// Availability of one publisher domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceDomainStatus {
    /// Domain collected successfully.
    Available,
    /// Domain collected with truncation or skipped items.
    Partial,
    /// Domain collection failed or was not readable.
    Unavailable,
}

/// Per-domain state exposed to API and UI consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceDomainState {
    /// Domain identifier.
    pub domain: WorkspaceDomainName,
    /// Domain status.
    pub status: WorkspaceDomainStatus,
    /// Whether domain results were truncated.
    pub truncated: bool,
    /// Sanitized failure/skip reason when applicable.
    pub error: Option<String>,
}

/// Additive publisher/bridge status attached to workspace responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceMetadataStatus {
    /// Source of workspace metadata.
    pub source: WorkspaceMetadataSource,
    /// Publisher-derived freshness (from publisher collection timestamps).
    pub freshness: SnapshotFreshness,
    /// Publisher publication timestamp in milliseconds since Unix epoch.
    pub published_at_unix_ms: Option<u64>,
    /// Age of the publisher snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Publisher sequence number within a publisher run.
    pub sequence: Option<u64>,
    /// Publisher crate version string.
    pub publisher_version: Option<String>,
    /// Whether any domain is partial or truncated.
    pub partial: bool,
    /// Whether any domain reports truncation.
    pub truncated: bool,
    /// Sanitized bridge/validation error when unavailable.
    pub error: Option<String>,
    /// Per-domain availability states.
    pub domains: Vec<WorkspaceDomainState>,
}

impl WorkspaceMetadataStatus {
    /// Build a disabled status when bridge mode is not configured.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            source: WorkspaceMetadataSource::Disabled,
            freshness: SnapshotFreshness::Unavailable,
            published_at_unix_ms: None,
            snapshot_age_seconds: None,
            sequence: None,
            publisher_version: None,
            partial: false,
            truncated: false,
            error: None,
            domains: Vec::new(),
        }
    }

    /// Build an unavailable bridge status with a sanitized reason.
    #[must_use]
    pub fn bridge_unavailable(error: impl Into<String>) -> Self {
        Self {
            source: WorkspaceMetadataSource::Bridge,
            freshness: SnapshotFreshness::Unavailable,
            published_at_unix_ms: None,
            snapshot_age_seconds: None,
            sequence: None,
            publisher_version: None,
            partial: false,
            truncated: false,
            error: Some(sanitize_reason(error.into())),
            domains: Vec::new(),
        }
    }
}

/// Role/status for a single published domain payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceDomainSnapshot<T> {
    /// Domain collection status.
    pub status: WorkspaceDomainStatus,
    /// Domain snapshot when available or partial.
    pub snapshot: Option<T>,
    /// Sanitized failure reason when unavailable.
    pub error: Option<String>,
    /// Whether domain results were truncated.
    pub truncated: bool,
}

/// Published domain snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceMetadataDomains {
    /// Project and linked-worktree snapshot.
    pub projects: WorkspaceDomainSnapshot<ProjectDiscoverySnapshot>,
    /// OpenSpec progress snapshot.
    pub openspec: WorkspaceDomainSnapshot<OpenSpecSnapshot>,
    /// Pi agent metadata snapshot.
    pub agents: WorkspaceDomainSnapshot<AgentMonitoringSnapshot>,
}

/// Versioned workspace metadata snapshot published over the bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceMetadataFile {
    /// Snapshot schema version.
    pub schema_version: u32,
    /// Publisher binary version.
    pub publisher_version: String,
    /// Monotonic sequence number within a publisher run.
    pub sequence: u64,
    /// Publication timestamp in milliseconds since Unix epoch.
    pub published_at_unix_ms: u64,
    /// Collection timestamp in milliseconds since Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Published domain snapshots and statuses.
    pub domains: WorkspaceMetadataDomains,
}

impl WorkspaceMetadataFile {
    /// Validate schema version, bounds, timestamps, and domain consistency.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != WORKSPACE_METADATA_SCHEMA_VERSION {
            return Err(format!(
                "unsupported workspace metadata schema version {}",
                self.schema_version
            ));
        }
        if self.publisher_version.trim().is_empty()
            || self.publisher_version.len() > MAX_PUBLISHER_VERSION_LEN
            || self
                .publisher_version
                .chars()
                .any(|character| character.is_control())
        {
            return Err("invalid publisher_version".to_owned());
        }
        if self.sequence == 0 {
            return Err("sequence must be greater than zero".to_owned());
        }
        if self.published_at_unix_ms == 0 || self.collected_at_unix_ms == 0 {
            return Err("timestamps must be greater than zero".to_owned());
        }
        validate_domain("projects", &self.domains.projects)?;
        if let Some(snapshot) = &self.domains.projects.snapshot {
            validate_project_lifecycle(snapshot)?;
        }
        validate_domain("openspec", &self.domains.openspec)?;
        validate_domain("agents", &self.domains.agents)?;
        Ok(())
    }
}

fn validate_project_lifecycle(
    snapshot: &crate::collector::ProjectDiscoverySnapshot,
) -> Result<(), String> {
    for project in &snapshot.projects {
        for worktree in &project.worktrees {
            if let Some(lifecycle) = &worktree.lifecycle {
                lifecycle.validate()?;
            }
        }
    }
    Ok(())
}

fn validate_domain<T>(name: &str, domain: &WorkspaceDomainSnapshot<T>) -> Result<(), String> {
    if let Some(error) = &domain.error {
        if error.trim().is_empty()
            || error.len() > MAX_ERROR_LEN
            || error.chars().any(|character| character.is_control())
        {
            return Err(format!("invalid {name} domain error"));
        }
    }
    match domain.status {
        WorkspaceDomainStatus::Available => {
            if domain.snapshot.is_none() || domain.truncated || domain.error.is_some() {
                return Err(format!("invalid available {name} domain"));
            }
        }
        WorkspaceDomainStatus::Partial => {
            if domain.snapshot.is_none() {
                return Err(format!("partial {name} domain requires a snapshot"));
            }
        }
        WorkspaceDomainStatus::Unavailable => {
            if domain.snapshot.is_some() || domain.error.is_none() {
                return Err(format!("invalid unavailable {name} domain"));
            }
        }
    }
    Ok(())
}

/// Preserve only a short sanitized reason string.
#[must_use]
pub fn sanitize_reason(reason: String) -> String {
    let sanitized: String = reason
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed = sanitized.trim();
    if trimmed.is_empty() {
        "workspace metadata unavailable".to_owned()
    } else if trimmed.len() <= MAX_ERROR_LEN {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(MAX_ERROR_LEN).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collector::{
        AgentMonitoringSnapshot, CollectionEnvironment, OpenSpecSnapshot, ProjectDiscoverySnapshot,
    };

    fn sample_file() -> WorkspaceMetadataFile {
        let ts = 1_000;
        WorkspaceMetadataFile {
            schema_version: WORKSPACE_METADATA_SCHEMA_VERSION,
            publisher_version: "0.1.0".to_owned(),
            sequence: 1,
            published_at_unix_ms: ts,
            collected_at_unix_ms: ts,
            domains: WorkspaceMetadataDomains {
                projects: WorkspaceDomainSnapshot {
                    status: WorkspaceDomainStatus::Available,
                    snapshot: Some(ProjectDiscoverySnapshot {
                        collected_at_unix_ms: ts,
                        environment: CollectionEnvironment::Host,
                        projects: Vec::new(),
                        truncated: false,
                    }),
                    error: None,
                    truncated: false,
                },
                openspec: WorkspaceDomainSnapshot {
                    status: WorkspaceDomainStatus::Partial,
                    snapshot: Some(OpenSpecSnapshot {
                        collected_at_unix_ms: ts,
                        environment: CollectionEnvironment::Host,
                        changes: Vec::new(),
                        truncated: true,
                    }),
                    error: None,
                    truncated: true,
                },
                agents: WorkspaceDomainSnapshot {
                    status: WorkspaceDomainStatus::Unavailable,
                    snapshot: None,
                    error: Some("Pi bridge disabled".to_owned()),
                    truncated: false,
                },
            },
        }
    }

    #[test]
    fn validates_schema_version_domains_and_unknown_fields() {
        let file = sample_file();
        assert!(file.validate().is_ok());
        let mut wrong_version = file.clone();
        wrong_version.schema_version = 2;
        assert!(wrong_version.validate().is_err());
        let mut bad_partial = file.clone();
        bad_partial.domains.openspec.snapshot = None;
        assert!(bad_partial.validate().is_err());
        let mut bad_unavailable = file.clone();
        bad_unavailable.domains.agents.snapshot = Some(AgentMonitoringSnapshot {
            collected_at_unix_ms: 1,
            environment: CollectionEnvironment::Host,
            stale_after_seconds: 30,
            retention_seconds: 3600,
            integrations: Vec::new(),
            agents: Vec::new(),
            truncated: false,
        });
        assert!(bad_unavailable.validate().is_err());
        let mut json = serde_json::to_value(&file).unwrap();
        json["unknown_field"] = serde_json::json!(true);
        assert!(serde_json::from_value::<WorkspaceMetadataFile>(json).is_err());
    }

    #[test]
    fn serializes_status_variants_and_sanitizes_reason() {
        let disabled = WorkspaceMetadataStatus::disabled();
        let value = serde_json::to_value(&disabled).unwrap();
        assert_eq!(value["source"], "disabled");
        assert_eq!(value["freshness"], "unavailable");
        let unavailable = WorkspaceMetadataStatus::bridge_unavailable("bad\nreason");
        let value = serde_json::to_value(&unavailable).unwrap();
        assert_eq!(value["source"], "bridge");
        assert_eq!(value["freshness"], "unavailable");
        assert_eq!(value["error"], "bad reason");
        assert!(sanitize_reason("x".repeat(300)).len() <= 256);
    }
}
