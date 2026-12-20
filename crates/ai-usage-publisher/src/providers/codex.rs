//! ChatGPT / Codex official App Server read-only JSON-RPC adapter.

use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use moto_dev_center_core::{
    AI_USAGE_PROVIDER_CODEX, AiUsageAccountDailyRow, AiUsageAccountSummary, AiUsageCostBasis,
    AiUsageCostStatus, AiUsageLimitWindow,
};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::providers::ProviderError;
use crate::store::{
    record_integration_failure, record_integration_success, replace_meters, upsert_account_daily,
    upsert_account_summary,
};

const ALLOWED_METHODS: [&str; 3] = [
    "account/read",
    "account/rateLimits/read",
    "account/usage/read",
];
const MAX_RPC_FRAME_BYTES: usize = 262_144;
const MAX_DAILY_BUCKETS: usize = 5000;

/// Bounded JSON-RPC transport for Codex App Server.
pub trait CodexRpc {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, ProviderError>;
    fn notify(&mut self, method: &str, params: Value) -> Result<(), ProviderError>;
}

/// State parsed from Codex App Server.
#[derive(Debug, Clone, Default)]
pub struct CodexReport {
    pub plan: Option<String>,
    pub windows: Vec<AiUsageLimitWindow>,
    pub summary: Option<AiUsageAccountSummary>,
    pub daily: Vec<AiUsageAccountDailyRow>,
    pub usage_unsupported: bool,
}

/// Allowlisted read-only Codex App Server session.
pub struct ReadOnlyCodexSession<R: CodexRpc> {
    rpc: R,
}

impl<R: CodexRpc> ReadOnlyCodexSession<R> {
    pub fn open(mut rpc: R) -> Result<Self, ProviderError> {
        rpc.request(
            "initialize",
            json!({
                "clientInfo": {
                    "name": "moto-ai-usage-publisher",
                    "title": "Moto Dev Center AI Usage Publisher",
                    "version": moto_dev_center_core::SERVICE_VERSION,
                }
            }),
        )?;
        rpc.notify("initialized", json!({}))?;
        Ok(Self { rpc })
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, ProviderError> {
        if !ALLOWED_METHODS.contains(&method) {
            return Err(ProviderError::unsupported(
                "codex_method",
                "Codex App Server method is not allowlisted",
            ));
        }
        self.rpc.request(method, params)
    }

    pub fn read(&mut self) -> Result<CodexReport, ProviderError> {
        let account = self
            .call("account/read", json!({"refreshToken": false}))
            .unwrap_or(Value::Null);
        let plan = extract_plan(&account);
        let limits = self.call("account/rateLimits/read", json!({}))?;
        let windows = parse_rate_limits(&limits)?;
        let mut report = CodexReport {
            plan,
            windows,
            summary: None,
            daily: Vec::new(),
            usage_unsupported: false,
        };
        match self.call("account/usage/read", json!({})) {
            Ok(usage) => {
                let (summary, daily) = parse_account_usage(&usage)?;
                report.summary = summary;
                report.daily = daily;
            }
            Err(error) if error.unsupported => {
                report.usage_unsupported = true;
            }
            Err(error) if is_usage_auth_unsupported(&error) => {
                report.usage_unsupported = true;
            }
            Err(error) if error.category == "codex_method_not_found" => {
                report.usage_unsupported = true;
            }
            Err(error) => return Err(error),
        }
        Ok(report)
    }
}

fn is_usage_auth_unsupported(error: &ProviderError) -> bool {
    error.unsupported
        || error.message.to_ascii_lowercase().contains("chatgpt")
            && error.message.to_ascii_lowercase().contains("auth")
}

fn extract_plan(value: &Value) -> Option<String> {
    let plan = value
        .get("account")
        .and_then(|account| account.get("planType"))
        .or_else(|| value.get("planType"))
        .or_else(|| value.get("account").and_then(|account| account.get("plan")))
        .and_then(Value::as_str)?;
    let trimmed = plan.trim();
    if trimmed.is_empty() || trimmed.len() > 64 || trimmed.chars().any(char::is_control) {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Parse Codex rateLimits/read response into normalized limit windows.
pub fn parse_rate_limits(value: &Value) -> Result<Vec<AiUsageLimitWindow>, ProviderError> {
    let mut buckets: Vec<(String, Value)> = Vec::new();
    if let Some(map) = value.get("rateLimitsByLimitId").and_then(Value::as_object) {
        for (key, bucket) in map {
            if bucket.is_object() {
                buckets.push((key.clone(), bucket.clone()));
            }
        }
    } else if let Some(bucket) = value.get("rateLimits").filter(|v| v.is_object()) {
        let key = bucket
            .get("limitId")
            .and_then(Value::as_str)
            .unwrap_or("codex")
            .to_owned();
        buckets.push((key, bucket.clone()));
    }
    let mut windows = Vec::new();
    for (bucket_key, bucket) in buckets {
        let limit_id = bucket
            .get("limitId")
            .and_then(Value::as_str)
            .unwrap_or(&bucket_key)
            .to_owned();
        let limit_name = bucket
            .get("limitName")
            .and_then(Value::as_str)
            .unwrap_or("");
        let reached = bucket
            .get("rateLimitReachedType")
            .and_then(Value::as_str)
            .is_some();
        for slot in ["primary", "secondary"] {
            let Some(limit) = bucket.get(slot).and_then(Value::as_object) else {
                continue;
            };
            let used = limit
                .get("usedPercent")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
                .ok_or_else(|| {
                    ProviderError::new("codex_malformed", "Codex usedPercent is invalid", false)
                })?;
            let duration = limit
                .get("windowDurationMins")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v > 0 && *v <= 525_600);
            let resets = limit.get("resetsAt").and_then(Value::as_u64);
            let label = if limit_name.is_empty() {
                format!("{limit_id} {slot}")
            } else {
                format!("{limit_name} {slot}")
            };
            windows.push(AiUsageLimitWindow {
                key: format!("{limit_id}:{slot}"),
                label,
                status: if reached {
                    "rate-limited".to_owned()
                } else {
                    "ok".to_owned()
                },
                used_percent: Some(used),
                remaining_percent: Some(100.0 - used),
                resets_at_unix_sec: resets,
                window_duration_minutes: duration,
            });
        }
    }
    if windows.len() > 64 {
        return Err(ProviderError::new(
            "codex_malformed",
            "too many Codex limit windows",
            false,
        ));
    }
    Ok(windows)
}

/// Parse Codex account/usage/read response.
pub fn parse_account_usage(
    value: &Value,
) -> Result<(Option<AiUsageAccountSummary>, Vec<AiUsageAccountDailyRow>), ProviderError> {
    let summary = value
        .get("summary")
        .and_then(Value::as_object)
        .map(|summary| AiUsageAccountSummary {
            lifetime_tokens: summary.get("lifetimeTokens").and_then(Value::as_u64),
            peak_daily_tokens: summary.get("peakDailyTokens").and_then(Value::as_u64),
            longest_running_turn_sec: summary.get("longestRunningTurnSec").and_then(Value::as_u64),
            current_streak_days: summary.get("currentStreakDays").and_then(Value::as_u64),
            longest_streak_days: summary.get("longestStreakDays").and_then(Value::as_u64),
        });
    let mut daily = Vec::new();
    match value.get("dailyUsageBuckets") {
        None | Some(Value::Null) => {}
        Some(Value::Array(buckets)) => {
            if buckets.len() > MAX_DAILY_BUCKETS {
                return Err(ProviderError::new(
                    "codex_malformed",
                    "too many Codex daily buckets",
                    false,
                ));
            }
            let mut map: std::collections::BTreeMap<String, u64> =
                std::collections::BTreeMap::new();
            for bucket in buckets {
                let Some(object) = bucket.as_object() else {
                    return Err(ProviderError::new(
                        "codex_malformed",
                        "Codex daily bucket is invalid",
                        false,
                    ));
                };
                let day = object
                    .get("startDate")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ProviderError::new(
                            "codex_malformed",
                            "Codex daily bucket missing startDate",
                            false,
                        )
                    })?;
                if moto_dev_center_core::validate_day(day).is_err() {
                    return Err(ProviderError::new(
                        "codex_malformed",
                        "Codex daily bucket has invalid date",
                        false,
                    ));
                }
                let tokens = object
                    .get("tokens")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| {
                        ProviderError::new(
                            "codex_malformed",
                            "Codex daily bucket missing tokens",
                            false,
                        )
                    })?;
                let entry = map.entry(day.to_owned()).or_insert(0);
                *entry = entry.saturating_add(tokens);
            }
            for (day, tokens) in map {
                daily.push(AiUsageAccountDailyRow {
                    day,
                    provider_name: None,
                    model: None,
                    requests: None,
                    total_tokens: Some(tokens),
                    input_tokens: None,
                    output_tokens: None,
                    cache_read_tokens: None,
                    cache_write_tokens_5m: None,
                    cache_write_tokens_1h: None,
                    cache_write_tokens: None,
                    cost_nano_usd: None,
                    cost_status: AiUsageCostStatus::Unavailable,
                    cost_basis: AiUsageCostBasis::Unavailable,
                });
            }
        }
        Some(_) => {
            return Err(ProviderError::new(
                "codex_malformed",
                "Codex dailyUsageBuckets has invalid type",
                false,
            ));
        }
    }
    Ok((summary, daily))
}

/// Production stdio JSON-RPC transport for `codex app-server --listen stdio://`.
pub struct StdioCodexRpc {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Result<Value, String>>,
    timeout: Duration,
    next_id: u64,
}

impl StdioCodexRpc {
    pub fn spawn(
        binary: &Path,
        codex_home: Option<&Path>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        if !binary.is_absolute() || binary.starts_with("/srv/pi") {
            return Err(ProviderError::new(
                "codex_config",
                "Codex binary path is unsafe",
                false,
            ));
        }
        if let Some(home) = codex_home {
            validate_codex_home(home)?;
        }
        let mut command = Command::new(binary);
        command
            .arg("app-server")
            .arg("--listen")
            .arg("stdio://")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(home) = codex_home {
            command.env("CODEX_HOME", home);
        }
        let mut child = command.spawn().map_err(|_| {
            ProviderError::new(
                "codex_missing",
                "Codex binary is missing or could not be started",
                false,
            )
        })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            ProviderError::new("codex_spawn", "Codex app-server stdin unavailable", false)
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            ProviderError::new("codex_spawn", "Codex app-server stdout unavailable", false)
        })?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            let mut chunk = [0_u8; 1024];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => {
                        if !line.is_empty() {
                            let _ = tx.send(Err("truncated JSON-RPC frame".to_owned()));
                        }
                        return;
                    }
                    Ok(read) => {
                        for byte in &chunk[..read] {
                            if *byte == b'\n' {
                                if !line.is_empty() {
                                    let text = String::from_utf8_lossy(&line).to_string();
                                    match serde_json::from_str::<Value>(&text) {
                                        Ok(value) => {
                                            if tx.send(Ok(value)).is_err() {
                                                return;
                                            }
                                        }
                                        Err(_) => {
                                            let _ =
                                                tx.send(Err("malformed JSON-RPC frame".to_owned()));
                                        }
                                    }
                                    line.clear();
                                }
                            } else {
                                line.push(*byte);
                                if line.len() > MAX_RPC_FRAME_BYTES {
                                    let _ = tx
                                        .send(Err("JSON-RPC frame exceeded size bound".to_owned()));
                                    return;
                                }
                            }
                        }
                    }
                    Err(_) => return,
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            rx,
            timeout,
            next_id: 1,
        })
    }

    fn write_message(&mut self, value: &Value) -> Result<(), ProviderError> {
        let mut bytes = serde_json::to_vec(value).map_err(|_| {
            ProviderError::new("codex_protocol", "failed to encode JSON-RPC request", false)
        })?;
        bytes.push(b'\n');
        if bytes.len() > MAX_RPC_FRAME_BYTES {
            return Err(ProviderError::new(
                "codex_protocol",
                "JSON-RPC request exceeded size bound",
                false,
            ));
        }
        self.stdin
            .write_all(&bytes)
            .and_then(|()| self.stdin.flush())
            .map_err(|_| {
                ProviderError::new(
                    "codex_protocol",
                    "Codex app-server stdin write failed",
                    true,
                )
            })
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, ProviderError> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.write_message(&json!({"method": method, "id": id, "params": params}))?;
        let deadline = Instant::now() + self.timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ProviderError::new(
                    "codex_timeout",
                    "Codex app-server request timed out",
                    true,
                ));
            }
            let message = match self.rx.recv_timeout(remaining) {
                Ok(Ok(value)) => value,
                Ok(Err(message)) => {
                    return Err(ProviderError::new("codex_protocol", message, true));
                }
                Err(_) => {
                    return Err(ProviderError::new(
                        "codex_timeout",
                        "Codex app-server request timed out",
                        true,
                    ));
                }
            };
            // Reject and terminate on unexpected server requests; ignore notifications.
            if message.get("method").is_some() && message.get("id").is_some() {
                return Err(ProviderError::new(
                    "codex_unexpected_request",
                    "Codex app-server issued an unexpected server request",
                    false,
                ));
            }
            if message.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                let code = error.get("code").and_then(Value::as_i64);
                let text = error.get("message").and_then(Value::as_str).unwrap_or("");
                let lower = text.to_ascii_lowercase();
                if code == Some(-32601)
                    || lower.contains("method not found")
                    || lower.contains("unknown method")
                {
                    return Err(ProviderError::unsupported(
                        "codex_method_not_found",
                        "Codex App Server method is unsupported by this version",
                    ));
                }
                if lower.contains("auth")
                    || lower.contains("login")
                    || lower.contains("unauthorized")
                    || lower.contains("api key")
                    || lower.contains("chatgpt")
                {
                    return Err(ProviderError::new(
                        "codex_auth",
                        "Codex App Server authentication is missing, expired, or unsupported for this method",
                        false,
                    ));
                }
                return Err(ProviderError::new(
                    "codex_rpc",
                    "Codex App Server returned an error",
                    true,
                ));
            }
            return message.get("result").cloned().ok_or_else(|| {
                ProviderError::new("codex_protocol", "Codex response missing result", false)
            });
        }
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), ProviderError> {
        self.write_message(&json!({"method": method, "params": params}))
    }
}

impl CodexRpc for StdioCodexRpc {
    fn request(&mut self, method: &str, params: Value) -> Result<Value, ProviderError> {
        StdioCodexRpc::request(self, method, params)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), ProviderError> {
        StdioCodexRpc::notify(self, method, params)
    }
}

impl Drop for StdioCodexRpc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn validate_codex_home(home: &Path) -> Result<(), ProviderError> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if !home.is_absolute() || home.starts_with("/srv/pi") || home.starts_with("/home") {
        return Err(ProviderError::new(
            "codex_config",
            "Codex home must be outside home and /srv/pi",
            false,
        ));
    }
    if !home.exists() {
        std::fs::create_dir_all(home).map_err(|_| {
            ProviderError::new(
                "codex_config",
                "isolated Codex home could not be created",
                false,
            )
        })?;
        let _ = std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700));
    }
    let metadata = std::fs::symlink_metadata(home).map_err(|_| {
        ProviderError::new("codex_config", "isolated Codex home is unreadable", false)
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(ProviderError::new(
            "codex_config",
            "isolated Codex home must be a real directory",
            false,
        ));
    }
    let uid = crate::config::effective_uid();
    if metadata.uid() != uid || (metadata.permissions().mode() & 0o7777) != 0o700 {
        return Err(ProviderError::new(
            "codex_config",
            "isolated Codex home must be owner-only 0700",
            false,
        ));
    }
    Ok(())
}

/// Synchronize ChatGPT/Codex rate limits and account usage through an allowlisted session.
pub fn sync_codex<R: CodexRpc>(
    connection: &mut Connection,
    rpc: R,
    now_unix_ms: u64,
) -> Result<(), ProviderError> {
    let supported = ["limits", "daily_tokens", "lifetime_summary"];
    let unsupported = [
        "provider_model_breakdown",
        "requests",
        "cache_tokens",
        "reported_cost",
    ];
    let mut session = ReadOnlyCodexSession::open(rpc)?;
    let report = session.read()?;
    let packed: Vec<(String, String, String, AiUsageLimitWindow)> = report
        .windows
        .iter()
        .map(|window| {
            (
                window.key.clone(),
                window.label.clone(),
                window.status.clone(),
                window.clone(),
            )
        })
        .collect();
    replace_meters(
        connection,
        AI_USAGE_PROVIDER_CODEX,
        report.plan.as_deref(),
        &packed,
        now_unix_ms,
    )
    .map_err(|_| ProviderError::new("store", "AI usage store meter write failed", false))?;
    upsert_account_daily(
        connection,
        AI_USAGE_PROVIDER_CODEX,
        &report.daily,
        now_unix_ms,
    )
    .map_err(|_| ProviderError::new("store", "AI usage store account write failed", false))?;
    if let Some(summary) = &report.summary {
        upsert_account_summary(connection, AI_USAGE_PROVIDER_CODEX, summary, now_unix_ms).map_err(
            |_| ProviderError::new("store", "AI usage store summary write failed", false),
        )?;
    }
    let unsupported_list: Vec<&str> = if report.usage_unsupported {
        let mut list = unsupported.to_vec();
        list.push("account_usage");
        list
    } else {
        unsupported.to_vec()
    };
    record_integration_success(
        connection,
        AI_USAGE_PROVIDER_CODEX,
        now_unix_ms,
        &supported,
        &unsupported_list,
    )
    .map_err(|_| ProviderError::new("store", "AI usage store integration write failed", false))?;
    Ok(())
}

/// Convenience for callers that need to record a failure when spawning Codex fails.
pub fn record_codex_spawn_failure(
    connection: &Connection,
    now_unix_ms: u64,
    error: &ProviderError,
) {
    let _ = record_integration_failure(
        connection,
        AI_USAGE_PROVIDER_CODEX,
        now_unix_ms,
        None,
        &error.message,
        &["limits", "daily_tokens", "lifetime_summary"],
        &[
            "provider_model_breakdown",
            "requests",
            "cache_tokens",
            "reported_cost",
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct MockRpc {
        responses: VecDeque<Result<Value, ProviderError>>,
        calls: Vec<(String, Value)>,
    }
    impl CodexRpc for MockRpc {
        fn request(&mut self, method: &str, params: Value) -> Result<Value, ProviderError> {
            self.calls.push((method.to_owned(), params));
            self.responses
                .pop_front()
                .unwrap_or_else(|| Err(ProviderError::new("mock", "no response", false)))
        }
        fn notify(&mut self, method: &str, params: Value) -> Result<(), ProviderError> {
            self.calls.push((method.to_owned(), params));
            Ok(())
        }
    }

    fn limit_bucket() -> Value {
        json!({
            "rateLimits": {
                "limitId": "codex",
                "limitName": null,
                "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": 1730947200},
                "secondary": {"usedPercent": 40, "windowDurationMins": 10080, "resetsAt": 1731547200},
                "rateLimitReachedType": null
            },
            "rateLimitsByLimitId": {
                "codex": {
                    "limitId": "codex",
                    "limitName": null,
                    "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": 1730947200},
                    "secondary": {"usedPercent": 40, "windowDurationMins": 10080, "resetsAt": 1731547200}
                }
            }
        })
    }

    #[test]
    fn session_uses_only_allowlisted_methods_with_handshake() {
        let rpc = MockRpc {
            responses: VecDeque::from(vec![
                Ok(json!({})),
                Ok(json!({"account": {"type": "chatgpt", "planType": "plus"}})),
                Ok(limit_bucket()),
                Ok(json!({
                    "summary": {"lifetimeTokens": 1234567, "peakDailyTokens": null},
                    "dailyUsageBuckets": [{"startDate": "2026-06-18", "tokens": 12345}]
                })),
            ]),
            calls: Vec::new(),
        };
        let mut session = ReadOnlyCodexSession::open(rpc).expect("open");
        let report = session.read().expect("read");
        assert_eq!(report.plan.as_deref(), Some("plus"));
        assert_eq!(report.windows.len(), 2);
        assert_eq!(
            report.summary.as_ref().unwrap().lifetime_tokens,
            Some(1234567)
        );
        assert_eq!(report.summary.as_ref().unwrap().peak_daily_tokens, None);
        assert_eq!(report.daily.len(), 1);
        assert_eq!(report.daily[0].total_tokens, Some(12345));
        assert_eq!(report.daily[0].requests, None);
        let methods: Vec<&str> = session.rpc.calls.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(
            methods,
            vec![
                "initialize",
                "initialized",
                "account/read",
                "account/rateLimits/read",
                "account/usage/read"
            ]
        );
        assert!(
            methods
                .iter()
                .all(|m| *m == "initialize" || *m == "initialized" || ALLOWED_METHODS.contains(m))
        );
    }

    #[test]
    fn unsupported_usage_method_still_returns_rate_limits() {
        let rpc = MockRpc {
            responses: VecDeque::from(vec![
                Ok(json!({})),
                Ok(json!({})),
                Ok(limit_bucket()),
                Err(ProviderError::unsupported(
                    "codex_method_not_found",
                    "method not found",
                )),
            ]),
            calls: Vec::new(),
        };
        let mut session = ReadOnlyCodexSession::open(rpc).unwrap();
        let report = session.read().unwrap();
        assert!(report.usage_unsupported);
        assert_eq!(report.windows.len(), 2);
        assert!(report.daily.is_empty());
    }

    #[test]
    fn non_allowlisted_method_is_rejected_without_calling_rpc() {
        let rpc = MockRpc {
            responses: VecDeque::from(vec![Ok(json!({}))]),
            calls: Vec::new(),
        };
        let mut session = ReadOnlyCodexSession::open(rpc).unwrap();
        let error = session.call("thread/start", json!({})).unwrap_err();
        assert!(error.unsupported);
        assert_eq!(session.rpc.calls.len(), 2);
    }

    #[test]
    fn missing_binary_and_expired_auth_fail_closed() {
        let error = StdioCodexRpc::spawn(
            Path::new("/nonexistent/moto-codex-test-binary"),
            None,
            Duration::from_millis(100),
        )
        .err()
        .expect("missing binary must fail");
        assert_eq!(error.category, "codex_missing");
        assert!(!error.message.contains("nonexistent"));

        let rpc = MockRpc {
            responses: VecDeque::from(vec![
                Ok(json!({})),
                Ok(json!({})),
                Err(ProviderError::new(
                    "codex_auth",
                    "Codex App Server authentication is missing, expired, or unsupported for this method",
                    false,
                )),
            ]),
            calls: Vec::new(),
        };
        let mut session = ReadOnlyCodexSession::open(rpc).unwrap();
        let error = session.read().unwrap_err();
        assert_eq!(error.category, "codex_auth");
        assert!(!error.message.contains("token"));
    }

    #[test]
    fn isolated_codex_home_requires_owner_only_real_directory() {
        use std::os::unix::fs::PermissionsExt;
        let id = std::process::id();
        let root = std::env::temp_dir().join(format!("moto-codex-home-{id}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(validate_codex_home(&root).is_err());
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        validate_codex_home(&root).unwrap();
        let link = root.with_extension("link");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(validate_codex_home(&link).is_err());
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_invalid_rate_limit_values() {
        let bad = json!({"rateLimitsByLimitId": {"codex": {"limitId": "codex", "primary": {"usedPercent": 101, "windowDurationMins": 300, "resetsAt": 1}}}});
        assert!(parse_rate_limits(&bad).is_err());
        let null_usage = json!({"summary": null, "dailyUsageBuckets": null});
        let (summary, daily) = parse_account_usage(&null_usage).unwrap();
        assert!(summary.is_none());
        assert!(daily.is_empty());
    }
}
