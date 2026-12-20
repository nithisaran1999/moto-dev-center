import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import {
  aiUsageStateLabel,
  aiUsageStateMessage,
  aiUsageUiState,
  availabilityLabel,
  buildAiUsageQueryString,
  costBasisLabel,
  formatCacheHitRatio,
  formatInteger,
  formatNanoUsd,
  formatPercent,
  formatResetCountdown,
  formatTokenCount,
  parseAiUsageResponse,
  providerLabel,
  type AiUsageStatusResponse,
} from "../web/src/lib/ai-usage";

function metrics(overrides: Record<string, unknown> = {}) {
  return {
    input_tokens: 1000,
    output_tokens: 200,
    cache_read_tokens: 500,
    cache_write_tokens: 100,
    total_tokens: 1800,
    request_count: 3,
    cache_hit_ratio: 0.3125,
    cost: {
      status: "available",
      basis: "catalog_estimate",
      total_nano_usd: 15_000_000,
    },
    ...overrides,
  };
}

function response(
  overrides: Partial<AiUsageStatusResponse> = {},
): AiUsageStatusResponse {
  const base: AiUsageStatusResponse = {
    collector: {
      connected: true,
      last_attempt_unix_ms: 1_700_000_000_000,
      last_success_unix_ms: 1_700_000_000_000,
      last_error: null,
    },
    freshness: "fresh",
    snapshot_age_seconds: 1,
    metadata: {
      source: "bridge",
      availability: "available",
      freshness: "fresh",
      published_at_unix_ms: 1_700_000_000_000,
      snapshot_age_seconds: 1,
      sequence: 1,
      publisher_version: "0.1.0",
      partial: false,
      truncated: false,
      history_truncated: false,
      error: null,
      retention_days: 90,
      bucket_timezone: "utc",
      coverage: "opt_in_participating_projects",
    },
    query: {
      period: "daily",
      from: null,
      to: null,
      provider: null,
      model: null,
      project: null,
      worktree: null,
      session: null,
    },
    subscriptions: {
      providers: [
        {
          provider: "opencode_go",
          enabled: true,
          availability: "available",
          freshness: "fresh",
          last_sync_unix_ms: 1_700_000_000_000,
          plan: null,
          windows: [
            {
              key: "rolling",
              label: "5-hour",
              status: "ok",
              used_percent: 30,
              remaining_percent: 70,
              resets_at_unix_sec: 1_700_005_000,
              window_duration_minutes: null,
            },
          ],
          unsupported_fields: [],
          error: null,
        },
        {
          provider: "chatgpt_codex",
          enabled: true,
          availability: "unavailable",
          freshness: "unavailable",
          last_sync_unix_ms: null,
          plan: "plus",
          windows: [],
          unsupported_fields: ["provider_model_breakdown"],
          error: "Codex binary is missing",
        },
      ],
    },
    account_usage: {
      providers: [
        {
          provider: "opencode_go",
          enabled: true,
          availability: "available",
          freshness: "fresh",
          last_sync_unix_ms: 1_700_000_000_000,
          daily: [
            {
              day: "2024-01-01",
              provider_name: "opencode",
              model: "claude",
              requests: 4,
              total_tokens: 1800,
              input_tokens: 1000,
              output_tokens: 200,
              cache_read_tokens: 500,
              cache_write_tokens_5m: 100,
              cache_write_tokens_1h: 0,
              cache_write_tokens: 100,
              cost_nano_usd: 15_000_000,
              cost_status: "available",
              cost_basis: "provider_reported",
            },
          ],
          summary: null,
          supported_fields: [
            "limits",
            "daily_tokens",
            "requests",
            "cache_tokens",
            "provider_model",
            "cost",
          ],
          unsupported_fields: [],
          error: null,
        },
        {
          provider: "chatgpt_codex",
          enabled: true,
          availability: "unsupported",
          freshness: "unavailable",
          last_sync_unix_ms: 1_700_000_000_000,
          daily: [
            {
              day: "2024-01-01",
              provider_name: null,
              model: null,
              requests: null,
              total_tokens: 12345,
              input_tokens: null,
              output_tokens: null,
              cache_read_tokens: null,
              cache_write_tokens_5m: null,
              cache_write_tokens_1h: null,
              cache_write_tokens: null,
              cost_nano_usd: null,
              cost_status: "unavailable",
              cost_basis: "unavailable",
            },
          ],
          summary: {
            lifetime_tokens: 1234567,
            peak_daily_tokens: 45678,
            longest_running_turn_sec: 540,
            current_streak_days: 8,
            longest_streak_days: 14,
          },
          supported_fields: ["limits", "daily_tokens", "lifetime_summary"],
          unsupported_fields: [
            "provider_model_breakdown",
            "requests",
            "cache_tokens",
            "reported_cost",
          ],
          error: null,
        },
      ],
    },
    project_usage: {
      availability: "available",
      coverage: "opt_in_participating_projects",
      summary: { status: "available", ...metrics() },
      buckets: [
        { bucket_start: "2024-01-01", label: "2024-01-01", ...metrics() },
      ],
      models: [
        {
          provider: "anthropic",
          model: "claude",
          project_name: null,
          project_path: null,
          worktree_path: null,
          branch: null,
          workspace_path: null,
          session_key: null,
          workspace_match: null,
          ...metrics(),
        },
      ],
      projects: [
        {
          provider: null,
          model: null,
          project_name: "demo",
          project_path: "/tmp/demo",
          worktree_path: null,
          branch: "main",
          workspace_path: "/tmp/demo",
          session_key: "s".repeat(32),
          workspace_match: "project",
          ...metrics(),
        },
      ],
      worktrees: [],
      sessions: [
        {
          provider: null,
          model: null,
          project_name: "demo",
          project_path: "/tmp/demo",
          worktree_path: null,
          branch: "main",
          workspace_path: "/tmp/demo",
          session_key: "s".repeat(32),
          workspace_match: "project",
          ...metrics(),
        },
      ],
      available_filters: {
        providers: ["anthropic"],
        models: ["claude"],
        projects: ["demo"],
        worktrees: [],
        sessions: ["s".repeat(32)],
      },
    },
    integrations: [
      {
        id: "opencode_go",
        enabled: true,
        status: "available",
        freshness: "fresh",
        last_attempt_unix_ms: 1,
        last_success_unix_ms: 1,
        backoff_until_unix_ms: null,
        supported_fields: ["limits"],
        unsupported_fields: [],
        error: null,
      },
      {
        id: "chatgpt_codex",
        enabled: true,
        status: "unavailable",
        freshness: "unavailable",
        last_attempt_unix_ms: 1,
        last_success_unix_ms: null,
        backoff_until_unix_ms: null,
        supported_fields: ["limits"],
        unsupported_fields: ["provider_model_breakdown"],
        error: "Codex binary is missing",
      },
      {
        id: "pi_local",
        enabled: true,
        status: "available",
        freshness: "fresh",
        last_attempt_unix_ms: 1,
        last_success_unix_ms: 1,
        backoff_until_unix_ms: null,
        supported_fields: ["project_attribution"],
        unsupported_fields: [],
        error: null,
      },
    ],
    subscription_charges: {
      status: "unavailable",
      reason:
        "no billing API access; actual subscription charges are not collected",
    },
    warnings: [],
  };
  return { ...base, ...overrides };
}

describe("hybrid AI usage parsing and formatting", () => {
  test("parses valid four-section response and rejects malformed shapes", () => {
    const valid = response();
    expect(parseAiUsageResponse(valid)).toEqual(valid);
    expect(parseAiUsageResponse(null)).toBeNull();
    expect(parseAiUsageResponse({})).toBeNull();
    expect(
      parseAiUsageResponse({
        ...valid,
        metadata: { ...valid.metadata, availability: "bogus" },
      }),
    ).toBeNull();
    expect(
      parseAiUsageResponse({
        ...valid,
        subscriptions: { providers: [{ provider: "x" }] },
      }),
    ).toBeNull();
    expect(
      parseAiUsageResponse({
        ...valid,
        account_usage: { providers: [{ provider: "x" }] },
      }),
    ).toBeNull();
    expect(
      parseAiUsageResponse({
        ...valid,
        project_usage: { ...valid.project_usage, buckets: [{ bad: true }] },
      }),
    ).toBeNull();
    expect(
      parseAiUsageResponse({ ...valid, integrations: [{ bad: true }] }),
    ).toBeNull();
  });

  test("builds query strings and formats metrics, percentages, countdowns and costs", () => {
    expect(
      buildAiUsageQueryString({
        period: "weekly",
        from: "2024-01-01",
        to: "2024-02-01",
        provider: "anthropic",
        model: "",
        project: "demo",
        worktree: "",
        session: "abc",
      }),
    ).toBe(
      "period=weekly&from=2024-01-01&to=2024-02-01&provider=anthropic&project=demo&session=abc",
    );
    expect(formatTokenCount(184_000)).toBe("184.0k");
    expect(formatTokenCount(null)).toBe("Unavailable");
    expect(formatInteger(1234)).toBe("1,234");
    expect(formatPercent(30)).toBe("30%");
    expect(formatCacheHitRatio(0.3125)).toBe("31.3%");
    expect(formatNanoUsd(15_000_000)).toBe("$0.0150");
    expect(formatNanoUsd(null)).toBe("Unavailable");
    expect(formatResetCountdown(1_700_000_100, 1_700_000_000_000)).toBe(
      "Resets in 2m",
    );
    expect(formatResetCountdown(null, 1_700_000_000_000)).toBe(
      "Reset unavailable",
    );
    expect(costBasisLabel("provider_reported")).toContain("Provider");
    expect(providerLabel("opencode_go")).toBe("OpenCode Go Plus");
    expect(providerLabel("chatgpt_codex")).toBe("ChatGPT Plus / Codex");
    expect(availabilityLabel("unsupported")).toBe("Unsupported");
  });

  test("state helpers distinguish disabled, unavailable, stale, partial, empty and available", () => {
    expect(aiUsageUiState(null)).toBe("unavailable");
    expect(
      aiUsageUiState(
        response({
          metadata: { ...response().metadata, availability: "disabled" },
        }),
      ),
    ).toBe("disabled");
    expect(
      aiUsageUiState(
        response({
          metadata: { ...response().metadata, availability: "unavailable" },
        }),
      ),
    ).toBe("unavailable");
    expect(
      aiUsageUiState(
        response({ metadata: { ...response().metadata, freshness: "stale" } }),
      ),
    ).toBe("stale");
    expect(
      aiUsageUiState(
        response({ metadata: { ...response().metadata, partial: true } }),
      ),
    ).toBe("partial");
    const empty = response({
      subscriptions: { providers: [] },
      account_usage: { providers: [] },
      project_usage: {
        ...response().project_usage,
        summary: {
          status: "available",
          ...metrics({
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            total_tokens: 0,
            request_count: 0,
            cache_hit_ratio: null,
          }),
        },
        buckets: [],
        models: [],
        projects: [],
        worktrees: [],
        sessions: [],
      },
    });
    expect(aiUsageUiState(empty)).toBe("empty");
    expect(aiUsageUiState(response())).toBe("available");
    expect(aiUsageStateLabel("unsupported")).toBe("Unsupported");
    expect(
      aiUsageStateMessage(
        response({
          metadata: { ...response().metadata, availability: "disabled" },
        }),
      ),
    ).toContain("disabled");
  });
});

describe("AI Usage dashboard four sections", () => {
  const repoRoot = path.resolve(import.meta.dir, "..");
  const source = fs.readFileSync(
    path.join(repoRoot, "web/src/routes/ai-usage/+page.svelte"),
    "utf8",
  );
  test("replaces placeholder with hybrid four-section page and privacy boundaries", () => {
    expect(source).not.toContain("SectionPlaceholder");
    expect(source).not.toContain("Demo:");
    expect(source).not.toContain("Placeholder metric");
    expect(source).toContain("A. Subscriptions");
    expect(source).toContain("B. Account Usage");
    expect(source).toContain("C. Project Usage");
    expect(source).toContain("D. Integrations");
    expect(source).toContain("providerLabel(provider.provider)");
    expect(source).toContain("providerLabel(integration.id)");
    expect(source).toContain("Reset");
    expect(source).toContain("account-wide");
    expect(source).toContain("locally observed");
    expect(source).toContain("never summed");
    expect(source).toContain("unsupported_fields");
    expect(source).toContain("Actual subscription charges");
    expect(source.replace(/\s+/g, " ")).toContain(
      "No provider login, reset-credit, or credential controls exist here.",
    );
    expect(source).not.toMatch(
      /type="password"|credential input|login button/i,
    );
  });
});
