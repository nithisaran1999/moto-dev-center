use moto_dev_center_collector::{
    AgentMonitoringConfig, CollectorServer, Config, OpenSpecCollectionConfig,
    ProjectDiscoveryConfig, ServerConfig, init_tracing, server::ServerError,
};

fn version_requested(args: &[String]) -> bool {
    matches!(args, [flag] if flag == "--version" || flag == "-V")
}

fn version_line() -> String {
    format!(
        "{} {} (collector)",
        moto_dev_center_core::SERVICE_NAME,
        moto_dev_center_core::SERVICE_VERSION
    )
}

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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if version_requested(&args) {
        println!("{}", version_line());
        return;
    }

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
    )
    .with_integration_branches(config.integration_branches.clone());
    let agent_monitoring = AgentMonitoringConfig::new(
        config.agent_status_dir.clone(),
        config.agent_stale_after,
        config.agent_retention,
        config.agent_max_records,
        config.agent_max_file_bytes,
        config.agent_timeout,
    )
    .with_status_group_gid(config.agent_status_group_gid);
    let openspec_collection = OpenSpecCollectionConfig::new(
        config.openspec_max_changes,
        config.openspec_max_file_bytes,
        config.openspec_timeout,
    );
    let server_config = ServerConfig::new(socket_path)
        .with_socket_access(config.socket_access.clone())
        .with_project_discovery(discovery_config)
        .with_agent_monitoring(agent_monitoring)
        .with_openspec_collection(openspec_collection)
        .with_system_collection(config.system.clone())
        .with_docker_collection(config.docker.clone())
        .with_workspace_metadata(config.workspace_metadata.clone())
        .with_ai_usage_metadata(config.ai_usage_metadata.clone());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_fast_path_is_non_mutating_cli_path() {
        assert!(version_requested(&["--version".to_owned()]));
        assert!(version_requested(&["-V".to_owned()]));
        assert!(!version_requested(&[]));
        assert!(!version_requested(&["--serve".to_owned()]));
        let line = version_line();
        assert!(line.contains(moto_dev_center_core::SERVICE_NAME));
        assert!(line.contains(moto_dev_center_core::SERVICE_VERSION));
        assert!(line.contains("(collector)"));
    }
}
