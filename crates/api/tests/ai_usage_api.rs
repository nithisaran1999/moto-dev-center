use std::time::{Duration, SystemTime};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use moto_dev_center_api::{
    AgentCache, AiUsageCache, CollectorCache, ContainerCache, OpenSpecCache, ProjectCache,
    SystemCache, app_with_all_domain_caches_and_static_assets,
};
use moto_dev_center_core::{
    AI_USAGE_BRIDGE_SCHEMA_VERSION, AI_USAGE_COVERAGE, AI_USAGE_INTEGRATION_LOCAL,
    AI_USAGE_PROVIDER_CODEX, AI_USAGE_PROVIDER_OPENCODE, AiUsageAccountDailyRow,
    AiUsageAccountProvider, AiUsageAccountSummary, AiUsageAccountUsageSection, AiUsageAvailability,
    AiUsageBridgeFile, AiUsageCostBasis, AiUsageCostStatus, AiUsageDailyRow, AiUsageIntegration,
    AiUsageLimitWindow, AiUsageMetadataStatus, AiUsageProjectUsageSection, AiUsageSourceKind,
    AiUsageSubscriptionProvider, AiUsageSubscriptionsSection, AiUsageWorkspaceMatch,
    CollectionEnvironment, SnapshotFreshness,
};
use serde_json::Value;
use tower::ServiceExt;

fn account_row(
    day: &str,
    provider_name: Option<&str>,
    model: Option<&str>,
    total: u64,
) -> AiUsageAccountDailyRow {
    AiUsageAccountDailyRow {
        day: day.to_owned(),
        provider_name: provider_name.map(str::to_owned),
        model: model.map(str::to_owned),
        requests: provider_name.map(|_| 2),
        total_tokens: Some(total),
        input_tokens: provider_name.map(|_| total - 20),
        output_tokens: provider_name.map(|_| 20),
        cache_read_tokens: provider_name.map(|_| 10),
        cache_write_tokens_5m: provider_name.map(|_| 5),
        cache_write_tokens_1h: provider_name.map(|_| 0),
        cache_write_tokens: provider_name.map(|_| 5),
        cost_nano_usd: provider_name.map(|_| 15_000_000),
        cost_status: if provider_name.is_some() {
            AiUsageCostStatus::Available
        } else {
            AiUsageCostStatus::Unavailable
        },
        cost_basis: if provider_name.is_some() {
            AiUsageCostBasis::ProviderReported
        } else {
            AiUsageCostBasis::Unavailable
        },
    }
}
fn local_row(day: &str, project: &str, session: &str) -> AiUsageDailyRow {
    AiUsageDailyRow {
        day: day.to_owned(),
        source_kind: AiUsageSourceKind::AssistantMessage,
        provider: Some("anthropic".to_owned()),
        model: Some("claude".to_owned()),
        workspace_path: Some(format!("/tmp/{project}")),
        session_key: Some(session.to_owned()),
        workspace_match: AiUsageWorkspaceMatch::Project,
        project_name: Some(project.to_owned()),
        project_path: Some(format!("/tmp/{project}")),
        worktree_path: None,
        branch: Some("main".to_owned()),
        input_tokens: 100,
        output_tokens: 20,
        cache_read_tokens: 50,
        cache_write_tokens: 5,
        reasoning_tokens: Some(10),
        total_tokens: 175,
        request_count: 1,
        cost_nano_usd: Some(1_000),
        cost_status: AiUsageCostStatus::Available,
        cost_basis: AiUsageCostBasis::CatalogEstimate,
    }
}
fn file(now: u64) -> AiUsageBridgeFile {
    AiUsageBridgeFile {
        schema_version: AI_USAGE_BRIDGE_SCHEMA_VERSION,
        publisher_version: "0.1.0".to_owned(),
        sequence: 1,
        published_at_unix_ms: now,
        collected_at_unix_ms: now,
        environment: CollectionEnvironment::Host,
        retention_days: 90,
        bucket_timezone: "utc".to_owned(),
        coverage: AI_USAGE_COVERAGE.to_owned(),
        subscriptions: AiUsageSubscriptionsSection {
            providers: vec![
                AiUsageSubscriptionProvider {
                    provider: AI_USAGE_PROVIDER_OPENCODE.to_owned(),
                    enabled: true,
                    availability: AiUsageAvailability::Available,
                    freshness: SnapshotFreshness::Fresh,
                    last_sync_unix_ms: Some(now),
                    plan: None,
                    windows: vec![AiUsageLimitWindow {
                        key: "rolling".to_owned(),
                        label: "5-hour".to_owned(),
                        status: "ok".to_owned(),
                        used_percent: Some(30.0),
                        remaining_percent: Some(70.0),
                        resets_at_unix_sec: Some(now / 1000 + 3600),
                        window_duration_minutes: None,
                    }],
                    unsupported_fields: Vec::new(),
                    error: None,
                },
                AiUsageSubscriptionProvider {
                    provider: AI_USAGE_PROVIDER_CODEX.to_owned(),
                    enabled: true,
                    availability: AiUsageAvailability::Unavailable,
                    freshness: SnapshotFreshness::Unavailable,
                    last_sync_unix_ms: None,
                    plan: Some("plus".to_owned()),
                    windows: Vec::new(),
                    unsupported_fields: vec!["provider_model_breakdown".to_owned()],
                    error: Some("Codex binary missing".to_owned()),
                },
            ],
        },
        account_usage: AiUsageAccountUsageSection {
            providers: vec![
                AiUsageAccountProvider {
                    provider: AI_USAGE_PROVIDER_OPENCODE.to_owned(),
                    enabled: true,
                    availability: AiUsageAvailability::Available,
                    freshness: SnapshotFreshness::Fresh,
                    last_sync_unix_ms: Some(now),
                    daily: vec![
                        account_row("2024-01-01", Some("opencode"), Some("claude"), 175),
                        account_row("2024-01-02", Some("opencode"), Some("claude"), 200),
                    ],
                    summary: None,
                    supported_fields: vec!["limits".to_owned(), "daily_tokens".to_owned()],
                    unsupported_fields: Vec::new(),
                    error: None,
                },
                AiUsageAccountProvider {
                    provider: AI_USAGE_PROVIDER_CODEX.to_owned(),
                    enabled: true,
                    availability: AiUsageAvailability::Unsupported,
                    freshness: SnapshotFreshness::Unavailable,
                    last_sync_unix_ms: Some(now),
                    daily: vec![account_row("2024-01-01", None, None, 12345)],
                    summary: Some(AiUsageAccountSummary {
                        lifetime_tokens: Some(1234567),
                        peak_daily_tokens: None,
                        longest_running_turn_sec: Some(540),
                        current_streak_days: Some(8),
                        longest_streak_days: Some(14),
                    }),
                    supported_fields: vec!["limits".to_owned()],
                    unsupported_fields: vec![
                        "provider_model_breakdown".to_owned(),
                        "requests".to_owned(),
                    ],
                    error: None,
                },
            ],
        },
        project_usage: AiUsageProjectUsageSection {
            availability: AiUsageAvailability::Available,
            freshness: SnapshotFreshness::Fresh,
            coverage: AI_USAGE_COVERAGE.to_owned(),
            monitoring_since_unix_ms: Some(now - 1000),
            history_start_date: Some("2024-01-01".to_owned()),
            history_end_date: Some("2024-01-02".to_owned()),
            history_truncated: false,
            daily: vec![
                local_row("2024-01-01", "demo", &"a".repeat(32)),
                local_row("2024-01-02", "other", &"b".repeat(32)),
            ],
            truncated: false,
            error: None,
        },
        integrations: vec![
            AiUsageIntegration {
                id: AI_USAGE_PROVIDER_OPENCODE.to_owned(),
                enabled: true,
                status: AiUsageAvailability::Available,
                freshness: SnapshotFreshness::Fresh,
                last_attempt_unix_ms: Some(now),
                last_success_unix_ms: Some(now),
                backoff_until_unix_ms: None,
                supported_fields: vec!["limits".to_owned()],
                unsupported_fields: Vec::new(),
                error: None,
            },
            AiUsageIntegration {
                id: AI_USAGE_INTEGRATION_LOCAL.to_owned(),
                enabled: true,
                status: AiUsageAvailability::Available,
                freshness: SnapshotFreshness::Fresh,
                last_attempt_unix_ms: Some(now),
                last_success_unix_ms: Some(now),
                backoff_until_unix_ms: None,
                supported_fields: vec!["project_attribution".to_owned()],
                unsupported_fields: Vec::new(),
                error: None,
            },
        ],
        truncated: false,
        error: None,
    }
}
fn metadata(
    availability: AiUsageAvailability,
    freshness: SnapshotFreshness,
) -> AiUsageMetadataStatus {
    AiUsageMetadataStatus {
        source: if availability == AiUsageAvailability::Disabled {
            moto_dev_center_core::AiUsageSource::Disabled
        } else {
            moto_dev_center_core::AiUsageSource::Bridge
        },
        availability,
        freshness,
        published_at_unix_ms: Some(1_700_000_000_000),
        snapshot_age_seconds: Some(1),
        sequence: Some(1),
        publisher_version: Some("0.1.0".to_owned()),
        partial: matches!(
            availability,
            AiUsageAvailability::Partial | AiUsageAvailability::Unavailable
        ),
        truncated: false,
        history_truncated: false,
        error: None,
        retention_days: Some(90),
        bucket_timezone: Some("utc".to_owned()),
        coverage: Some(AI_USAGE_COVERAGE.to_owned()),
    }
}
fn router(cache: AiUsageCache) -> axum::Router {
    let stale = Duration::from_secs(30);
    app_with_all_domain_caches_and_static_assets(
        CollectorCache::new(stale),
        ProjectCache::new(stale),
        AgentCache::new(stale),
        OpenSpecCache::new(stale),
        SystemCache::new(stale),
        ContainerCache::new(stale),
        cache,
        None,
    )
}
async fn get_json(router: axum::Router, uri: &str) -> (StatusCode, Value) {
    let response = router
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn four_sections_filters_periods_and_scope_separation() {
    let cache = AiUsageCache::new(Duration::from_secs(30));
    let now = 1_700_000_000_000_u64;
    cache
        .record_success_with_metadata_at(
            Some(file(now)),
            Some(metadata(
                AiUsageAvailability::Available,
                SnapshotFreshness::Fresh,
            )),
            SystemTime::now(),
        )
        .await;
    let (status, body) = get_json(
        router(cache.clone()),
        "/api/ai-usage?period=weekly&from=2024-01-01&to=2024-01-02&provider=anthropic&project=demo&session=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["metadata"]["source"], "bridge");
    assert!(body["subscriptions"]["providers"].is_array());
    assert_eq!(
        body["subscriptions"]["providers"][0]["windows"][0]["used_percent"],
        30.0
    );
    assert!(body["account_usage"]["providers"].is_array());
    assert_eq!(body["project_usage"]["summary"]["total_tokens"], 175);
    assert_eq!(
        body["project_usage"]["sessions"][0]["session_key"],
        "a".repeat(32)
    );
    assert!(body["integrations"].is_array());
    assert_eq!(body["subscription_charges"]["status"], "unavailable");
    assert!(
        body.get("total").is_none(),
        "no combined total across scopes"
    );
    // No combined account+local total exists anywhere.
    assert!(!body.to_string().contains("combined_total"));

    let (status, body) = get_json(
        router(cache.clone()),
        "/api/ai-usage?period=monthly&provider=other",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["project_usage"]["summary"].is_null()
            || body["project_usage"]["summary"]["total_tokens"] == 0
    );
    assert!(body["warnings"].as_array().unwrap().iter().any(|w| {
        w.as_str()
            .unwrap_or("")
            .contains("provider/model filters do not apply")
    }));
    let (status, body) = get_json(router(cache.clone()), "/api/ai-usage?period=yearly").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "invalid_query");
    let (status, _) = get_json(router(cache.clone()), "/api/ai-usage?unknown=1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn disabled_unavailable_zero_and_disconnected_states_are_truthful() {
    let cache = AiUsageCache::new(Duration::from_secs(30));
    let (_, body) = get_json(router(cache.clone()), "/api/ai-usage").await;
    assert_eq!(body["metadata"]["availability"], "disabled");
    assert!(body["project_usage"]["summary"].is_null());
    assert!(
        body["subscriptions"]["providers"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    cache
        .record_success_with_metadata_at(
            Some(file(1_700_000_000_000)),
            Some(metadata(
                AiUsageAvailability::Available,
                SnapshotFreshness::Fresh,
            )),
            SystemTime::now(),
        )
        .await;
    let (_, body) = get_json(
        router(cache.clone()),
        "/api/ai-usage?project=missing&from=2024-01-01&to=2024-01-02",
    )
    .await;
    // Filtered local project has genuine available zero; account-wide providers remain separate.
    assert_eq!(body["project_usage"]["summary"]["total_tokens"], 0);
    assert_eq!(
        body["account_usage"]["providers"][0]["daily"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    cache
        .record_failure_at("collector down", SystemTime::now())
        .await;
    let (_, body) = get_json(router(cache.clone()), "/api/ai-usage").await;
    assert_eq!(body["collector"]["connected"], false);
    assert_eq!(body["collector"]["last_error"], "collector down");
    assert!(body["project_usage"]["summary"].is_object());

    cache
        .record_success_with_metadata_at(
            None,
            Some(metadata(
                AiUsageAvailability::Unavailable,
                SnapshotFreshness::Unavailable,
            )),
            SystemTime::now(),
        )
        .await;
    let (_, body) = get_json(router(cache.clone()), "/api/ai-usage").await;
    assert_eq!(body["metadata"]["availability"], "unavailable");
    assert!(body["project_usage"]["summary"].is_null());
}
