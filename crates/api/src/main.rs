use moto_dev_center_api::{Config, init_tracing, run};

#[tokio::main]
async fn main() {
    init_tracing();

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!(%error, "configuration error");
            std::process::exit(2);
        }
    };

    if let Err(error) = run(config).await {
        tracing::error!(%error, "server error");
        std::process::exit(1);
    }
}
