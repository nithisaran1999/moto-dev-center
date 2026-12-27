import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import {
  HANDOFF_OUTCOME_CODES,
  JOB_CHECK_MAX_CHARS,
  JOB_DETAIL_MAX_CHARS,
  JOB_OPTIONAL_MAX_CHARS,
  JOB_SUMMARY_MAX_CHARS,
  buildJobQueryString,
  defaultJobQuery,
  handoffOutcomeLabel,
  instructionFieldText,
  jobFeatureErrorMessage,
  jobStatusLabel,
  jobTypeLabel,
  parseHandoffBundle,
  parseJobApiError,
  parseJobListResponse,
  parseJobView,
  parseSessionStatus,
} from "../web/src/lib/jobs";

const repoRoot = path.resolve(import.meta.dir, "..");
const read = (relative: string) =>
  fs.readFileSync(path.join(repoRoot, relative), "utf8");

const pageSource = read("web/src/routes/jobs/+page.svelte");
const storeSource = read("web/src/lib/jobs.svelte.ts");
const helperSource = read("web/src/lib/jobs.ts");
const navSource = read("web/src/lib/navigation.ts");

function jobView(overrides: Record<string, unknown> = {}) {
  return {
    id: "job-1",
    revision: 2,
    status: "reviewed",
    job_type: "fix_bug",
    project_path: "/home/moto/projects/moto-dev-center",
    worktree_path: null,
    base_branch: "main",
    base_commit: "0123456789abcdef0123456789abcdef01234567",
    instructions: { summary: "Fix stale state" },
    request_digest: "a".repeat(64),
    preview_arguments: { authoritative: false, native_cli_fingerprint: null },
    created_at_unix_ms: 1000,
    updated_at_unix_ms: 2000,
    expires_at_unix_ms: 9000,
    approved_at_unix_ms: null,
    approval_expires_at_unix_ms: null,
    ...overrides,
  };
}

describe("jobs client contract parsing", () => {
  test("parses valid job views and rejects malformed or unknown shapes", () => {
    expect(parseJobView(jobView())?.id).toBe("job-1");
    expect(parseJobView({ ...jobView(), status: "executed" })).toBeNull();
    expect(parseJobView({ ...jobView(), job_type: "shell" })).toBeNull();
    expect(parseJobView({ ...jobView(), revision: "2" })).toBeNull();
    expect(parseJobView({ ...jobView(), instructions: "raw command" })).toBeNull();
    expect(parseJobView({ ...jobView(), worktree_path: 7 })).toBeNull();
  });

  test("parses list, session, handoff, and structured errors strictly", () => {
    const list = parseJobListResponse({
      items: [jobView()],
      total: 1,
      limit: 50,
      offset: 0,
    });
    expect(list?.total).toBe(1);
    expect(parseJobListResponse({ items: [{ id: "x" }], total: 1, limit: 50, offset: 0 })).toBeNull();
    expect(parseSessionStatus({ authenticated: true, expires_at_unix_ms: 10, csrf_token: "abc" })).toEqual({
      authenticated: true,
      expires_at_unix_ms: 10,
      csrf_token: "abc",
    });
    expect(parseSessionStatus({ authenticated: "yes" })).toBeNull();
    expect(parseJobApiError(409, { error: { code: "job_stale", message: "Changed" } })).toEqual({
      status: 409,
      code: "job_stale",
      message: "Changed",
      field: null,
    });
  });

  test("requires only bounded handoff bundle fields and preserves null native fingerprint", () => {
    const bundle = {
      job_id: "job-1",
      revision: 3,
      job_type: "fix_bug",
      status: "approved",
      project_path: "/home/moto/projects/moto-dev-center",
      worktree_path: null,
      base_branch: "main",
      base_commit: "0123456789abcdef0123456789abcdef01234567",
      request_digest: "a".repeat(64),
      approval_id: "approval-1",
      approval_expires_at_unix_ms: 9999,
      advisory_preview_arguments: { authoritative: false },
      native_cli_fingerprint: null,
      native_fingerprint_required: true,
      operator_binary: "/opt/moto-dev-center/current/bin/moto-workspace-operator",
      preview_command: "preview --json",
      confirm_command: "create --confirm --json",
      operator_requirements: ["Run as non-root owner"],
      credential_isolation_notice: "No secrets included.",
      execution_performed_by_api: false,
      handoff_is_operator_reported: true,
    };
    expect(parseHandoffBundle(bundle)?.native_cli_fingerprint).toBeNull();
    expect(parseHandoffBundle({ ...bundle, preview_command: undefined })).toBeNull();
    expect(parseHandoffBundle({ ...bundle, operator_requirements: "run" })).toBeNull();
  });

  test("labels truthfully and builds bounded query strings", () => {
    expect(jobStatusLabel("handed_off")).toContain("operator-reported");
    expect(jobTypeLabel("fix_bug")).toBe("Fix bug");
    expect(handoffOutcomeLabel("partial_failure")).toContain("operator-reported");
    expect(HANDOFF_OUTCOME_CODES.length).toBe(4);
    expect(jobFeatureErrorMessage("jobs_disabled")).toContain("disabled by default");
    expect(buildJobQueryString({ limit: 25, offset: 50 })).toBe("limit=25&offset=50");
    expect(defaultJobQuery().limit).toBe(50);
    expect(instructionFieldText({ summary: "hello" }, "summary")).toBe("hello");
    expect(instructionFieldText({}, "summary")).toBe("");
    expect(JOB_SUMMARY_MAX_CHARS).toBe(500);
    expect(JOB_DETAIL_MAX_CHARS).toBe(2000);
    expect(JOB_OPTIONAL_MAX_CHARS).toBe(1000);
    expect(JOB_CHECK_MAX_CHARS).toBe(256);
  });
});

describe("Jobs UI architecture and safety audit", () => {
  test("adds Jobs navigation without modifying workspace-operation navigation", () => {
    expect(navSource).toContain("href: '/jobs'");
    expect(navSource).toContain("ShieldCheck");
  });

  test("never persists secrets in browser storage, URLs, or diagnostic output", () => {
    for (const source of [pageSource, storeSource, helperSource]) {
      expect(source).not.toMatch(/localStorage|sessionStorage|document\.cookie/);
      expect(source).not.toMatch(/console\.(log|debug|info|warn|error)/);
      expect(source).not.toMatch(/URLSearchParams.*(token|credential|nonce)/);
    }
    expect(storeSource).toContain("credentials: 'same-origin'");
    expect(storeSource).toContain("'X-Moto-CSRF-Token': this.csrfToken");
    expect(storeSource).toContain("'Idempotency-Key': idempotencyKey");
    expect(storeSource).toContain("cache: 'no-store'");
  });

  test("renders job instructions as untrusted plain text and shows truthful disabled/login states", () => {
    expect(pageSource).toContain("Immutable job instructions (untrusted plain text)");
    expect(pageSource).not.toContain("{@html");
    expect(pageSource).toContain("jobs.featureError");
    expect(pageSource).toContain("!jobs.authenticated");
    expect(pageSource).toContain("Authentication is required even through Tailscale Serve");
    expect(pageSource).toContain('type="password"');
    expect(pageSource).toContain("Sign in");
    expect(pageSource).toContain("Logout");
    expect(pageSource).not.toContain("Demo data");
  });

  test("provides bounded intake and review views from discovered projects only", () => {
    expect(pageSource).toContain("discoveredProjects");
    expect(pageSource).toContain("projects.status?.snapshot?.projects");
    expect(pageSource).toContain("JOB_SUMMARY_MAX_CHARS");
    expect(pageSource).toContain("JOB_DETAIL_MAX_CHARS");
    expect(pageSource).toContain("maxlength={JOB_SUMMARY_MAX_CHARS}");
    expect(pageSource).toContain("<dialog");
    expect(pageSource).toContain("aria-labelledby=\"approval-dialog-title\"");
    expect(pageSource).toContain("selected.request_digest");
    expect(pageSource).toContain("step-up");
    expect(pageSource).toContain("Advisory preview arguments (non-authoritative)");
    expect(pageSource).toContain("JSON.stringify(");
    expect(pageSource).not.toMatch(/argv|env=|command line|shell input/i);
  });

  test("contains no execution, cleanup, agent launch, or automatic retry controls", () => {
    for (const source of [pageSource, storeSource]) {
      expect(source).not.toMatch(/Create Worktree|Launch Agent|Run command|Execute job|Run job/i);
      expect(source).not.toMatch(/worktree remove|git worktree add|docker run|tmux (new|send)|launchAgent\(/i);
      expect(source).not.toMatch(/setTimeout\s*\(\s*\(\)\s*=>\s*.*(retry|mutate)/i);
    }
    expect(pageSource).toContain("The Dashboard never executes workspace creation");
    expect(pageSource).toContain("Manual handoff bundle (read-only)");
    expect(pageSource).toContain("Record operator outcome");
    expect(pageSource).toContain("not verified execution success");
    expect(pageSource).toContain("overflow-x-auto");
    expect(pageSource).toContain("break-all");
  });

  test("handles stale, expired, conflict, and authentication failures without retry", () => {
    expect(pageSource).toContain("jobs.conflict");
    expect(pageSource).toContain("jobs.mutationError");
    expect(pageSource).toContain("Stale, expired, or conflicting request");
    expect(storeSource).toContain("if (this.mutating || !this.csrfToken)");
    expect(storeSource).toContain("apiError.status === 401");
    expect(storeSource).toContain("if (status !== 503) return null");
  });
});
