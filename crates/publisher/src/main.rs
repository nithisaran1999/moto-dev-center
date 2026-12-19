use moto_dev_center_core::SERVICE_VERSION;
use moto_dev_center_publisher::{
    PublisherConfig, isolation::enforce_process_isolation, logging, now_unix_ms, publish_once,
};

fn version_requested(args: &[String]) -> bool {
    matches!(args, [flag] if flag == "--version" || flag == "-V")
}

fn version_line() -> String {
    format!(
        "{} {} (workspace-publisher)",
        moto_dev_center_core::SERVICE_NAME,
        SERVICE_VERSION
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

fn publish_cycle(config: &PublisherConfig, sequence: u64) {
    match publish_once(config, sequence, now_unix_ms()) {
        Ok(outcome) => tracing::info!(
            sequence = outcome.sequence,
            environment = ?outcome.environment,
            projects = outcome.projects,
            openspec_changes = outcome.openspec_changes,
            agents = outcome.agents,
            partial = outcome.partial,
            unavailable = outcome.unavailable,
            "workspace metadata published"
        ),
        Err(_) => tracing::error!(sequence, "workspace metadata publish failed"),
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if version_requested(&args) {
        println!("{}", version_line());
        return;
    }
    logging::init_tracing();
    let config = match PublisherConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(%error, "workspace publisher configuration error");
            std::process::exit(2);
        }
    };
    if let Err(error) = enforce_process_isolation(&config) {
        tracing::error!(%error, "workspace publisher least-privilege isolation failed");
        std::process::exit(3);
    }
    tracing::info!(
        service = "moto-dev-center-workspace-publisher",
        version = SERVICE_VERSION,
        interval_secs = config.publish_interval.as_secs(),
        root_count = config.project_roots.len(),
        isolation_required = config.require_isolation,
        "starting workspace publisher"
    );
    let mut sequence = 1_u64;
    publish_cycle(&config, sequence);
    let mut shutdown = std::pin::pin!(shutdown_signal());
    loop {
        let sleep = tokio::time::sleep(config.publish_interval);
        tokio::select! {
            () = &mut shutdown => {
                tracing::info!("workspace publisher stopped");
                return;
            }
            () = sleep => {
                sequence = sequence.saturating_add(1);
                publish_cycle(&config, sequence);
            }
        }
    }
}
