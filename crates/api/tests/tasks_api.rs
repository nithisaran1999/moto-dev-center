use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use moto_dev_center_api::{
    AgentCache, AiUsageCache, CollectorCache, ContainerCache, OpenSpecCache, ProjectCache,
    SystemCache, TaskService, TasksConfig, app, app_with_all_domain_caches_tasks_and_static_assets,
};
use moto_dev_center_core::{
    CollectionEnvironment, DiscoveredProject, OpenSpecArtifactAvailability, OpenSpecChange,
    OpenSpecChangeState, OpenSpecSnapshot, OpenSpecWorkspaceAssociation, OpenSpecWorkspaceKind,
    ProjectDiscoverySnapshot, ProjectWorktree, RemoteInfo, RemoteProvider, WorkingTreeStatus,
};
use serde_json::{Value, json};
use tower::ServiceExt;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
const ORIGIN: &str = "https://tasks.example.test";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "moto-task-api-{label}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn project_snapshot(projects: Vec<DiscoveredProject>) -> ProjectDiscoverySnapshot {
    ProjectDiscoverySnapshot {
        collected_at_unix_ms: 1_700_000_000_000,
        environment: CollectionEnvironment::Container,
        projects,
        truncated: false,
    }
}

fn sample_project(path: &str, worktree_path: Option<&str>) -> DiscoveredProject {
    DiscoveredProject {
        name: "demo".to_owned(),
        path: path.to_owned(),
        branch: Some("main".to_owned()),
        detached_head: false,
        head_commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        working_tree: WorkingTreeStatus {
            clean: true,
            staged: 0,
            unstaged: 0,
            untracked: 0,
            conflicted: 0,
            has_conflicts: false,
        },
        remote: RemoteInfo {
            provider: RemoteProvider::Github,
            sanitized_url: Some("github.com/example/demo".to_owned()),
        },
        worktrees: worktree_path
            .map(|path| {
                vec![ProjectWorktree {
                    path: path.to_owned(),
                    branch: Some("feat-tasks".to_owned()),
                    detached_head: false,
                    head_commit: Some("1111111111111111111111111111111111111111".to_owned()),
                    working_tree: WorkingTreeStatus {
                        clean: true,
                        staged: 0,
                        unstaged: 0,
                        untracked: 0,
                        conflicted: 0,
                        has_conflicts: false,
                    },
                    lifecycle: None,
                }]
            })
            .unwrap_or_default(),
    }
}

fn sample_openspec(project_path: &str, workspace_path: &str) -> OpenSpecSnapshot {
    OpenSpecSnapshot {
        collected_at_unix_ms: 1_700_000_000_000,
        environment: CollectionEnvironment::Container,
        changes: vec![OpenSpecChange {
            name: "add-demo".to_owned(),
            state: OpenSpecChangeState::Implementation,
            artifacts: OpenSpecArtifactAvailability {
                proposal: true,
                design: true,
                specs: false,
                tasks: true,
            },
            total_tasks: 4,
            completed_tasks: 2,
            progress_percent: 50,
            workspace: OpenSpecWorkspaceAssociation {
                project_name: "demo".to_owned(),
                project_path: project_path.to_owned(),
                workspace_path: workspace_path.to_owned(),
                workspace_kind: OpenSpecWorkspaceKind::LinkedWorktree,
                branch: Some("feat-tasks".to_owned()),
                detached_head: false,
            },
        }],
        truncated: false,
    }
}

async fn record_snapshots(
    projects: &ProjectCache,
    openspec: &OpenSpecCache,
    project_snapshot: ProjectDiscoverySnapshot,
    openspec_snapshot: OpenSpecSnapshot,
) {
    let now = SystemTime::now();
    projects.record_success_at(project_snapshot, now).await;
    openspec.record_success_at(openspec_snapshot, now).await;
}

fn build_router(
    task_service: TaskService,
    projects: ProjectCache,
    openspec: OpenSpecCache,
) -> axum::Router {
    let stale = Duration::from_secs(30);
    app_with_all_domain_caches_tasks_and_static_assets(
        CollectorCache::new(stale),
        projects,
        AgentCache::new(stale),
        openspec,
        SystemCache::new(stale),
        ContainerCache::new(stale),
        AiUsageCache::new(stale),
        task_service,
        None,
    )
}

fn enabled_service(dir: &TempDir, origin: &str) -> TaskService {
    TaskService::from_config(&TasksConfig::from_values(
        Some("true"),
        Some(dir.path.to_str().unwrap()),
        Some(origin),
    ))
}

async fn request(
    router: &axum::Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let body = match body {
        Some(value) => body_bytes(value),
        None => Body::empty(),
    };
    let response = router
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).to_string()))
    };
    (status, headers, json)
}

fn body_bytes(value: Value) -> Body {
    Body::from(serde_json::to_vec(&value).unwrap())
}

fn mutation_headers() -> [(&'static str, &'static str); 2] {
    [("origin", ORIGIN), ("content-type", "application/json")]
}

fn task_payload(title: &str) -> Value {
    json!({
        "title": title,
        "description": "task description",
        "status": "todo",
        "priority": "high",
        "due_date": "2027-02-28"
    })
}

async fn create_task(router: &axum::Router, title: &str) -> Value {
    let (status, _, body) = request(
        router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(task_payload(title)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create failed: {body}");
    body
}

#[tokio::test]
async fn default_disabled_and_fail_closed_configuration_keep_existing_endpoints() {
    let (status, _, body) = request(&app(), Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "tasks_disabled");
    let (status, _, body) = request(
        &app(),
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(task_payload("Disabled")),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "tasks_disabled");
    let (health_status, _, health) = request(&app(), Method::GET, "/api/health", &[], None).await;
    assert_eq!(health_status, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    let dir = TempDir::new("config");
    let missing_origin = TaskService::from_config(&TasksConfig::from_values(
        Some("true"),
        Some(dir.path.to_str().unwrap()),
        None,
    ));
    let router = build_router(
        missing_origin,
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let (status, _, body) = request(&router, Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "task_origin_configuration_invalid");
    assert!(!dir.path.join("tasks.sqlite3").exists());

    for bad_origin in [
        "https://*.example.test",
        "https://a.test,https://b.test",
        "https://example.test/path",
        "ftp://example.test",
        "not-an-origin",
    ] {
        let service = TaskService::from_config(&TasksConfig::from_values(
            Some("true"),
            Some(dir.path.to_str().unwrap()),
            Some(bad_origin),
        ));
        let router = build_router(
            service,
            ProjectCache::new(Duration::from_secs(30)),
            OpenSpecCache::new(Duration::from_secs(30)),
        );
        let (status, _, body) = request(&router, Method::GET, "/api/tasks", &[], None).await;
        assert_eq!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "origin {bad_origin}"
        );
        assert_eq!(body["error"]["code"], "task_origin_configuration_invalid");
    }

    let missing_dir =
        TaskService::from_config(&TasksConfig::from_values(Some("true"), None, Some(ORIGIN)));
    let router = build_router(
        missing_dir,
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let (status, _, body) = request(&router, Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "task_configuration_invalid");
}

#[tokio::test]
async fn unsafe_or_newer_storage_fails_closed_without_breaking_health() {
    let dir = TempDir::new("unsafe");
    fs::set_permissions(&dir.path, fs::Permissions::from_mode(0o755)).unwrap();
    let service = enabled_service(&dir, ORIGIN);
    let router = build_router(
        service,
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let (status, _, body) = request(&router, Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "task_storage_unavailable");
    let (health, _, _) = request(&router, Method::GET, "/api/health", &[], None).await;
    assert_eq!(health, StatusCode::OK);

    let newer_dir = TempDir::new("newer");
    let db_path = newer_dir.path.join("tasks.sqlite3");
    fs::write(&db_path, b"").unwrap();
    fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600)).unwrap();
    let connection = rusqlite::Connection::open(&db_path).unwrap();
    connection
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    drop(connection);
    let service = enabled_service(&newer_dir, ORIGIN);
    let router = build_router(
        service,
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let (status, _, body) = request(&router, Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "task_storage_schema_incompatible");
    let (health, _, _) = request(&router, Method::GET, "/api/health", &[], None).await;
    assert_eq!(health, StatusCode::OK);
}

#[tokio::test]
async fn lifecycle_conflicts_queries_and_pagination() {
    let dir = TempDir::new("lifecycle");
    let projects = ProjectCache::new(Duration::from_secs(30));
    let openspec = OpenSpecCache::new(Duration::from_secs(30));
    let router = build_router(enabled_service(&dir, ORIGIN), projects, openspec);

    let created = create_task(&router, "First task").await;
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["revision"], 1);
    assert_eq!(created["status"], "todo");
    assert_eq!(created["priority"], "high");
    assert_eq!(created["due_date"], "2027-02-28");
    assert!(created["associations"].is_object());

    let (status, _, list) = request(&router, Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["id"], id);

    let (status, _, updated) = request(
        &router,
        Method::PATCH,
        &format!("/api/tasks/{id}"),
        &mutation_headers(),
        Some(json!({
            "title": "Updated task",
            "priority": "urgent",
            "description": null,
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["title"], "Updated task");
    assert_eq!(updated["description"], "");

    let (status, _, conflict) = request(
        &router,
        Method::PATCH,
        &format!("/api/tasks/{id}"),
        &mutation_headers(),
        Some(json!({"title": "Stale", "expected_revision": 1})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "task_revision_conflict");
    assert_eq!(conflict["current"]["revision"], 2);

    let (status, _, same) = request(
        &router,
        Method::POST,
        &format!("/api/tasks/{id}/transition"),
        &mutation_headers(),
        Some(json!({"status": "todo", "expected_revision": 2})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(same["error"]["code"], "task_validation_error");

    let (status, _, transitioned) = request(
        &router,
        Method::POST,
        &format!("/api/tasks/{id}/transition"),
        &mutation_headers(),
        Some(json!({"status": "in_progress", "expected_revision": 2})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{transitioned}");
    assert_eq!(transitioned["status"], "in_progress");
    assert_eq!(transitioned["revision"], 3);

    let (status, _, archived) = request(
        &router,
        Method::POST,
        &format!("/api/tasks/{id}/archive"),
        &mutation_headers(),
        Some(json!({"expected_revision": 3})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(archived["archived_at_unix_ms"].is_number());
    let (status, _, _) = request(
        &router,
        Method::POST,
        &format!("/api/tasks/{id}/archive"),
        &mutation_headers(),
        Some(json!({"expected_revision": 4})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _, _) = request(
        &router,
        Method::PATCH,
        &format!("/api/tasks/{id}"),
        &mutation_headers(),
        Some(json!({"title": "Archived edit", "expected_revision": 4})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _, active) = request(&router, Method::GET, "/api/tasks", &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(active["total"], 0);
    let (_, _, archived_only) = request(
        &router,
        Method::GET,
        "/api/tasks?archived=only&sort=title&order=asc&limit=10&offset=0",
        &[],
        None,
    )
    .await;
    assert_eq!(archived_only["total"], 1);

    let (status, _, restored) = request(
        &router,
        Method::POST,
        &format!("/api/tasks/{id}/restore"),
        &mutation_headers(),
        Some(json!({"expected_revision": 4})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert!(restored["archived_at_unix_ms"].is_null());
    assert_eq!(restored["status"], "in_progress");
    assert_eq!(restored["revision"], 5);

    let (status, _, bad_query) =
        request(&router, Method::GET, "/api/tasks?limit=0", &[], None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_query["error"]["code"], "task_validation_error");
    let (status, _, duplicate_query) = request(
        &router,
        Method::GET,
        "/api/tasks?limit=1&limit=2",
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(duplicate_query["error"]["code"], "task_validation_error");
    let (status, _, unknown_query) =
        request(&router, Method::GET, "/api/tasks?bogus=1", &[], None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(unknown_query["error"]["code"], "task_validation_error");
    let (status, _, control_query) =
        request(&router, Method::GET, "/api/tasks?q=bad%0A", &[], None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(control_query["error"]["code"], "task_validation_error");
    let (status, _, _) = request(&router, Method::GET, "/api/tasks/missing", &[], None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, validation) = request(
        &router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(json!({"title": "   "})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(validation["error"]["code"], "task_validation_error");
    let (status, _, validation) = request(
        &router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(json!({"title": "Bad", "status": "done", "unknown": true})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(validation["error"]["code"], "task_validation_error");
    let (status, _, date_validation) = request(
        &router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(json!({"title": "Bad date", "due_date": "2023-02-29"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(date_validation["error"]["code"], "task_validation_error");
}

#[tokio::test]
async fn origin_content_type_host_and_cors_negative_security_matrix() {
    let dir = TempDir::new("security");
    let router = build_router(
        enabled_service(&dir, ORIGIN),
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let payload = task_payload("Security test");

    let bad_headers_cases: Vec<Vec<(&str, &str)>> = vec![
        vec![("content-type", "application/json")],
        vec![("origin", "null"), ("content-type", "application/json")],
        vec![("origin", ""), ("content-type", "application/json")],
        vec![
            ("origin", "not a url"),
            ("content-type", "application/json"),
        ],
        vec![
            ("origin", "https://other.example.test"),
            ("content-type", "application/json"),
        ],
        vec![
            ("origin", "https://tasks.example.test/path"),
            ("content-type", "application/json"),
        ],
        vec![
            ("host", "tasks.example.test"),
            ("x-forwarded-host", "tasks.example.test"),
            ("x-forwarded-proto", "https"),
            ("content-type", "application/json"),
        ],
        vec![
            ("origin", "https://other.example.test"),
            ("host", "tasks.example.test"),
            ("x-forwarded-host", "tasks.example.test"),
            ("content-type", "application/json"),
        ],
    ];
    for headers in bad_headers_cases {
        let (status, response_headers, body) = request(
            &router,
            Method::POST,
            "/api/tasks",
            &headers,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "headers {headers:?}: {body}");
        assert_eq!(body["error"]["code"], "task_origin_rejected");
        assert!(
            response_headers
                .get("access-control-allow-origin")
                .is_none()
        );
    }

    // Multiple Origin header values are rejected.
    let duplicate = Request::builder()
        .method(Method::POST)
        .uri("/api/tasks")
        .header("origin", ORIGIN)
        .header("origin", "https://other.example.test")
        .header("content-type", "application/json")
        .body(body_bytes(payload.clone()))
        .unwrap();
    let response = router.clone().oneshot(duplicate).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    for content_type in [
        "text/plain",
        "application/x-www-form-urlencoded",
        "multipart/form-data",
        "",
    ] {
        let headers = vec![("origin", ORIGIN), ("content-type", content_type)];
        let (status, _, body) = request(
            &router,
            Method::POST,
            "/api/tasks",
            &headers,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{content_type}");
        assert_eq!(body["error"]["code"], "task_content_type_rejected");
    }
    let missing_ct = Request::builder()
        .method(Method::POST)
        .uri("/api/tasks")
        .header("origin", ORIGIN)
        .body(body_bytes(payload.clone()))
        .unwrap();
    let response = router.clone().oneshot(missing_ct).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    // Missing JSON body on GET/detail is irrelevant; valid mutation succeeds without CORS headers.
    let (status, response_headers, body) = request(
        &router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(payload),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(
        response_headers
            .get("access-control-allow-origin")
            .is_none()
    );
    assert!(
        response_headers
            .get("access-control-allow-methods")
            .is_none()
    );

    // Preflight is not granted and emits no permissive CORS headers.
    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/tasks")
        .header("origin", ORIGIN)
        .header("access-control-request-method", "POST")
        .body(Body::empty())
        .unwrap();
    let response = router.clone().oneshot(preflight).await.unwrap();
    assert!(!response.status().is_success());
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );

    // Oversized body is rejected with a structured payload-too-large response.
    let large = json!({"title": "Large", "description": "x".repeat(70_000)});
    let (status, _, body) = request(
        &router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(large),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "task_payload_too_large");
}

#[tokio::test]
async fn get_and_unsupported_methods_never_mutate_tasks() {
    let dir = TempDir::new("readonly");
    let router = build_router(
        enabled_service(&dir, ORIGIN),
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let created = create_task(&router, "Read only").await;
    let id = created["id"].as_str().unwrap();

    for uri in [
        "/api/tasks?status=done&archived=only".to_owned(),
        format!("/api/tasks/{id}?archive=true&status=done"),
    ] {
        let (status, _, _) = request(&router, Method::GET, &uri, &[], None).await;
        assert!(status.is_success());
    }
    let (status, _, _) = request(
        &router,
        Method::HEAD,
        &format!("/api/tasks/{id}"),
        &[],
        None,
    )
    .await;
    assert!(status.is_success() || status == StatusCode::METHOD_NOT_ALLOWED);

    let (status, _, _) = request(
        &router,
        Method::PUT,
        &format!("/api/tasks/{id}"),
        &mutation_headers(),
        Some(json!({"title": "Should not change", "expected_revision": 1})),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let (status, _, _) = request(
        &router,
        Method::DELETE,
        &format!("/api/tasks/{id}"),
        &mutation_headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    let (status, _, fetched) =
        request(&router, Method::GET, &format!("/api/tasks/{id}"), &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["title"], "Read only");
    assert_eq!(fetched["status"], "todo");
    assert_eq!(fetched["revision"], 1);
}

#[tokio::test]
async fn associations_validate_and_degrade_without_mutating_tasks() {
    let dir = TempDir::new("assoc");
    let tasks = enabled_service(&dir, ORIGIN);
    let projects = ProjectCache::new(Duration::from_secs(30));
    let openspec = OpenSpecCache::new(Duration::from_secs(30));
    record_snapshots(
        &projects,
        &openspec,
        project_snapshot(vec![sample_project("/tmp/demo", Some("/tmp/demo-wt"))]),
        sample_openspec("/tmp/demo", "/tmp/demo-wt"),
    )
    .await;
    let router = build_router(tasks.clone(), projects, openspec);

    let (status, _, created) = request(
        &router,
        Method::POST,
        "/api/tasks",
        &mutation_headers(),
        Some(json!({
            "title": "Linked task",
            "project_path": "/tmp/demo",
            "worktree_path": "/tmp/demo-wt",
            "openspec_change": {"name": "add-demo", "workspace_path": "/tmp/demo-wt"}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["associations"]["project"]["state"], "resolved");
    assert_eq!(created["associations"]["worktree"]["state"], "resolved");
    assert_eq!(
        created["associations"]["openspec_change"]["state"],
        "resolved"
    );
    let id = created["id"].as_str().unwrap().to_owned();

    for bad in [
        json!({"title": "Bad project", "project_path": "/tmp/unknown"}),
        json!({
            "title": "Worktree without project",
            "worktree_path": "/tmp/demo-wt"
        }),
        json!({
            "title": "Mismatched worktree",
            "project_path": "/tmp/demo",
            "worktree_path": "/tmp/other-wt"
        }),
        json!({
            "title": "Unknown openspec",
            "openspec_change": {"name": "missing", "workspace_path": "/tmp/demo-wt"}
        }),
        json!({
            "title": "Mismatched openspec project",
            "project_path": "/tmp/demo",
            "worktree_path": "/tmp/demo-wt",
            "openspec_change": {"name": "add-demo", "workspace_path": "/tmp/demo"}
        }),
    ] {
        let (status, _, body) = request(
            &router,
            Method::POST,
            "/api/tasks",
            &mutation_headers(),
            Some(bad),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"]["code"], "task_validation_error");
    }

    // Snapshot loss preserves stored references and reports missing associations.
    let projects2 = ProjectCache::new(Duration::from_secs(30));
    let openspec2 = OpenSpecCache::new(Duration::from_secs(30));
    record_snapshots(
        &projects2,
        &openspec2,
        project_snapshot(Vec::new()),
        OpenSpecSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            changes: Vec::new(),
            truncated: false,
        },
    )
    .await;
    let router_missing = build_router(tasks.clone(), projects2, openspec2);
    let (status, _, missing) = request(
        &router_missing,
        Method::GET,
        &format!("/api/tasks/{id}"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(missing["project_path"], "/tmp/demo");
    assert_eq!(missing["worktree_path"], "/tmp/demo-wt");
    assert_eq!(missing["openspec_change_name"], "add-demo");
    assert_eq!(missing["associations"]["project"]["state"], "missing");
    assert_eq!(missing["associations"]["worktree"]["state"], "missing");
    assert_eq!(
        missing["associations"]["openspec_change"]["state"],
        "missing"
    );

    // Unavailable caches report context unavailable, not stale/missing.
    let router_unavailable = build_router(
        tasks,
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let (status, _, unavailable) = request(
        &router_unavailable,
        Method::GET,
        &format!("/api/tasks/{id}"),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        unavailable["associations"]["project"]["state"],
        "context_unavailable"
    );
    assert_eq!(
        unavailable["associations"]["openspec_change"]["state"],
        "context_unavailable"
    );
}

#[tokio::test]
async fn concurrent_mutations_allow_one_winner_and_one_conflict() {
    let dir = TempDir::new("concurrency");
    let router = build_router(
        enabled_service(&dir, ORIGIN),
        ProjectCache::new(Duration::from_secs(30)),
        OpenSpecCache::new(Duration::from_secs(30)),
    );
    let created = create_task(&router, "Concurrent task").await;
    let id = created["id"].as_str().unwrap().to_owned();

    let request_a = Request::builder()
        .method(Method::PATCH)
        .uri(format!("/api/tasks/{id}"))
        .header("origin", ORIGIN)
        .header("content-type", "application/json")
        .body(body_bytes(
            json!({"title": "Winner A", "expected_revision": 1}),
        ))
        .unwrap();
    let request_b = Request::builder()
        .method(Method::PATCH)
        .uri(format!("/api/tasks/{id}"))
        .header("origin", ORIGIN)
        .header("content-type", "application/json")
        .body(body_bytes(
            json!({"title": "Winner B", "expected_revision": 1}),
        ))
        .unwrap();
    let (response_a, response_b) = tokio::join!(
        router.clone().oneshot(request_a),
        router.clone().oneshot(request_b)
    );
    let status_a = response_a.unwrap().status();
    let status_b = response_b.unwrap().status();
    let mut statuses = [status_a, status_b];
    statuses.sort_by_key(|status| status.as_u16());
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);

    let (_, _, fetched) =
        request(&router, Method::GET, &format!("/api/tasks/{id}"), &[], None).await;
    assert_eq!(fetched["revision"], 2);
    assert!(matches!(
        fetched["title"].as_str(),
        Some("Winner A") | Some("Winner B")
    ));
}
