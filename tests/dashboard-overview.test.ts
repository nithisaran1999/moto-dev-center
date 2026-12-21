import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import {
  ACTIVE_DEVELOPMENT_PREVIEW_LIMIT,
  buildDashboardView,
  DASHBOARD_LINKS,
  DASHBOARD_LINK_TARGETS,
  environmentLabelFor,
  previewItems,
  type DashboardInput,
} from "../web/src/lib/dashboard";
import {
  DAILY_FOCUS_PREVIEW_LIMIT,
  DASHBOARD_TASKS_LIMIT,
  DASHBOARD_TASK_STATUSES,
  buildDailyFocus,
  dashboardTaskQuery,
  dashboardTaskQueryString,
  formatDueLabel,
  taskDueDeltaDays,
} from "../web/src/lib/dashboard-focus";
import { buildAiUsageView } from "../web/src/lib/dashboard-ai";
import { buildAiUsageQueryString, defaultAiUsageQuery } from "../web/src/lib/ai-usage";

const available = (value: unknown) => ({
  value,
  status: "available",
  reason: null,
});
const metricUnavailable = (
  status = "unavailable",
  reason = "fixture failure",
) => ({
  value: null,
  status,
  reason,
});

function cleanTree() {
  return {
    clean: true,
    staged: 0,
    unstaged: 0,
    untracked: 0,
    conflicted: 0,
    has_conflicts: false,
  };
}

function dirtyTree(overrides = {}) {
  return {
    clean: false,
    staged: 1,
    unstaged: 2,
    untracked: 1,
    conflicted: 0,
    has_conflicts: false,
    ...overrides,
  };
}

function project(name, overrides = {}) {
  return {
    name,
    path: `/tmp/${name}`,
    branch: "main",
    detached_head: false,
    head_commit: "0123456789abcdef0123456789abcdef01234567",
    working_tree: cleanTree(),
    remote: { provider: "github", sanitized_url: `github.com/example/${name}` },
    worktrees: [],
    ...overrides,
  };
}

function worktree(pathName, overrides = {}) {
  return {
    path: pathName,
    branch: "feat/test",
    detached_head: false,
    head_commit: "0123456789abcdef0123456789abcdef01234567",
    working_tree: cleanTree(),
    ...overrides,
  };
}

function projectsSnapshot(projects = [], overrides = {}) {
  return {
    collected_at_unix_ms: 1000,
    environment: "host",
    projects,
    truncated: false,
    ...overrides,
  };
}

function agentRecord(state, reportedState, overrides = {}) {
  return {
    agent_type: "pi",
    session_id: `session-${state}`,
    reported_state: reportedState ?? state,
    state,
    status_updated_at_unix_ms: 1000,
    heartbeat_unix_ms: 1000,
    workspace: {
      workspace_path: "/tmp/demo",
      match_kind: "project",
      project_name: "demo",
      project_path: "/tmp/demo",
      worktree_path: null,
      branch: "main",
      ...(overrides.workspace ?? {}),
    },
    ...overrides,
  };
}

function agentsSnapshot(agents = [], overrides = {}) {
  return {
    collected_at_unix_ms: 1000,
    environment: "host",
    stale_after_seconds: 30,
    retention_seconds: 3600,
    integrations: [
      { kind: "pi_project_status_bridge", status: "active" },
      { kind: "workmux_native_status", status: "unsupported" },
    ],
    agents,
    truncated: false,
    ...overrides,
  };
}

function openspecChange(name, state, completed, total, overrides = {}) {
  return {
    name,
    state,
    artifacts: { proposal: true, design: false, specs: false, tasks: true },
    total_tasks: total,
    completed_tasks: completed,
    progress_percent: total > 0 ? Math.round((completed / total) * 100) : 0,
    workspace: {
      project_name: "demo",
      project_path: "/tmp/demo",
      workspace_path: "/tmp/demo",
      workspace_kind: "main_worktree",
      branch: "main",
      detached_head: false,
      ...(overrides.workspace ?? {}),
    },
    ...overrides,
  };
}

function openspecSnapshot(changes = [], overrides = {}) {
  return {
    collected_at_unix_ms: 1000,
    environment: "host",
    changes,
    truncated: false,
    ...overrides,
  };
}

function containerRecord(name, overrides = {}) {
  return {
    id: `id-${name}`,
    name,
    image: "fixture:latest",
    state: "running",
    health: "healthy",
    created_at_unix_ms: 100,
    uptime_seconds: 42,
    devcontainer: false,
    shared_service: null,
    statistics: {
      sampled_at_unix_ms: 1000,
      cpu_percent: available(10),
      memory_used_bytes: available(100),
      memory_limit_bytes: available(200),
      memory_usage_percent: available(50),
    },
    ...overrides,
  };
}

function containersSnapshot(containers = [], overrides = {}) {
  const dockerStatus = overrides.dockerStatus ?? "available";
  const dockerReason = overrides.dockerReason ?? null;
  const rest = { ...overrides };
  delete rest.dockerStatus;
  delete rest.dockerReason;
  return {
    collected_at_unix_ms: 1000,
    environment: "host",
    docker: { status: dockerStatus, reason: dockerReason },
    containers,
    truncated: false,
    ...rest,
  };
}

function systemSnapshot(overrides = {}) {
  return {
    collected_at_unix_ms: 1000,
    environment: "host",
    hostname: "fixture-host",
    os_name: "Fixture OS",
    os_version: "1",
    uptime_seconds: 90061,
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
      used_percent: metricUnavailable("not_applicable", "no swap"),
    }),
    temperature_celsius: metricUnavailable("unsupported", "no sensor"),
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
    ],
    truncated: false,
    ...overrides,
  };
}

function status(
  snapshot,
  {
    freshness = "fresh",
    age = 0,
    connected = true,
    lastError = null,
  } = {},
) {
  return {
    collector: {
      connected,
      last_attempt_unix_ms: 1000,
      last_success_unix_ms: connected ? 1000 : null,
      last_error: lastError,
    },
    freshness,
    snapshot_age_seconds: snapshot === null ? null : age,
    snapshot,
  };
}

function source(statusValue, error = null, loading = false) {
  return { status: statusValue, error, loading };
}

function taskView(overrides = {}) {
  return {
    id: "task-1",
    title: "Task",
    description: "",
    status: "todo",
    priority: "medium",
    due_date: null,
    project_path: "/tmp/demo",
    worktree_path: null,
    openspec_change_name: null,
    openspec_workspace_path: null,
    revision: 1,
    created_at_unix_ms: 1000,
    updated_at_unix_ms: 1000,
    archived_at_unix_ms: null,
    associations: {
      project: { state: "resolved", snapshot_freshness: "fresh" },
      worktree: null,
      openspec_change: null,
    },
    ...overrides,
  };
}

function taskList(items = [], overrides = {}) {
  return {
    items,
    total: items.length,
    limit: DASHBOARD_TASKS_LIMIT,
    offset: 0,
    ...overrides,
  };
}

function taskSource(statusValue, overrides = {}) {
  return {
    status: statusValue,
    error: null,
    featureError: null,
    loading: false,
    lastUpdatedAt: null,
    ...overrides,
  };
}

function taskFeatureError(code, message = "fixture error") {
  return { status: 503, code, message, field: null, current: null };
}

function aiUsageResponse(overrides = {}) {
  const base = {
    collector: {
      connected: true,
      last_attempt_unix_ms: 1000,
      last_success_unix_ms: 1000,
      last_error: null,
    },
    freshness: "fresh",
    snapshot_age_seconds: 1,
    metadata: {
      source: "bridge",
      availability: "available",
      freshness: "fresh",
      published_at_unix_ms: 1000,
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
          last_sync_unix_ms: 1000,
          plan: "plus",
          windows: [
            {
              key: "rolling",
              label: "5-hour",
              status: "ok",
              used_percent: 30,
              remaining_percent: 70,
              resets_at_unix_sec: 1_700_000_600,
              window_duration_minutes: 300,
            },
          ],
          unsupported_fields: [],
          error: null,
        },
        {
          provider: "chatgpt_codex",
          enabled: true,
          availability: "available",
          freshness: "fresh",
          last_sync_unix_ms: 1000,
          plan: "plus",
          windows: [
            {
              key: "primary",
              label: "Primary",
              status: "ok",
              used_percent: 20,
              remaining_percent: 80,
              resets_at_unix_sec: 1_700_003_600,
              window_duration_minutes: null,
            },
          ],
          unsupported_fields: ["provider_model_breakdown"],
          error: null,
        },
      ],
    },
    account_usage: { providers: [] },
    project_usage: {
      availability: "available",
      coverage: "opt_in_participating_projects",
      summary: {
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
        status: "available",
      },
      buckets: [],
      models: [],
      projects: [],
      worktrees: [],
      sessions: [],
      available_filters: {
        providers: [],
        models: [],
        projects: [],
        worktrees: [],
        sessions: [],
      },
    },
    integrations: [],
    subscription_charges: {
      status: "unavailable",
      reason: "no billing API access",
    },
    warnings: [],
  };
  return { ...base, ...overrides };
}

function aiUsageSource(statusValue, overrides = {}) {
  return {
    status: statusValue,
    error: null,
    loading: false,
    lastUpdatedAt: null,
    ...overrides,
  };
}

function baseInput(overrides = {}) {
  return {
    healthState: "connected",
    system: source(status(systemSnapshot())),
    containers: source(status(containersSnapshot())),
    projects: source(status(projectsSnapshot())),
    agents: source(status(agentsSnapshot())),
    openspec: source(status(openspecSnapshot())),
    ...overrides,
  } satisfies DashboardInput;
}

describe("summary calculations", () => {
  test("counts projects separately from linked worktrees and dirty worktrees", () => {
    const input = baseInput({
      projects: source(
        status(
          projectsSnapshot([
            project("demo", {
              working_tree: dirtyTree(),
              worktrees: [
                worktree("/tmp/demo-wt-1", { working_tree: dirtyTree() }),
                worktree("/tmp/demo-wt-2"),
              ],
            }),
            project("other", {
              worktrees: [worktree("/tmp/other-wt-1")],
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.projects.projects).toBe(2);
    expect(view.summary.projects.linkedWorktrees).toBe(3);
    expect(view.summary.projects.dirtyWorktrees).toBe(1);
    expect(view.summary.projects.dirtyProjects).toBe(1);
    expect(view.summary.projects.availability).toBe("available");
    const projectCard = view.summary.cards.find((card) => card.key === "projects");
    const worktreeCard = view.summary.cards.find((card) => card.key === "worktrees");
    expect(projectCard?.value).toBe("2");
    expect(worktreeCard?.value).toBe("3");
  });

  test("clean linked worktrees report genuine zero, not unavailable", () => {
    const input = baseInput({
      projects: source(
        status(
          projectsSnapshot([
            project("demo", {
              worktrees: [worktree("/tmp/demo-wt-1"), worktree("/tmp/demo-wt-2")],
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.projects.projects).toBe(1);
    expect(view.summary.projects.linkedWorktrees).toBe(2);
    expect(view.summary.projects.dirtyWorktrees).toBe(0);
    expect(view.summary.projects.availability).toBe("available");
  });

  test("counts only effective working, idle, and stale agent states", () => {
    const input = baseInput({
      agents: source(
        status(
          agentsSnapshot([
            agentRecord("working", "working"),
            agentRecord("idle", "idle"),
            agentRecord("stale", "working"),
            agentRecord("waiting", "waiting"),
            agentRecord("completed", "completed"),
            agentRecord("error", "error"),
            agentRecord("unknown", "unknown"),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.agents.working).toBe(1);
    expect(view.summary.agents.idle).toBe(1);
    expect(view.summary.agents.stale).toBe(1);
    expect(view.summary.agents.total).toBe(7);
    expect(view.summary.agents.availability).toBe("available");
    expect(view.summary.agents.monitoring).toBe("active");
    const card = view.summary.cards.find((candidate) => candidate.key === "agents");
    expect(card?.label).toBe("Working agents");
    expect(card?.value).toBe("1");
    expect(card?.detail).toContain("Total: 7");
    expect(card?.detail).toContain("Idle: 1");
    expect(card?.detail).toContain("Stale: 1");
  });

  test("empty active monitoring reports genuine zero agent counts", () => {
    const view = buildDashboardView(baseInput());
    expect(view.summary.agents.working).toBe(0);
    expect(view.summary.agents.idle).toBe(0);
    expect(view.summary.agents.stale).toBe(0);
    expect(view.summary.agents.total).toBe(0);
    expect(view.summary.agents.availability).toBe("available");
    expect(view.summary.agents.monitoring).toBe("active");
  });

  test("aggregates active OpenSpec tasks and excludes archived changes", () => {
    const input = baseInput({
      openspec: source(
        status(
          openspecSnapshot([
            openspecChange("active-one", "implementation", 2, 4),
            openspecChange("active-two", "planning", 1, 2),
            openspecChange("archived", "archived", 5, 5),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.openspec.activeChanges).toBe(2);
    expect(view.summary.openspec.workspaceCount).toBe(1);
    expect(view.summary.openspec.workspaceOccurrences).toBe(2);
    expect(view.summary.openspec.divergentProgressCount).toBe(0);
    expect(view.summary.openspec.completedTasks).toBe(3);
    expect(view.summary.openspec.totalTasks).toBe(6);
    expect(view.summary.openspec.progressPercent).toBe(50);
    const card = view.summary.cards.find((candidate) => candidate.key === "openspec");
    expect(card?.value).toBe("2");
    expect(card?.detail).toContain("3 / 6 tasks (50%)");
  });

  test("active changes without tasks and archived-only snapshots stay truthful", () => {
    const noTasks = buildDashboardView(
      baseInput({
        openspec: source(
          status(openspecSnapshot([openspecChange("planned", "planning", 0, 0)])),
        ),
      }),
    );
    expect(noTasks.summary.openspec.activeChanges).toBe(1);
    expect(noTasks.summary.openspec.totalTasks).toBe(0);
    expect(noTasks.summary.openspec.progressPercent).toBe(0);
    expect(noTasks.summary.openspec.detail).toContain("no tasks");

    const archivedOnly = buildDashboardView(
      baseInput({
        openspec: source(
          status(openspecSnapshot([openspecChange("old", "archived", 4, 4)])),
        ),
      }),
    );
    expect(archivedOnly.summary.openspec.activeChanges).toBe(0);
    expect(archivedOnly.summary.openspec.completedTasks).toBe(0);
    expect(archivedOnly.summary.openspec.totalTasks).toBe(0);
    expect(archivedOnly.summary.openspec.availability).toBe("available");
  });

  test("counts running and unhealthy containers from real inventory", () => {
    const input = baseInput({
      containers: source(
        status(
          containersSnapshot([
            containerRecord("healthy-running"),
            containerRecord("unhealthy-running", { health: "unhealthy" }),
            containerRecord("stopped", {
              state: "exited",
              health: "none",
              uptime_seconds: null,
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.containers.running).toBe(2);
    expect(view.summary.containers.unhealthy).toBe(1);
    expect(view.summary.containers.total).toBe(3);
    expect(view.summary.containers.availability).toBe("available");
    const card = view.summary.cards.find((candidate) => candidate.key === "containers");
    expect(card?.value).toBe("2");
    expect(card?.detail).toContain("1 unhealthy");
  });

  test("available Docker with no containers reports genuine zero", () => {
    const view = buildDashboardView(baseInput());
    expect(view.summary.containers.running).toBe(0);
    expect(view.summary.containers.unhealthy).toBe(0);
    expect(view.summary.containers.availability).toBe("available");
    const card = view.summary.cards.find((candidate) => candidate.key === "containers");
    expect(card?.value).toBe("0");
    expect(card?.availability).toBe("available");
  });

  test("truncated snapshots are marked partial everywhere", () => {
    const input = baseInput({
      projects: source(
        status(projectsSnapshot([project("demo")], { truncated: true })),
      ),
      agents: source(
        status(agentsSnapshot([agentRecord("working", "working")], { truncated: true })),
      ),
      openspec: source(
        status(openspecSnapshot([openspecChange("change", "planning", 0, 1)], { truncated: true })),
      ),
      containers: source(
        status(containersSnapshot([containerRecord("runner")], { truncated: true })),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.projects.availability).toBe("partial");
    expect(view.summary.projects.truncated).toBeTrue();
    expect(view.summary.agents.availability).toBe("partial");
    expect(view.summary.openspec.availability).toBe("partial");
    expect(view.summary.containers.availability).toBe("partial");
    expect(
      view.summary.cards.find((candidate) => candidate.key === "containers")?.detail,
    ).toContain("partial");
  });
});

describe("degraded infrastructure and container states", () => {
  test("renders real system metrics, identity, and timestamps", () => {
    const view = buildDashboardView(baseInput());
    const system = view.infrastructure.system;
    expect(system.availability).toBe("available");
    expect(system.provenance).toBe("host");
    expect(system.snapshot?.hostname).toBe("fixture-host");
    expect(system.snapshot?.uptimeFormatted).toBe("1d 1h");
    expect(system.snapshot?.cpuUsagePercent.value).toBe(25.5);
    expect(system.snapshot?.cpuUsagePercent.formatted).toBe("25.5%");
    expect(system.snapshot?.memory.formatted).toContain("750 B of 1000 B");
    expect(system.snapshot?.mounts[0].usage.value?.used_percent).toBe(75);
    expect(system.cacheWarning).toBeNull();
  });

  test("keeps unsupported, unavailable, and not-applicable metrics distinct", () => {
    const snapshot = systemSnapshot({
      temperature_celsius: metricUnavailable("unsupported", "no sensor"),
      swap: available({
        total_bytes: 0,
        free_bytes: 0,
        used_bytes: 0,
        used_percent: metricUnavailable("not_applicable", "no swap"),
      }),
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
        { path: "/missing", usage: metricUnavailable("unavailable", "permission denied") },
      ],
    });
    const view = buildDashboardView(baseInput({ system: source(status(snapshot)) }));
    const system = view.infrastructure.system.snapshot;
    expect(system?.temperatureCelsius.status).toBe("unsupported");
    expect(system?.temperatureCelsius.statusLabel).toBe("Unsupported");
    expect(system?.temperatureCelsius.value).toBeNull();
    expect(system?.cpuUsagePercent.value).toBe(25.5);
    expect(system?.swap.notConfigured).toBeTrue();
    expect(system?.swap.status).toBe("not_applicable");
    expect(system?.swap.formatted).toBe("No swap configured");
    expect(system?.mounts[0].usage.status).toBe("available");
    expect(system?.mounts[1].usage.status).toBe("unavailable");
    expect(system?.mounts[1].usage.formatted).toBeNull();
    expect(system?.mounts[1].usage.reason).toBe("permission denied");
  });

  test("shows no configured mounts explicitly", () => {
    const view = buildDashboardView(
      baseInput({ system: source(status(systemSnapshot({ mounts: [] }))) }),
    );
    expect(view.infrastructure.system.snapshot?.mounts).toEqual([]);
    expect(view.infrastructure.system.snapshot?.mountsAvailability).toBe("empty");
  });

  test("truncated system snapshot is partial and visible in attention", () => {
    const view = buildDashboardView(
      baseInput({ system: source(status(systemSnapshot({ truncated: true }))) }),
    );
    expect(view.infrastructure.system.availability).toBe("partial");
    expect(view.infrastructure.system.truncated).toBeTrue();
    expect(view.attention.items.some((item) => item.title === "System results truncated")).toBeTrue();
  });

  test("Docker disabled, unsupported, and unavailable are never zero containers", () => {
    for (const [dockerStatus, expectedAvailability, expectedValue] of [
      ["disabled", "disabled", "Docker disabled"],
      ["unsupported", "unsupported", "Docker unsupported"],
      ["unavailable", "unavailable", "Docker unavailable"],
    ] as const) {
      const view = buildDashboardView(
        baseInput({
          containers: source(
            status(
              containersSnapshot([], {
                dockerStatus,
                dockerReason: "fixture reason",
              }),
            ),
          ),
        }),
      );
      expect(view.summary.containers.availability).toBe(expectedAvailability);
      expect(view.summary.containers.running).toBeNull();
      expect(view.summary.containers.unhealthy).toBeNull();
      expect(view.summary.containers.dockerStatus).toBe(dockerStatus);
      const card = view.summary.cards.find((candidate) => candidate.key === "containers");
      expect(card?.value).toBe(expectedValue);
      if (dockerStatus === "unavailable") {
        const notice = view.attention.items.find(
          (item) => item.kind === "container_health_unavailable",
        );
        expect(notice?.detail).toContain("fixture reason");
        expect(view.attention.informational.some((item) => item.kind === "container_health_unavailable")).toBeFalse();
      } else {
        expect(view.attention.items.some((item) => item.kind === "container_health_unavailable")).toBeFalse();
        const info = view.attention.informational.find(
          (item) => item.kind === "container_health_unavailable",
        );
        expect(info?.detail).toContain("fixture reason");
      }
      expect(view.attention.complete).toBeFalse();
    }
  });

  test("unhealthy containers appear in attention when Docker is available", () => {
    const view = buildDashboardView(
      baseInput({
        containers: source(
          status(
            containersSnapshot([
              containerRecord("bad-one", { health: "unhealthy" }),
              containerRecord("good-one"),
            ]),
          ),
        ),
      }),
    );
    const unhealthy = view.attention.items.filter(
      (item) => item.kind === "unhealthy_container",
    );
    expect(unhealthy).toHaveLength(1);
    expect(unhealthy[0].title).toContain("bad-one");
    expect(unhealthy[0].href).toBe(DASHBOARD_LINKS.containers);
  });

  test("available Docker with no unhealthy containers reports no container attention", () => {
    const view = buildDashboardView(
      baseInput({
        containers: source(status(containersSnapshot([containerRecord("runner")]))),
      }),
    );
    expect(
      view.attention.items.some(
        (item) =>
          item.kind === "unhealthy_container" ||
          item.kind === "container_health_unavailable",
      ),
    ).toBeFalse();
    expect(view.attention.complete).toBeTrue();
  });

  test("truncated container inventory marks health findings partial", () => {
    const view = buildDashboardView(
      baseInput({
        containers: source(
          status(
            containersSnapshot([containerRecord("bad", { health: "unhealthy" })], {
              truncated: true,
            }),
          ),
        ),
      }),
    );
    expect(
      view.attention.items.some((item) => item.title === "Container inventory truncated"),
    ).toBeTrue();
    expect(view.summary.containers.availability).toBe("partial");
  });

  test("agent bridge disabled or unavailable is not a genuine zero", () => {
    for (const [bridgeStatus, availability] of [
      ["disabled", "disabled"],
      ["unavailable", "unavailable"],
      ["unsupported", "unsupported"],
    ] as const) {
      const input = baseInput({
        agents: source(
          status(
            agentsSnapshot([], {
              integrations: [
                { kind: "pi_project_status_bridge", status: bridgeStatus },
                { kind: "workmux_native_status", status: "unsupported" },
              ],
            }),
          ),
        ),
      });
      const view = buildDashboardView(input);
      expect(view.summary.agents.availability).toBe(availability);
      expect(view.summary.agents.working).toBeNull();
      expect(view.summary.agents.total).toBeNull();
      expect(view.summary.agents.monitoring).toBe(bridgeStatus);
      expect(view.activeDevelopment.agents.availability).toBe(availability);
      expect(view.activeDevelopment.agents.items).toEqual([]);
      const card = view.summary.cards.find((candidate) => candidate.key === "agents");
      expect(card?.value).not.toBe("0");
    }
  });
});

describe("partial failures, loading, and freshness", () => {
  test("one failed endpoint does not zero-fill other sources or the failed summary", () => {
    const input = baseInput({
      projects: source(null, "Unable to load projects: timeout."),
      openspec: source(
        status(openspecSnapshot([openspecChange("active", "planning", 1, 2)])),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.projects.availability).toBe("unavailable");
    expect(view.summary.projects.projects).toBeNull();
    expect(view.activeDevelopment.dirty.availability).toBe("unavailable");
    expect(view.activeDevelopment.dirty.detail).toContain("timeout");
    expect(view.summary.openspec.activeChanges).toBe(1);
    expect(view.activeDevelopment.openspec.items).toHaveLength(1);
    expect(
      view.attention.items.some(
        (item) => item.kind === "source_error" && item.title.includes("Projects"),
      ),
    ).toBeTrue();
  });

  test("pending initial loading is independent and does not claim zero", () => {
    const input = baseInput({
      projects: source(null, null, true),
      agents: source(null, null, true),
    });
    const view = buildDashboardView(input);
    expect(view.summary.projects.loading).toBeTrue();
    expect(view.summary.projects.projects).toBeNull();
    expect(
      view.summary.cards.find((candidate) => candidate.key === "projects")?.value,
    ).toBe("Loading…");
    expect(view.summary.openspec.activeChanges).toBe(0);
    expect(
      view.attention.items.some((item) => item.title.includes("System request failed")),
    ).toBeFalse();
  });

  test("existing data is retained while a refresh error is surfaced", () => {
    const input = baseInput({
      projects: {
        status: status(projectsSnapshot([project("demo")])),
        error: "Unable to load projects: timeout.",
        loading: false,
      },
    });
    const view = buildDashboardView(input);
    expect(view.summary.projects.projects).toBe(1);
    expect(view.summary.projects.availability).toBe("available");
    const errorItem = view.attention.items.find(
      (item) => item.kind === "source_error" && item.title.includes("Projects refresh failed"),
    );
    expect(errorItem?.detail).toContain("timeout");
  });

  test("fresh, stale, unavailable, and disconnected freshness are distinct", () => {
    const fresh = buildDashboardView(baseInput());
    expect(fresh.infrastructure.system.freshness).toBe("fresh");
    expect(fresh.infrastructure.system.connected).toBeTrue();
    expect(fresh.infrastructure.system.cacheWarning).toBeNull();
    expect(fresh.attention.complete).toBeTrue();

    const stale = buildDashboardView(
      baseInput({
        system: source(
          status(systemSnapshot(), { freshness: "stale", age: 45, connected: true }),
        ),
      }),
    );
    expect(stale.infrastructure.system.freshness).toBe("stale");
    expect(stale.infrastructure.system.snapshotAgeSeconds).toBe(45);
    expect(stale.infrastructure.system.cacheWarning).toBe("stale");
    expect(stale.infrastructure.system.snapshot).not.toBeNull();
    expect(
      stale.attention.items.some(
        (item) => item.kind === "stale" && item.detail.includes("45 seconds"),
      ),
    ).toBeTrue();

    const disconnected = buildDashboardView(
      baseInput({
        system: source(
          status(systemSnapshot(), {
            freshness: "fresh",
            connected: false,
            lastError: "connection refused",
          }),
        ),
      }),
    );
    expect(disconnected.infrastructure.system.connected).toBeFalse();
    expect(disconnected.infrastructure.system.freshness).toBe("fresh");
    expect(disconnected.infrastructure.system.cacheWarning).toBe("disconnected");
    expect(
      disconnected.attention.items.some(
        (item) => item.kind === "disconnected" && item.detail.includes("connection refused"),
      ),
    ).toBeTrue();
    expect(
      disconnected.attention.items.some((item) => item.kind === "stale"),
    ).toBeFalse();

    const unavailable = buildDashboardView(
      baseInput({
        system: source(
          status(null, {
            freshness: "unavailable",
            age: null,
            connected: true,
          }),
        ),
      }),
    );
    expect(unavailable.infrastructure.system.availability).toBe("unavailable");
    expect(unavailable.infrastructure.system.snapshot).toBeNull();
    expect(
      unavailable.attention.items.some(
        (item) => item.title === "System snapshot unavailable",
      ),
    ).toBeTrue();
  });
});

describe("active development, attention, and provenance", () => {
  test("lists dirty projects and dirty linked worktrees", () => {
    const input = baseInput({
      projects: source(
        status(
          projectsSnapshot([
            project("dirty", { working_tree: dirtyTree({ staged: 2 }) }),
            project("clean", {
              worktrees: [
                worktree("/tmp/clean-wt", {
                  branch: "feat/work",
                  working_tree: dirtyTree({ conflicted: 1, has_conflicts: true }),
                }),
              ],
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.activeDevelopment.dirty.items).toHaveLength(2);
    expect(view.activeDevelopment.dirty.items[0]).toMatchObject({
      kind: "project",
      projectName: "dirty",
      staged: 2,
    });
    expect(view.activeDevelopment.dirty.items[1]).toMatchObject({
      kind: "worktree",
      projectName: "clean",
      branch: "feat/work",
      hasConflicts: true,
      conflicted: 1,
    });
    expect(
      view.attention.items.some(
        (item) => item.kind === "conflict" && item.title.includes("clean worktree"),
      ),
    ).toBeTrue();
  });

  test("lists active agents with association, unmatched state, and excludes inactive states", () => {
    const input = baseInput({
      agents: source(
        status(
          agentsSnapshot([
            agentRecord("working", "working"),
            agentRecord("idle", "idle", {
              workspace: {
                workspace_path: "/unmatched",
                match_kind: "unmatched",
                project_name: null,
                project_path: null,
                worktree_path: null,
                branch: null,
              },
            }),
            agentRecord("stale", "working"),
            agentRecord("completed", "completed"),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.activeDevelopment.agents.items).toHaveLength(3);
    expect(view.activeDevelopment.agents.items.map((item) => item.state)).toEqual([
      "working",
      "idle",
      "stale",
    ]);
    expect(view.activeDevelopment.agents.items[0].matchKind).toBe("project");
    expect(view.activeDevelopment.agents.items[1].matchKind).toBe("unmatched");
    expect(view.activeDevelopment.agents.items[1].projectName).toBeNull();
    expect(view.activeDevelopment.agents.items[1].worktreePath).toBeNull();
    expect(view.activeDevelopment.agents.items[2].state).toBe("stale");
    expect(
      view.attention.items.some(
        (item) => item.kind === "stale_agent" && item.title.includes("Stale pi agent"),
      ),
    ).toBeTrue();
  });

  test("lists non-archived OpenSpec changes and excludes archived entries", () => {
    const input = baseInput({
      openspec: source(
        status(
          openspecSnapshot([
            openspecChange("implementing", "implementation", 1, 2),
            openspecChange("old", "archived", 3, 3),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.activeDevelopment.openspec.items).toHaveLength(1);
    expect(view.activeDevelopment.openspec.items[0]).toMatchObject({
      name: "implementing",
      progressPercent: 50,
      projectName: "demo",
    });
  });

  test("prioritizes incomplete OpenSpec changes over completed ones without dropping them", () => {
    const input = baseInput({
      openspec: source(
        status(
          openspecSnapshot([
            openspecChange("complete-a", "tasks_complete", 4, 4),
            openspecChange("planning", "planning", 0, 3),
            openspecChange("complete-b", "tasks_complete", 2, 2),
            openspecChange("implementing", "implementation", 1, 3),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.openspec.activeChanges).toBe(4);
    expect(view.activeDevelopment.openspec.items.map((item) => item.name)).toEqual([
      "planning",
      "implementing",
      "complete-a",
      "complete-b",
    ]);
  });

  test("deduplicates repeated OpenSpec changes for totals while preserving workspace-qualified identities", () => {
    const input = baseInput({
      openspec: source(
        status(
          openspecSnapshot([
            openspecChange("shared-change", "implementation", 1, 4, {
              workspace: {
                project_name: "demo",
                project_path: "/tmp/demo",
                workspace_path: "/tmp/demo",
                workspace_kind: "main_worktree",
                branch: "main",
                detached_head: false,
              },
            }),
            openspecChange("shared-change", "implementation", 3, 4, {
              workspace: {
                project_name: "demo",
                project_path: "/tmp/demo",
                workspace_path: "/tmp/demo-wt",
                workspace_kind: "linked_worktree",
                branch: "feat/shared",
                detached_head: false,
              },
            }),
            openspecChange("other-change", "planning", 0, 2, {
              workspace: {
                project_name: "demo",
                project_path: "/tmp/demo",
                workspace_path: "/tmp/demo-wt",
                workspace_kind: "linked_worktree",
                branch: "feat/shared",
                detached_head: false,
              },
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.openspec.activeChanges).toBe(2);
    expect(view.summary.openspec.workspaceCount).toBe(2);
    expect(view.summary.openspec.workspaceOccurrences).toBe(3);
    expect(view.summary.openspec.divergentProgressCount).toBe(1);
    expect(view.summary.openspec.completedTasks).toBe(3);
    expect(view.summary.openspec.totalTasks).toBe(6);
    expect(view.summary.openspec.detail).toContain("3 occurrences across 2 workspaces");
    expect(view.summary.openspec.detail).toContain("1 with differing worktree progress");
    expect(view.activeDevelopment.openspec.items).toHaveLength(2);
    const shared = view.activeDevelopment.openspec.items.find(
      (item) => item.name === "shared-change",
    );
    expect(shared?.workspaces).toHaveLength(2);
    expect(shared?.workspaces.map((workspace) => workspace.workspaceQualifiedId)).toEqual([
      "/tmp/demo-wt:shared-change",
      "/tmp/demo:shared-change",
    ]);
    expect(shared?.workspaces.map((workspace) => workspace.branch)).toEqual([
      "feat/shared",
      "main",
    ]);
    expect(shared?.completedTasks).toBe(3);
    expect(shared?.divergentProgress).toBeTrue();
    expect(shared?.minProgressPercent).toBe(25);
    expect(shared?.maxProgressPercent).toBe(75);
    expect(shared?.taskSummaryLabel).toBe("1–3 / 4 tasks");
    expect(shared?.progressSummaryLabel).toBe("25%–75%");
  });

  test("groups OpenSpec changes by canonical project identity and change name", () => {
    const input = baseInput({
      openspec: source(
        status(
          openspecSnapshot([
            openspecChange("same-change", "implementation", 1, 4, {
              workspace: {
                project_name: "alpha",
                project_path: "/tmp/alpha",
                workspace_path: "/tmp/alpha",
                workspace_kind: "main_worktree",
                branch: "main",
                detached_head: false,
              },
            }),
            openspecChange("same-change", "implementation", 2, 4, {
              workspace: {
                project_name: "beta",
                project_path: "/tmp/beta",
                workspace_path: "/tmp/beta",
                workspace_kind: "main_worktree",
                branch: "main",
                detached_head: false,
              },
            }),
            openspecChange("other-change", "planning", 0, 2, {
              workspace: {
                project_name: "alpha",
                project_path: "/tmp/alpha",
                workspace_path: "/tmp/alpha",
                workspace_kind: "main_worktree",
                branch: "main",
                detached_head: false,
              },
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.openspec.activeChanges).toBe(3);
    expect(view.summary.openspec.workspaceCount).toBe(2);
    expect(view.summary.openspec.workspaceOccurrences).toBe(3);
    expect(view.summary.openspec.divergentProgressCount).toBe(0);
    expect(
      view.activeDevelopment.openspec.items.filter((item) => item.name === "same-change"),
    ).toHaveLength(2);
    expect(
      view.activeDevelopment.openspec.items.map((item) => item.projectPath).sort(),
    ).toEqual(["/tmp/alpha", "/tmp/alpha", "/tmp/beta"]);
  });

  test("active development previews cap at five while preserving total counts", () => {
    const dirtyProjects = Array.from({ length: 7 }, (_, index) =>
      project(`dirty-${index}`, { working_tree: dirtyTree() }),
    );
    const agents = Array.from({ length: 7 }, (_, index) =>
      agentRecord("working", "working", { session_id: `agent-${index}` }),
    );
    const changes = Array.from({ length: 7 }, (_, index) =>
      openspecChange(`change-${index}`, index === 0 ? "planning" : "implementation", 1, 2),
    );
    const view = buildDashboardView(
      baseInput({
        projects: source(status(projectsSnapshot(dirtyProjects))),
        agents: source(status(agentsSnapshot(agents))),
        openspec: source(status(openspecSnapshot(changes))),
      }),
    );
    expect(ACTIVE_DEVELOPMENT_PREVIEW_LIMIT).toBe(5);
    expect(previewItems(view.activeDevelopment.dirty.items)).toHaveLength(5);
    expect(previewItems(view.activeDevelopment.agents.items)).toHaveLength(5);
    expect(previewItems(view.activeDevelopment.openspec.items)).toHaveLength(5);
    expect(view.activeDevelopment.dirty.items).toHaveLength(7);
    expect(view.activeDevelopment.agents.items).toHaveLength(7);
    expect(view.activeDevelopment.openspec.items).toHaveLength(7);
    expect(view.summary.projects.projects).toBe(7);
    expect(view.summary.agents.total).toBe(7);
    expect(view.summary.openspec.activeChanges).toBe(7);
  });

  test("preserves mixed host and container provenance and labels environments", () => {
    const input = baseInput({
      system: source(
        status(systemSnapshot({ environment: "container" })),
      ),
      projects: source(
        status(projectsSnapshot([], { environment: "host" })),
      ),
      containers: source(
        status(containersSnapshot([], { environment: "container" })),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.provenance.system).toBe("container");
    expect(view.provenance.containers).toBe("container");
    expect(view.provenance.projects).toBe("host");
    expect(view.provenance.containsContainerData).toBeTrue();
    expect(view.provenance.hasMixedProvenance).toBeTrue();
    expect(view.infrastructure.system.provenance).toBe("container");
    expect(environmentLabelFor(view.provenance.system)).toBe("Container-scoped data");
    expect(environmentLabelFor("host")).toBe("Native host data");
  });

  test("pure container provenance is identified without claiming mixed host data", () => {
    const input = baseInput({
      system: source(status(systemSnapshot({ environment: "container" }))),
      projects: source(status(projectsSnapshot([], { environment: "container" }))),
      agents: source(status(agentsSnapshot([], { environment: "container" }))),
      openspec: source(status(openspecSnapshot([], { environment: "container" }))),
      containers: source(status(containersSnapshot([], { environment: "container" }))),
    });
    const view = buildDashboardView(input);
    expect(view.provenance.containsContainerData).toBeTrue();
    expect(view.provenance.hasMixedProvenance).toBeFalse();
  });

  test("backend unavailable and disconnected sources appear in attention", () => {
    const view = buildDashboardView(
      baseInput({
        healthState: "unavailable",
        containers: source(null, "Network error"),
      }),
    );
    expect(
      view.attention.items.some((item) => item.kind === "backend_unavailable"),
    ).toBeTrue();
    expect(
      view.attention.items.some(
        (item) => item.kind === "source_error" && item.title.includes("Containers"),
      ),
    ).toBeTrue();
    expect(
      view.attention.items.some(
        (item) => item.kind === "container_health_unavailable",
      ),
    ).toBeTrue();
  });
});

describe("navigation and Overview presentation", () => {
  test("every dashboard link target maps to an existing route page", () => {
    const webRoot = path.resolve(import.meta.dir, "../web");
    for (const target of DASHBOARD_LINK_TARGETS) {
      const routeFile = path.join(webRoot, "src/routes", target, "+page.svelte");
      expect(fs.existsSync(routeFile)).toBeTrue();
    }
  });

  test("Overview page has no demo content and only read-only controls", async () => {
    const pagePath = path.resolve(import.meta.dir, "../web/src/routes/+page.svelte");
    const source = await Bun.file(pagePath).text();
    for (const forbidden of [
      "Demo data",
      "DemoBadge",
      "demoMetrics",
      "demoActivity",
      "Placeholder",
      "Start container",
      "Stop container",
      "Restart container",
      "Delete container",
      "View logs",
      "View secrets",
    ]) {
      expect(source.includes(forbidden)).toBeFalse();
    }
    const buttons = source.match(/<Button[\s\S]*?<\/Button>/g) ?? [];
    expect(buttons.length).toBeGreaterThan(0);
    for (const button of buttons) {
      expect(button.includes("Refresh") || button.includes("Retry")).toBeTrue();
    }
  });

  test("Overview layout prioritizes daily focus and active development, with compact responsive accessible sections", async () => {
    const pagePath = path.resolve(import.meta.dir, "../web/src/routes/+page.svelte");
    const source = await Bun.file(pagePath).text();
    expect(source).toContain("items-start");
    expect(source).toContain("previewItems");
    expect(source).not.toContain("model.summary.cards");
    expect(source).not.toContain("Attention required");
    const dailyFocusIndex = source.indexOf('id="daily-focus-heading"');
    const activeIndex = source.indexOf('id="active-development-heading"');
    const aiIndex = source.indexOf('id="ai-usage-heading"');
    const infrastructureIndex = source.indexOf('id="infrastructure-heading"');
    expect(dailyFocusIndex).toBeGreaterThan(-1);
    expect(activeIndex).toBeGreaterThan(dailyFocusIndex);
    expect(aiIndex).toBeGreaterThan(activeIndex);
    expect(infrastructureIndex).toBeGreaterThan(aiIndex);
    for (const link of [
      "View tasks",
      "View projects",
      "View worktrees",
      "View agents",
      "View OpenSpec",
      "View AI Usage",
      "View server",
      "View containers",
    ]) {
      expect(source).toContain(link);
    }
    expect(source).toContain("{#if model.attention.items.length > 0}");
    expect(source).toContain("aria-labelledby");
    expect(source).toContain('role="progressbar"');
    expect(source).toContain("aria-valuenow");
    expect(source).toContain("focus-visible:ring-2");
    expect(source).toContain("sm:grid-cols-2");
    expect(source).toContain("lg:grid-cols-2");
    expect(source).toContain("lg:grid-cols-3");
    expect(source).toContain("<UsageBar");
    expect(source).toContain("Local observed");
    expect(source).toContain("Account-wide and local scopes are separate and never summed.");
    expect(source).toContain("workspaces.slice(0, 2)");
    expect(source).toContain("workspaceQualifiedId");
    expect(source).toContain("activeAgents");
    expect(source).toContain("agentStateClass");
    expect(source).toContain("working");
    expect(source).toContain("idle");
    expect(source).toContain("stale");
    expect(source).not.toContain("model.attention.informational");
    expect(source).toContain("divide-y");
    expect(source).not.toContain("<Badge");
    expect(source).not.toContain("bg-muted/20");
    expect(source).toContain("divergentProgress");
    expect(source).toContain("taskSummaryLabel");
    expect(source).toContain("progressSummaryLabel");
    expect(source).toContain("minProgressPercent");
    expect(source).toContain("maxProgressPercent");
    expect(source).toContain("Progress varies across worktrees.");
    for (const link of [
      "DASHBOARD_LINKS.tasks",
      "DASHBOARD_LINKS.projects",
      "DASHBOARD_LINKS.worktrees",
      "DASHBOARD_LINKS.agents",
      "DASHBOARD_LINKS.openspec",
      "DASHBOARD_LINKS.server",
      "DASHBOARD_LINKS.containers",
      "model.aiUsage.href",
    ]) {
      expect(source).toContain(link);
    }
    expect(source).toContain("xl:grid-cols-4");
    expect(source).toContain("min-w-0");
    expect(source).toContain("truncate");
    expect(source).toContain("aria-valuemin");
    expect(source).toContain("aria-valuemax");
    expect(source).toContain("aria-valuetext");
    expect(source).toContain('role="status"');
    expect(source).toContain('role="alert"');
    const layoutCss = await Bun.file(
      path.resolve(import.meta.dir, "../web/src/routes/layout.css"),
    ).text();
    expect(layoutCss).toContain(":root");
    expect(layoutCss).toContain(".dark");
    expect(layoutCss).toContain("--background");
    expect(layoutCss).toContain("--foreground");
    expect(source).not.toContain("recharts");
    expect(source).not.toContain("chart.js");
    expect(source).not.toContain("sparkline");
    expect(source).not.toContain("bg-white");
    expect(source).not.toContain("text-black");
    expect(source).toContain("text-muted-foreground");
    expect(source).toContain("dark:text-amber");
    const layoutSource = await Bun.file(
      path.resolve(import.meta.dir, "../web/src/routes/+layout.svelte"),
    ).text();
    expect(layoutSource).toContain("max-w-7xl");
  });

  test("Overview lifecycle and refresh avoid duplicate polling and keep health layout-owned", async () => {
    const pagePath = path.resolve(import.meta.dir, "../web/src/routes/+page.svelte");
    const source = await Bun.file(pagePath).text();
    expect(source).toContain("system.start()");
    expect(source).toContain("containers.start()");
    expect(source).toContain("projects.start()");
    expect(source).toContain("agents.start()");
    expect(source).toContain("openspec.start()");
    expect(source).toContain("dashboardTasks.start()");
    expect(source).toContain("aiUsage.start(defaultAiUsageQuery())");
    expect(source).not.toContain("health.start()");
    expect(source).not.toContain("health.stop()");
    expect(source).toContain("Promise.allSettled");
    expect(source).toContain("dashboardTasks.refresh()");
    expect(source).toContain("aiUsage.refresh(defaultAiUsageQuery())");
    expect(source).toContain("clearInterval(clock)");
    expect(source).toContain("dashboardTasks.stop()");
    expect(source).toContain("aiUsage.stop()");
  });

  test("Dashboard task source and AI usage store reuse contracts with one-request guards", async () => {
    const tasksStoreSource = await Bun.file(
      path.resolve(import.meta.dir, "../web/src/lib/dashboard-tasks.svelte.ts"),
    ).text();
    expect(tasksStoreSource).toContain("#inFlight");
    expect(tasksStoreSource).toContain("AbortController");
    expect(tasksStoreSource).toContain("REQUEST_TIMEOUT_MS");
    expect(tasksStoreSource).toContain("parseTaskListResponse");
    expect(tasksStoreSource).toContain("isFeatureStateError");
    expect(tasksStoreSource).toContain("dashboardTaskQuery()");
    expect(tasksStoreSource).toContain("setInterval");
    expect(tasksStoreSource).toContain("clearInterval");
    for (const forbidden of ["createTask", "editTask", "transitionTask", "archiveTask", "restoreTask"]) {
      expect(tasksStoreSource).not.toContain(forbidden);
    }
    const aiStoreSource = await Bun.file(
      path.resolve(import.meta.dir, "../web/src/lib/ai-usage.svelte.ts"),
    ).text();
    expect(aiStoreSource).toContain("refresh(queryOverride?: AiUsageQueryParams)");
    expect(aiStoreSource).toContain("start(queryOverride?: AiUsageQueryParams)");
    expect(aiStoreSource).toContain("queryOverride ?? this.query");
    expect(aiStoreSource).toContain("#queryOverride");
    expect(aiStoreSource).toContain("#inFlight");
    expect(aiStoreSource).toContain("clearInterval");
  });
});

describe("workspace publisher status aggregation", () => {
  const baseWorkspace = {
    source: "bridge",
    freshness: "fresh",
    published_at_unix_ms: 1000,
    snapshot_age_seconds: 1,
    sequence: 1,
    publisher_version: "0.1.0",
    partial: false,
    truncated: false,
    error: null,
    domains: [
      { domain: "projects", status: "available", truncated: false, error: null },
      { domain: "openspec", status: "available", truncated: false, error: null },
      { domain: "agents", status: "available", truncated: false, error: null }
    ]
  };

  function withWorkspace(statusValue, workspace_metadata) {
    return { ...statusValue, workspace_metadata };
  }

  test("disabled and unavailable publisher states are not shown as zero project values", () => {
    const disabled = buildDashboardView(
      baseInput({
        projects: source(
          withWorkspace(status(null), { ...baseWorkspace, source: "disabled" })
        ),
        agents: source(
          withWorkspace(status(null), { ...baseWorkspace, source: "disabled" })
        ),
        openspec: source(
          withWorkspace(status(null), { ...baseWorkspace, source: "disabled" })
        )
      })
    );
    expect(disabled.summary.projects.projects).toBeNull();
    expect(disabled.summary.projects.availability).toBe("disabled");
    expect(disabled.summary.projects.detail).toContain("disabled");
    expect(disabled.summary.agents.availability).toBe("disabled");
    expect(disabled.summary.openspec.availability).toBe("disabled");
    expect(
      disabled.attention.items.some((item) =>
        String(item.title).includes("workspace publisher disabled")
      )
    ).toBeFalse();
    expect(
      disabled.attention.informational.some((item) =>
        String(item.title).includes("workspace publisher disabled")
      )
    ).toBeTrue();
    expect(disabled.attention.complete).toBeFalse();

    const unavailable = buildDashboardView(
      baseInput({
        projects: source(
          withWorkspace(status(null), {
            ...baseWorkspace,
            freshness: "unavailable",
            error: "publisher missing"
          })
        )
      })
    );
    expect(unavailable.summary.projects.projects).toBeNull();
    expect(unavailable.summary.projects.detail).toContain("publisher missing");
    expect(unavailable.summary.projects.availability).toBe("unavailable");
    expect(
      unavailable.attention.items.some((item) =>
        String(item.detail).includes("publisher missing")
      )
    ).toBeTrue();
  });

  test("stale publisher status stays stale and partial domain stays partial", () => {
    const stale = buildDashboardView(
      baseInput({
        projects: source(
          withWorkspace(status(projectsSnapshot([project("demo")])), {
            ...baseWorkspace,
            freshness: "stale",
            snapshot_age_seconds: 90
          })
        )
      })
    );
    expect(stale.summary.projects.availability).toBe("stale");
    expect(stale.summary.projects.detail).toContain("Stale publisher snapshot");
    expect(
      stale.attention.items.some((item) => String(item.title).includes("publisher snapshot stale"))
    ).toBeTrue();
    expect(stale.attention.complete).toBeFalse();

    const partial = buildDashboardView(
      baseInput({
        projects: source(
          withWorkspace(status(projectsSnapshot([project("demo")])), {
            ...baseWorkspace,
            partial: true,
            truncated: true,
            domains: [
              { domain: "projects", status: "partial", truncated: true, error: null },
              { domain: "openspec", status: "available", truncated: false, error: null },
              { domain: "agents", status: "available", truncated: false, error: null }
            ]
          })
        )
      })
    );
    expect(partial.summary.projects.availability).toBe("partial");
    expect(partial.summary.projects.detail).toContain("partial");
  });

  test("fresh available empty projects remain genuine empty and provenance remains host", () => {
    const view = buildDashboardView(
      baseInput({
        projects: source(
          withWorkspace(status(projectsSnapshot([], { environment: "host" })), baseWorkspace)
        )
      })
    );
    expect(view.summary.projects.projects).toBe(0);
    expect(view.summary.projects.availability).toBe("available");
    expect(view.summary.projects.provenance).toBe("host");
    const card = view.summary.cards.find((candidate) => candidate.key === "projects");
    expect(card?.value).toBe("0");
    expect(view.attention.complete).toBeTrue();
  });

describe("Docker bridge metadata in dashboard", () => {
  test("prefers explicit running and stopped counts over derived legacy counts", () => {
    const input = baseInput({
      containers: source(
        status(
          containersSnapshot([containerRecord("one")], {
            running_count: 4,
            stopped_count: 2,
          }),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.containers.running).toBe(4);
    expect(view.summary.containers.stopped).toBe(2);
    const card = view.summary.cards.find((candidate) => candidate.key === "containers");
    expect(card?.value).toBe("4");
    expect(card?.detail).toContain("2 stopped");
  });

  test("reports stale and partial Docker bridge metadata truthfully", () => {
    const input = baseInput({
      containers: source({
        ...status(containersSnapshot([containerRecord("one")])),
        docker_metadata: {
          source: "bridge",
          freshness: "stale",
          published_at_unix_ms: 900,
          snapshot_age_seconds: 42,
          sequence: 2,
          publisher_version: "0.1.0",
          partial: true,
          truncated: false,
          error: null,
        },
      }),
    });
    const view = buildDashboardView(input);
    expect(view.summary.containers.availability).toBe("stale");
    expect(view.attention.items.some((item) => item.title === "Docker metadata stale")).toBeTrue();
    expect(view.attention.items.some((item) => item.title === "Docker metadata partial")).toBeTrue();
    expect(view.summary.containers.detail).toContain("Docker metadata stale");
  });

  test("does not fabricate counts when explicit and inventory data are absent", () => {
    const input = baseInput({
      containers: source(
        status(containersSnapshot([], { dockerStatus: "disabled", dockerReason: "off" })),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.summary.containers.running).toBeNull();
    expect(view.summary.containers.stopped).toBeNull();
    expect(view.summary.containers.availability).toBe("disabled");
  });
});
});


describe("Daily Focus", () => {
  const now = new Date(2026, 11, 21, 10, 0, 0);

  test("categorizes in-progress, review, overdue, and approaching due dates with deterministic boundaries", () => {
    const tasks = [
      taskView({
        id: "in-progress",
        title: "In progress due today",
        status: "in_progress",
        due_date: "2026-12-21",
      }),
      taskView({
        id: "review",
        title: "Awaiting review due in 7 days",
        status: "review",
        due_date: "2026-12-28",
      }),
      taskView({
        id: "overdue",
        title: "Overdue todo",
        status: "todo",
        due_date: "2026-12-20",
      }),
      taskView({
        id: "eight-days",
        title: "Due in 8 days",
        status: "backlog",
        due_date: "2026-12-29",
      }),
      taskView({
        id: "done",
        title: "Done task",
        status: "done",
        due_date: "2026-12-20",
      }),
      taskView({
        id: "archived",
        title: "Archived task",
        status: "in_progress",
        due_date: "2026-12-20",
        archived_at_unix_ms: 2000,
      }),
    ];
    const view = buildDailyFocus(taskSource(taskList(tasks, { total: tasks.length })), now);
    const groups = Object.fromEntries(view.groups.map((group) => [group.key, group]));
    expect(groups.in_progress.items.map((item) => item.id)).toEqual(["in-progress"]);
    expect(groups.review.items.map((item) => item.id)).toEqual(["review"]);
    expect(groups.overdue.items.map((item) => item.id)).toEqual(["overdue"]);
    expect(groups.due_soon.items.map((item) => item.id)).toEqual(["in-progress", "review"]);
    expect(groups.overdue.items[0].dueLabel).toBe("Overdue by 1 day");
    expect(groups.due_soon.items[0].dueLabel).toBe("Due today");
    expect(groups.due_soon.items[1].dueLabel).toBe("Due in 7 days");
    expect(view.availability).toBe("available");
    expect(view.totalActive).toBe(6);
  });

  test("uses local calendar date semantics and due label boundaries", () => {
    expect(taskDueDeltaDays("2026-12-21", now)).toBe(0);
    expect(taskDueDeltaDays("2026-12-20", now)).toBe(-1);
    expect(taskDueDeltaDays("2026-12-28", now)).toBe(7);
    expect(taskDueDeltaDays("2026-12-29", now)).toBe(8);
    expect(taskDueDeltaDays("invalid", now)).toBeNull();
    expect(formatDueLabel("2026-12-20", now)).toBe("Overdue by 1 day");
    expect(formatDueLabel("2026-12-21", now)).toBe("Due today");
    expect(formatDueLabel("2026-12-22", now)).toBe("Due tomorrow");
    expect(formatDueLabel("2026-12-28", now)).toBe("Due in 7 days");
    expect(formatDueLabel(null, now)).toBe("No due date");
  });

  test("marks bounded task responses partial instead of complete", () => {
    const view = buildDailyFocus(
      taskSource(
        taskList(
          [taskView({ id: "only-one", status: "in_progress", due_date: "2026-12-21" })],
          { total: 250 },
        ),
      ),
      now,
    );
    expect(view.availability).toBe("partial");
    expect(view.partial).toBeTrue();
    expect(view.totalActive).toBe(250);
    expect(view.detail).toContain("partial");
    expect(view.groups.find((group) => group.key === "in_progress")?.total).toBe(1);
  });

  test("distinguishes disabled, configuration, storage, loading, and unavailable task states", () => {
    const disabled = buildDailyFocus(
      taskSource(null, { featureError: taskFeatureError("tasks_disabled", "disabled") }),
      now,
    );
    expect(disabled.availability).toBe("disabled");
    expect(disabled.featureErrorCode).toBe("tasks_disabled");
    expect(disabled.featureErrorTitle).toContain("disabled");
    expect(disabled.canRetry).toBeFalse();
    expect(disabled.groups.every((group) => group.total === 0)).toBeTrue();

    const config = buildDailyFocus(
      taskSource(null, { featureError: taskFeatureError("task_origin_configuration_invalid") }),
      now,
    );
    expect(config.availability).toBe("unavailable");
    expect(config.featureErrorTitle).toContain("origin");

    const storage = buildDailyFocus(
      taskSource(null, { featureError: taskFeatureError("task_storage_unavailable") }),
      now,
    );
    expect(storage.availability).toBe("unavailable");
    expect(storage.canRetry).toBeTrue();

    const loading = buildDailyFocus(
      { status: null, error: null, featureError: null, loading: true, lastUpdatedAt: null },
      now,
    );
    expect(loading.loading).toBeTrue();
    expect(loading.totalActive).toBeNull();
    expect(loading.availability).toBe("unavailable");

    const failed = buildDailyFocus(taskSource(null, { error: "timeout" }), now);
    expect(failed.availability).toBe("unavailable");
    expect(failed.detail).toContain("timeout");
    expect(failed.canRetry).toBeTrue();

    const empty = buildDailyFocus(taskSource(taskList([], { total: 0 })), now);
    expect(empty.availability).toBe("empty");
    expect(empty.groups.every((group) => group.items.length === 0)).toBeTrue();
  });

  test("caps Daily Focus previews while preserving full totals", () => {
    const tasks = Array.from({ length: 7 }, (_, index) =>
      taskView({
        id: `task-${index}`,
        title: `Task ${index}`,
        status: "in_progress",
        due_date: "2026-12-21",
      }),
    );
    const view = buildDailyFocus(taskSource(taskList(tasks)), now);
    const group = view.groups.find((entry) => entry.key === "in_progress");
    expect(group?.total).toBe(7);
    expect(group?.items).toHaveLength(7);
    expect(previewItems(group?.items ?? [])).toHaveLength(DAILY_FOCUS_PREVIEW_LIMIT);
  });

  test("builds one bounded dashboard task query", () => {
    const query = dashboardTaskQuery();
    expect(query.status).toBe(DASHBOARD_TASK_STATUSES);
    expect(query.archived).toBe("exclude");
    expect(query.sort).toBe("due_date");
    expect(query.order).toBe("asc");
    expect(query.limit).toBe(DASHBOARD_TASKS_LIMIT);
    expect(dashboardTaskQueryString()).toBe(
      "status=backlog%2Ctodo%2Cin_progress%2Creview&sort=due_date&order=asc&limit=200",
    );
  });
});

describe("AI Usage overview", () => {
  const fixedNowMs = 1_700_000_000_000;

  test("renders provider limits, remaining allowance, and reset countdowns", () => {
    const view = buildAiUsageView(aiUsageSource(aiUsageResponse()), fixedNowMs);
    expect(view.availability).toBe("available");
    expect(view.accountWideLabel).toBe("Account-wide provider limits");
    expect(view.providers.map((provider) => provider.label)).toEqual([
      "OpenCode Go Plus",
      "ChatGPT Plus / Codex",
    ]);
    const opencode = view.providers[0];
    expect(opencode.windows[0].usedLabel).toBe("30% used");
    expect(opencode.windows[0].remainingLabel).toBe("70% remaining");
    expect(opencode.windows[0].resetCountdown).toBe("Resets in 10m");
    const chatgpt = view.providers[1];
    expect(chatgpt.windows[0].remainingLabel).toBe("80% remaining");
    expect(chatgpt.windows[0].resetCountdown).toBe("Resets in 1h 0m");
    expect(chatgpt.unsupportedFields).toContain("provider_model_breakdown");
  });

  test("keeps account-wide limits separate from local observed usage and never sums them", () => {
    const view = buildAiUsageView(aiUsageSource(aiUsageResponse()), fixedNowMs);
    expect(view.localScope.availability).toBe("available");
    expect(view.localScope.detail).toContain("opted-in participating projects");
    expect(view.localScope.summary?.totalTokensLabel).toBe("1.8k");
    expect(view.localScope.summary?.requestCountLabel).toBe("3");
    expect(view.localScope.summary?.costLabel).toBe("$0.0150");
    expect("combinedTotal" in view).toBeFalse();
    expect("total" in view).toBeFalse();
  });

  test("shows missing, disabled, partial, stale, and unavailable states truthfully", () => {
    const response = aiUsageResponse();
    response.subscriptions.providers = [response.subscriptions.providers[0]];
    const missing = buildAiUsageView(aiUsageSource(response), fixedNowMs);
    const chatgpt = missing.providers.find((provider) => provider.provider === "chatgpt_codex");
    expect(chatgpt?.availability).toBe("unavailable");
    expect(chatgpt?.windows).toEqual([]);
    expect(chatgpt?.detail).toContain("No subscription limit data");

    const disabled = aiUsageResponse({
      metadata: {
        ...aiUsageResponse().metadata,
        source: "disabled",
        availability: "disabled",
        freshness: "unavailable",
      },
      subscriptions: { providers: [] },
      project_usage: {
        ...aiUsageResponse().project_usage,
        availability: "disabled",
        summary: null,
      },
    });
    const disabledView = buildAiUsageView(aiUsageSource(disabled), fixedNowMs);
    expect(disabledView.availability).toBe("disabled");
    expect(disabledView.providers.every((provider) => provider.availability === "disabled")).toBeTrue();
    expect(disabledView.localScope.availability).toBe("disabled");
    expect(disabledView.localScope.summary).toBeNull();

    const stale = aiUsageResponse({
      metadata: {
        ...aiUsageResponse().metadata,
        freshness: "stale",
        snapshot_age_seconds: 90,
      },
      freshness: "stale",
    });
    const staleView = buildAiUsageView(aiUsageSource(stale), fixedNowMs);
    expect(staleView.availability).toBe("stale");
    expect(staleView.freshness).toBe("stale");

    const partial = aiUsageResponse({
      metadata: {
        ...aiUsageResponse().metadata,
        availability: "partial",
        partial: true,
      },
    });
    const partialView = buildAiUsageView(aiUsageSource(partial), fixedNowMs);
    expect(partialView.availability).toBe("partial");
    expect(partialView.state).toBe("partial");

    const unavailable = buildAiUsageView(
      aiUsageSource(null, { error: "AI usage bridge unavailable" }),
      fixedNowMs,
    );
    expect(unavailable.availability).toBe("unavailable");
    expect(unavailable.error).toContain("unavailable");
    expect(unavailable.providers.every((provider) => provider.windows.length === 0)).toBeTrue();
    expect(unavailable.localScope.summary).toBeNull();
    expect(unavailable.canRetry).toBeTrue();
  });

  test("handles unavailable windows and genuine zero local usage distinctly", () => {
    const response = aiUsageResponse();
    response.subscriptions.providers[0].windows = [
      {
        key: "weekly",
        label: "Weekly",
        status: "unknown",
        used_percent: null,
        remaining_percent: null,
        resets_at_unix_sec: null,
        window_duration_minutes: null,
      },
    ];
    response.project_usage.summary = {
      input_tokens: 0,
      output_tokens: 0,
      cache_read_tokens: 0,
      cache_write_tokens: 0,
      total_tokens: 0,
      request_count: 0,
      cache_hit_ratio: null,
      cost: { status: "available", basis: "catalog_estimate", total_nano_usd: 0 },
      status: "available",
    };
    const view = buildAiUsageView(aiUsageSource(response), fixedNowMs);
    const window = view.providers[0].windows[0];
    expect(window.usedLabel).toBe("Usage unavailable");
    expect(window.remainingLabel).toBe("Remaining unavailable");
    expect(window.resetCountdown).toBe("Reset unavailable");
    expect(view.localScope.availability).toBe("available");
    expect(view.localScope.summary?.totalTokensLabel).toBe("0");
    expect(view.localScope.summary?.requestCountLabel).toBe("0");
  });

  test("updates reset countdowns from local time and preserves default query behavior", () => {
    const response = aiUsageResponse();
    const earlier = buildAiUsageView(aiUsageSource(response), fixedNowMs);
    const later = buildAiUsageView(aiUsageSource(response), fixedNowMs + 5 * 60_000);
    expect(earlier.providers[0].windows[0].resetCountdown).toBe("Resets in 10m");
    expect(later.providers[0].windows[0].resetCountdown).toBe("Resets in 5m");
    expect(defaultAiUsageQuery()).toEqual({
      period: "daily",
      from: "",
      to: "",
      provider: "",
      model: "",
      project: "",
      worktree: "",
      session: "",
    });
    expect(buildAiUsageQueryString(defaultAiUsageQuery())).toBe("period=daily");
  });
});

describe("Infrastructure service health and branches", () => {
  test("reports backend, collector, and Docker service health truthfully", () => {
    const healthy = buildDashboardView(baseInput());
    const health = Object.fromEntries(
      healthy.infrastructure.serviceHealth.items.map((item) => [item.key, item]),
    );
    expect(health.backend.availability).toBe("available");
    expect(health.backend.statusLabel).toBe("Backend connected");
    expect(health.collector.availability).toBe("available");
    expect(health.collector.statusLabel).toBe("Connected");
    expect(health.docker.availability).toBe("available");
    expect(health.docker.statusLabel).toBe("Available");

    const degraded = buildDashboardView(
      baseInput({
        healthState: "unavailable",
        system: source(
          status(systemSnapshot(), { freshness: "stale", age: 45, connected: true }),
        ),
        containers: source(
          status(containersSnapshot([], { dockerStatus: "disabled", dockerReason: "off" })),
        ),
      }),
    );
    const degradedHealth = Object.fromEntries(
      degraded.infrastructure.serviceHealth.items.map((item) => [item.key, item]),
    );
    expect(degradedHealth.backend.availability).toBe("unavailable");
    expect(degradedHealth.collector.availability).toBe("stale");
    expect(degradedHealth.collector.detail).toContain("System");
    expect(degradedHealth.docker.availability).toBe("disabled");
    expect(degradedHealth.docker.statusLabel).toBe("Disabled");

    const unknown = buildDashboardView(
      baseInput({
        system: { status: null, error: null, loading: false },
        containers: { status: null, error: null, loading: false },
        projects: { status: null, error: null, loading: false },
        agents: { status: null, error: null, loading: false },
        openspec: { status: null, error: null, loading: false },
      }),
    );
    const unknownCollector = unknown.infrastructure.serviceHealth.items.find(
      (item) => item.key === "collector",
    );
    expect(unknownCollector?.availability).toBe("unavailable");
    expect(unknownCollector?.statusLabel).toBe("Unknown");
  });

  test("prioritizes conflicted, dirty, and active branches with detached and partial states", () => {
    const input = baseInput({
      projects: source(
        status(
          projectsSnapshot([
            project("demo", {
              branch: "main",
              working_tree: cleanTree(),
              worktrees: [
                worktree("/tmp/clean-wt", {
                  branch: "feat/clean",
                  working_tree: cleanTree(),
                }),
                worktree("/tmp/active-wt", {
                  branch: "feat/active",
                  working_tree: cleanTree(),
                }),
                worktree("/tmp/dirty-wt", {
                  branch: "feat/dirty",
                  working_tree: dirtyTree(),
                }),
                worktree("/tmp/conflict-wt", {
                  branch: null,
                  detached_head: true,
                  working_tree: dirtyTree({ conflicted: 2, has_conflicts: true }),
                }),
              ],
            }),
          ]),
        ),
      ),
      agents: source(
        status(
          agentsSnapshot([
            agentRecord("working", "working", {
              workspace: {
                workspace_path: "/tmp/active-wt",
                match_kind: "worktree",
                project_name: "demo",
                project_path: "/tmp/demo",
                worktree_path: "/tmp/active-wt",
                branch: "feat/active",
              },
            }),
          ]),
        ),
      ),
    });
    const view = buildDashboardView(input);
    expect(view.activeDevelopment.branches.items.map((item) => item.branch)).toEqual([
      null,
      "feat/dirty",
      "feat/active",
      "feat/clean",
      "main",
    ]);
    expect(view.activeDevelopment.branches.items[0]).toMatchObject({
      kind: "worktree",
      branch: null,
      detachedHead: true,
      dirty: true,
      conflicted: 2,
    });
    expect(view.activeDevelopment.branches.items[2]).toMatchObject({
      branch: "feat/active",
      activeAgents: 1,
    });
    expect(view.activeDevelopment.branches.detail).toContain("2 dirty");
    expect(view.activeDevelopment.branches.detail).toContain("1 active");
    expect(view.activeDevelopment.branches.detail).toContain("1 conflicted");

    const truncated = buildDashboardView(
      baseInput({
        projects: source(
          status(projectsSnapshot([project("demo")], { truncated: true })),
        ),
      }),
    );
    expect(truncated.activeDevelopment.branches.availability).toBe("partial");
  });

  test("treats intentionally disabled integrations as informational instead of warnings", () => {
    const view = buildDashboardView(
      baseInput({
        containers: source(
          status(containersSnapshot([], { dockerStatus: "disabled", dockerReason: "off" })),
        ),
        tasks: taskSource(null, {
          featureError: taskFeatureError("tasks_disabled", "disabled"),
        }),
        aiUsage: aiUsageSource(
          aiUsageResponse({
            metadata: {
              ...aiUsageResponse().metadata,
              source: "disabled",
              availability: "disabled",
              freshness: "unavailable",
            },
            subscriptions: { providers: [] },
          }),
        ),
        agents: source(
          status(
            agentsSnapshot([], {
              integrations: [
                { kind: "pi_project_status_bridge", status: "disabled" },
                { kind: "workmux_native_status", status: "unsupported" },
              ],
            }),
          ),
        ),
      }),
    );
    expect(view.attention.items).toEqual([]);
    expect(view.attention.informational.some((item) => item.kind === "task_error")).toBeTrue();
    expect(view.attention.informational.some((item) => item.kind === "ai_usage_error")).toBeTrue();
    expect(
      view.attention.informational.some((item) => item.kind === "container_health_unavailable"),
    ).toBeTrue();
    expect(view.attention.complete).toBeFalse();
  });

  test("includes task and AI usage failures in warnings without a false all-clear", () => {
    const view = buildDashboardView(
      baseInput({
        tasks: taskSource(null, { error: "tasks timeout" }),
        aiUsage: aiUsageSource(null, { error: "ai usage timeout" }),
      }),
    );
    expect(view.attention.items.some((item) => item.kind === "task_error")).toBeTrue();
    expect(view.attention.items.some((item) => item.kind === "ai_usage_error")).toBeTrue();
    expect(view.attention.complete).toBeFalse();
  });
});
