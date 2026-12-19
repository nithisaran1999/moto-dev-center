import { describe, expect, test } from "bun:test";
import { parseContainersStatusResponse } from "../web/src/lib/infrastructure";

const available = (value: unknown) => ({
  value,
  status: "available",
  reason: null,
});
const notApplicable = {
  value: null,
  status: "not_applicable",
  reason: "not running",
};

function containerRecord() {
  return {
    id: "0123456789abcdef",
    name: "shared-postgres",
    image: "postgres:18",
    state: "running",
    health: "healthy",
    created_at_unix_ms: 100,
    uptime_seconds: 42,
    devcontainer: true,
    shared_service: "postgresql",
    ports: [
      { container_port: 5432, protocol: "tcp", host_port: 15432 },
      { container_port: 5432, protocol: "tcp", host_port: null },
    ],
    statistics: {
      sampled_at_unix_ms: 1000,
      cpu_percent: available(160),
      memory_used_bytes: available(750),
      memory_limit_bytes: available(2000),
      memory_usage_percent: available(37.5),
    },
  };
}

function response(status = "available") {
  return {
    collector: {
      connected: true,
      last_attempt_unix_ms: 1000,
      last_success_unix_ms: 1000,
      last_error: null,
    },
    freshness: "fresh",
    snapshot_age_seconds: 0,
    docker_metadata: {
      source: "bridge",
      freshness: "fresh",
      published_at_unix_ms: 1000,
      snapshot_age_seconds: 0,
      sequence: 1,
      publisher_version: "0.1.0",
      partial: false,
      truncated: false,
      error: null,
    },
    snapshot: {
      collected_at_unix_ms: 1000,
      environment: "host",
      docker: {
        status,
        reason: status === "available" ? null : "fixture reason",
      },
      containers: status === "available" ? [containerRecord()] : [],
      running_count: status === "available" ? 1 : null,
      stopped_count: status === "available" ? 0 : null,
      truncated: false,
    },
  };
}

describe("container response validation", () => {
  test("accepts every Docker availability state", () => {
    for (const status of [
      "disabled",
      "unsupported",
      "unavailable",
      "available",
    ]) {
      const parsed = parseContainersStatusResponse(response(status));
      expect(parsed.snapshot?.docker.status).toBe(status);
      expect(parsed.collector.connected).toBeTrue();
      expect(parsed.freshness).toBe("fresh");
    }
  });

  test("preserves mixed states, health, classifications, and multi-core usage", () => {
    const input = response();
    input.snapshot.containers = [
      containerRecord(),
      {
        ...containerRecord(),
        id: "fedcba9876543210",
        name: "stopped-redis",
        state: "exited",
        health: "none",
        uptime_seconds: null,
        shared_service: "redis",
        statistics: {
          sampled_at_unix_ms: null,
          cpu_percent: notApplicable,
          memory_used_bytes: notApplicable,
          memory_limit_bytes: notApplicable,
          memory_usage_percent: notApplicable,
        },
      },
      {
        ...containerRecord(),
        id: "aaaaaaaaaaaaaaaa",
        state: "paused",
        health: "starting",
      },
      {
        ...containerRecord(),
        id: "bbbbbbbbbbbbbbbb",
        state: "unknown",
        health: "unknown",
      },
    ];
    const parsed = parseContainersStatusResponse(input);
    expect(parsed.snapshot?.containers[0].statistics.cpu_percent.value).toBe(
      160,
    );
    expect(parsed.snapshot?.containers[0].devcontainer).toBeTrue();
    expect(parsed.snapshot?.containers[0].shared_service).toBe("postgresql");
    expect(parsed.snapshot?.containers[1].state).toBe("exited");
    expect(parsed.snapshot?.containers[1].uptime_seconds).toBeNull();
    expect(parsed.snapshot?.containers[1].statistics.cpu_percent.status).toBe(
      "not_applicable",
    );
    expect(parsed.snapshot?.containers[2].state).toBe("paused");
    expect(parsed.snapshot?.containers[3].health).toBe("unknown");
  });

  test("discards unexpected sensitive fields during reconstruction", () => {
    const input = response();
    input.snapshot.containers[0] = {
      ...containerRecord(),
      labels: { secret: "LABEL-SECRET" },
      environment: ["PASSWORD=SECRET"],
      mounts: ["/secret/mount"],
      logs: "SECRET LOG",
    };
    const parsed = parseContainersStatusResponse(input);
    const serialized = JSON.stringify(parsed);
    expect(serialized).not.toContain("LABEL-SECRET");
    expect(serialized).not.toContain("PASSWORD");
    expect(serialized).not.toContain("/secret/mount");
    expect(serialized).not.toContain("SECRET LOG");
  });

  test("rejects malformed states and non-finite statistics", () => {
    const invalidState = response();
    invalidState.snapshot.containers[0].state = "mutated";
    expect(() => parseContainersStatusResponse(invalidState)).toThrow(
      "unsupported value",
    );
    const invalidNumber = response();
    invalidNumber.snapshot.containers[0].statistics.cpu_percent = available(
      Number.NaN,
    );
    expect(() => parseContainersStatusResponse(invalidNumber)).toThrow(
      "finite number",
    );
    expect(() =>
      parseContainersStatusResponse({ freshness: "fresh" }),
    ).toThrow();
  });

  test("preserves additive ports, counts, and bridge metadata safely", () => {
    const parsed = parseContainersStatusResponse(response());
    expect(parsed.snapshot?.running_count).toBe(1);
    expect(parsed.snapshot?.stopped_count).toBe(0);
    expect(parsed.snapshot?.containers[0].ports).toEqual([
      { container_port: 5432, protocol: "tcp", host_port: 15432 },
      { container_port: 5432, protocol: "tcp", host_port: null },
    ]);
    expect(parsed.docker_metadata?.source).toBe("bridge");
    expect(parsed.docker_metadata?.freshness).toBe("fresh");
  });

  test("accepts legacy snapshots without additive fields as null", () => {
    const legacy = response();
    delete (legacy as Record<string, unknown>).docker_metadata;
    delete (legacy.snapshot as Record<string, unknown>).running_count;
    delete (legacy.snapshot as Record<string, unknown>).stopped_count;
    delete (legacy.snapshot.containers[0] as Record<string, unknown>).ports;
    const parsed = parseContainersStatusResponse(legacy);
    expect(parsed.docker_metadata).toBeNull();
    expect(parsed.snapshot?.running_count).toBeNull();
    expect(parsed.snapshot?.stopped_count).toBeNull();
    expect(parsed.snapshot?.containers[0].ports).toBeNull();
  });

  test("discards host bind addresses and preserves invalid port rejection", () => {
    const input = response();
    (input.snapshot.containers[0].ports as unknown[])[0] = {
      container_port: 5432,
      protocol: "tcp",
      host_port: 15432,
      ip: "0.0.0.0",
    };
    const parsed = parseContainersStatusResponse(input);
    expect(JSON.stringify(parsed)).not.toContain("0.0.0.0");
    const invalid = response();
    (invalid.snapshot.containers[0].ports as unknown[])[0] = {
      container_port: 70000,
      protocol: "tcp",
      host_port: null,
    };
    expect(() => parseContainersStatusResponse(invalid)).toThrow();
  });

  test("preserves stale, partial, and unavailable bridge states", () => {
    const stale = response();
    stale.docker_metadata = {
      ...stale.docker_metadata,
      freshness: "stale",
      snapshot_age_seconds: 42,
      partial: true,
      error: "daemon unavailable",
    };
    const parsed = parseContainersStatusResponse(stale);
    expect(parsed.docker_metadata?.freshness).toBe("stale");
    expect(parsed.docker_metadata?.snapshot_age_seconds).toBe(42);
    expect(parsed.docker_metadata?.partial).toBeTrue();
    expect(parsed.docker_metadata?.error).toBe("daemon unavailable");
  });
});
