import { describe, expect, test } from "bun:test";
import {
  formatBytes,
  formatDuration,
  formatPercent,
  metricStatusLabel,
  environmentLabel,
  cacheWarning,
  parseSystemStatusResponse,
  usageBarWidth,
} from "../web/src/lib/infrastructure";

const available = (value: unknown) => ({
  value,
  status: "available",
  reason: null,
});
const unavailable = (status = "unavailable", reason = "fixture failure") => ({
  value: null,
  status,
  reason,
});

function systemResponse() {
  return {
    collector: {
      connected: true,
      last_attempt_unix_ms: 1000,
      last_success_unix_ms: 1000,
      last_error: null,
    },
    freshness: "fresh",
    snapshot_age_seconds: 0,
    snapshot: {
      collected_at_unix_ms: 1000,
      environment: "container",
      hostname: "fixture-host",
      os_name: "Fixture OS",
      os_version: null,
      uptime_seconds: 42,
      sample_started_at_unix_ms: 900,
      sample_completed_at_unix_ms: 1000,
      cpu: {
        model: "Fixture CPU",
        logical_cores: available(8),
        usage_percent: available(25.5),
        load_averages: available({ one: 0.1, five: 0.2, fifteen: 0.3 }),
      },
      memory: available({
        total_bytes: 1000,
        available_bytes: 250,
        used_bytes: 750,
        used_percent: 75,
      }),
      swap: available({
        total_bytes: 0,
        free_bytes: 0,
        used_bytes: 0,
        used_percent: unavailable("not_applicable", "no swap"),
      }),
      temperature_celsius: unavailable("unsupported", "no sensor"),
      mounts: [
        {
          path: "/",
          usage: available({
            total_bytes: 2000,
            available_bytes: 500,
            used_bytes: 1500,
            used_percent: 75,
          }),
        },
        { path: "/missing", usage: unavailable() },
      ],
      truncated: false,
    },
  };
}

describe("system response validation", () => {
  test("reconstructs valid metrics, zero values, and independent failures", () => {
    const parsed = parseSystemStatusResponse(systemResponse());
    expect(parsed.snapshot?.cpu.usage_percent.value).toBe(25.5);
    expect(parsed.snapshot?.memory.value?.used_percent).toBe(75);
    expect(parsed.snapshot?.swap.value?.used_percent.status).toBe(
      "not_applicable",
    );
    expect(parsed.snapshot?.temperature_celsius.value).toBeNull();
    expect(parsed.snapshot?.mounts[1].usage.status).toBe("unavailable");
    expect(parsed.snapshot?.environment).toBe("container");
  });

  test("rejects non-finite numbers and available nulls", () => {
    const nan = systemResponse();
    nan.snapshot.cpu.usage_percent = available(Number.NaN);
    expect(() => parseSystemStatusResponse(nan)).toThrow("finite number");
    const missing = systemResponse();
    missing.snapshot.cpu.usage_percent = available(null);
    expect(() => parseSystemStatusResponse(missing)).toThrow(
      "required when available",
    );
  });

  test("rejects unexpected values in non-available metrics and malformed shapes", () => {
    const invalid = systemResponse();
    invalid.snapshot.temperature_celsius = {
      value: 42,
      status: "unsupported",
      reason: null,
    };
    expect(() => parseSystemStatusResponse(invalid)).toThrow("must be null");
    expect(() => parseSystemStatusResponse({ freshness: "fresh" })).toThrow();
  });

  test("reconstructs only allowlisted fields", () => {
    const input = systemResponse();
    const parsed = parseSystemStatusResponse({
      ...input,
      snapshot: {
        ...input.snapshot,
        secret: "do-not-propagate",
      },
    });
    expect("secret" in (parsed.snapshot ?? {})).toBeFalse();
  });
});

describe("resource formatting", () => {
  test("formats bytes, percentages, and durations", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.00 KiB");
    expect(formatBytes(10 * 1024)).toBe("10.0 KiB");
    expect(formatBytes(Number.NaN)).toBe("Unavailable");
    expect(formatPercent(25.55)).toBe("25.6%");
    expect(formatPercent(160)).toBe("160.0%");
    expect(formatDuration(42)).toBe("42s");
    expect(formatDuration(3661)).toBe("1h 1m");
    expect(formatDuration(90000)).toBe("1d 1h");
  });

  test("clamps only visual bars and labels metric states", () => {
    expect(usageBarWidth(-1)).toBe(0);
    expect(usageBarWidth(160)).toBe(100);
    expect(usageBarWidth(Number.NaN)).toBe(0);
    expect(metricStatusLabel("not_applicable")).toBe("Not applicable");
    expect(metricStatusLabel("unsupported")).toBe("Unsupported");
  });

  test("distinguishes provenance and cached-data warnings", () => {
    expect(environmentLabel("container")).toBe("Container-scoped data");
    expect(environmentLabel("host")).toBe("Native host data");
    expect(cacheWarning(false, "fresh")).toBe("disconnected");
    expect(cacheWarning(true, "stale")).toBe("stale");
    expect(cacheWarning(true, "fresh")).toBeNull();
  });
});
