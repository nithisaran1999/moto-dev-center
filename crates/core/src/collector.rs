//! Collector domain contracts shared by the API and the collector process.

use serde::{Deserialize, Serialize};

/// Version of the collector Unix socket JSON protocol.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum accepted size of a protocol request line in bytes.
pub const MAX_REQUEST_BYTES: usize = 4096;
/// Maximum accepted size of a protocol response line in bytes.
pub const MAX_RESPONSE_BYTES: usize = 65_536;

/// Where a snapshot was collected from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionEnvironment {
    /// Collected natively on the host.
    Host,
    /// Collected inside a container.
    Container,
}

/// Basic read-only host information collected from fixed local sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSnapshot {
    /// Collection time as milliseconds since the Unix epoch.
    pub collected_at_unix_ms: u64,
    /// Whether collection ran on the host or inside a container.
    pub environment: CollectionEnvironment,
    /// Machine hostname.
    pub hostname: String,
    /// Operating system name.
    pub os_name: String,
    /// Operating system version, when available.
    pub os_version: Option<String>,
    /// System uptime in whole seconds.
    pub uptime_seconds: u64,
}

/// Freshness of the cached snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotFreshness {
    /// Snapshot age is within the configured stale threshold.
    Fresh,
    /// Snapshot age exceeds the configured stale threshold.
    Stale,
    /// No snapshot has ever been cached.
    Unavailable,
}

/// Collector connectivity details from the latest refresh attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectorConnectivity {
    /// Whether the latest refresh attempt succeeded.
    pub connected: bool,
    /// Time of the latest refresh attempt as milliseconds since the Unix epoch.
    pub last_attempt_unix_ms: Option<u64>,
    /// Time of the latest successful refresh as milliseconds since the Unix epoch.
    pub last_success_unix_ms: Option<u64>,
    /// Latest refresh error, when disconnected.
    pub last_error: Option<String>,
}

/// Response body for `GET /api/collector/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectorStatusResponse {
    /// Collector connectivity state.
    pub collector: CollectorConnectivity,
    /// Freshness of the cached snapshot.
    pub freshness: SnapshotFreshness,
    /// Age of the cached snapshot in whole seconds.
    pub snapshot_age_seconds: Option<u64>,
    /// Cached host snapshot, when available.
    pub snapshot: Option<HostSnapshot>,
}

/// Supported protocol request methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolMethod {
    /// Collect and return a fresh host snapshot.
    GetSnapshot,
}

/// Request sent from the API to the collector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolRequest {
    /// Protocol version used by the request.
    pub protocol_version: u32,
    /// Caller-supplied request identifier.
    pub request_id: String,
    /// Requested method.
    pub method: ProtocolMethod,
}

/// Stable protocol error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolErrorCode {
    /// Request JSON or required fields were invalid.
    InvalidRequest,
    /// Request exceeded the maximum allowed size.
    RequestTooLarge,
    /// Request protocol version is not supported.
    UnsupportedProtocolVersion,
    /// Request method is not supported.
    UnsupportedMethod,
    /// Host information could not be collected.
    CollectionFailed,
    /// Unexpected internal collector error.
    InternalError,
}

/// Outcome of a protocol request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ProtocolResult {
    /// Successful snapshot response.
    Ok {
        /// Collected host snapshot.
        snapshot: HostSnapshot,
    },
    /// Structured protocol error response.
    Error {
        /// Stable error code.
        code: ProtocolErrorCode,
        /// Human-readable error message.
        message: String,
    },
}

/// Response sent from the collector to the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolResponse {
    /// Protocol version used by the response.
    pub protocol_version: u32,
    /// Matching request identifier when the request was parseable.
    pub request_id: Option<String>,
    /// Result payload or structured error.
    pub result: ProtocolResult,
}

impl ProtocolResponse {
    /// Build a successful snapshot response.
    #[must_use]
    pub fn ok(request_id: impl Into<String>, snapshot: HostSnapshot) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id: Some(request_id.into()),
            result: ProtocolResult::Ok { snapshot },
        }
    }

    /// Build a structured error response.
    #[must_use]
    pub fn error(
        request_id: Option<String>,
        code: ProtocolErrorCode,
        message: impl Into<String>,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            result: ProtocolResult::Error {
                code,
                message: message.into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> HostSnapshot {
        HostSnapshot {
            collected_at_unix_ms: 1_700_000_000_000,
            environment: CollectionEnvironment::Container,
            hostname: "dev-container".to_owned(),
            os_name: "Arch Linux".to_owned(),
            os_version: Some("rolling".to_owned()),
            uptime_seconds: 42,
        }
    }

    #[test]
    fn host_snapshot_round_trips_with_expected_json_fields() {
        let snapshot = sample_snapshot();
        let value = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert_eq!(value["collected_at_unix_ms"], 1_700_000_000_000_u64);
        assert_eq!(value["environment"], "container");
        assert_eq!(value["hostname"], "dev-container");
        assert_eq!(value["os_name"], "Arch Linux");
        assert_eq!(value["os_version"], "rolling");
        assert_eq!(value["uptime_seconds"], 42);

        let decoded: HostSnapshot = serde_json::from_value(value).expect("snapshot deserializes");
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn optional_os_version_serializes_as_null() {
        let snapshot = HostSnapshot {
            os_version: None,
            environment: CollectionEnvironment::Host,
            ..sample_snapshot()
        };
        let value = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert_eq!(value["environment"], "host");
        assert!(value["os_version"].is_null());
        let decoded: HostSnapshot = serde_json::from_value(value).expect("snapshot deserializes");
        assert_eq!(decoded.os_version, None);
        assert_eq!(decoded.environment, CollectionEnvironment::Host);
    }

    #[test]
    fn protocol_request_and_response_round_trip() {
        let request = ProtocolRequest {
            protocol_version: PROTOCOL_VERSION,
            request_id: "req-1".to_owned(),
            method: ProtocolMethod::GetSnapshot,
        };
        let request_value = serde_json::to_value(&request).expect("request serializes");
        assert_eq!(request_value["protocol_version"], 1);
        assert_eq!(request_value["request_id"], "req-1");
        assert_eq!(request_value["method"], "get_snapshot");
        let decoded: ProtocolRequest =
            serde_json::from_value(request_value).expect("request deserializes");
        assert_eq!(decoded, request);

        let response = ProtocolResponse::ok("req-1", sample_snapshot());
        let response_value = serde_json::to_value(&response).expect("response serializes");
        assert_eq!(response_value["protocol_version"], 1);
        assert_eq!(response_value["request_id"], "req-1");
        assert_eq!(response_value["result"]["status"], "ok");
        assert_eq!(
            response_value["result"]["snapshot"]["environment"],
            "container"
        );
        let decoded: ProtocolResponse =
            serde_json::from_value(response_value).expect("response deserializes");
        assert_eq!(decoded, response);
    }

    #[test]
    fn protocol_error_response_serializes_code() {
        let response = ProtocolResponse::error(
            None,
            ProtocolErrorCode::UnsupportedProtocolVersion,
            "unsupported protocol version",
        );
        let value = serde_json::to_value(&response).expect("response serializes");
        assert_eq!(value["request_id"], serde_json::Value::Null);
        assert_eq!(value["result"]["status"], "error");
        assert_eq!(value["result"]["code"], "unsupported_protocol_version");
        assert_eq!(value["result"]["message"], "unsupported protocol version");
        let decoded: ProtocolResponse =
            serde_json::from_value(value).expect("response deserializes");
        assert_eq!(decoded, response);
    }

    #[test]
    fn collector_status_round_trips_and_serializes_freshness() {
        let status = CollectorStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: Some(1_700_000_000_500),
                last_success_unix_ms: Some(1_700_000_000_000),
                last_error: Some("connection refused".to_owned()),
            },
            freshness: SnapshotFreshness::Stale,
            snapshot_age_seconds: Some(31),
            snapshot: Some(sample_snapshot()),
        };
        let value = serde_json::to_value(&status).expect("status serializes");
        assert_eq!(value["collector"]["connected"], false);
        assert_eq!(value["collector"]["last_error"], "connection refused");
        assert_eq!(value["freshness"], "stale");
        assert_eq!(value["snapshot_age_seconds"], 31);
        assert_eq!(value["snapshot"]["environment"], "container");
        let decoded: CollectorStatusResponse =
            serde_json::from_value(value).expect("status deserializes");
        assert_eq!(decoded, status);

        for (freshness, expected) in [
            (SnapshotFreshness::Fresh, "fresh"),
            (SnapshotFreshness::Stale, "stale"),
            (SnapshotFreshness::Unavailable, "unavailable"),
        ] {
            assert_eq!(
                serde_json::to_value(freshness).expect("freshness serializes"),
                expected
            );
        }
    }

    #[test]
    fn status_optional_fields_serialize_as_null() {
        let status = CollectorStatusResponse {
            collector: CollectorConnectivity {
                connected: false,
                last_attempt_unix_ms: None,
                last_success_unix_ms: None,
                last_error: None,
            },
            freshness: SnapshotFreshness::Unavailable,
            snapshot_age_seconds: None,
            snapshot: None,
        };
        let value = serde_json::to_value(&status).expect("status serializes");
        assert!(value["collector"]["last_attempt_unix_ms"].is_null());
        assert!(value["collector"]["last_success_unix_ms"].is_null());
        assert!(value["collector"]["last_error"].is_null());
        assert!(value["snapshot_age_seconds"].is_null());
        assert!(value["snapshot"].is_null());
        let decoded: CollectorStatusResponse =
            serde_json::from_value(value).expect("status deserializes");
        assert_eq!(decoded, status);
    }
}
