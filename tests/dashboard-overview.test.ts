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
      const notice = view.attention.items.find(
        (item) => item.kind === "container_health_unavailable",
      );
      expect(notice?.detail).toContain("fixture reason");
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
    expect(view.activeDevelopment.agents.items).toHaveLength(2);
    expect(view.activeDevelopment.agents.items[0].matchKind).toBe("project");
    expect(view.activeDevelopment.agents.items[1].matchKind).toBe("unmatched");
    expect(view.activeDevelopment.agents.items[1].projectName).toBeNull();
    expect(view.activeDevelopment.agents.items[1].worktreePath).toBeNull();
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

  test("Overview layout preserves independent card heights, attention order, and preview links", async () => {
    const pagePath = path.resolve(import.meta.dir, "../web/src/routes/+page.svelte");
    const source = await Bun.file(pagePath).text();
    expect(source).toContain("items-start");
    expect(source).toContain("previewItems");
    const summaryIndex = source.indexOf("model.summary.cards");
    const attentionIndex = source.indexOf("Attention required");
    const activeIndex = source.indexOf("Active development");
    const infrastructureIndex = source.indexOf("Infrastructure overview");
    expect(summaryIndex).toBeGreaterThan(-1);
    expect(attentionIndex).toBeGreaterThan(summaryIndex);
    expect(activeIndex).toBeGreaterThan(attentionIndex);
    expect(infrastructureIndex).toBeGreaterThan(activeIndex);
    for (const link of ["View projects", "View worktrees", "View agents", "View OpenSpec"]) {
      expect(source).toContain(link);
    }
    const layoutSource = await Bun.file(
      path.resolve(import.meta.dir, "../web/src/routes/+layout.svelte"),
    ).text();
    expect(layoutSource).toContain("max-w-7xl");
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
