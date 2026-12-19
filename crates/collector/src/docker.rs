//! Collector-facing wrapper around the shared fixed read-only Docker client.

use moto_dev_center_core::ContainerSnapshot;

use crate::config::DockerConfig;

pub use moto_dev_center_docker::{
    DOCKER_REQUEST_CONCURRENCY, DOCKER_SOCKET_PATH, DockerClient, DockerClientError,
    MAX_DOCKER_CONTAINERS, MAX_DOCKER_RESPONSE_BYTES, apply_inspect_projection, apply_statistics,
    apply_statistics_two_samples, empty_statistics, parse_inventory, parse_inventory_outcome,
    running_stopped_counts, unavailable_statistics, validate_container_id,
};

/// Collect Docker inventory using the current process provenance.
pub async fn collect_containers(config: &DockerConfig) -> ContainerSnapshot {
    moto_dev_center_docker::collect_containers(&config.to_settings()).await
}

/// Collect Docker inventory with explicit provenance and clock for deterministic tests.
pub async fn collect_containers_at(
    config: &DockerConfig,
    environment: moto_dev_center_core::CollectionEnvironment,
    now_unix_ms: u64,
) -> ContainerSnapshot {
    moto_dev_center_docker::collect_containers_at(&config.to_settings(), environment, now_unix_ms)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DockerConfig, SharedServiceMapping};
    use moto_dev_center_core::{
        CollectionEnvironment, ContainerHealth, ContainerRecord, ContainerState, DockerStatus,
        MetricStatus,
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixListener;
    use tokio::task::JoinHandle;

    struct TestSocket(PathBuf);

    impl Drop for TestSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn socket_path(label: &str) -> PathBuf {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "moto-docker-client-{}-{id}-{label}.sock",
            std::process::id()
        ))
    }

    async fn mock_response(
        label: &str,
        expected_request: &'static str,
        status: u16,
        body: String,
        chunked: bool,
        delay: Duration,
    ) -> (TestSocket, JoinHandle<String>) {
        let path = socket_path(label);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("mock socket binds");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept request");
            let mut buffer = vec![0_u8; 4096];
            let read = stream.read(&mut buffer).await.expect("read request");
            let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
            assert!(
                request.starts_with(expected_request),
                "unexpected request: {request}"
            );
            tokio::time::sleep(delay).await;
            let headers = if chunked {
                format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                )
            } else {
                format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
            };
            stream.write_all(headers.as_bytes()).await.unwrap();
            if chunked {
                let midpoint = body.len() / 2;
                for chunk in [&body[..midpoint], &body[midpoint..]] {
                    stream
                        .write_all(format!("{:X}\r\n{}\r\n", chunk.len(), chunk).as_bytes())
                        .await
                        .unwrap();
                }
                stream.write_all(b"0\r\n\r\n").await.unwrap();
            } else {
                stream.write_all(body.as_bytes()).await.unwrap();
            }
            stream.shutdown().await.unwrap();
            request
        });
        (TestSocket(path), handle)
    }

    #[tokio::test]
    async fn supports_only_fixed_ping_list_inspect_and_stats_gets() {
        let id = "0123456789abcdef";
        let (socket, ping) = mock_response(
            "ping",
            "GET /v1.41/_ping HTTP/1.1",
            200,
            "OK".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .ping()
            .await
            .unwrap();
        ping.await.unwrap();

        let (socket, list) = mock_response(
            "list",
            "GET /v1.41/containers/json?all=1 HTTP/1.1",
            200,
            "[]".to_owned(),
            true,
            Duration::ZERO,
        )
        .await;
        assert_eq!(
            DockerClient::new(socket.0.clone(), Duration::from_secs(1))
                .list()
                .await
                .unwrap(),
            b"[]"
        );
        list.await.unwrap();

        let (socket, inspect) = mock_response(
            "inspect",
            "GET /v1.41/containers/0123456789abcdef/json HTTP/1.1",
            200,
            "{}".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .inspect(id)
            .await
            .unwrap();
        inspect.await.unwrap();

        let (socket, stats) = mock_response(
            "stats",
            "GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1",
            200,
            "{}".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .stats(id)
            .await
            .unwrap();
        stats.await.unwrap();
    }

    async fn mock_sequence(
        label: &str,
        responses: Vec<(&'static str, String)>,
    ) -> (TestSocket, JoinHandle<Vec<String>>) {
        let path = socket_path(label);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("mock Docker socket binds");
        let handle = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (expected, body) in responses {
                let (mut stream, _) = listener.accept().await.expect("accept Docker request");
                let mut buffer = vec![0_u8; 4096];
                let read = stream.read(&mut buffer).await.expect("read Docker request");
                let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                assert!(
                    request.starts_with(expected),
                    "unexpected request: {request}"
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
                requests.push(request);
            }
            requests
        });
        (TestSocket(path), handle)
    }

    #[tokio::test]
    async fn orchestration_is_disabled_unsupported_or_unavailable_without_retrying() {
        let disabled = DockerConfig {
            socket_path: socket_path("disabled-no-io"),
            ..DockerConfig::default()
        };
        let snapshot = collect_containers_at(&disabled, CollectionEnvironment::Host, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Disabled);

        let unsupported = DockerConfig {
            enabled: true,
            socket_path: socket_path("unsupported-no-io"),
            ..DockerConfig::default()
        };
        let snapshot =
            collect_containers_at(&unsupported, CollectionEnvironment::Container, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Unsupported);

        let snapshot = collect_containers_at(&unsupported, CollectionEnvironment::Host, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Unavailable);
        assert!(snapshot.containers.is_empty());
    }

    #[tokio::test]
    async fn mock_daemon_supports_inventory_enrichment_and_recovery() {
        let unavailable_config = DockerConfig {
            enabled: true,
            socket_path: socket_path("recovery"),
            ..DockerConfig::default()
        };
        let first =
            collect_containers_at(&unavailable_config, CollectionEnvironment::Host, 1).await;
        assert_eq!(first.docker.status, DockerStatus::Unavailable);

        let path = unavailable_config.socket_path.clone();
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = tokio::spawn(async move {
            for (expected, body) in [
                ("GET /v1.41/_ping HTTP/1.1", "OK"),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", "[]"),
            ] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = [0_u8; 2048];
                let read = stream.read(&mut buffer).await.unwrap();
                assert!(String::from_utf8_lossy(&buffer[..read]).starts_with(expected));
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
        });
        let recovered =
            collect_containers_at(&unavailable_config, CollectionEnvironment::Host, 2).await;
        assert_eq!(recovered.docker.status, DockerStatus::Available);
        assert!(recovered.containers.is_empty());
        server.await.unwrap();
        let _ = std::fs::remove_file(&path);

        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/shared-postgres"],
            "Image": "postgres:18",
            "Created": 100,
            "State": "running",
            "Labels": { "devcontainer.local_folder": "/secret/workspace" }
        }])
        .to_string();
        let inspect = serde_json::json!({
            "State": {
                "StartedAt": "1970-01-01T00:16:40Z",
                "Health": { "Status": "healthy" }
            },
            "Config": { "Env": ["SECRET=DO-NOT-EXPOSE"] },
            "Mounts": [{ "Source": "/secret/mount" }]
        })
        .to_string();
        let first_stats = serde_json::to_vec(&serde_json::json!({
            "read": "2023-05-18T14:00:00Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 1000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 10000,
                "online_cpus": 16
            },
            "memory_stats": {
                "usage": 1000,
                "limit": 2000,
                "stats": { "total_inactive_file": 250 }
            }
        }))
        .unwrap();
        let second_stats = serde_json::to_vec(&serde_json::json!({
            "read": "2023-05-18T14:00:00.100000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 2000, "percpu_usage": [2, 2] },
                "system_cpu_usage": 20000,
                "online_cpus": 16
            },
            "memory_stats": {
                "usage": 1000,
                "limit": 2000,
                "stats": { "total_inactive_file": 250 }
            }
        }))
        .unwrap();
        let (socket, server) = mock_sequence(
            "full-inventory",
            vec![
                ("GET /v1.41/_ping HTTP/1.1", "OK".to_owned()),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", list),
                (
                    "GET /v1.41/containers/0123456789abcdef/json HTTP/1.1",
                    inspect,
                ),
                (
                    "GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1",
                    String::from_utf8(first_stats).unwrap(),
                ),
                (
                    "GET /v1.41/containers/0123456789abcdef/stats?stream=false&one-shot=true HTTP/1.1",
                    String::from_utf8(second_stats).unwrap(),
                ),
            ],
        )
        .await;
        let config = DockerConfig {
            enabled: true,
            shared_services: vec![SharedServiceMapping {
                name: "shared-postgres".to_owned(),
                kind: moto_dev_center_core::SharedServiceKind::PostgreSql,
            }],
            socket_path: socket.0.clone(),
            ..DockerConfig::default()
        };
        let snapshot = collect_containers_at(&config, CollectionEnvironment::Host, 1_100_000).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Available);
        assert_eq!(snapshot.containers.len(), 1);
        let container = &snapshot.containers[0];
        assert_eq!(container.health, ContainerHealth::Healthy);
        assert_eq!(container.uptime_seconds, Some(100));
        assert_eq!(container.statistics.cpu_percent.value, Some(160.0));
        assert!(container.devcontainer);
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 5);
        let encoded = serde_json::to_string(&snapshot).unwrap();
        assert!(!encoded.contains("DO-NOT-EXPOSE"));
        assert!(!encoded.contains("/secret/mount"));
        assert!(!encoded.contains("/secret/workspace"));
    }

    #[tokio::test]
    async fn enrichment_timeout_preserves_inventory_and_marks_truncation() {
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/slow"],
            "Image": "fixture",
            "Created": 100,
            "State": "running",
            "Labels": {}
        }])
        .to_string();
        let path = socket_path("slow-enrichment");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = tokio::spawn(async move {
            for (expected, body, delay) in [
                ("GET /v1.41/_ping HTTP/1.1", "OK".to_owned(), 0),
                ("GET /v1.41/containers/json?all=1 HTTP/1.1", list, 0),
                (
                    "GET /v1.41/containers/0123456789abcdef/json HTTP/1.1",
                    "{\"State\":{}}".to_owned(),
                    200,
                ),
            ] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = [0_u8; 2048];
                let read = stream.read(&mut buffer).await.unwrap();
                assert!(String::from_utf8_lossy(&buffer[..read]).starts_with(expected));
                tokio::time::sleep(Duration::from_millis(delay)).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        let config = DockerConfig {
            enabled: true,
            timeout: Duration::from_millis(30),
            socket_path: path.clone(),
            ..DockerConfig::default()
        };
        let snapshot = collect_containers_at(&config, CollectionEnvironment::Host, 1).await;
        assert_eq!(snapshot.docker.status, DockerStatus::Available);
        assert_eq!(snapshot.containers.len(), 1);
        assert!(snapshot.truncated);
        assert_eq!(
            snapshot.containers[0].statistics.cpu_percent.status,
            MetricStatus::Unavailable
        );
        server.abort();
        let _ = std::fs::remove_file(path);
    }

    fn running_record() -> ContainerRecord {
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/stats-test"],
            "Image": "fixture",
            "Created": 100,
            "State": "running",
            "Labels": {}
        }]);
        parse_inventory(&serde_json::to_vec(&list).unwrap(), &[])
            .unwrap()
            .remove(0)
    }

    fn valid_stats() -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "read": "2023-05-18T14:00:00.000000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 2000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 20000,
                "online_cpus": 16
            },
            "precpu_stats": {
                "cpu_usage": { "total_usage": 1000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 10000,
                "online_cpus": 16
            },
            "memory_stats": {
                "usage": 1000,
                "limit": 2000,
                "stats": { "total_inactive_file": 250 }
            }
        }))
        .unwrap()
    }

    #[test]
    fn calculates_multicore_cpu_and_cgroup_memory_with_sample_time() {
        let mut container = running_record();
        apply_statistics(&mut container, &valid_stats());
        assert_eq!(container.statistics.cpu_percent.value, Some(160.0));
        assert_eq!(container.statistics.memory_used_bytes.value, Some(750));
        assert_eq!(container.statistics.memory_limit_bytes.value, Some(2000));
        assert_eq!(container.statistics.memory_usage_percent.value, Some(37.5));
        assert!(container.statistics.sampled_at_unix_ms.is_some());
    }

    #[test]
    fn two_sample_stats_without_precpu_stats_compute_cpu_and_memory() {
        let mut container = running_record();
        let first = serde_json::json!({
            "read": "2026-12-19T15:00:00.000000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 1000, "percpu_usage": [1, 1] },
                "system_cpu_usage": 10000,
                "online_cpus": 16
            },
            "memory_stats": { "usage": 900, "limit": 2000, "stats": { "inactive_file": 100 } }
        });
        let second = serde_json::json!({
            "read": "2026-12-19T15:00:00.100000000Z",
            "cpu_stats": {
                "cpu_usage": { "total_usage": 2000, "percpu_usage": [2, 2] },
                "system_cpu_usage": 20000,
                "online_cpus": 16
            },
            "memory_stats": { "usage": 1000, "limit": 2000, "stats": { "inactive_file": 250 } }
        });
        apply_statistics_two_samples(
            &mut container,
            &serde_json::to_vec(&first).unwrap(),
            &serde_json::to_vec(&second).unwrap(),
        );
        assert_eq!(container.statistics.cpu_percent.value, Some(160.0));
        assert_eq!(container.statistics.memory_used_bytes.value, Some(750));
        assert_eq!(container.statistics.memory_limit_bytes.value, Some(2000));
        assert_eq!(container.statistics.memory_usage_percent.value, Some(37.5));
        assert!(container.statistics.sampled_at_unix_ms.is_some());
    }

    #[test]
    fn zero_cpu_delta_is_available_zero_not_unavailable() {
        let mut container = running_record();
        let first = serde_json::json!({
            "read": "2026-12-19T15:00:00Z",
            "cpu_stats": { "cpu_usage": { "total_usage": 1000 }, "system_cpu_usage": 10000, "online_cpus": 8 },
            "memory_stats": { "usage": 0, "limit": 1000, "stats": {} }
        });
        let second = serde_json::json!({
            "read": "2026-12-19T15:00:00.100000000Z",
            "cpu_stats": { "cpu_usage": { "total_usage": 1000 }, "system_cpu_usage": 20000, "online_cpus": 8 },
            "memory_stats": { "usage": 0, "limit": 1000, "stats": {} }
        });
        apply_statistics_two_samples(
            &mut container,
            &serde_json::to_vec(&first).unwrap(),
            &serde_json::to_vec(&second).unwrap(),
        );
        assert_eq!(
            container.statistics.cpu_percent.status,
            MetricStatus::Available
        );
        assert_eq!(container.statistics.cpu_percent.value, Some(0.0));
        assert_eq!(
            container.statistics.memory_used_bytes.status,
            MetricStatus::Available
        );
        assert_eq!(container.statistics.memory_used_bytes.value, Some(0));
        assert_eq!(container.statistics.memory_usage_percent.value, Some(0.0));
    }

    #[test]
    fn cgroup_v2_inactive_file_and_multicore_cpu_are_supported() {
        let mut container = running_record();
        let first = serde_json::json!({
            "cpu_stats": { "cpu_usage": { "total_usage": 1000 }, "system_cpu_usage": 10000, "online_cpus": 8 },
            "memory_stats": { "usage": 1000, "limit": 4000, "stats": { "inactive_file": 500 } }
        });
        let second = serde_json::json!({
            "cpu_stats": { "cpu_usage": { "total_usage": 1500 }, "system_cpu_usage": 20000, "online_cpus": 8 },
            "memory_stats": { "usage": 2000, "limit": 4000, "stats": { "inactive_file": 500 } }
        });
        apply_statistics_two_samples(
            &mut container,
            &serde_json::to_vec(&first).unwrap(),
            &serde_json::to_vec(&second).unwrap(),
        );
        // (500/10000) * 8 * 100 = 40%
        assert_eq!(container.statistics.cpu_percent.value, Some(40.0));
        assert_eq!(container.statistics.memory_used_bytes.value, Some(1500));
        assert_eq!(container.statistics.memory_usage_percent.value, Some(37.5));
    }

    #[test]
    fn stats_fail_independently_and_preserve_memory_when_cpu_is_invalid() {
        let mut first = running_record();
        apply_statistics(&mut first, &valid_stats());
        let mut second = running_record();
        apply_statistics(&mut second, b"not-json");
        assert_eq!(first.statistics.cpu_percent.value, Some(160.0));
        assert_eq!(
            second.statistics.cpu_percent.status,
            MetricStatus::Unavailable
        );
        assert_eq!(
            second.statistics.memory_used_bytes.status,
            MetricStatus::Unavailable
        );

        let invalid_cpu: serde_json::Value = serde_json::from_slice(&valid_stats()).unwrap();
        let mut value = invalid_cpu;
        value["cpu_stats"]["cpu_usage"]["total_usage"] = serde_json::json!(500);
        value["memory_stats"]["limit"] = serde_json::json!(0);
        value["memory_stats"]["stats"] = serde_json::json!({ "inactive_file": 5000 });
        apply_statistics(&mut second, &serde_json::to_vec(&value).unwrap());
        assert_eq!(
            second.statistics.cpu_percent.status,
            MetricStatus::Unavailable
        );
        // Cache greater than usage is clamped rather than underflowing.
        assert_eq!(second.statistics.memory_used_bytes.value, Some(0));
        assert_eq!(
            second.statistics.memory_limit_bytes.status,
            MetricStatus::Unavailable
        );
        assert_eq!(
            second.statistics.memory_usage_percent.status,
            MetricStatus::Unavailable
        );
    }

    #[test]
    fn stopped_containers_do_not_report_usage() {
        let list = serde_json::json!([{
            "Id": "0123456789abcdef",
            "Names": ["/stopped"],
            "Image": "fixture",
            "Created": 100,
            "State": "exited",
            "Labels": {}
        }]);
        let mut container = parse_inventory(&serde_json::to_vec(&list).unwrap(), &[])
            .unwrap()
            .remove(0);
        apply_statistics(&mut container, &valid_stats());
        assert_eq!(
            container.statistics.cpu_percent.status,
            MetricStatus::NotApplicable
        );
        assert_eq!(
            container.statistics.memory_used_bytes.status,
            MetricStatus::NotApplicable
        );
        assert_eq!(container.statistics.sampled_at_unix_ms, None);
    }

    #[test]
    fn inventory_and_inspect_are_normalized_and_sensitive_metadata_is_dropped() {
        let mappings = vec![
            SharedServiceMapping {
                name: "shared-postgres".to_owned(),
                kind: moto_dev_center_core::SharedServiceKind::PostgreSql,
            },
            SharedServiceMapping {
                name: "cache".to_owned(),
                kind: moto_dev_center_core::SharedServiceKind::Redis,
            },
        ];
        let list = serde_json::json!([
            {
                "Id": "0123456789abcdef",
                "Names": ["/shared-postgres"],
                "Image": "postgres:18",
                "Created": 100,
                "State": "running",
                "Labels": {
                    "devcontainer.local_folder": "/secret/workspace",
                    "arbitrary": "SECRET-LABEL-VALUE"
                }
            },
            {
                "Id": "fedcba9876543210",
                "Names": ["/cache"],
                "Image": "redis:8",
                "Created": 200,
                "State": "exited",
                "Labels": {}
            },
            {
                "Id": "aaaaaaaaaaaaaaaa",
                "Names": ["/shared-postgres-child"],
                "Image": "custom",
                "Created": 300,
                "State": "paused",
                "Labels": {}
            },
            {
                "Id": "bbbbbbbbbbbbbbbb",
                "Names": [],
                "Image": "unknown",
                "Created": 400,
                "State": "future-state",
                "Labels": {}
            }
        ]);
        let mut containers =
            parse_inventory(&serde_json::to_vec(&list).unwrap(), &mappings).unwrap();
        assert_eq!(containers.len(), 4);
        assert_eq!(containers[0].name, "shared-postgres");
        assert_eq!(containers[0].state, ContainerState::Running);
        assert!(containers[0].devcontainer);
        assert_eq!(
            containers[0].shared_service,
            Some(moto_dev_center_core::SharedServiceKind::PostgreSql)
        );
        assert_eq!(containers[0].created_at_unix_ms, Some(100_000));
        assert_eq!(
            containers[1].statistics.cpu_percent.status,
            MetricStatus::NotApplicable
        );
        assert_eq!(containers[2].shared_service, None);
        assert_eq!(containers[3].state, ContainerState::Unknown);
        assert_eq!(containers[3].name, "bbbbbbbbbbbb");

        let inspect = serde_json::json!({
            "State": {
                "StartedAt": "1970-01-01T00:16:40Z",
                "Health": { "Status": "healthy" }
            },
            "Config": { "Env": ["PASSWORD=SECRET-INSPECT-VALUE"] },
            "Mounts": [{ "Source": "/secret/mount", "Contents": "SECRET-MOUNT-CONTENT" }]
        });
        apply_inspect_projection(
            &mut containers[0],
            &serde_json::to_vec(&inspect).unwrap(),
            1_100_000,
        )
        .unwrap();
        assert_eq!(containers[0].health, ContainerHealth::Healthy);
        assert_eq!(containers[0].uptime_seconds, Some(100));

        let no_health = serde_json::json!({
            "State": { "StartedAt": "2999-01-01T00:00:00Z" }
        });
        apply_inspect_projection(
            &mut containers[0],
            &serde_json::to_vec(&no_health).unwrap(),
            1_100_000,
        )
        .unwrap();
        assert_eq!(containers[0].health, ContainerHealth::None);
        assert_eq!(containers[0].uptime_seconds, None);

        let encoded = serde_json::to_string(&containers).unwrap();
        for forbidden in [
            "SECRET-LABEL-VALUE",
            "SECRET-INSPECT-VALUE",
            "SECRET-MOUNT-CONTENT",
            "/secret/workspace",
            "/secret/mount",
            "Labels",
            "Mounts",
            "Env",
        ] {
            assert!(!encoded.contains(forbidden));
        }
    }

    #[tokio::test]
    async fn rejects_invalid_ids_without_opening_a_socket() {
        let client = DockerClient::new(socket_path("invalid-id"), Duration::from_secs(1));
        for id in [
            "short",
            "0123456789ABCD",
            "../0123456789ab",
            "0123456789ab/",
        ] {
            assert!(client.inspect(id).await.is_err());
            assert!(client.stats(id).await.is_err());
        }
    }

    #[tokio::test]
    async fn rejects_status_malformed_json_timeout_oversize_and_refusal() {
        let (socket, server) = mock_response(
            "status",
            "GET /v1.41/_ping HTTP/1.1",
            500,
            "secret daemon detail".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        let error = DockerClient::new(socket.0.clone(), Duration::from_secs(1))
            .ping()
            .await
            .expect_err("non-200 fails");
        assert_eq!(error.to_string(), "Docker returned HTTP 500");
        assert!(!error.to_string().contains("secret"));
        server.await.unwrap();

        let (socket, server) = mock_response(
            "malformed",
            "GET /v1.41/containers/json?all=1 HTTP/1.1",
            200,
            "not-json".to_owned(),
            false,
            Duration::ZERO,
        )
        .await;
        assert!(
            DockerClient::new(socket.0.clone(), Duration::from_secs(1))
                .list()
                .await
                .is_err()
        );
        server.await.unwrap();

        let (socket, server) = mock_response(
            "timeout",
            "GET /v1.41/_ping HTTP/1.1",
            200,
            "OK".to_owned(),
            false,
            Duration::from_millis(200),
        )
        .await;
        assert!(
            DockerClient::new(socket.0.clone(), Duration::from_millis(10))
                .ping()
                .await
                .is_err()
        );
        server.abort();

        let (socket, server) = mock_response(
            "oversize",
            "GET /v1.41/containers/json?all=1 HTTP/1.1",
            200,
            "x".repeat(MAX_DOCKER_RESPONSE_BYTES + 1),
            false,
            Duration::ZERO,
        )
        .await;
        assert!(
            DockerClient::new(socket.0.clone(), Duration::from_secs(1))
                .list()
                .await
                .is_err()
        );
        server.abort();

        let error = DockerClient::new(socket_path("refused"), Duration::from_millis(20))
            .list()
            .await
            .expect_err("missing socket fails");
        assert_eq!(error.to_string(), "Docker request failed");
    }
}
