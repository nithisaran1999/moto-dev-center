use moto_dev_center_api::{Config, init_tracing, run};

fn version_requested(args: &[String]) -> bool {
    matches!(args, [flag] if flag == "--version" || flag == "-V")
}

fn version_line() -> String {
    format!(
        "{} {} (api)",
        moto_dev_center_core::SERVICE_NAME,
        moto_dev_center_core::SERVICE_VERSION
    )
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
            tracing::error!(%error, "configuration error");
            std::process::exit(2);
        }
    };

    if let Err(error) = run(config).await {
        tracing::error!(%error, "server error");
        std::process::exit(1);
    }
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
        assert!(line.contains("(api)"));
    }
}
