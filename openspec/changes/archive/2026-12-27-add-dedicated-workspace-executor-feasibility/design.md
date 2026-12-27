# Design

## Context

See `proposal.md` for motivation, `docs/workspace-executor-feasibility-evaluation.md` for the completed planning evaluation record, and `specs/workspace-executor-feasibility/spec.md` for normative criteria. The archived `2026-12-25-add-safe-workspace-operations` feasibility spike established two unresolved blockers on Git 2.56.1: parent-prefix `safe.directory` trust does not cover dynamically created child linked worktrees (every exact path needs an entry, while wildcard trust and `chown` are policy-forbidden), and distinct-UID/ACL/sticky-bit enforcement plus owner Workmux 0.1.286 / persistent `dev-moto-dev-center` usability could not be proven in an unprivileged container fixture. The resulting production state is a creation-only manual owner CLI (`moto-workspace-operator`), an execution-free API/UI, and a deliberately absent dedicated executor (`workspace-operations-executor` spec).

Current invariants that shape every option: one persistent DevContainer reused by all linked worktrees at identical host/container absolute paths (`/home/moto/projects/moto-dev-center-worktrees/<workspace>`); `/srv/pi` read-only; SSH agent forwarded only to the owner container via `${localEnv:SSH_AUTH_SOCK}` → `/tmp/ssh-auth.sock`; no Docker or host tmux socket in the container; no sudo, chown, wildcard `safe.directory`, global Git config changes, or `/home` ACL/chmod changes by automation; collector/API/publishers hold no repository write or shell privileges.

## Goals / Non-Goals

**Goals:**
- Produce a falsifiable, planning-only feasibility decision for **workspace creation and ownership compatibility** that identifies what new native evidence or architecture resolves each prior blocker.
- Compare at least three execution models across exact-path Git trust, native distinct-UID isolation, Workmux/DevContainer compatibility, credential/SSH isolation, least-privilege failure recovery, and future authenticated web-job suitability.
- Recommend one model and record explicit blockers and measurable native exit criteria before any future implementation proposal.

**Non-Goals:**
- No implementation, sudo, deployment, native mutation, account/group creation, ACL/default grant, chown, `safe.directory` registration, executor service/socket/state, or `/api/workspace-operations/*` endpoint.
- No cleanup execution, worktree/branch deletion, automatic Pi/agent launch, Workmux/tmux launch, merge/commit/push/fetch, or production privilege expansion.
- No change to the archived manual CLI, read-only lifecycle assessment, task/AI usage/Docker boundaries, or authentication model.
- No dependency on or re-verification of deferred `verify-disaster-recovery` tasks `2.3`, `4.3`, `5.3`; they remain explicitly deferred/unchecked.

## Decisions

### D1. Do not repeat the fixture spike; require new native evidence or architecture

Re-running the temporary-repository/current-UID fixture test would reproduce the same unknowns. Each prior blocker is mapped to **new** evidence or a different architecture:

| Prior blocker | New evidence or architecture required (not performed here) |
| --- | --- |
| Exact per-worktree Git `safe.directory` (Git 2.56.1); parent-prefix refused, wildcard/chown forbidden | Native Arch-host test with real distinct non-root identities on a dynamically created linked worktree under `/home/moto/projects/moto-dev-center-worktrees`, comparing exact-path `git -c safe.directory=<absolute-worktree>` / per-worktree owner-level registration against parent-prefix-only trust; no `*`, `chown`, or global/system config. If no exact-path registration mechanism can be provisioned safely for unknown future paths, the dedicated executor model remains blocked. |
| Distinct-UID/ACL/sticky isolation unproven | Real distinct-UID allow/deny matrix with an existing non-root owner (`moto`, UID 1000) and a candidate non-root executor identity, checking authorized worktree read/write, denial on unrelated repos, `.ssh`, `/srv/pi`, credentials, Pi sessions, Docker/tmux sockets, plus sticky-bit/default-ACL protection of the shared worktree root and `.git` refs. Native tool availability and exact ACL syntax are resolved during that approved native proof, not assumed. |
| Owner Workmux/DevContainer usability unproven | Native owner check that an executor-created or handoff-created worktree supports `git status`, Workmux 0.1.286 workspace recognition, and `dev-moto-dev-center` launch at the identical absolute path without ownership repair, ACL widening, or per-worktree containers. |

### D2. Execution model comparison

All three models are evaluated for **creation only**; none includes cleanup execution or automatic agent launch.

| Dimension | 1. Dedicated executor identity (future candidate) | 2. Owner-mediated execution with explicit approval (future staged candidate) | 3. Existing manual operator CLI + controlled job handoff (**recommended**) |
| --- | --- | --- | --- |
| **Git worktree ownership & exact-path trust** | Requires native exact per-worktree `safe.directory` registration without wildcard/chown; dynamic unknown paths remain the core unresolved blocker. | Runs as the existing owner (`moto`), so Git ownership matches automatically; no `safe.directory` grant needed, but requires a reviewed host-side owner execution path if API-triggered. | Runs as the existing non-root owner via reviewed `moto-workspace-operator` with fixed non-force Git argv; no trust grant required; controlled handoff carries a reviewed preview + exact SHA-256 fingerprint. |
| **Native distinct-UID isolation** | Only model that provides distinct-UID isolation, but allow/deny, sticky-bit, and `.git` ref protection are **unproven**; needs native proof before adoption. | No distinct-UID boundary (owner privilege); isolation relies on explicit approval, Scope/single-operator trust, and owner-side process sandbox limits, not UID separation. | Same as Model 2; preserves current owner-only security without claiming UID isolation. |
| **Workmux & persistent DevContainer compatibility** | Must prove owner usability of executor-created files and exact path visibility; risk of ownership/permission repair needs native proof. | Owner identity preserves owner Workmux/DevContainer usability; still requires native approval workflow verification if automated. | Already aligned with the verified same-path Workmux/DevContainer launch flow; handoff does not alter container topology or mounts. |
| **Credential & SSH agent isolation** | Executor must be denied `/tmp/ssh-auth.sock`, `~/.ssh`, `/srv/pi`, credentials, Pi sessions; requires native socket/group proof. | Owner process retains existing SSH forwarding; no new credential surface, but any job runner must never relay agent or credentials to a web/API process. | Best alignment: operator runs CLI in the existing owner container/session; API/UI never touch SSH agent or credentials; handoff artifact contains only non-sensitive reviewed plan/fingerprint. |
| **Least-privilege execution & failure recovery** | Requires new sandbox unit, state, socket/protocol, grant lifecycle, and transactional recovery; high complexity and unproven failure modes. | Requires audited approval gate, bounded owner runner, and rollback of job state; no account/ACL provisioning but still a new execution path. | Reuses existing `preview`/`create` structured outcomes (`succeeded`/`rejected`/`failed`/`partial_failure`), fixed non-force argv, fingerprint revalidation, and manual guidance; zero new runtime privileges. |
| **Suitability for future authenticated web-based jobs (fix-bug/refactor)** | Strongest long-term isolation *if* native blockers are resolved and auth/authz is designed. | Practical staged path to web-triggered creation after authentication design; still owner-privilege so needs explicit per-job approval/audit. | Near-term safe bridge: web UI can prepare a reviewed job bundle/handoff for operator approval and creation; no one-click web mutation yet, but establishes auditable intent suitable for later authentication. |

### D3. Recommended execution model

**Recommend Model 3 — existing manual operator CLI with a controlled job handoff mechanism** — as the planning-only recommendation for the next evaluation milestone.

Rationale:
- It resolves the previous spike's blockers **by architecture rather than by repeating them**: no dedicated executor identity, no per-worktree `safe.directory` grant, no ACL/chown/sudo, and no new service/account.
- It preserves every current spec boundary (`workspace-operations-executor`, `workspace-operations-api`, task/AI/Docker isolation) and the verified single-container topology.
- It provides a concrete, auditable handoff path (reviewed preview plan + exact fingerprint + explicit operator confirmation) that can later feed an authenticated web-based job intake once authentication/authorization is designed.
- Model 2 is the staged evolution only after auth design and an owner-side controlled runner are separately approved; Model 1 remains blocked until native exact-path trust and distinct-UID/ACL/sticky proof succeed with real identities.

This recommendation does **not** enable one-click web-based creation now; web mutation endpoints and execution remain prohibited. The operator accepted Model 3 as the near-term approach; the evaluation record separates existing implemented capabilities, proposed handoff capabilities, unverified native isolation requirements, future owner-mediated execution, and the blocked dedicated executor architecture.

### D3a. Fingerprint caveat and proposed handoff safety boundaries

The `moto-workspace-operator` preview SHA-256 fingerprint is an **integrity binding** between a reviewed read-only preview and an explicitly confirmed create; it is **not authentication, authorization, or a digital signature**. It does not prove the identity of the confirmer, grant permission to invoke the CLI, or constitute a signed policy decision. Existing single-operator Tailnet trust and canonical-Origin/JSON CSRF checks are also not authentication.

Proposed Model 3 handoff boundaries (not implemented here): **immutable request parameters** (allowlisted canonical fields pinned at preview with no free-form argv/env/shell/fetch/force or post-preview edits), **explicit operator confirmation** (`--confirm` + exact fingerprint + immediate pre-mutation revalidation; no confirm-on-submit), **stale request rejection** (pinned base commit, bounded freshness/expiry, immediate revalidation on changed HEAD/paths/branches/fingerprint), and **credential isolation** (no SSH agent socket, private keys, `~/.ssh`, `/srv/pi`, credentials, Pi transcripts, or task contents in handoff; no API/Dashboard/UI access to forwarding or credentials). Failures remain structured (`succeeded`/`rejected`/`failed`/`partial_failure`) with no automatic retry, deletion, cleanup, or agent launch and with bounded manual recovery guidance.

### D4. Measurable native acceptance criteria (future proof, not executed here)

A future implementation proposal must cite evidence meeting these criteria with separate operator approval:

1. **Exact-path trust:** on a dynamically created linked worktree under the configured sibling root, `git status` (and bounded read/write metadata check) succeeds for the relevant identity using only exact-path trust; fails when exact-path trust is absent; no `*` entry, global/system config change, or `chown` is used.
2. **Distinct-UID allow/deny (Model 1 only):** authorized worktree path writable; unrelated repositories, `.ssh`, `/srv/pi`, credentials, Pi sessions, `/var/run/docker.sock`, and host tmux socket denied; sticky/default-ACL protection prevents owner or peer workspaces from deleting another workspace's directory or Git refs.
3. **Workmux/DevContainer:** owner `git status`, Workmux 0.1.286 recognition, and `dev-moto-dev-center` launch at identical absolute path succeed without permission repair, per-worktree containers, or added socket mounts.
4. **Credential/SSH:** no executor or API/UI process gains access to SSH agent socket, private keys, `/srv/pi`, or credentials; existing SSH forwarding remains owner-only.
5. **Failure recovery:** structured outcomes with no automatic retry/force/delete; partial_failure produces bounded manual recovery guidance and no unreviewed cleanup.
6. **Decision record:** names the recommended model, unresolved blockers, required native evidence, and pass/fail exit criteria; keeps `2.3`, `4.3`, `5.3` deferred.

### D5. Deferred disaster recovery tasks and future web jobs

- `verify-disaster-recovery` tasks `2.3` (native rollback failure injection), `4.3` (destructive uninstall flags), and `5.3` (production failure recovery during reboot) remain **deferred/unverified** and are not implied or re-verified by this planning change. No requirement here depends on their completion because this change does not execute or deploy anything; any **future** production execution privilege change must still be gated by separate operator approval and fresh deployment verification.
- Future authenticated web-based fix-bug/refactor jobs would need: authentication/authorization design (CSRF Origin checks are not authentication), explicit per-job approval/audit, controlled worktree creation via the chosen model, read-only lifecycle/task/OpenSpec context already available, and separate approval for cleanup execution and any agent launch. None of those execution capabilities are added here.

## Risks / Trade-offs

- **Model 3 does not deliver automatic web creation** → Acceptable for feasibility: it preserves safety and creates an auditable handoff format; Model 2/1 remain future staged options after auth and native proof.
- **Controlled handoff could become an unreviewed bypass** → Handoff artifacts SHALL contain only non-sensitive reviewed plan/fingerprint data and require explicit operator confirmation/fingerprint match, never implicit execution.
- **Model 1 native proof may remain blocked by Git exact-path trust** → Record as an unresolved blocker; do not fall back to wildcard trust, chown, or ACL widening.
- **Owner-mediated models concentrate owner privilege** → Require explicit approval, bounded argv, no shell/network, and no credential/SSH agent relay; never claim distinct-UID isolation for them.
- **Deferred DR gaps (`2.3`, `4.3`, `5.3`)** → Explicitly preserved as unverified; no new production execution privilege is authorized until separately approved and evidenced.

## Migration Plan

No migration or deployment occurs in this change. If the recorded feasibility decision later passes native proof and operator approval, a separate change would define the exact execution model, account/grant/socket boundaries (if any), transaction/recovery behavior, deployment assets, and native acceptance harness before any apply. Rollback for this planning-only change is simply closing or revising the active OpenSpec change; no host state is touched.

## Open Questions

- During a separately approved native proof, which exact-path `safe.directory` registration mechanism (if any) is natively supported without wildcard trust or global config changes?
- What operator-owned handoff location and retention policy best fits the reviewed job bundle without leaking private task or repository content?
- When authentication is designed, will web-based job intake remain single-operator or require multi-user authorization before Model 2/1 adoption?
