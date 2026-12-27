# Proposal

## Why

The archived `add-safe-workspace-operations` feasibility spike showed that automatic Dashboard/API workspace creation through a dedicated executor cannot yet be made safe: Git 2.56.1 requires exact per-worktree `safe.directory` entries for dynamic paths (parent-prefix trust is rejected, wildcard trust and chown are forbidden), and distinct-UID/ACL/sticky-bit isolation plus owner Workmux/DevContainer usability cannot be proven unprivileged in this container. The resulting MVP is a creation-only manual owner CLI, with dedicated executor automation explicitly deferred. Before proposing any web-based coding-agent job execution (future fix-bug/refactor workflows), the project needs a planning-only feasibility evaluation that identifies what **new native evidence or architecture** resolves those blockers rather than repeating the fixture spike.

## What Changes

- Define a planning-only feasibility evaluation for workspace **creation and ownership compatibility only**, comparing at least three execution models: (1) dedicated executor identity, (2) owner-mediated execution with explicit approval, and (3) the existing manual operator CLI with a controlled job handoff mechanism.
- Require an explicit resolution strategy for exact-path Git `safe.directory` trust without wildcard trust/chown/global Git config changes, plus measurable native distinct-UID/ACL/sticky-bit proof criteria on a real Arch host.
- Require evaluation of Workmux 0.1.286 and persistent `dev-moto-dev-center` compatibility, credential and SSH agent isolation, least-privilege failure recovery, and suitability for future authenticated web-based jobs.
- Gate any future executor implementation proposal on the recorded feasibility outcome, explicit operator approval, and verified resolution of the ownership/trust blockers.
- Preserve all current boundaries: no cleanup execution, automatic Pi/agent launch, production executor services, new accounts/groups, ACL grants, web mutation endpoints, sudo, or native mutation.
- Keep the three deferred `verify-disaster-recovery` tasks (`2.3`, `4.3`, `5.3`) explicitly deferred; this change does not depend on their verification for a planning-only evaluation, and no new production execution privilege is authorized by it.

## Capabilities

### New Capabilities

- `workspace-executor-feasibility`: Planning-only evaluation criteria, execution-model comparison, exact-path Git trust and native distinct-UID proof requirements, and non-implementation guardrails for future workspace creation execution.

### Modified Capabilities

- `workspace-operations-executor`: Add a feasibility-gate requirement that any future dedicated executor proposal SHALL record resolution of exact per-worktree `safe.directory` trust and native distinct-UID/ACL/sticky isolation evidence before implementation or activation is considered.

## Impact

- Adds a new active planning-only OpenSpec change with proposal, design, tasks, and delta specs; no Rust, SvelteKit, deployment, or production changes.
- Preserves the creation-only manual `moto-workspace-operator` CLI, read-only Dashboard/API (`/api/workspace-operations/*` absent), owner-only state, SSH agent forwarding, and existing task/AI usage/Docker isolation.
- Affects only future planning gates for web-based coding agent operations (fix-bug and refactor workflows); no execution capability is granted now.
- No implementation, sudo, deployment, native mutation, commit, or archive is performed by preparing this change.
