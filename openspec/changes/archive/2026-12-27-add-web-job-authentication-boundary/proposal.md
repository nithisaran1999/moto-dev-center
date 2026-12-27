# Proposal

## Why

The accepted Model 3 architecture (`docs/workspace-executor-feasibility-evaluation.md`) proposes web intake of `fix_bug` and `refactor` jobs feeding a reviewed manual handoff to `moto-workspace-operator`, but explicitly states that Tailnet membership, canonical-Origin/JSON checks, and the preview SHA-256 fingerprint are **not authentication, authorization, or a signature**. Before any web job intake is implemented, the project needs an implementable authentication and authorization boundary designed for a single operator that does not weaken the existing manual owner CLI, loopback-only API, or private-network isolation.

## What Changes

- Define an application-managed single-operator authentication and session lifecycle as the primary authentication boundary, and explicitly reject Trusted Identity Provider (OIDC/SSO) integration and Tailscale identity/header-based trust as MVP authenticators (Tailnet policy remains a network boundary only).
- Define authorization for job creation, review, and approval with an explicit non-implicit single-operator principal, fresh step-up confirmation for approval, and approval binding to an immutable request digest and exact revision.
- Define the smallest practical MVP: `fix_bug` and `refactor` job types, project selection restricted to discovered canonical projects, bounded structured instructions, explicit job states and allowed transitions, short approval expiry with stale-request rejection, idempotency and replay prevention, dedicated owner-only SQLite job/audit persistence, sanitized append-only audit events, and a read-only manual handoff bundle for `moto-workspace-operator`.
- Define UI requirements for login, intake, review, approval confirmation, handoff display, session expiry, and truthful disabled/unavailable states, with no execution controls.
- Define direct-access protections: job endpoints disabled by default, no authentication bypass for loopback or `Host`/`X-Forwarded-*`/Tailscale identity headers, no permissive CORS, unchanged systemd sandboxing, and credential isolation from SSH agent, `/srv/pi`, keys, Docker/tmux sockets, and repository writes.
- Include implementation-ready acceptance criteria and negative security rejection tests; this remains a planning/design change with no implementation, deployment, native mutation, commit, or archive.

**BREAKING**: None for existing contracts. Job routes, state, and required configuration are additive and disabled by default; `/api/tasks`, existing read-only endpoints, and `/api/workspace-operations/*` absence are unchanged.

## Capabilities

### New Capabilities

- `job-authentication`: Application-managed single-operator authentication, session lifecycle, identity trust-boundary evaluation (application-managed vs trusted IdP vs Tailscale identity), cookie/CORS protections, and direct-access rejection rules.
- `web-job-intake`: Bounded `fix_bug`/`refactor` job intake, discovered-project selection, explicit job lifecycle and state transitions, dedicated persistent job records, sanitized audit events, and read-only Dashboard UI requirements.
- `job-approval-authorization`: Authorization for job creation, review, and approval; approval digest binding, expiry, stale-request rejection, idempotency, replay prevention, and the gated Model 3 manual handoff contract.

### Modified Capabilities

- `private-network-access`: Add a default-disabled, fail-closed requirement for authenticated job endpoints inside the existing loopback-only API and tailnet-only Tailscale Serve boundary, with no direct-access or forwarded-identity bypass.

## Impact

- Planning artifacts only under `openspec/changes/add-web-job-authentication-boundary/`; no Rust, SvelteKit, deployment, or host changes are made by this change.
- Future implementation would add a disabled-by-default API router group (`/api/auth/session`, `/api/jobs*`), a dedicated API-owned SQLite database separate from `tasks.sqlite3` and AI usage storage, explicit operator activation/configuration in manual deployment assets, and a new Dashboard job surface with login and handoff views.
- Preserves the creation-only manual `moto-workspace-operator` CLI, no `/api/workspace-operations/*` routes, no executor service/account/ACL/safe.directory creation, no shell execution, no automatic worktree creation or agent launch, no Docker access, no cleanup execution, and no public API exposure.
