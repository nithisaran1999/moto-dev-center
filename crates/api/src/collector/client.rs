//! Unix domain socket client for the collector protocol.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moto_dev_center_core::{
    AgentMonitoringSnapshot, AiUsageBridgeFile, AiUsageMetadataStatus, ContainerSnapshot,
    DockerMetadataStatus, HostSnapshot, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OpenSpecSnapshot,
    PROTOCOL_VERSION, ProjectDiscoverySnapshot, ProtocolErrorCode, ProtocolMethod, ProtocolRequest,
    ProtocolResponse, ProtocolResult, SystemSnapshot, WorkspaceMetadataStatus,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

/// Errors returned by collector client requests.
#[derive(Debug)]
pub enum CollectorClientError {
    /// Failed to connect to the collector socket.
    Connect(std::io::Error),
    /// Failed during socket I/O.
    Io(std::io::Error),
    /// Request exceeded the configured timeout.
    Timeout,
    /// Response was malformed or did not match the request.
    InvalidResponse(String),
    /// Response exceeded the protocol size limit.
    ResponseTooLarge,
    /// Response used an unsupported protocol version.
    UnsupportedProtocolVersion(u32),
    /// Collector returned a structured protocol error.
    Protocol {
        /// Stable error code returned by the collector.
        code: ProtocolErrorCode,
        /// Error message returned by the collector.
        message: String,
    },
}

impl fmt::Display for CollectorClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(error) => write!(f, "collector connection failed: {error}"),
            Self::Io(error) => write!(f, "collector I/O error: {error}"),
            Self::Timeout => f.write_str("collector request timed out"),
            Self::InvalidResponse(message) => write!(f, "invalid collector response: {message}"),
            Self::ResponseTooLarge => f.write_str("collector response exceeded size limit"),
            Self::UnsupportedProtocolVersion(version) => {
                write!(
                    f,
                    "collector returned unsupported protocol version {version}"
                )
            }
            Self::Protocol { code, message } => {
                write!(
                    f,
                    "collector protocol error {}: {message}",
                    error_code_label(*code)
                )
            }
        }
    }
}

impl std::error::Error for CollectorClientError {}

/// Workspace domain fetch result including additive publisher/bridge status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceDomainResponse<T> {
    /// Domain snapshot when available.
    pub snapshot: Option<T>,
    /// Additive workspace publisher/bridge status.
    pub workspace_metadata: Option<WorkspaceMetadataStatus>,
}

/// AI usage fetch result including dedicated bridge metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct AiUsageDomainResponse {
    /// Published dedicated usage snapshot when available.
    pub snapshot: Option<AiUsageBridgeFile>,
    /// Additive AI usage metadata status.
    pub ai_usage_metadata: Option<AiUsageMetadataStatus>,
}

/// Container fetch result including additive Docker metadata bridge status.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerDomainResponse {
    /// Container snapshot when available.
    pub snapshot: Option<ContainerSnapshot>,
    /// Additive Docker metadata source/freshness status.
    pub docker_metadata: Option<DockerMetadataStatus>,
}

/// Client that requests host snapshots from the collector over a Unix socket.
#[derive(Clone)]
pub struct CollectorClient {
    socket_path: PathBuf,
    request_timeout: Duration,
    next_request_id: Arc<AtomicU64>,
}

impl CollectorClient {
    /// Build a client for the configured socket path and request timeout.
    #[must_use]
    pub fn new(socket_path: impl Into<PathBuf>, request_timeout: Duration) -> Self {
        Self {
            socket_path: socket_path.into(),
            request_timeout,
            next_request_id: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Return the configured socket path.
    #[must_use]
    pub fn socket_path(&self) -> &std::path::Path {
        &self.socket_path
    }

    /// Fetch one host snapshot using protocol version 1.
    pub async fn fetch_snapshot(&self) -> Result<HostSnapshot, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_snapshot_inner()).await {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch one project discovery snapshot using protocol version 1.
    pub async fn fetch_projects(&self) -> Result<ProjectDiscoverySnapshot, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_projects_inner()).await {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch one agent monitoring snapshot using protocol version 1.
    pub async fn fetch_agents(&self) -> Result<AgentMonitoringSnapshot, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_agents_inner()).await {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch one system resource snapshot using protocol version 1.
    pub async fn fetch_system(&self) -> Result<SystemSnapshot, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_system_inner()).await {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch one Docker container snapshot using protocol version 1.
    pub async fn fetch_containers(&self) -> Result<ContainerSnapshot, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_containers_inner()).await {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch one Docker container snapshot with additive bridge metadata status.
    pub async fn fetch_containers_with_status(
        &self,
    ) -> Result<ContainerDomainResponse, CollectorClientError> {
        match tokio::time::timeout(
            self.request_timeout,
            self.fetch_containers_with_status_inner(),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch one OpenSpec progress snapshot using protocol version 1.
    pub async fn fetch_openspec(&self) -> Result<OpenSpecSnapshot, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_openspec_inner()).await {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch projects with additive workspace publisher status.
    pub async fn fetch_projects_with_status(
        &self,
    ) -> Result<WorkspaceDomainResponse<ProjectDiscoverySnapshot>, CollectorClientError> {
        match tokio::time::timeout(
            self.request_timeout,
            self.fetch_projects_with_status_inner(),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch agents with additive workspace publisher status.
    pub async fn fetch_agents_with_status(
        &self,
    ) -> Result<WorkspaceDomainResponse<AgentMonitoringSnapshot>, CollectorClientError> {
        match tokio::time::timeout(self.request_timeout, self.fetch_agents_with_status_inner())
            .await
        {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch OpenSpec with additive workspace publisher status.
    pub async fn fetch_openspec_with_status(
        &self,
    ) -> Result<WorkspaceDomainResponse<OpenSpecSnapshot>, CollectorClientError> {
        match tokio::time::timeout(
            self.request_timeout,
            self.fetch_openspec_with_status_inner(),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    /// Fetch dedicated hybrid AI usage snapshot and metadata.
    pub async fn fetch_ai_usage_with_status(
        &self,
    ) -> Result<AiUsageDomainResponse, CollectorClientError> {
        match tokio::time::timeout(
            self.request_timeout,
            self.fetch_ai_usage_with_status_inner(),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => Err(CollectorClientError::Timeout),
        }
    }

    async fn fetch_snapshot_inner(&self) -> Result<HostSnapshot, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetSnapshot).await?;
        match response.result {
            ProtocolResult::Ok {
                snapshot: Some(snapshot),
                ..
            } => Ok(*snapshot),
            ProtocolResult::Ok { .. } => Err(CollectorClientError::InvalidResponse(
                "protocol response did not include a host snapshot".to_owned(),
            )),
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn fetch_projects_inner(&self) -> Result<ProjectDiscoverySnapshot, CollectorClientError> {
        self.fetch_projects_with_status_inner()
            .await?
            .snapshot
            .ok_or_else(|| {
                CollectorClientError::InvalidResponse(
                    "protocol response did not include a project snapshot".to_owned(),
                )
            })
    }

    async fn fetch_projects_with_status_inner(
        &self,
    ) -> Result<WorkspaceDomainResponse<ProjectDiscoverySnapshot>, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetProjects).await?;
        match response.result {
            ProtocolResult::Ok {
                projects,
                workspace_metadata,
                ..
            } => {
                if projects.is_none() && workspace_metadata.is_none() {
                    return Err(CollectorClientError::InvalidResponse(
                        "protocol response did not include a project snapshot".to_owned(),
                    ));
                }
                Ok(WorkspaceDomainResponse {
                    snapshot: projects.map(|value| *value),
                    workspace_metadata,
                })
            }
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn fetch_agents_inner(&self) -> Result<AgentMonitoringSnapshot, CollectorClientError> {
        self.fetch_agents_with_status_inner()
            .await?
            .snapshot
            .ok_or_else(|| {
                CollectorClientError::InvalidResponse(
                    "protocol response did not include an agent snapshot".to_owned(),
                )
            })
    }

    async fn fetch_agents_with_status_inner(
        &self,
    ) -> Result<WorkspaceDomainResponse<AgentMonitoringSnapshot>, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetAgents).await?;
        match response.result {
            ProtocolResult::Ok {
                agents,
                workspace_metadata,
                ..
            } => {
                if agents.is_none() && workspace_metadata.is_none() {
                    return Err(CollectorClientError::InvalidResponse(
                        "protocol response did not include an agent snapshot".to_owned(),
                    ));
                }
                Ok(WorkspaceDomainResponse {
                    snapshot: agents.map(|value| *value),
                    workspace_metadata,
                })
            }
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn fetch_ai_usage_with_status_inner(
        &self,
    ) -> Result<AiUsageDomainResponse, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetAiUsage).await?;
        match response.result {
            ProtocolResult::Ok {
                ai_usage,
                ai_usage_metadata,
                ..
            } => {
                if ai_usage.is_none() && ai_usage_metadata.is_none() {
                    return Err(CollectorClientError::InvalidResponse(
                        "protocol response did not include AI usage metadata".to_owned(),
                    ));
                }
                Ok(AiUsageDomainResponse {
                    snapshot: ai_usage.map(|value| *value),
                    ai_usage_metadata,
                })
            }
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn fetch_system_inner(&self) -> Result<SystemSnapshot, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetSystem).await?;
        match response.result {
            ProtocolResult::Ok {
                system: Some(system),
                ..
            } => Ok(*system),
            ProtocolResult::Ok { .. } => Err(CollectorClientError::InvalidResponse(
                "protocol response did not include a system snapshot".to_owned(),
            )),
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn fetch_containers_inner(&self) -> Result<ContainerSnapshot, CollectorClientError> {
        self.fetch_containers_with_status_inner()
            .await?
            .snapshot
            .ok_or_else(|| {
                CollectorClientError::InvalidResponse(
                    "protocol response did not include a container snapshot".to_owned(),
                )
            })
    }

    async fn fetch_containers_with_status_inner(
        &self,
    ) -> Result<ContainerDomainResponse, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetContainers).await?;
        match response.result {
            ProtocolResult::Ok {
                containers,
                docker_metadata,
                ..
            } => {
                if containers.is_none() && docker_metadata.is_none() {
                    return Err(CollectorClientError::InvalidResponse(
                        "protocol response did not include a container snapshot".to_owned(),
                    ));
                }
                Ok(ContainerDomainResponse {
                    snapshot: containers.map(|value| *value),
                    docker_metadata,
                })
            }
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn fetch_openspec_inner(&self) -> Result<OpenSpecSnapshot, CollectorClientError> {
        self.fetch_openspec_with_status_inner()
            .await?
            .snapshot
            .ok_or_else(|| {
                CollectorClientError::InvalidResponse(
                    "protocol response did not include an OpenSpec snapshot".to_owned(),
                )
            })
    }

    async fn fetch_openspec_with_status_inner(
        &self,
    ) -> Result<WorkspaceDomainResponse<OpenSpecSnapshot>, CollectorClientError> {
        let response = self.request(ProtocolMethod::GetOpenspec).await?;
        match response.result {
            ProtocolResult::Ok {
                openspec,
                workspace_metadata,
                ..
            } => {
                if openspec.is_none() && workspace_metadata.is_none() {
                    return Err(CollectorClientError::InvalidResponse(
                        "protocol response did not include an OpenSpec snapshot".to_owned(),
                    ));
                }
                Ok(WorkspaceDomainResponse {
                    snapshot: openspec.map(|value| *value),
                    workspace_metadata,
                })
            }
            ProtocolResult::Error { code, message } => {
                Err(CollectorClientError::Protocol { code, message })
            }
        }
    }

    async fn request(
        &self,
        method: ProtocolMethod,
    ) -> Result<ProtocolResponse, CollectorClientError> {
        let request_id = format!(
            "api-{}-{}",
            std::process::id(),
            self.next_request_id.fetch_add(1, Ordering::Relaxed)
        );
        let request = ProtocolRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: request_id.clone(),
            method,
        };
        let mut payload = serde_json::to_vec(&request).map_err(|error| {
            CollectorClientError::InvalidResponse(format!("failed to encode request: {error}"))
        })?;
        if payload.len() > MAX_REQUEST_BYTES {
            return Err(CollectorClientError::InvalidResponse(
                "request exceeded protocol size limit".to_owned(),
            ));
        }
        payload.push(b'\n');

        let mut stream = UnixStream::connect(&self.socket_path)
            .await
            .map_err(CollectorClientError::Connect)?;
        stream
            .write_all(&payload)
            .await
            .map_err(CollectorClientError::Io)?;
        stream.flush().await.map_err(CollectorClientError::Io)?;

        let response_bytes = read_response_line(&mut stream).await?;
        let response: ProtocolResponse = serde_json::from_slice(&response_bytes).map_err(|_| {
            CollectorClientError::InvalidResponse("malformed protocol response JSON".to_owned())
        })?;

        if response.protocol_version != PROTOCOL_VERSION {
            return Err(CollectorClientError::UnsupportedProtocolVersion(
                response.protocol_version,
            ));
        }
        if response.request_id.as_deref() != Some(request_id.as_str()) {
            return Err(CollectorClientError::InvalidResponse(
                "protocol response request_id mismatch".to_owned(),
            ));
        }
        Ok(response)
    }
}

async fn read_response_line(stream: &mut UnixStream) -> Result<Vec<u8>, CollectorClientError> {
    let mut data = Vec::new();
    let mut chunk = [0_u8; 1024];

    loop {
        let remaining = MAX_RESPONSE_BYTES + 1 - data.len();
        if remaining == 0 {
            return Err(CollectorClientError::ResponseTooLarge);
        }
        let max_read = remaining.min(chunk.len());
        let read = stream
            .read(&mut chunk[..max_read])
            .await
            .map_err(CollectorClientError::Io)?;
        if read == 0 {
            if data.is_empty() {
                return Err(CollectorClientError::InvalidResponse(
                    "collector closed connection without a response".to_owned(),
                ));
            }
            return Ok(data);
        }

        for &byte in &chunk[..read] {
            if byte == b'\n' {
                if data.len() > MAX_RESPONSE_BYTES {
                    return Err(CollectorClientError::ResponseTooLarge);
                }
                return Ok(data);
            }
            data.push(byte);
            if data.len() > MAX_RESPONSE_BYTES {
                return Err(CollectorClientError::ResponseTooLarge);
            }
        }
    }
}

fn error_code_label(code: ProtocolErrorCode) -> &'static str {
    match code {
        ProtocolErrorCode::InvalidRequest => "invalid_request",
        ProtocolErrorCode::RequestTooLarge => "request_too_large",
        ProtocolErrorCode::UnsupportedProtocolVersion => "unsupported_protocol_version",
        ProtocolErrorCode::UnsupportedMethod => "unsupported_method",
        ProtocolErrorCode::CollectionFailed => "collection_failed",
        ProtocolErrorCode::InternalError => "internal_error",
    }
}
