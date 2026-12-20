# Proposal

## Why

Moto Dev Center already discovers projects and worktrees, reads agent status and OpenSpec progress, and presents AI usage, but the Tasks route is still a demo placeholder. Developers need a single place to manage their own development work with explicit links to the repositories, worktrees, and OpenSpec changes they are working on, without turning read-only monitoring into an execution or repository-mutation system.

## What Changes

- Add a manually managed task lifecycle (Backlog, Todo, In Progress, Review, Done) with Low/Medium/High/Urgent priorities, title, description, optional due date, timestamps, revision-based concurrency, and reversible archive/restore.
- Persist tasks in a dedicated SQLite database owned by the API service with versioned schema migrations, owner-only files, transaction/concurrency handling, bounded validation, and indefinite reversible retention of archived tasks (no automatic purge or hard delete in the MVP).
- Store optional project/worktree associations by canonical path and optional OpenSpec change links by workspace path plus change name; resolve current metadata from existing snapshots and report stale/missing associations rather than deleting or guessing links.
- Expose typed task API operations for create, read, edit, status transitions, archive/restore, filtering, search, sorting, pagination, and conflict/validation errors, while preserving all existing read-only endpoints.
- Treat task writes as a new security boundary: task management is disabled by default in production and requires explicit operator opt-in; enabled access fails closed unless a single trusted canonical origin is explicitly configured. Mutation endpoints require exactly one matching Origin header and `application/json`, reject missing/null/malformed/mismatched origins, never derive trust from `Host`/`X-Forwarded-*`, expose no state-changing GET endpoints or permissive CORS, and document that CSRF protection is not authentication. The MVP is explicitly single-operator with no implicit user identity or multi-user authorization claims, and preserves loopback binding and tailnet-only Tailscale Serve exposure.
- Replace the Tasks placeholder with an API-backed Kanban and list dashboard offering search, filtering, quick creation, task details, accessible status controls, and truthful loading/empty/error/conflict/stale states, with read-only contextual project/worktree, agent, OpenSpec, and project/worktree-level AI usage information and no task-level token attribution.
- Provide explicit deployment enable/disable operations: activation requires an operator-supplied trusted canonical origin and confirmation of a restrictive Tailnet access policy plus localized single-operator trust assumptions; disabled-by-default installs keep the API with no task state-directory write access. Provision and verify the dedicated API-only state directory only for activated deployments, preserve the database across upgrade/rollback/disable/uninstall (unless an operator explicitly removes it), and document automated plus manual native verification and rollback procedures.

## Capabilities

### New Capabilities

- `task-management`: Manually managed task lifecycle, fields, archive/restore retention, SQLite persistence and migrations, concurrency, project/worktree/OpenSpec association semantics, read-only contextual data boundaries, and separation from OpenSpec tasks and AI usage storage.
- `tasks-api`: Typed task HTTP API contract, validation, filtering/sorting/pagination, transition and archive/restore operations, stale association reporting, structured errors, disabled/fail-closed configuration, read-only GET semantics, canonical-origin mutation protection, single-operator trust documentation, and negative security tests.
- `tasks-dashboard`: API-backed Kanban and list Tasks page, search/filter/quick-create/details workflows, accessible status management, contextual read-only display, and truthful empty/error/conflict/degraded states.

### Modified Capabilities

- `private-network-access`: Writable task requests remain inside the existing loopback and tailnet-only boundary with explicit canonical-origin enforcement, no CORS or public listener, disabled-by-default production opt-in, and documented single-operator Tailnet-policy confirmation.
- `systemd-services`: The API unit receives task state-directory write access only while tasks are explicitly enabled and only within the dedicated owner-only task directory; disabled deployments keep no task write path, other services get no access, and existing API sandboxing remains unchanged.
- `production-packaging`: Release rollback must preserve task data and fail closed when a retained release cannot understand the database schema, without deleting newer state or weakening rollback validation.
- `deployment-operations`: Install/upgrade/verify/rollback/uninstall procedures keep tasks disabled by default, add explicit enable/disable activation requiring a canonical origin and Tailnet/single-operator trust acceptance, provision/validate/preserve/report task state, cover negative deployment fixtures, and document a separate manual native verification and rollback procedure.

## Impact

- Backend: `crates/core` task domain/API contracts; `crates/api` task router, validation, origin guard, SQLite store/migrations, configuration, and integration tests; use of the already locked `rusqlite` bundled SQLite stack in the API (dedicated `tasks` module, no shared database with AI usage).
- Frontend: typed task store/helpers and replacement of `web/src/routes/tasks/+page.svelte`, reusing existing SvelteKit/Svelte 5, Tailwind, shadcn-svelte, and Lucide components plus existing projects/agents/OpenSpec/AI usage stores for read-only context.
- Deployment: conditional API systemd task state-directory configuration, `api.env` disabled defaults and explicit enable/disable configuration, trusted-origin validation, status/verify reporting including negative origin/security checks, upgrade/rollback/uninstall preservation, and production docs.
- Existing collector, workspace publisher, Docker publisher, Pi bridge, and AI usage publisher behavior, protocols, isolation, and storage remain unchanged and receive no task database access.
- No shell execution, Git mutation, Docker control, agent execution, OpenSpec file mutation, public exposure, new auth system, or automatic commit/push/deploy is introduced.
