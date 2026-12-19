//! Unix domain socket server for the collector protocol.

use std::fmt;
use std::future::Future;
use std::io;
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
use crate::config::{DockerConfig, SystemConfig};
use crate::discovery::ProjectDiscoveryConfig;
use crate::openspec::OpenSpecCollectionConfig;
use crate::protocol::{
    ReadLineError, encode_response, log_response, process_request_with_infrastructure,
    read_bounded_line,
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
}

impl ServerConfig {
    /// Build a server configuration with default timeouts.
    #[must_use]
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
            io_timeout: DEFAULT_IO_TIMEOUT,
            drain_timeout: DEFAULT_DRAIN_TIMEOUT,
            project_discovery: ProjectDiscoveryConfig::default(),
            agent_monitoring: AgentMonitoringConfig::default(),
            openspec_collection: OpenSpecCollectionConfig::default(),
            system_collection: SystemConfig::default(),
            docker_collection: DockerConfig::default(),
        }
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
}

impl CollectorServer {
    /// Bind the configured Unix domain socket.
    pub fn bind(config: ServerConfig) -> Result<Self, ServerError> {
        if let Some(parent) = config.socket_path.parent() {
            if !parent.as_os_str().is_empty() {
                if !parent.exists() {
                    return Err(ServerError::new(format!(
                        "socket parent directory does not exist: {}",
                        parent.display()
                    )));
                }
                if !parent.is_dir() {
                    return Err(ServerError::new(format!(
                        "socket parent path is not a directory: {}",
                        parent.display()
                    )));
                }
            }
        }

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

        let listener = UnixListener::bind(&config.socket_path).map_err(|error| {
            ServerError::new(format!(
                "failed to bind collector socket {}: {error}",
                config.socket_path.display()
            ))
        })?;

        if let Err(error) =
            std::fs::set_permissions(&config.socket_path, std::fs::Permissions::from_mode(0o600))
        {
            let _ = std::fs::remove_file(&config.socket_path);
            return Err(ServerError::new(format!(
                "failed to set socket permissions on {}: {error}",
                config.socket_path.display()
            )));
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

        let guard = SocketGuard {
            path: config.socket_path,
            dev: metadata.dev(),
            ino: metadata.ino(),
        };

        tracing::info!(
            socket = %guard.path.display(),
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

async fn handle_connection(
    mut stream: UnixStream,
    io_timeout: Duration,
    project_discovery: ProjectDiscoveryConfig,
    agent_monitoring: AgentMonitoringConfig,
    openspec_collection: OpenSpecCollectionConfig,
    system_collection: SystemConfig,
    docker_collection: DockerConfig,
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

async fn handle_connection_inner(
    stream: &mut UnixStream,
    project_discovery: &ProjectDiscoveryConfig,
    agent_monitoring: &AgentMonitoringConfig,
    openspec_collection: &OpenSpecCollectionConfig,
    system_collection: &SystemConfig,
    docker_collection: &DockerConfig,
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

    let response = process_request_with_infrastructure(
        &request_bytes,
        project_discovery,
        agent_monitoring,
        openspec_collection,
        system_collection,
        docker_collection,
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
