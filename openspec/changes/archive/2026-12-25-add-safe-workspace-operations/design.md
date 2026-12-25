# Design

## Context

See `proposal.md` for motivation and delta specs for normative behavior. This reduced MVP replaces the blocked automatic dedicated-executor design with a reviewed manual operator CLI for creation mutation while preserving read-only Dashboard/API/lifecycle behavior and strictly read-only cleanup evidence.

### Feasibility spike outcome

A fixture-only spike using temporary repositories/current UID/libacl/Git behavior found:

- **Exact per-worktree `safe.directory` blocker (Git 2.56.1):** parent-prefix trust for the worktree root does not trust child worktrees; each dynamic worktree path needs an exact entry. Wildcard/`*` trust works mechanically but is policy-forbidden, and automatic chown/registration cannot be provisioned by a sandboxed executor for unknown future paths.
- **Native distinct-identity/ACL/sticky enforcement required:** fixture metadata inheritance/masks and Git write-set observations succeeded, but actual distinct-UID allow/deny/process isolation, sticky-bit/ref protection, and Workmux/DevContainer owner usability cannot be proven unprivileged in this container.
- **Recommendation adopted:** use the manual operator CLI architecture running as the existing non-root workspace owner for creation mutation in this change; defer dedicated executor automation and its account/ACL/safe.directory/native harness work until those blockers are separately resolved and approved.

## Goals / Non-Goals

**Goals**
- Creation-only manual CLI run as the existing non-root workspace owner.
- Explicit read-only preview + fingerprint-bound explicit confirmation + immediate final revalidation.
- Strict canonical project/worktree-root/base-commit/branch/destination/protected-branch validation.
- Fixed non-force Git worktree creation with sanitized environment/config and bounded execution.
- Preserve normal owner Git/Workmux/DevContainer usability without sudo, service accounts, ACLs, chown, wildcard `safe.directory`, or global Git config changes.
- Structured outcomes and manual recovery guidance; no automatic retry/delete/force or Workmux/tmux/container/dependency/Pi/agent launch.
- Read-only Dashboard/API with static manual guidance; preserve existing lifecycle/metadata monitoring and strictly read-only cleanup readiness/preview.
- Remove unsupported production executor activation paths/assets and document deferred future work without claiming native acceptance.

**Non-Goals**
- Automatic Dashboard/API creation execution, browser-to-host execution, arbitrary shell, or browser command invocation.
- Cleanup execution, worktree removal, branch deletion, force, merge, commit, push, fetch, or agent control.
- Dedicated service accounts/groups, ACL/default ACL grants, chown, systemd executor units, exact safe.directory provisioning, grant scripts, or native executor harnesses (deferred future work).
- Authentication/multi-user authorization changes; existing single-operator CSRF model remains.

## Final Decisions

### D1. Manual operator CLI identity and scope

- Binary `moto-workspace-operator` in `crates/workspace-ops`; run directly as current effective UID matching real UID, non-zero. Root/sudo/setuid transitions are rejected with `unsupported_identity`.
- No environment-configured executable/git binary or arbitrary argv; fixed known root-owned Git locations (`/usr/local/bin/git`, `/usr/bin/git`, `/bin/git`). No shell, no network/fetch.
- Source of truth contracts/validators in `crates/core/src/operations.rs`.
- Only creation mutation is allowed. Cleanup remains strictly read-only elsewhere (existing lifecycle API/UI); the CLI has no cleanup command and the API/UI expose no cleanup execution.

### D2. Input and path validation

- `preview` and `create` require explicit `--project-path`, `--worktree-root`, `--base-branch`, `--new-branch`, optional repeatable `--protected-branch` (defaults `main`, `master`); `create` additionally requires `--expected-fingerprint` and `--confirm`. Unknown/positional/duplicate/malformed options are rejected.
- Validate branch names with strict lowercase segment rules rejecting whitespace/control/NUL, leading `-`, `..`, `@{`, `//`, `.lock`, trailing slash/dot, >128 chars; commit id 40/64 lowercase hex; fingerprint 64 lowercase hex; canonical absolute path strings no `/./`/`..`/`//`/trailing slash/control/NUL.
- Project path: existing real non-symlink directory, canonical path spelling, owned by current UID, not world-writable, real internal non-symlink `.git` directory owned by current UID (refuse linked-worktree gitfiles/external dirs), not forbidden broad/system roots. Worktree root: existing real non-symlink owner-owned directory not world-writable, not equal/overlapping project tree, not broad `/`, `/home`, direct `/home/<user>`, `/tmp`, `/root`, `/etc`, `/usr`, `/var`, `/run`, `/dev`, `/proc`, `/sys`, `/bin`, `/sbin`, `/boot`, `/srv/pi`. Shared root containing other projects' worktrees is allowed for manual owner operation.
- Destination path is deterministic Workmux convention: `<worktree-root>/<new-branch with '/' replaced by '-'>`; must be canonical, unused, non-symlink, and not registered in `git worktree list`.
- Base branch must validate, exist as local `refs/heads/<base>`, and resolve to a full pinned commit. New branch must not be protected, already exist locally, or match any remote-tracking branch. No implicit remote-only/ambiguous base resolution.

### D3. Preview, fingerprint, confirmation, and immediate revalidation

- Preview is strictly read-only: no files/refs/state/locks created. It returns `PreviewOutcome { plan, blockers }`; valid plan includes schema/action/canonical project/worktree root/path/base branch/pinned commit/new branch/sorted protected branches and deterministic SHA-256 fingerprint over all fields.
- Create validates `--confirm` and expected fingerprint, computes a fresh plan, requires exact fingerprint match, then revalidates all preconditions immediately before mutation and checks the plan fingerprint again. Any change/collision/unsafe state yields `rejected` before mutation. Explicit confirmation/fingerprint binding replaces durable daemon plans/state; the CLI persists no state/audit database and has no automatic fallback/retry.

### D4. Fixed Git execution security

- Fixed reviewed argv only: `git -C <project> -c core.hooksPath=/dev/null -c core.fsmonitor=false -c core.progress=false -c core.pager=cat -c core.editor=false -c core.askPass= worktree add --no-track -b <new-branch> <target-path> <pinned-commit>`.
- Sanitized env: clear environment; fixed PATH, HOME=/nonexistent, LC_ALL/LANG=C, `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_SYSTEM=/dev/null`, `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_TERMINAL_PROMPT=0`, pager/editor neutralized. No shell (`Command` direct argv), no user/system/global Git config.
- Before Git inspection/mutation inspect `.git`: regular non-symlink bounded config; reject include/includeIf/filter/submodule/credential/alias/safe/url/http/gpg/mergetool/difftool and executable-helper keys (`hooksPath`, `fsmonitor`, `sshCommand`, `askPass`, `gitProxy`, `attributesFile`, `worktreeConfig`, pager/editor/proxy/sslverify, safe `directory`); reject `config.worktree`, both symlink and non-file config, config >64KiB; reject non-sample/active/symlink hooks and hooks dir >256 entries. Commands also pass hook/fsmonitor/progress overrides.
- Bounded output (256KiB) and timeout (inspection 5s, mutation 15s) with process-group `SIGKILL` cleanup; timeout/truncation blocks or reports failure/partial, never success.
- Fixed Git inspection: `rev-parse --is-inside-work-tree`, `--show-toplevel` matching canonical project, `rev-parse HEAD`, optional symbolic HEAD, local base ref commit, `show-ref` local new branch, `for-each-ref refs/remotes`, `worktree list --porcelain` primary/target checks. Malformed/truncated/unavailable state blocks before mutation.

### D5. Outcomes, postconditions, and manual recovery

- Outcomes: `succeeded` (exit 0), `rejected` (exit 2, no mutation), `failed` (exit 1, no observed artifacts), `partial_failure` (exit 3, artifacts may exist or postconditions failed). JSON output contains action, outcome, optional plan, blockers, bounded message, optional recovery guidance.
- Success postconditions verify real canonical target dir owned by current UID, Git worktree top-level match, symbolic HEAD branch equals new branch, worktree HEAD/base ref/new branch ref equal pinned base commit, base branch ref still pinned commit, primary HEAD and checked-out branch unchanged, and `git status --porcelain` usability can be exercised by owner (test).
- Failure/partial never retries, deletes, force-removes, or changes branches. Guidance directs manual inspection with `git worktree list`, `git branch --list`, and target path. Success notes no Workmux/tmux/container/dependency/Pi/agent launch and normal manual owner workflows/next collector refresh.

### D6. Dashboard/API read-only boundary and deployment cleanup

- No `/api/workspace-operations/*` routes, operations service/config/env/executor client/state/protocol. Existing API routes/privileges/lifecycle/metadata/task contracts are preserved; no new CORS/auth/authentication behavior.
- Projects and Worktrees render static `ManualWorkspaceGuidance` as a compact native `<details>` disclosure, collapsed by default, with a short visible manual CLI description in `<summary>` and full preview/create commands only inside the expandable guide. Place it after primary project discovery/worktree tables to prioritize data tables. It uses keyboard/screen-reader-accessible native disclosure semantics, responsive overflow-safe code blocks, existing theme tokens, and no buttons/forms/inputs/click handlers/fetch/browser-to-host execution. Existing lifecycle filters/table/cleanup readiness and provenance remain.
- Release packaging includes reviewed `bin/moto-workspace-operator` in each versioned release, `SHA256SUMS`, `release.json` (`components` includes `workspace_operator`, `has_workspace_operator: true`), and binary compatibility validation; conditional deployment validation requires/checks the operator when manifest declares it while remaining compatible with retained releases without it. No service/unit/account/socket/state/PATH symlink is installed. Documentation/UI show explicit absolute invocation `/opt/moto-dev-center/current/bin/moto-workspace-operator` (or retained `<release>/bin/...`), never assuming PATH.
- Remove production executor assets/flags/account/group/ACL/safe.directory provisioning/verification harnesses: no `moto-workspace-ops.service/socket`, `workspace-executor.env.example`, `verify-workspace-executor-*`, `deploy/native-verify`, `docs/native-workspace-executor-verification.md`, identity reassessment harness, or deploy-production activation options; no dedicated executor crate modules for protocol/state/isolation/server. Deploy script restored to prior baseline behavior plus conditional manual-operator release validation, audited by tests.

### D7. Deferred dedicated executor future work

- Future dedicated non-root identity, per-project grants, exact non-wildcard `safe.directory`, no-capability systemd sandbox, state/socket ownership, grant lifecycle, and native proof remain deferred and unimplemented.
- Blockers to resolve before a future proposal: exact per-worktree registration/ownership-preserving workflow for dynamic worktree paths without wildcard trust/chown; native distinct-UID/ACL/default/sticky-bit ref protection proof; owner Workmux/DevContainer usability proof; separate explicit operator approval and native acceptance.
- No accounts, ACLs, permissions, service units, native drills, or deployment are performed or claimed by this change.

### D8. Testing and isolated preview

- Rust core/unit tests cover validators/fingerprint; CLI integration fixtures (temporary repos/dirs only) cover preview read-only, exact fingerprint/confirm/revalidation, base advance mismatch, protected/invalid/injected/existing/remote-tracking branches, non-canonical/symlink/broad/overlap/collision paths, unsafe configs/hooks, owner edit/stage/commit usability, failure/partial recovery guidance, and arbitrary CLI option rejection.
- Frontend/deployment audit tests assert compact collapsed-by-default guidance with commands inside, placement after discovery/tables, static/accessible/execution-free behavior, absent API routes/client/assets/flags, docs deferral without native-pass claims, fixed Git/no privileged command mechanisms, preview scripts/recipes, operator release binary/checksum/manifest/validation, and native acceptance script (Python 3 stdlib, explicit release binary, temp fixtures only).
- `scripts/workspace-preview.sh` (`just workspace-preview` / `--verify-startup`) uses private temporary fixture repos/collector/API/web; runs read-only CLI preview, starts fixture services with no executor/operations env, verifies read-only project/lifecycle feeds and 404 absence of old operation routes, and in verify mode runs confirmed fixture creation and verifies discovery; no production/real repo/Docker/tmux/agents/sudo/ACL changes.
- `scripts/workspace-operator-native-acceptance.py` accepts an explicit `--release-dir`/`--operator-bin` (defaults to `/opt/moto-dev-center/current`, never PATH), verifies release manifest/checksum when release directory is used, refuses root/sudo, creates temporary Git fixture repos with Python 3 stdlib only (no jq/Cargo), runs preview/confirmation/create/duplicate/stale/protected/unsafe/owner-workflow checks, removes its temporary fixture on exit, and makes no real workspace/permission/deployment changes. It is prepared/tested with local fixture/release packaging; actual host execution remains native task 8.x unchecked.

## Threat Model / Boundaries

| Risk | Mitigation | Residual / deferred |
| --- | --- | --- |
| CLI invoked with root/sudo/wrong owner | Reject euid 0 or uid != euid; require project/root owner match | OS/root can run anything; trusted operator |
| Shell/path/branch injection | Strict validators, canonical non-symlink paths, fixed argv/no shell, known root-owned Git binary | Trusted Git binary/OS |
| Unsafe Git config/hooks/filter execution | Bounded config/hook inspection, reject sections/keys, `GIT_CONFIG_GLOBAL/SYSTEM=/dev/null`, hooks disabled override | Complex future Git config may be over-blocked; fail closed |
| Destination overwrite/collision/race | Preview/check path/branch/ref/worktrees, immediate revalidation, Git refuses collisions, no force | External concurrent owner actions still possible; no auto rollback |
| Fingerprint/confirmation bypass | Required exact fingerprint + confirm; recompute/revalidate before mutation | No persisted expiry/idempotency; manual operator controls invocation |
| Partial failure destruction | Never retry/delete/force/change existing refs; report artifacts + manual guidance | Manual owner cleanup review required |
| API/browser compromise | No mutation API/UI endpoint or browser-to-host path; static guidance only | Existing single-operator read/task boundaries unchanged |
| Cleanup execution risk | No cleanup execution route/CLI/control; lifecycle read-only | Cleanup execution deferred separately |
| Deferred executor activation accidentally introduced | Removed assets/flags/code and audit tests; docs deferral | Future separate approved proposal/native proof required |

## Native Verification Status

All native acceptance tasks remain unchecked. This change records only fixture/local verification and does not claim native manual-CLI host acceptance, dedicated executor native isolation, account/ACL/safe.directory deployment, or production changes.

## Deferred / unverified boundaries (not completed or claimed)

The following items are explicitly **not completed tests or verified acceptance results**. They are retained as unchecked future work/limitations outside the archived MVP task checklist so the archived manual CLI scope contains only verified tasks. Unresolved isolation, ACL, safe.directory, and external-writer coordination limitations remain in force.

- [ ] 8.4 Unverified native boundary: root/sudo/wrong-owner invocation refusal was not separately native-exercised (script/code guards covered by fixture/static tests only).
- [ ] 8.5 Unverified native boundary: timeout/failure/partial-failure recovery guidance and host Workmux/persistent DevContainer usability of manually created worktrees were not separately native-exercised; only fixture/unit coverage exists where applicable.
- [ ] 8.6 Unverified deferred boundary: dedicated executor identity/account/ACL/safe.directory isolation and cleanup execution/external-writer coordination were not implemented or native-accepted.

## 9. Deferred dedicated executor future work (superseded; not implemented or tested)

These items are explicitly deferred future work, not completed tests and not part of the archived manual operator CLI MVP scope:

- [ ] 9.1 Separately approve and design an exact per-worktree `safe.directory` registration/ownership-preserving workflow that avoids wildcard trust and automatic chown.
- [ ] 9.2 Natively prove distinct-UID/ACL/default/sticky-bit enforcement and cross-UID process/credential isolation with real fixture identities.
- [ ] 9.3 Natively prove owner Moto/Workmux/DevContainer usability for executor-created worktrees with narrow grants and exact safe.directory config.
- [ ] 9.4 Implement dedicated executor identity/state/socket/protocol, per-project grant lifecycle, sandbox units, deployment migration/rollback/uninstall, and native verification harness.
- [ ] 9.5 Keep cleanup execution/deletion deferred to a separate future change with explicit external-writer safety proof.
