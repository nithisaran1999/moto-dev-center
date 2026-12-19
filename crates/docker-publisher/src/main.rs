use moto_dev_center_core::SERVICE_VERSION;
use moto_dev_center_docker_publisher::{
    PublisherConfig, isolation::enforce_process_isolation, logging, now_unix_ms, publish_once,
};

fn version_requested(args: &[String]) -> bool {
    matches!(args, [flag] if flag == "--version" || flag == "-V")
}

fn version_line() -> String {
    format!(
        "{} {} (docker-publisher)",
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

async fn publish_cycle(config: &PublisherConfig, sequence: u64) {
    match publish_once(config, sequence, now_unix_ms()).await {
        Ok(outcome) => tracing::info!(
            sequence = outcome.sequence,
            environment = ?outcome.environment,
            docker = ?outcome.docker_status,
            containers = outcome.containers,
            running = outcome.running_count,
            stopped = outcome.stopped_count,
            partial = outcome.partial,
            truncated = outcome.truncated,
            "Docker metadata published"
        ),
        Err(_) => tracing::error!(sequence, "Docker metadata publish failed"),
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
            tracing::error!(%error, "Docker publisher configuration error");
            std::process::exit(2);
        }
    };
    if let Err(error) = enforce_process_isolation(&config) {
        tracing::error!(%error, "Docker publisher least-privilege isolation failed");
        std::process::exit(3);
    }
    tracing::info!(
        service = "moto-dev-center-docker-publisher",
        version = SERVICE_VERSION,
        interval_secs = config.publish_interval.as_secs(),
        isolation_required = config.require_isolation,
        "starting Docker metadata publisher"
    );
    let mut sequence = 1_u64;
    publish_cycle(&config, sequence).await;
    let mut shutdown = std::pin::pin!(shutdown_signal());
    loop {
        let sleep = tokio::time::sleep(config.publish_interval);
        tokio::select! {
            () = &mut shutdown => {
                tracing::info!("Docker metadata publisher stopped");
                return;
            }
            () = sleep => {
                sequence = sequence.saturating_add(1);
                publish_cycle(&config, sequence).await;
            }
        }
    }
}
