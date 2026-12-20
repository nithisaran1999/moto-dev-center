import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import {
  associationStateLabel,
  associationStateMessage,
  buildTaskQueryString,
  defaultTaskQuery,
  isFeatureStateError,
  parseTaskApiError,
  parseTaskListResponse,
  parseTaskView,
  taskFeatureErrorMessage,
  taskFeatureErrorTitle,
  taskPriorityLabel,
  taskStatusLabel,
} from "../web/src/lib/tasks";

const repoRoot = path.resolve(import.meta.dir, "..");
const pageSource = fs.readFileSync(
  path.join(repoRoot, "web/src/routes/tasks/+page.svelte"),
  "utf8",
);
const storeSource = fs.readFileSync(
  path.join(repoRoot, "web/src/lib/tasks.svelte.ts"),
  "utf8",
);
const helperSource = fs.readFileSync(
  path.join(repoRoot, "web/src/lib/tasks.ts"),
  "utf8",
);

function taskView(overrides: Record<string, unknown> = {}) {
  return {
    id: "abc123",
    title: "Implement tasks",
    description: "Task description",
    status: "todo",
    priority: "high",
    due_date: "2027-02-28",
    project_path: "/tmp/demo",
    worktree_path: "/tmp/demo-wt",
    openspec_change_name: "add-demo",
    openspec_workspace_path: "/tmp/demo-wt",
    revision: 3,
    created_at_unix_ms: 1_700_000_000_000,
    updated_at_unix_ms: 1_700_000_001_000,
    archived_at_unix_ms: null,
    associations: {
      project: { state: "resolved", snapshot_freshness: "fresh" },
      worktree: { state: "stale", snapshot_freshness: "stale" },
      openspec_change: { state: "context_unavailable", snapshot_freshness: "unavailable" },
    },
    ...overrides,
  };
}

describe("task response parsing and query building", () => {
  test("parses valid task view and rejects malformed or invalid payloads", () => {
    const parsed = parseTaskView(taskView());
    expect(parsed?.id).toBe("abc123");
    expect(parsed?.associations.worktree?.state).toBe("stale");
    expect(parseTaskView(taskView({ status: "bogus" }))).toBeNull();
    expect(parseTaskView(taskView({ priority: "bogus" }))).toBeNull();
    expect(parseTaskView(taskView({ revision: "3" }))).toBeNull();
    expect(parseTaskView(taskView({ archived_at_unix_ms: "never" }))).toBeNull();
    expect(parseTaskView(taskView({ associations: null }))).toBeNull();
    expect(
      parseTaskView(
        taskView({
          associations: {
            project: { state: "bogus", snapshot_freshness: "fresh" },
            worktree: null,
            openspec_change: null,
          },
        }),
      ),
    ).toBeNull();
  });

  test("only projects allowlisted task fields and never accepts implicit identity fields", () => {
    const parsed = parseTaskView(
      taskView({ user_id: "u1", owner: "someone", role: "admin", session: "s1" }),
    );
    expect(parsed).not.toBeNull();
    expect(Object.keys(parsed ?? {})).not.toContain("user_id");
    expect(Object.keys(parsed ?? {})).not.toContain("owner");
    expect(Object.keys(parsed ?? {})).not.toContain("role");
    expect(Object.keys(parsed ?? {})).not.toContain("session");
    expect(helperSource).not.toContain("owner_id");
    expect(helperSource).not.toContain("assignee");
  });

  test("parses paginated list responses and rejects malformed items", () => {
    const parsed = parseTaskListResponse({
      items: [taskView()],
      total: 1,
      limit: 50,
      offset: 0,
    });
    expect(parsed?.items).toHaveLength(1);
    expect(parsed?.total).toBe(1);
    expect(parsed?.limit).toBe(50);
    expect(parsed?.offset).toBe(0);
    expect(
      parseTaskListResponse({ items: [taskView({ id: "" })], total: 1, limit: 50, offset: 0 }),
    ).toBeNull();
    expect(
      parseTaskListResponse({ items: [taskView()], total: "1", limit: 50, offset: 0 }),
    ).toBeNull();
    expect(
      parseTaskListResponse({ items: [taskView()], total: 1, limit: 50, offset: 0 }),
    ).not.toBeNull();
  });

  test("builds only allowlisted query parameters and omits defaults", () => {
    expect(buildTaskQueryString(defaultTaskQuery())).toBe("");
    expect(
      buildTaskQueryString({
        ...defaultTaskQuery(),
        q: "hello world",
        status: "todo",
        priority: "urgent",
        project: "/tmp/my project",
        worktree: "/tmp/wt",
        archived: "only",
        sort: "due_date",
        order: "asc",
        limit: 25,
        offset: 50,
      }),
    ).toBe(
      "q=hello%20world&status=todo&priority=urgent&project=%2Ftmp%2Fmy%20project&worktree=%2Ftmp%2Fwt&archived=only&sort=due_date&order=asc&limit=25&offset=50",
    );
  });

  test("parses structured API errors and conflict current state", () => {
    const error = parseTaskApiError(409, {
      error: {
        code: "task_revision_conflict",
        message: "Task was modified by another request; review the current state",
      },
      current: taskView(),
    });
    expect(error.code).toBe("task_revision_conflict");
    expect(error.current?.revision).toBe(3);
    expect(error.message).toContain("review the current state");
    const fallback = parseTaskApiError(500, { unexpected: true });
    expect(fallback.code).toBe("http_500");
    expect(fallback.current).toBeNull();
    const network = parseTaskApiError(0, null);
    expect(network.code).toBe("network_error");
  });
});

describe("task labels, feature states, and degraded vocabulary", () => {
  test("maps status, priority, and association labels truthfully", () => {
    expect(taskStatusLabel("backlog")).toBe("Backlog");
    expect(taskStatusLabel("in_progress")).toBe("In Progress");
    expect(taskPriorityLabel("urgent")).toBe("Urgent");
    expect(associationStateLabel("resolved")).toBe("Resolved");
    expect(associationStateLabel("stale")).toBe("Stale");
    expect(associationStateLabel("missing")).toBe("Missing");
    expect(associationStateLabel("context_unavailable")).toBe("Context unavailable");
    expect(associationStateMessage("context_unavailable")).toContain("does not prove");
    expect(associationStateMessage("missing")).toContain("stored path is preserved");
  });

  test("distinguishes disabled, origin-config, and storage feature errors", () => {
    for (const code of [
      "tasks_disabled",
      "task_origin_configuration_invalid",
      "task_configuration_invalid",
      "task_storage_schema_incompatible",
      "task_storage_unavailable",
    ]) {
      expect(isFeatureStateError(code)).toBeTrue();
      expect(taskFeatureErrorTitle(code).length).toBeGreaterThan(0);
      expect(taskFeatureErrorMessage(code).length).toBeGreaterThan(0);
    }
    expect(taskFeatureErrorTitle("tasks_disabled")).toContain("disabled");
    expect(taskFeatureErrorMessage("tasks_disabled")).toContain("disabled by default");
    expect(taskFeatureErrorMessage("task_origin_configuration_invalid")).toContain(
      "Host or X-Forwarded",
    );
    expect(taskFeatureErrorMessage("task_storage_schema_incompatible")).toContain(
      "preserved",
    );
    expect(isFeatureStateError("task_revision_conflict")).toBeFalse();
    expect(pageSource).toContain("CSRF");
  });
});

describe("Tasks page and store security/UI regression checks", () => {
  test("replaces placeholder and keeps real Kanban/list views", () => {
    expect(pageSource).not.toContain("SectionPlaceholder");
    expect(pageSource).not.toContain("Demo:");
    expect(pageSource).not.toContain("Placeholder count");
    expect(pageSource).not.toContain("demo-data");
    expect(pageSource).toContain("Kanban");
    expect(pageSource).toContain("List");
    expect(pageSource).toContain("Quick create task");
    expect(pageSource).toContain("No tasks yet");
  });

  test("offers accessible explicit status controls and archive/restore", () => {
    expect(pageSource).toContain("Change task status");
    expect(pageSource).toContain("aria-label={`Status for ${task.title}`}");
    expect(pageSource).toContain("Archive task");
    expect(pageSource).toContain("Restore task");
    expect(pageSource).toContain("Task status");
    expect(pageSource).toContain("Priority:");
    expect(pageSource).toContain("aria-pressed");
    expect(pageSource).toContain("role=\"progressbar\"");
    expect(pageSource).toContain("sr-only");
  });

  test("renders disabled, configuration, conflict, and degraded states without fake zero", () => {
    expect(pageSource).toContain("taskFeatureErrorMessage");
    expect(pageSource + helperSource).toContain("Task management disabled");
    expect(pageSource).toContain("Task changed elsewhere");
    expect(pageSource).toContain("Your change was not applied");
    expect(pageSource).toContain("Keep edits / use latest revision");
    expect(pageSource).toContain("Discard edits / reload");
    expect(pageSource).toContain("Task request failed");
    expect(pageSource + helperSource).toContain("Context unavailable");
    expect(pageSource).toContain("Host data");
    expect(pageSource).toContain("Container data");
    expect(pageSource).toContain("Collector disconnected");
    expect(pageSource).toContain("Truncated");
    expect(pageSource).toContain("disabled or unavailable");
    expect(pageSource).toContain("not zero usage");
  });

  test("labels read-only context and never claims task-level token attribution", () => {
    expect(pageSource).toContain("Development context (read-only)");
    expect(pageSource).toContain("Related agent status (read-only contextual)");
    expect(pageSource).toContain("No agent assignment, message, execution, termination, or control action");
    expect(pageSource).toContain("not task-attributed");
    expect(pageSource).toContain("not divided, allocated, or claimed as task-level token");
    expect(pageSource).toContain("Local project usage summary");
    expect(pageSource).toContain("never changes OpenSpec");
  });

  test("has no implicit identity/multi-user UI or forbidden mutation controls", () => {
    for (const forbidden of [
      "Login",
      "Sign in",
      "User profile",
      "Task owner",
      "Assignee",
      "Assign to user",
      "User role",
      "Permission",
      "Start container",
      "Stop container",
      "Docker",
      "Git push",
      "Execute command",
      "Run shell",
      "Terminate agent",
      "Message agent",
    ]) {
      expect(pageSource).not.toContain(forbidden);
    }
    expect(pageSource).not.toContain("SectionPlaceholder");
  });

  test("store uses timeout/abort, non-optimistic mutations, and conflict handling", () => {
    expect(storeSource).toContain("AbortController");
    expect(storeSource).toContain("readJsonSafe");
    expect(storeSource).toContain("parseTaskApiError");
    expect(storeSource).toContain("parseTaskView");
    expect(storeSource).toContain("current");
    expect(storeSource).toContain("task_revision_conflict");
    expect(storeSource).toContain("task_state_conflict");
    expect(storeSource).toContain("refresh(this.currentQuery)");
    expect(storeSource).not.toContain("optimistic");
    expect(storeSource).toContain("Content-Type");
    expect(storeSource).toContain("application/json");
    expect(storeSource).not.toContain("Origin");
    expect(storeSource).not.toContain("X-Forwarded");
  });
});
