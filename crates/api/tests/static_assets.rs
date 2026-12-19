use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use moto_dev_center_api::{
    AgentCache, CollectorCache, ContainerCache, OpenSpecCache, ProjectCache, SystemCache,
    app_with_infrastructure_caches_and_static_assets, config::Config,
};
use tower::ServiceExt;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("moto-static-{}-{}-{label}", std::process::id(), id));
        fs::create_dir_all(&dir).expect("temp dir creates");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn router(static_dir: Option<PathBuf>) -> axum::Router {
    let stale = Duration::from_secs(30);
    app_with_infrastructure_caches_and_static_assets(
        CollectorCache::new(stale),
        ProjectCache::new(stale),
        AgentCache::new(stale),
        OpenSpecCache::new(stale),
        SystemCache::new(stale),
        ContainerCache::new(stale),
        static_dir,
    )
}

async fn request(router: axum::Router, uri: &str) -> (StatusCode, String, String) {
    let response = router
        .oneshot(
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("request valid"),
        )
        .await
        .expect("router responds");
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body readable");
    (
        status,
        content_type,
        String::from_utf8_lossy(&body).to_string(),
    )
}

#[tokio::test]
async fn serves_spa_deep_routes_and_api_from_one_origin() {
    let dir = TempDir::new("assets");
    fs::write(dir.0.join("index.html"), "<html>spa-shell</html>").unwrap();
    fs::create_dir_all(dir.0.join("_app")).unwrap();
    fs::write(dir.0.join("_app/app.js"), "console.log('ok')").unwrap();

    let app = router(Some(dir.0.clone()));

    let (status, content_type, body) = request(app.clone(), "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.contains("text/html"));
    assert!(body.contains("spa-shell"));

    let (status, _, body) = request(app.clone(), "/projects/some-id").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("spa-shell"));

    let (status, content_type, body) = request(app.clone(), "/_app/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.contains("javascript"));
    assert!(body.contains("console.log"));

    let (status, content_type, body) = request(app.clone(), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.contains("application/json"));
    assert!(body.contains("\"status\":\"ok\""));
}

#[tokio::test]
async fn unknown_api_routes_are_json_404_not_spa_fallback() {
    let dir = TempDir::new("api404");
    fs::write(dir.0.join("index.html"), "<html>spa-shell</html>").unwrap();
    let app = router(Some(dir.0.clone()));

    for uri in ["/api/unknown", "/api", "/api/nested/unknown"] {
        let (status, content_type, body) = request(app.clone(), uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert!(content_type.contains("application/json"), "{uri}");
        assert!(body.contains("not_found"), "{uri}");
        assert!(!body.contains("spa-shell"), "{uri}");
    }
}

#[tokio::test]
async fn rejects_missing_or_insecure_static_directory_configuration() {
    let missing = TempDir::new("missing");
    let missing_path = missing.0.join("does-not-exist");
    let config = Config::from_values_with_static_dir(None, None, missing_path.to_str())
        .expect("absolute path config valid");
    assert!(config.validated_static_dir().is_err());

    let empty = TempDir::new("empty");
    let config = Config::from_values_with_static_dir(None, None, empty.0.to_str())
        .expect("absolute path config valid");
    let error = config
        .validated_static_dir()
        .expect_err("missing index is rejected");
    assert!(error.to_string().contains("index.html"));

    let link_parent = TempDir::new("symlink-parent");
    let target = link_parent.0.join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("index.html"), "ok").unwrap();
    let link = link_parent.0.join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let config = Config::from_values_with_static_dir(None, None, link.to_str())
        .expect("absolute path config valid");
    assert!(config.validated_static_dir().is_err());

    let nested = TempDir::new("nested-symlink");
    fs::write(nested.0.join("index.html"), "ok").unwrap();
    let outside_file = link_parent.0.join("outside.txt");
    fs::write(&outside_file, "outside-secret").unwrap();
    std::os::unix::fs::symlink(&outside_file, nested.0.join("leak.txt")).unwrap();
    let config = Config::from_values_with_static_dir(None, None, nested.0.to_str())
        .expect("absolute path config valid");
    let error = config
        .validated_static_dir()
        .expect_err("nested symlink must be rejected");
    assert!(error.to_string().contains("symlinks"));
}

#[tokio::test]
async fn does_not_serve_files_outside_static_root() {
    let parent = TempDir::new("traversal");
    let assets = parent.0.join("web");
    fs::create_dir_all(&assets).unwrap();
    fs::write(assets.join("index.html"), "<html>spa-shell</html>").unwrap();
    fs::write(parent.0.join("secret.txt"), "outside-secret").unwrap();

    let app = router(Some(assets));
    for uri in [
        "/../secret.txt",
        "/..%2fsecret.txt",
        "/%2e%2e/secret.txt",
        "/%2e%2e%2fsecret.txt",
    ] {
        let (_, _, body) = request(app.clone(), uri).await;
        assert!(!body.contains("outside-secret"), "leaked through {uri}");
    }
}
