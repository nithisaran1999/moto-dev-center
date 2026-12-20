//! OpenCode Go / Go Plus official usage meter and usage export adapter.

use std::io::Read;
use std::time::Duration;

use moto_dev_center_core::{
    AI_USAGE_PROVIDER_OPENCODE, AiUsageAccountDailyRow, AiUsageCostBasis, AiUsageCostStatus,
    AiUsageLimitWindow,
};
use rusqlite::Connection;
use serde_json::Value;

use crate::config::OpenCodeConfig;
use crate::providers::{ProviderError, parse_rfc3339_utc_secs, read_credential_file};
use crate::store::{
    record_integration_failure, record_integration_success, replace_meters, upsert_account_daily,
};

pub const USAGE_URL: &str = "https://opencode.ai/inference/go/v1/usage";
pub const EXPORT_URL_BASE: &str = "https://opencode.ai/console/api/v2/usage/export";
const MAX_USAGE_BODY_BYTES: usize = 64 * 1024;
const MAX_EXPORT_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_EXPORT_ROWS: usize = 10_000;
const MAX_METER_WINDOWS: usize = 3;

/// Raw HTTP response from fixed official endpoint.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub retry_after: Option<String>,
    pub body: Vec<u8>,
}

/// Injectable OpenCode HTTP transport (production uses fixed HTTPS endpoints).
pub trait OpenCodeTransport {
    fn fetch_usage(&self, credential: &str) -> Result<HttpResponse, ProviderError>;
    fn fetch_export(&self, credential: &str, range: &str) -> Result<HttpResponse, ProviderError>;
}

/// Production HTTPS transport using fixed endpoints, no redirects, bounded sizes/timeouts.
pub struct UreqOpenCodeTransport {
    timeout: Duration,
    max_bytes: usize,
}

impl UreqOpenCodeTransport {
    #[must_use]
    pub fn new(timeout: Duration, max_bytes: usize) -> Self {
        Self {
            timeout,
            max_bytes: max_bytes.min(MAX_EXPORT_BODY_BYTES),
        }
    }

    fn request(
        &self,
        url: &str,
        accept: &str,
        credential: &str,
        limit: usize,
    ) -> Result<HttpResponse, ProviderError> {
        let agent = ureq::AgentBuilder::new()
            .timeout(self.timeout)
            .redirects(0)
            .build();
        let result = agent
            .get(url)
            .set("Authorization", &format!("Bearer {credential}"))
            .set("Accept", accept)
            .call();
        let (status, response) = match result {
            Ok(response) => (response.status(), response),
            Err(ureq::Error::Status(status, response)) => (status, response),
            Err(_) => {
                return Err(ProviderError::new(
                    "opencode_transport",
                    "OpenCode request failed before receiving an HTTP response",
                    true,
                ));
            }
        };
        let content_type = response.header("content-type").unwrap_or("").to_owned();
        let retry_after = response.header("retry-after").map(str::to_owned);
        let mut body = Vec::new();
        response
            .into_reader()
            .take(limit.min(self.max_bytes) as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|_| {
                ProviderError::new(
                    "opencode_body",
                    "OpenCode response body could not be read",
                    true,
                )
            })?;
        if body.len() > limit.min(self.max_bytes) {
            return Err(ProviderError::new(
                "opencode_oversized",
                "OpenCode response exceeded size bound",
                false,
            ));
        }
        Ok(HttpResponse {
            status,
            content_type,
            retry_after,
            body,
        })
    }
}

impl OpenCodeTransport for UreqOpenCodeTransport {
    fn fetch_usage(&self, credential: &str) -> Result<HttpResponse, ProviderError> {
        self.request(
            USAGE_URL,
            "application/json",
            credential,
            MAX_USAGE_BODY_BYTES,
        )
    }

    fn fetch_export(&self, credential: &str, range: &str) -> Result<HttpResponse, ProviderError> {
        if !matches!(range, "7d" | "30d" | "90d") {
            return Err(ProviderError::new(
                "opencode_range",
                "unsupported OpenCode export range",
                false,
            ));
        }
        let url = format!("{EXPORT_URL_BASE}?range={range}");
        self.request(&url, "text/csv", credential, MAX_EXPORT_BODY_BYTES)
    }
}

/// Parse OpenCode Go usage meter JSON into normalized limit windows.
pub fn parse_usage_body(bytes: &[u8]) -> Result<Vec<AiUsageLimitWindow>, ProviderError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| {
        ProviderError::new(
            "opencode_malformed",
            "OpenCode usage response is malformed JSON",
            false,
        )
    })?;
    let usage = value
        .get("usage")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            ProviderError::new(
                "opencode_malformed",
                "OpenCode usage response missing usage object",
                false,
            )
        })?;
    let mut windows = Vec::new();
    for (key, label) in [
        ("rolling", "5-hour"),
        ("weekly", "Weekly"),
        ("monthly", "Monthly"),
    ] {
        let meter = usage.get(key).and_then(Value::as_object).ok_or_else(|| {
            ProviderError::new(
                "opencode_malformed",
                "OpenCode usage response missing a meter",
                false,
            )
        })?;
        let status = meter
            .get("status")
            .and_then(Value::as_str)
            .filter(|value| {
                !value.is_empty() && value.len() <= 64 && !value.chars().any(char::is_control)
            })
            .ok_or_else(|| {
                ProviderError::new(
                    "opencode_malformed",
                    "OpenCode meter status is invalid",
                    false,
                )
            })?;
        let percent = meter
            .get("percent")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
            .ok_or_else(|| {
                ProviderError::new(
                    "opencode_malformed",
                    "OpenCode meter percent is invalid",
                    false,
                )
            })?;
        let resets_raw = meter
            .get("resetsAt")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                ProviderError::new(
                    "opencode_malformed",
                    "OpenCode meter resetsAt is missing",
                    false,
                )
            })?;
        let resets = parse_rfc3339_utc_secs(resets_raw).ok_or_else(|| {
            ProviderError::new(
                "opencode_malformed",
                "OpenCode meter resetsAt is invalid",
                false,
            )
        })?;
        windows.push(AiUsageLimitWindow {
            key: key.to_owned(),
            label: label.to_owned(),
            status: status.to_owned(),
            used_percent: Some(percent),
            remaining_percent: Some(100.0 - percent),
            resets_at_unix_sec: Some(resets),
            window_duration_minutes: None,
        });
    }
    if windows.len() > MAX_METER_WINDOWS {
        return Err(ProviderError::new(
            "opencode_malformed",
            "too many OpenCode meters",
            false,
        ));
    }
    Ok(windows)
}

/// Parse OpenCode workspace usage export CSV into aggregated account daily rows.
pub fn parse_export_csv(bytes: &[u8]) -> Result<Vec<AiUsageAccountDailyRow>, ProviderError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        ProviderError::new(
            "opencode_malformed",
            "OpenCode export CSV is not UTF-8",
            false,
        )
    })?;
    let mut lines = parse_csv(text)?;
    if lines.is_empty() {
        return Err(ProviderError::new(
            "opencode_malformed",
            "OpenCode export CSV is empty",
            false,
        ));
    }
    let header = lines.remove(0);
    let required = [
        "day",
        "provider",
        "model",
        "requests",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_5m_tokens",
        "cache_write_1h_tokens",
        "cost_micro_cents",
        "cost_usd",
    ];
    let mut indices = Vec::new();
    for name in required {
        let index = header
            .iter()
            .position(|column| column == name)
            .ok_or_else(|| {
                ProviderError::new(
                    "opencode_malformed",
                    "OpenCode export CSV missing required column",
                    false,
                )
            })?;
        indices.push(index);
    }
    if lines.len() > MAX_EXPORT_ROWS {
        return Err(ProviderError::new(
            "opencode_oversized",
            "OpenCode export row bound exceeded",
            false,
        ));
    }
    #[derive(Default)]
    struct Acc {
        requests: u64,
        input: u64,
        output: u64,
        cache_read: u64,
        write_5m: u64,
        write_1h: u64,
        cost_total: u64,
        cost_missing: bool,
    }
    let mut grouped: std::collections::BTreeMap<String, Acc> = std::collections::BTreeMap::new();
    for line in lines {
        if line.len() <= indices.iter().copied().max().unwrap_or(0) {
            return Err(ProviderError::new(
                "opencode_malformed",
                "OpenCode export row is truncated",
                false,
            ));
        }
        let day = line[indices[0]].clone();
        if moto_dev_center_core::validate_day(&day).is_err() {
            return Err(ProviderError::new(
                "opencode_malformed",
                "OpenCode export row has invalid day",
                false,
            ));
        }
        let provider = validate_cell(&line[indices[1]], 128)?;
        let model = validate_cell(&line[indices[2]], 256)?;
        let parse_u64_col = |index: usize| -> Result<u64, ProviderError> {
            line[index].trim().parse::<u64>().map_err(|_| {
                ProviderError::new(
                    "opencode_malformed",
                    "OpenCode export numeric cell is invalid",
                    false,
                )
            })
        };
        let requests = parse_u64_col(indices[3])?;
        let input = parse_u64_col(indices[4])?;
        let output = parse_u64_col(indices[5])?;
        let cache_read = parse_u64_col(indices[6])?;
        let write_5m = parse_u64_col(indices[7])?;
        let write_1h = parse_u64_col(indices[8])?;
        let cost = parse_cost_cell(&line[indices[9]], &line[indices[10]])?;
        let key = format!("{day}\u{0}{provider}\u{0}{model}");
        let entry = grouped.entry(key).or_default();
        entry.requests = entry.requests.saturating_add(requests);
        entry.input = entry.input.saturating_add(input);
        entry.output = entry.output.saturating_add(output);
        entry.cache_read = entry.cache_read.saturating_add(cache_read);
        entry.write_5m = entry.write_5m.saturating_add(write_5m);
        entry.write_1h = entry.write_1h.saturating_add(write_1h);
        if let Some(cost) = cost {
            entry.cost_total = entry.cost_total.saturating_add(cost);
        } else {
            entry.cost_missing = true;
        }
    }
    let mut rows = Vec::new();
    for (key, acc) in grouped {
        let mut parts = key.split('\0');
        let day = parts.next().unwrap_or("").to_owned();
        let provider = parts.next().unwrap_or("").to_owned();
        let model = parts.next().unwrap_or("").to_owned();
        let write = acc.write_5m.saturating_add(acc.write_1h);
        let total = acc
            .input
            .saturating_add(acc.output)
            .saturating_add(acc.cache_read)
            .saturating_add(write);
        let cost_status = if acc.cost_missing {
            AiUsageCostStatus::Partial
        } else {
            AiUsageCostStatus::Available
        };
        let cost_nano = if acc.cost_total > 0 || !acc.cost_missing {
            Some(acc.cost_total)
        } else {
            None
        };
        rows.push(AiUsageAccountDailyRow {
            day,
            provider_name: Some(provider),
            model: Some(model),
            requests: Some(acc.requests),
            total_tokens: Some(total),
            input_tokens: Some(acc.input),
            output_tokens: Some(acc.output),
            cache_read_tokens: Some(acc.cache_read),
            cache_write_tokens_5m: Some(acc.write_5m),
            cache_write_tokens_1h: Some(acc.write_1h),
            cache_write_tokens: Some(write),
            cost_nano_usd: cost_nano,
            cost_status,
            cost_basis: AiUsageCostBasis::ProviderReported,
        });
    }
    Ok(rows)
}

fn validate_cell(value: &str, max_len: usize) -> Result<String, ProviderError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > max_len || trimmed.chars().any(char::is_control) {
        return Err(ProviderError::new(
            "opencode_malformed",
            "OpenCode export text cell is invalid",
            false,
        ));
    }
    Ok(trimmed.to_owned())
}

fn parse_cost_cell(micro_cents: &str, cost_usd: &str) -> Result<Option<u64>, ProviderError> {
    let micro = micro_cents.trim();
    if !micro.is_empty() {
        if let Ok(value) = micro.parse::<u64>() {
            // 1 USD = 100,000,000 micro-cents = 1,000,000,000 nano-USD.
            return Ok(value.checked_mul(10));
        }
        if !micro.chars().all(|c| c.is_ascii_digit()) {
            return Err(ProviderError::new(
                "opencode_malformed",
                "OpenCode cost_micro_cents is invalid",
                false,
            ));
        }
    }
    let usd = cost_usd.trim();
    if usd.is_empty() {
        return Ok(None);
    }
    parse_decimal_nano_usd(usd)
}

fn parse_decimal_nano_usd(value: &str) -> Result<Option<u64>, ProviderError> {
    if value.is_empty()
        || value.starts_with('-')
        || value.chars().any(|c| !c.is_ascii_digit() && c != '.')
    {
        return Err(ProviderError::new(
            "opencode_malformed",
            "OpenCode cost_usd is invalid",
            false,
        ));
    }
    let mut parts = value.split('.');
    let whole = parts.next().unwrap_or("");
    let fraction = parts.next().unwrap_or("");
    if parts.next().is_some() || whole.is_empty() || fraction.len() > 9 {
        return Err(ProviderError::new(
            "opencode_malformed",
            "OpenCode cost_usd is invalid",
            false,
        ));
    }
    let whole: u64 = whole.parse().map_err(|_| {
        ProviderError::new("opencode_malformed", "OpenCode cost_usd is invalid", false)
    })?;
    let frac_num: u64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().map_err(|_| {
            ProviderError::new("opencode_malformed", "OpenCode cost_usd is invalid", false)
        })?
    };
    let scale = 10_u64.pow(9 - fraction.len() as u32);
    let frac_nano = frac_num.checked_mul(scale).ok_or_else(|| {
        ProviderError::new("opencode_malformed", "OpenCode cost_usd overflows", false)
    })?;
    Ok(whole
        .checked_mul(1_000_000_000)
        .and_then(|v| v.checked_add(frac_nano)))
}

fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, ProviderError> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                other => field.push(other),
            }
        }
        if rows.len() > MAX_EXPORT_ROWS + 1 {
            return Err(ProviderError::new(
                "opencode_oversized",
                "OpenCode export row bound exceeded",
                false,
            ));
        }
    }
    if in_quotes {
        return Err(ProviderError::new(
            "opencode_malformed",
            "OpenCode export CSV has unterminated quote",
            false,
        ));
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

fn response_error(response: &HttpResponse) -> ProviderError {
    let retry_after = response
        .retry_after
        .as_deref()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    match response.status {
        401 => ProviderError::new(
            "opencode_auth",
            "OpenCode credential is invalid or expired",
            false,
        ),
        403 => ProviderError::new(
            "opencode_permission",
            "OpenCode credential lacks Usage Read permission or Go subscription",
            false,
        ),
        429 => ProviderError::new("opencode_rate_limit", "OpenCode rate limit reached", true)
            .with_retry_after(retry_after),
        503 => ProviderError::new(
            "opencode_unavailable",
            "OpenCode daily totals are not available yet",
            true,
        ),
        400 => ProviderError::new(
            "opencode_request",
            "OpenCode rejected the export request range",
            false,
        ),
        _ => ProviderError::new(
            "opencode_http",
            "OpenCode returned an unexpected HTTP status",
            response.status >= 500,
        ),
    }
}

/// Synchronize OpenCode limit meters into persistent storage.
pub fn sync_opencode_meter<T: OpenCodeTransport>(
    connection: &mut Connection,
    config: &OpenCodeConfig,
    transport: &T,
    owner_uid: u32,
    now_unix_ms: u64,
) -> Result<(), ProviderError> {
    let credential_path = config.credential_file.as_deref().ok_or_else(|| {
        ProviderError::new(
            "opencode_config",
            "OpenCode credential file is not configured",
            false,
        )
    })?;
    let credential = read_credential_file(credential_path, owner_uid)?;
    let supported = [
        "limits",
        "daily_tokens",
        "requests",
        "cache_tokens",
        "provider_model",
        "cost",
    ];
    let unsupported: [&str; 0] = [];
    let result = (|| -> Result<(), ProviderError> {
        let response = transport.fetch_usage(&credential)?;
        if response.status != 200 {
            return Err(response_error(&response));
        }
        if !response
            .content_type
            .to_ascii_lowercase()
            .starts_with("application/json")
        {
            return Err(ProviderError::new(
                "opencode_malformed",
                "OpenCode usage response content type is invalid",
                false,
            ));
        }
        let windows = parse_usage_body(&response.body)?;
        let packed: Vec<(String, String, String, AiUsageLimitWindow)> = windows
            .into_iter()
            .map(|window| {
                (
                    window.key.clone(),
                    window.label.clone(),
                    window.status.clone(),
                    window,
                )
            })
            .collect();
        replace_meters(
            connection,
            AI_USAGE_PROVIDER_OPENCODE,
            None,
            &packed,
            now_unix_ms,
        )
        .map_err(|_| ProviderError::new("store", "AI usage store meter write failed", false))
    })();
    match &result {
        Ok(()) => record_integration_success(
            connection,
            AI_USAGE_PROVIDER_OPENCODE,
            now_unix_ms,
            &supported,
            &unsupported,
        )
        .map_err(|_| {
            ProviderError::new("store", "AI usage store integration write failed", false)
        })?,
        Err(error) => record_integration_failure(
            connection,
            AI_USAGE_PROVIDER_OPENCODE,
            now_unix_ms,
            None,
            &error.message,
            &supported,
            &unsupported,
        )
        .map_err(|_| {
            ProviderError::new("store", "AI usage store integration write failed", false)
        })?,
    }
    result
}

/// Synchronize configured OpenCode usage export ranges into persistent storage.
pub fn sync_opencode_export<T: OpenCodeTransport>(
    connection: &mut Connection,
    config: &OpenCodeConfig,
    transport: &T,
    owner_uid: u32,
    now_unix_ms: u64,
) -> Result<(), ProviderError> {
    let credential_path = config.credential_file.as_deref().ok_or_else(|| {
        ProviderError::new(
            "opencode_config",
            "OpenCode credential file is not configured",
            false,
        )
    })?;
    let credential = read_credential_file(credential_path, owner_uid)?;
    let supported = [
        "limits",
        "daily_tokens",
        "requests",
        "cache_tokens",
        "provider_model",
        "cost",
    ];
    let unsupported: [&str; 0] = [];
    let mut first_error: Option<ProviderError> = None;
    for range in &config.export_ranges {
        match transport.fetch_export(&credential, range) {
            Ok(response) if response.status == 200 => {
                if !response
                    .content_type
                    .to_ascii_lowercase()
                    .starts_with("text/csv")
                {
                    first_error.get_or_insert(ProviderError::new(
                        "opencode_malformed",
                        "OpenCode export content type is invalid",
                        false,
                    ));
                    continue;
                }
                match parse_export_csv(&response.body) {
                    Ok(rows) => {
                        if let Err(error) = upsert_account_daily(
                            connection,
                            AI_USAGE_PROVIDER_OPENCODE,
                            &rows,
                            now_unix_ms,
                        ) {
                            first_error.get_or_insert(ProviderError::new(
                                "store",
                                error.to_string(),
                                false,
                            ));
                        }
                    }
                    Err(error) => {
                        first_error.get_or_insert(error);
                    }
                }
            }
            Ok(response) => {
                first_error.get_or_insert(response_error(&response));
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if let Some(error) = first_error {
        record_integration_failure(
            connection,
            AI_USAGE_PROVIDER_OPENCODE,
            now_unix_ms,
            None,
            &error.message,
            &supported,
            &unsupported,
        )
        .map_err(|_| {
            ProviderError::new("store", "AI usage store integration write failed", false)
        })?;
        Err(error)
    } else {
        record_integration_success(
            connection,
            AI_USAGE_PROVIDER_OPENCODE,
            now_unix_ms,
            &supported,
            &unsupported,
        )
        .map_err(|_| {
            ProviderError::new("store", "AI usage store integration write failed", false)
        })?;
        Ok(())
    }
}

/// Synchronize both OpenCode meters and configured exports (used by tests/tools).
pub fn sync_opencode<T: OpenCodeTransport>(
    connection: &mut Connection,
    config: &OpenCodeConfig,
    transport: &T,
    owner_uid: u32,
    now_unix_ms: u64,
) -> Result<(), ProviderError> {
    let meter = sync_opencode_meter(connection, config, transport, owner_uid, now_unix_ms);
    let export = sync_opencode_export(connection, config, transport, owner_uid, now_unix_ms);
    meter.and(export)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_official_usage_meters() {
        let body = br#"{"usage":{"rolling":{"status":"ok","percent":30,"resetsAt":"2026-11-21T15:00:00.000Z"},"weekly":{"status":"rate-limited","percent":100,"resetsAt":"2026-11-23T00:00:00.000Z"},"monthly":{"status":"ok","percent":50,"resetsAt":"2026-12-01T00:00:00.000Z"}}}"#;
        let windows = parse_usage_body(body).expect("parse meters");
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].key, "rolling");
        assert_eq!(windows[0].used_percent, Some(30.0));
        assert_eq!(windows[0].remaining_percent, Some(70.0));
        assert!(windows[0].resets_at_unix_sec.is_some());
    }

    #[test]
    fn rejects_invalid_usage_meter_responses() {
        assert!(parse_usage_body(b"not json").is_err());
        assert!(parse_usage_body(br#"{"usage":{"rolling":{"status":"ok","percent":101,"resetsAt":"2026-11-21T15:00:00.000Z"}}}"#).is_err());
        assert!(parse_usage_body(br#"{"usage":{}}"#).is_err());
    }

    #[test]
    fn parses_export_csv_aggregates_and_costs() {
        let csv = "day,user_type,user_id,user_name,provider,model,requests,input_tokens,output_tokens,cache_read_tokens,cache_write_5m_tokens,cache_write_1h_tokens,cost_micro_cents,cost_usd\r\n2026-11-24,member,user_1,alice@example.com,opencode,claude,10,1000,200,500,100,50,151233480,1.5123348\r\n2026-11-24,service_account,svc_1,CI,opencode,claude,2,200,50,0,0,0,100,0.000001\r\n";
        let rows = parse_export_csv(csv.as_bytes()).expect("parse csv");
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.day, "2026-11-24");
        assert_eq!(row.provider_name.as_deref(), Some("opencode"));
        assert_eq!(row.model.as_deref(), Some("claude"));
        assert_eq!(row.requests, Some(12));
        assert_eq!(row.input_tokens, Some(1200));
        assert_eq!(row.output_tokens, Some(250));
        assert_eq!(row.cache_read_tokens, Some(500));
        assert_eq!(row.cache_write_tokens_5m, Some(100));
        assert_eq!(row.cache_write_tokens_1h, Some(50));
        assert_eq!(row.cache_write_tokens, Some(150));
        assert_eq!(row.total_tokens, Some(2100));
        assert_eq!(row.cost_nano_usd, Some(1_512_335_800));
        assert_eq!(row.cost_status, AiUsageCostStatus::Available);
        assert_eq!(row.cost_basis, AiUsageCostBasis::ProviderReported);
        let serialized = serde_json::to_string(&rows).unwrap();
        assert!(!serialized.contains("alice@example.com"));
    }

    #[test]
    fn rejects_malformed_export_csv() {
        assert!(parse_export_csv(b"").is_err());
        assert!(parse_export_csv(b"day,provider\n2026-01-01,x\n").is_err());
        assert!(parse_export_csv(b"day,provider,model,requests,input_tokens,output_tokens,cache_read_tokens,cache_write_5m_tokens,cache_write_1h_tokens,cost_micro_cents,cost_usd\nbad,opencode,m,1,1,1,1,1,1,1,0.01\n").is_err());
    }

    #[test]
    fn parses_decimal_cost_exact_without_float() {
        assert_eq!(
            parse_decimal_nano_usd("2.145").unwrap(),
            Some(2_145_000_000)
        );
        assert_eq!(parse_decimal_nano_usd("0.000000001").unwrap(), Some(1));
        assert!(parse_decimal_nano_usd("-1").is_err());
        assert!(parse_decimal_nano_usd("1.0000000001").is_err());
    }
}
