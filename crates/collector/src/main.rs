use moto_dev_center_collector::{
    AgentMonitoringConfig, CollectorServer, Config, OpenSpecCollectionConfig,
    ProjectDiscoveryConfig, ServerConfig, init_tracing, server::ServerError,
};

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to listen for SIGTERM");
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received Ctrl+C, shutting down"),
        () = terminate => tracing::info!("received SIGTERM, shutting down"),
    }
}

#[tokio::main]
async fn main() {
    init_tracing();

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(%error, "collector configuration error");
            std::process::exit(2);
        }
    };

    let socket_path = config.socket_path().to_path_buf();
    tracing::info!(
        socket = %socket_path.display(),
        service = "moto-dev-center-collector",
        version = moto_dev_center_core::SERVICE_VERSION,
        "starting Moto Dev Center collector"
    );

    let discovery_config = ProjectDiscoveryConfig::new(
        config.project_roots.clone(),
        config.gitlab_hosts.clone(),
        config.discovery_limits.clone(),
    );
    let agent_monitoring = AgentMonitoringConfig::new(
        config.agent_status_dir.clone(),
        config.agent_stale_after,
        config.agent_retention,
        config.agent_max_records,
        config.agent_max_file_bytes,
        config.agent_timeout,
    );
    let openspec_collection = OpenSpecCollectionConfig::new(
        config.openspec_max_changes,
        config.openspec_max_file_bytes,
        config.openspec_timeout,
    );
    let server_config = ServerConfig::new(socket_path)
        .with_project_discovery(discovery_config)
        .with_agent_monitoring(agent_monitoring)
        .with_openspec_collection(openspec_collection)
        .with_system_collection(config.system.clone())
        .with_docker_collection(config.docker.clone());
    let server = match CollectorServer::bind(server_config) {
        Ok(server) => server,
        Err(error) => {
            tracing::error!(%error, "collector startup error");
            std::process::exit(1);
        }
    };

    if let Err(error) = server.run(shutdown_signal()).await {
        report_server_error(error);
        std::process::exit(1);
    }
}

fn report_server_error(error: ServerError) {
    tracing::error!(%error, "collector server error");
}
