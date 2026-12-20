//! Unix domain socket server for the collector protocol.

use std::ffi::CString;
use std::fmt;
use std::future::Future;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use moto_dev_center_core::{
    MAX_REQUEST_BYTES, ProtocolErrorCode, ProtocolResponse, ProtocolResult,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::agents::AgentMonitoringConfig;
use crate::config::{
    AiUsageMetadataConfig, DEFAULT_SOCKET_MODE, DockerConfig, PRODUCTION_SOCKET_DIR_MODE,
    PRODUCTION_SOCKET_MODE, SocketAccessConfig, SystemConfig, WorkspaceMetadataConfig,
};
use crate::discovery::ProjectDiscoveryConfig;
use crate::openspec::OpenSpecCollectionConfig;
use crate::protocol::{
    ReadLineError, encode_response, log_response,
    process_request_with_infrastructure_workspace_and_ai_usage, read_bounded_line,
};

/// Default per-connection I/O timeout.
pub const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(2);
/// Default bounded drain timeout for shutdown.
pub const DEFAULT_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// Collector server configuration, including test-injectable timeouts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// Unix domain socket path to bind.
    pub socket_path: PathBuf,
    /// Restricted socket access settings.
    pub socket_access: SocketAccessConfig,
    /// Timeout applied to each connection's request/response exchange.
    pub io_timeout: Duration,
    /// Maximum time to wait for in-flight connections during shutdown.
    pub drain_timeout: Duration,
    /// Project discovery configuration applied to project requests.
    pub project_discovery: ProjectDiscoveryConfig,
    /// Agent monitoring configuration applied to agent requests.
    pub agent_monitoring: AgentMonitoringConfig,
    /// OpenSpec collection configuration applied to OpenSpec requests.
    pub openspec_collection: OpenSpecCollectionConfig,
    /// System resource collection configuration.
    pub system_collection: SystemConfig,
    /// Docker inventory collection configuration.
    pub docker_collection: DockerConfig,
    /// Workspace metadata bridge configuration.
    pub workspace_metadata: WorkspaceMetadataConfig,
    /// Dedicated AI usage metadata bridge configuration.
    pub ai_usage_metadata: AiUsageMetadataConfig,
}

impl ServerConfig {
    /// Build a server configuration with default timeouts.
    #[must_use]
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
            socket_access: SocketAccessConfig::default(),
            io_timeout: DEFAULT_IO_TIMEOUT,
            drain_timeout: DEFAULT_DRAIN_TIMEOUT,
            project_discovery: ProjectDiscoveryConfig::default(),
            agent_monitoring: AgentMonitoringConfig::default(),
            openspec_collection: OpenSpecCollectionConfig::default(),
            system_collection: SystemConfig::default(),
            docker_collection: DockerConfig::default(),
            workspace_metadata: WorkspaceMetadataConfig::default(),
            ai_usage_metadata: AiUsageMetadataConfig::default(),
        }
    }

    /// Override restricted production socket access settings.
    #[must_use]
    pub fn with_socket_access(mut self, socket_access: SocketAccessConfig) -> Self {
        self.socket_access = socket_access;
        self
    }

    /// Override the per-connection I/O timeout.
    #[must_use]
    pub fn with_io_timeout(mut self, io_timeout: Duration) -> Self {
        self.io_timeout = io_timeout;
        self
    }

    /// Override the shutdown drain timeout.
    #[must_use]
    pub fn with_drain_timeout(mut self, drain_timeout: Duration) -> Self {
        self.drain_timeout = drain_timeout;
        self
    }

    /// Configure project discovery roots, GitLab hosts, and bounds.
    #[must_use]
    pub fn with_project_discovery(mut self, project_discovery: ProjectDiscoveryConfig) -> Self {
        self.project_discovery = project_discovery;
        self
    }

    /// Configure agent monitoring bridge directory and bounds.
    #[must_use]
    pub fn with_agent_monitoring(mut self, agent_monitoring: AgentMonitoringConfig) -> Self {
        self.agent_monitoring = agent_monitoring;
        self
    }

    /// Configure Docker inventory collection.
    #[must_use]
    pub fn with_docker_collection(mut self, docker_collection: DockerConfig) -> Self {
        self.docker_collection = docker_collection;
        self
    }

    /// Configure system resource collection.
    #[must_use]
    pub fn with_system_collection(mut self, system_collection: SystemConfig) -> Self {
        self.system_collection = system_collection;
        self
    }

    /// Configure bounded OpenSpec collection.
    #[must_use]
    pub fn with_openspec_collection(
        mut self,
        openspec_collection: OpenSpecCollectionConfig,
    ) -> Self {
        self.openspec_collection = openspec_collection;
        self
    }

    /// Configure workspace metadata bridge collection.
    #[must_use]
    pub fn with_workspace_metadata(mut self, workspace_metadata: WorkspaceMetadataConfig) -> Self {
        self.workspace_metadata = workspace_metadata;
        self
    }

    /// Configure dedicated AI usage metadata bridge collection.
    #[must_use]
    pub fn with_ai_usage_metadata(mut self, ai_usage_metadata: AiUsageMetadataConfig) -> Self {
        self.ai_usage_metadata = ai_usage_metadata;
        self
    }
}

/// Error returned while binding or serving the collector socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerError {
    message: String,
}

impl ServerError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ServerError {}

/// Owns a bound socket path and removes it only when it is still the same socket.
#[derive(Debug)]
struct SocketGuard {
    path: PathBuf,
    dev: u64,
    ino: u64,
}

impl SocketGuard {
    fn cleanup(&self) {
        let Ok(metadata) = std::fs::symlink_metadata(&self.path) else {
            return;
        };
        if metadata.file_type().is_socket()
            && metadata.dev() == self.dev
            && metadata.ino() == self.ino
        {
            if let Err(error) = std::fs::remove_file(&self.path) {
                tracing::warn!(
                    socket = %self.path.display(),
                    %error,
                    "failed to remove collector socket"
                );
            }
        }
    }
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn effective_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions.
    unsafe { libc::geteuid() }
}

fn process_has_group(gid: u32) -> bool {
    // SAFETY: `getegid` has no preconditions.
    if unsafe { libc::getegid() } == gid {
        return true;
    }
    // SAFETY: querying the required supplementary group count is safe.
    let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    if count <= 0 {
        return false;
    }
    let mut groups = vec![0 as libc::gid_t; count as usize];
    // SAFETY: the vector buffer has capacity for `count` gid entries.
    let filled = unsafe { libc::getgroups(count, groups.as_mut_ptr()) };
    filled > 0 && groups[..filled as usize].contains(&gid)
}

fn validate_socket_parent(
    socket_path: &Path,
    access: &SocketAccessConfig,
) -> Result<(), ServerError> {
    let Some(parent) = socket_path.parent() else {
        if access.is_production_group_mode() {
            return Err(ServerError::new(
                "production socket path must have a parent directory",
            ));
        }
        return Ok(());
    };
    if parent.as_os_str().is_empty() {
        if access.is_production_group_mode() {
            return Err(ServerError::new(
                "production socket path must be absolute with a parent directory",
            ));
        }
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(parent).map_err(|_| {
        ServerError::new(format!(
            "socket parent directory does not exist: {}",
            parent.display()
        ))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(ServerError::new(format!(
            "socket parent path is not a real directory: {}",
            parent.display()
        )));
    }
    if !access.is_production_group_mode() {
        return Ok(());
    }
    let Some(group_gid) = access.group_gid else {
        return Ok(());
    };
    let mode = metadata.permissions().mode() & 0o7777;
    if mode != PRODUCTION_SOCKET_DIR_MODE {
        return Err(ServerError::new(format!(
            "production socket parent {} must have mode 0750, found {mode:04o}",
            parent.display()
        )));
    }
    if metadata.uid() != effective_uid() {
        return Err(ServerError::new(format!(
            "production socket parent {} must be owned by the collector service user",
            parent.display()
        )));
    }
    if metadata.gid() != group_gid {
        return Err(ServerError::new(format!(
            "production socket parent {} must belong to configured restricted group {group_gid}",
            parent.display()
        )));
    }
    Ok(())
}

fn validate_process_group_membership(access: &SocketAccessConfig) -> Result<(), ServerError> {
    if let Some(group_gid) = access.group_gid {
        if !process_has_group(group_gid) {
            return Err(ServerError::new(format!(
                "collector service user is not a member of configured socket group {group_gid}"
            )));
        }
    }
    Ok(())
}

fn apply_socket_permissions(
    socket_path: &Path,
    access: &SocketAccessConfig,
) -> Result<(), ServerError> {
    if let Some(group_gid) = access.group_gid {
        let path = CString::new(socket_path.as_os_str().as_bytes()).map_err(|_| {
            ServerError::new(format!(
                "socket path contains NUL: {}",
                socket_path.display()
            ))
        })?;
        // SAFETY: `path` is NUL-terminated and `chown` only updates ownership.
        let result = unsafe { libc::chown(path.as_ptr(), libc::uid_t::MAX, group_gid) };
        if result != 0 {
            return Err(ServerError::new(format!(
                "failed to set socket group on {}: {}",
                socket_path.display(),
                io::Error::last_os_error()
            )));
        }
    }
    let expected_mode = if access.is_production_group_mode() {
        PRODUCTION_SOCKET_MODE
    } else {
        DEFAULT_SOCKET_MODE
    };
    std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(expected_mode)).map_err(
        |error| {
            ServerError::new(format!(
                "failed to set socket permissions on {}: {error}",
                socket_path.display()
            ))
        },
    )
}

/// Bound collector server ready to accept connections.
pub struct CollectorServer {
    listener: UnixListener,
    guard: SocketGuard,
    io_timeout: Duration,
    drain_timeout: Duration,
    project_discovery: ProjectDiscoveryConfig,
    agent_monitoring: AgentMonitoringConfig,
    openspec_collection: OpenSpecCollectionConfig,
    system_collection: SystemConfig,
    docker_collection: DockerConfig,
    workspace_metadata: WorkspaceMetadataConfig,
    ai_usage_metadata: AiUsageMetadataConfig,
}

impl CollectorServer {
    /// Bind the configured Unix domain socket.
    pub fn bind(config: ServerConfig) -> Result<Self, ServerError> {
        validate_socket_parent(&config.socket_path, &config.socket_access)?;
        validate_process_group_membership(&config.socket_access)?;

        match std::fs::symlink_metadata(&config.socket_path) {
            Ok(metadata) => {
                if metadata.file_type().is_socket() {
                    std::fs::remove_file(&config.socket_path).map_err(|error| {
                        ServerError::new(format!(
                            "failed to remove stale socket {}: {error}",
                            config.socket_path.display()
                        ))
                    })?;
                } else {
                    return Err(ServerError::new(format!(
                        "refusing to overwrite non-socket path {}",
                        config.socket_path.display()
                    )));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(ServerError::new(format!(
                    "failed to inspect socket path {}: {error}",
                    config.socket_path.display()
                )));
            }
        }

        // The production unit sets UMask=0077 and the runtime directory is
        // 0750, so the socket has no group/world access before permissions are
        // applied below. Group access is granted only after ownership/checks.
        let listener = UnixListener::bind(&config.socket_path).map_err(|error| {
            ServerError::new(format!(
                "failed to bind collector socket {}: {error}",
                config.socket_path.display()
            ))
        })?;

        if let Err(error) = apply_socket_permissions(&config.socket_path, &config.socket_access) {
            let _ = std::fs::remove_file(&config.socket_path);
            return Err(error);
        }

        let metadata = match std::fs::symlink_metadata(&config.socket_path) {
            Ok(metadata) => metadata,
            Err(error) => {
                let _ = std::fs::remove_file(&config.socket_path);
                return Err(ServerError::new(format!(
                    "failed to inspect bound socket {}: {error}",
                    config.socket_path.display()
                )));
            }
        };
        let expected_mode = if config.socket_access.is_production_group_mode() {
            PRODUCTION_SOCKET_MODE
        } else {
            DEFAULT_SOCKET_MODE
        };
        if metadata.permissions().mode() & 0o7777 != expected_mode
            || (config.socket_access.is_production_group_mode()
                && Some(metadata.gid()) != config.socket_access.group_gid)
        {
            let _ = std::fs::remove_file(&config.socket_path);
            return Err(ServerError::new(format!(
                "bound socket {} did not match restricted permissions",
                config.socket_path.display()
            )));
        }

        let guard = SocketGuard {
            path: config.socket_path,
            dev: metadata.dev(),
            ino: metadata.ino(),
        };

        tracing::info!(
            socket = %guard.path.display(),
            mode = format!("{:04o}", metadata.permissions().mode() & 0o7777),
            group_gid = ?config.socket_access.group_gid,
            io_timeout_ms = config.io_timeout.as_millis() as u64,
            drain_timeout_ms = config.drain_timeout.as_millis() as u64,
            "collector bound Unix domain socket"
        );

        Ok(Self {
            listener,
            guard,
            io_timeout: config.io_timeout,
            drain_timeout: config.drain_timeout,
            project_discovery: config.project_discovery.clone(),
            agent_monitoring: config.agent_monitoring.clone(),
            openspec_collection: config.openspec_collection.clone(),
            system_collection: config.system_collection.clone(),
            docker_collection: config.docker_collection.clone(),
            workspace_metadata: config.workspace_metadata.clone(),
            ai_usage_metadata: config.ai_usage_metadata.clone(),
        })
    }

    /// Return the bound socket path.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.guard.path
    }

    /// Serve until the provided shutdown future resolves.
    pub async fn run<F>(self, shutdown: F) -> Result<(), ServerError>
    where
        F: Future<Output = ()>,
    {
        let Self {
            listener,
            guard,
            io_timeout,
            drain_timeout,
            project_discovery,
            agent_monitoring,
            openspec_collection,
            system_collection,
            docker_collection,
            workspace_metadata,
            ai_usage_metadata,
        } = self;
        let mut tasks = JoinSet::new();
        let mut shutdown = std::pin::pin!(shutdown);

        loop {
            tokio::select! {
                () = &mut shutdown => {
                    tracing::info!("collector shutdown requested");
                    break;
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, _peer)) => {
                            tasks.spawn(handle_connection(
                                stream,
                                io_timeout,
                                project_discovery.clone(),
                                agent_monitoring.clone(),
                                openspec_collection.clone(),
                                system_collection.clone(),
                                docker_collection.clone(),
                                workspace_metadata.clone(),
                                ai_usage_metadata.clone(),
                            ));
                        }
                        Err(error) => {
                            tracing::warn!(%error, "failed to accept collector connection");
                        }
                    }
                }
                Some(joined) = tasks.join_next(), if !tasks.is_empty() => {
                    if let Err(error) = joined {
                        if error.is_panic() {
                            tracing::error!("collector connection task panicked");
                        }
                    }
                }
            }
        }

        drop(listener);

        let drained = timeout(drain_timeout, async {
            while let Some(joined) = tasks.join_next().await {
                if let Err(error) = joined {
                    if error.is_panic() {
                        tracing::error!("collector connection task panicked");
                    }
                }
            }
        })
        .await;

        if drained.is_err() {
            tracing::warn!("collector connection drain timed out; aborting remaining tasks");
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        }

        guard.cleanup();
        tracing::info!(socket = %guard.path.display(), "collector stopped");

        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_connection(
    mut stream: UnixStream,
    io_timeout: Duration,
    project_discovery: ProjectDiscoveryConfig,
    agent_monitoring: AgentMonitoringConfig,
    openspec_collection: OpenSpecCollectionConfig,
    system_collection: SystemConfig,
    docker_collection: DockerConfig,
    workspace_metadata: WorkspaceMetadataConfig,
    ai_usage_metadata: AiUsageMetadataConfig,
) {
    match timeout(
        io_timeout,
        handle_connection_inner(
            &mut stream,
            &project_discovery,
            &agent_monitoring,
            &openspec_collection,
            &system_collection,
            &docker_collection,
            &workspace_metadata,
            &ai_usage_metadata,
        ),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            tracing::warn!(%error, "collector connection error");
        }
        Err(_) => {
            tracing::warn!(
                timeout_ms = io_timeout.as_millis() as u64,
                "collector connection timed out"
            );
        }
    }
}

#[derive(Debug)]
enum ConnectionError {
    Io(io::Error),
    Encode(serde_json::Error),
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Encode(error) => write!(f, "response encoding error: {error}"),
        }
    }
}

impl std::error::Error for ConnectionError {}

#[allow(clippy::too_many_arguments)]
async fn handle_connection_inner(
    stream: &mut UnixStream,
    project_discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
    system_collection: &SystemConfig,
    docker_collection: &DockerConfig,
    workspace_metadata: &WorkspaceMetadataConfig,
    ai_usage_metadata: &AiUsageMetadataConfig,
) -> Result<(), ConnectionError> {
    let request_bytes = match read_bounded_line(stream, MAX_REQUEST_BYTES).await {
        Ok(bytes) => bytes,
        Err(ReadLineError::TooLarge) => {
            let response = ProtocolResponse::error(
                None,
                ProtocolErrorCode::RequestTooLarge,
                format!("request exceeds {MAX_REQUEST_BYTES} bytes"),
            );
            log_response(&response);
            let result = write_response(stream, &response).await;
            drain_oversized_tail(stream).await;
            return result;
        }
        Err(ReadLineError::Empty) => {
            tracing::debug!("collector client disconnected before sending a request");
            return Ok(());
        }
        Err(ReadLineError::Io(error)) => return Err(ConnectionError::Io(error)),
    };

    let response = process_request_with_infrastructure_workspace_and_ai_usage(
        &request_bytes,
        project_discovery,
        agent_monitoring,
        openspec_collection,
        system_collection,
        docker_collection,
        workspace_metadata,
        ai_usage_metadata,
    )
    .await;
    log_response(&response);
    write_response(stream, &response).await
}

async fn drain_oversized_tail(stream: &mut UnixStream) {
    let _ = timeout(Duration::from_millis(50), async {
        let mut buffer = [0_u8; 256];
        let mut drained = 0_usize;
        while drained <= MAX_REQUEST_BYTES {
            let Ok(read) = stream.read(&mut buffer).await else {
                break;
            };
            if read == 0 {
                break;
            }
            drained += read;
            if buffer[..read].contains(&b'\n') {
                break;
            }
        }
    })
    .await;
}

async fn write_response(
    stream: &mut UnixStream,
    response: &ProtocolResponse,
) -> Result<(), ConnectionError> {
    let bytes = encode_response(response).map_err(ConnectionError::Encode)?;
    stream
        .write_all(&bytes)
        .await
        .map_err(ConnectionError::Io)?;
    stream.write_all(b"\n").await.map_err(ConnectionError::Io)?;
    stream.flush().await.map_err(ConnectionError::Io)?;
    Ok(())
}

/// Return whether a response indicates success, used by tests and logs.
#[must_use]
pub fn response_succeeded(response: &ProtocolResponse) -> bool {
    matches!(response.result, ProtocolResult::Ok { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_socket(label: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "moto-c-{}-{}-{}.sock",
            std::process::id(),
            id,
            label
        ))
    }

    struct RemoveOnDrop(PathBuf);

    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[tokio::test]
    async fn binds_with_user_only_permissions_and_cleans_up_on_drop() {
        let path = temp_socket("perm");
        let _cleanup = RemoveOnDrop(path.clone());
        let server = CollectorServer::bind(ServerConfig::new(&path)).expect("binds");
        assert_eq!(server.socket_path(), path.as_path());
        let mode = std::fs::symlink_metadata(&path)
            .expect("socket metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        drop(server);
        assert!(!path.exists());
    }

    fn current_gid() -> u32 {
        // SAFETY: `getegid` has no preconditions.
        unsafe { libc::getegid() }
    }

    fn production_dir(label: &str) -> (PathBuf, RemoveOnDrop) {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("moto-c-prod-{}-{}-{label}", std::process::id(), id));
        std::fs::create_dir(&dir).expect("prod dir creates");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750))
            .expect("prod dir mode");
        let cleanup_path = dir.clone();
        let cleanup = RemoveOnDrop(cleanup_path);
        (dir, cleanup)
    }

    #[tokio::test]
    async fn production_group_socket_uses_restricted_mode_and_directory() {
        let (dir, cleanup) = production_dir("secure");
        let path = dir.join("collector.sock");
        let mut config = ServerConfig::new(&path);
        config.socket_access = crate::config::SocketAccessConfig {
            group_gid: Some(current_gid()),
            mode: 0o660,
        };
        let server = CollectorServer::bind(config).expect("production socket binds");
        let metadata = std::fs::symlink_metadata(&path).expect("socket metadata");
        assert!(metadata.file_type().is_socket());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o660);
        assert_eq!(metadata.gid(), current_gid());
        drop(server);
        assert!(!path.exists());
        drop(cleanup);
        let _ = std::fs::remove_dir(&dir);
    }

    #[tokio::test]
    async fn production_group_socket_rejects_insecure_parent_and_non_member_group() {
        let (dir, _cleanup) = production_dir("insecure");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = dir.join("collector.sock");
        let mut config = ServerConfig::new(&path);
        config.socket_access = crate::config::SocketAccessConfig {
            group_gid: Some(current_gid()),
            mode: 0o660,
        };
        let error = CollectorServer::bind(config)
            .err()
            .expect("insecure parent mode is rejected");
        assert!(error.to_string().contains("0750"));
        assert!(!path.exists());

        let (secure_dir, _cleanup2) = production_dir("group");
        let path = secure_dir.join("collector.sock");
        let mut config = ServerConfig::new(&path);
        config.socket_access = crate::config::SocketAccessConfig {
            group_gid: Some(4_000_000_000),
            mode: 0o660,
        };
        let error = CollectorServer::bind(config)
            .err()
            .expect("group-mismatched parent is rejected");
        assert!(error.to_string().contains("must belong"));
        assert!(!path.exists());

        let membership_error =
            validate_process_group_membership(&crate::config::SocketAccessConfig {
                group_gid: Some(4_000_000_000),
                mode: 0o660,
            })
            .expect_err("non-member group is rejected");
        assert!(membership_error.to_string().contains("not a member"));
    }

    #[tokio::test]
    async fn production_group_socket_rejects_symlinked_parent() {
        let (dir, _cleanup) = production_dir("real");
        let link_parent = std::env::temp_dir().join(format!(
            "moto-c-link-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::os::unix::fs::symlink(&dir, &link_parent).expect("symlink creates");
        let path = link_parent.join("collector.sock");
        let mut config = ServerConfig::new(&path);
        config.socket_access = crate::config::SocketAccessConfig {
            group_gid: Some(current_gid()),
            mode: 0o660,
        };
        let error = CollectorServer::bind(config)
            .err()
            .expect("symlinked parent is rejected");
        assert!(error.to_string().contains("real directory"));
        let _ = std::fs::remove_file(&link_parent);
    }

    #[tokio::test]
    async fn binds_with_default_timeouts() {
        let config = ServerConfig::new("/tmp/example.sock");
        assert_eq!(config.io_timeout, DEFAULT_IO_TIMEOUT);
        assert_eq!(config.drain_timeout, DEFAULT_DRAIN_TIMEOUT);
    }

    #[tokio::test]
    async fn refuses_to_overwrite_non_socket_file() {
        let path = temp_socket("file");
        std::fs::write(&path, b"do not delete").expect("write regular file");
        let _cleanup = RemoveOnDrop(path.clone());

        let error = CollectorServer::bind(ServerConfig::new(&path))
            .err()
            .expect("regular file must not be removed");
        assert!(error.to_string().contains("non-socket"));
        assert_eq!(
            std::fs::read(&path).expect("file remains"),
            b"do not delete"
        );
    }

    #[tokio::test]
    async fn replaces_stale_socket() {
        let path = temp_socket("stale");
        let _cleanup = RemoveOnDrop(path.clone());
        {
            let _stale = std::os::unix::net::UnixListener::bind(&path).expect("stale socket binds");
        }
        assert!(path.exists());
        let server =
            CollectorServer::bind(ServerConfig::new(&path)).expect("stale socket replaced");
        assert_eq!(server.socket_path(), path.as_path());
    }

    #[tokio::test]
    async fn rejects_missing_parent_directory() {
        let path = PathBuf::from("/tmp/moto-missing-parent-dir-for-collector/socket.sock");
        let error = CollectorServer::bind(ServerConfig::new(path))
            .err()
            .expect("missing parent fails");
        assert!(error.to_string().contains("parent directory"));
    }
}
