# Manual workspace operations (creation-only MVP)

Workspace creation in this release is a **manual operator CLI action**. The Dashboard and API remain read-only: they expose no executable workspace-creation endpoint, no cleanup-execution endpoint, no arbitrary shell command, and no browser-to-host execution path. The Dashboard provides operator guidance and existing read-only lifecycle/project metadata only.

## Identity and safety boundary

- The reviewed CLI binary is `moto-workspace-operator` (crate `crates/workspace-ops`).
- Run it directly in a host or DevContainer shell as the **existing non-root workspace owner**. Root, sudo, and privilege transitions are rejected.
- No service accounts/groups are required or created, and no POSIX ACLs, ownership changes, chown, group membership widening, or global/system Git configuration changes are made.
- No wildcard `safe.directory` trust is added or required; the CLI runs as the repository owner.
- No shell, fetch, network operation, force removal, branch deletion, Workmux/tmux invocation, container/dependency startup, Pi process, or agent launch occurs.
- Cleanup remains strictly read-only lifecycle evidence/preview. Cleanup execution is deferred and unavailable; no cleanup route or CLI action exists.

Relevant deployment assets for a dedicated production executor, systemd units, account provisioning, ACL/safe.directory grants, and native isolation harnesses were removed from the production deployment path. Dedicated executor automation is deferred future work; see below.

## Obtaining and invoking the reviewed release binary

Release packaging includes `bin/moto-workspace-operator` inside each immutable release directory under `/opt/moto-dev-center/releases/<version>-<short-sha>/`, covered by `SHA256SUMS` and declared in `release.json` as component `workspace_operator` with `has_workspace_operator: true`. The deployment helper does **not** install a service, account, socket, or `/usr/local/bin` symlink for it; the binary is an explicit manual operator tool, not a daemon.

Do **not** assume `moto-workspace-operator` is already on `PATH`. Invoke the reviewed release binary by absolute path, resolved through the active release symlink (or directly from a retained release directory for verification):

```bash
OPERATOR="/opt/moto-dev-center/current/bin/moto-workspace-operator"
# Or: OPERATOR="/opt/moto-dev-center/releases/<version>-<short-sha>/bin/moto-workspace-operator"
"$OPERATOR" --version
```

Run it as the existing non-root workspace owner. For source development, `cargo build --release -p moto-dev-center-workspace-ops` produces `target/release/moto-workspace-operator`; native-host acceptance should use the packaged reviewed release binary and not Cargo on the host.

### 1. Read-only preview

```bash
OPERATOR="/opt/moto-dev-center/current/bin/moto-workspace-operator"
"$OPERATOR" preview \
  --project-path /canonical/path/to/project \
  --worktree-root /canonical/path/to/worktrees \
  --base-branch main \
  --new-branch feat/my-branch
```

- `--project-path` must be a canonical existing absolute directory owned by the current non-root user, with a real internal non-symlink `.git` directory (a main repository, not a linked worktree or gitfile).
- `--worktree-root` must be a canonical existing absolute non-symlink directory owned by the current user, not world-writable, not a broad home/system/runtime root, and not equal to or overlapping the project working tree. A shared root containing other projects' worktrees is allowed for this manual owner action.
- `--base-branch` must be a valid local branch with a resolvable pinned commit.
- `--new-branch` must be a valid branch name, unused locally and as a remote-tracking branch, and not protected. Default protected branches are `main` and `master`; add more with repeatable `--protected-branch NAME`.
- The destination path is derived deterministically as `worktree-root` plus the branch name with `/` replaced by `-` (the existing Workmux branch-directory convention). The path must be canonical, unused, and non-symlink.
- Preview performs no mutation and persists no state. Add `--json` for strict structured JSON output or use human-readable output.

### 2. Explicit confirmation

Review the preview plan (project, worktree root/path, base branch, pinned base commit SHA, new branch, protected branches, and fingerprint), then bind creation to that exact preview:

```bash
OPERATOR="/opt/moto-dev-center/current/bin/moto-workspace-operator"
"$OPERATOR" create \
  --project-path /canonical/path/to/project \
  --worktree-root /canonical/path/to/worktrees \
  --base-branch main \
  --new-branch feat/my-branch \
  --expected-fingerprint PREVIEW_FINGERPRINT \
  --confirm
```

- Replace `PREVIEW_FINGERPRINT` with the exact 64-character lowercase SHA-256 fingerprint from preview.
- Creation requires both the matching fingerprint and `--confirm`. Missing confirmation, malformed/wrong fingerprint, or any repository/path state change invalidates the request before mutation.
- The CLI validates, checks the fingerprint, and then revalidates all preconditions immediately before executing the fixed non-force Git command.
- The only mutation command is a fixed argument vector equivalent to `git worktree add --no-track -b NEW_BRANCH WORKTREE_PATH BASE_COMMIT`; no shell is spawned.
- Git runs with cleared/sanitized environment and disabled system/global config, prompts, hooks override, fsmonitor, and progress. Repository-local config sections/keys that could execute helpers/filters/includes/credential/network behavior are rejected, and active non-sample hooks are rejected before mutation.
- Postconditions verify the created worktree directory, canonical path, owner, branch/HEAD at the pinned commit, new branch ref, unchanged base branch commit and unchanged primary HEAD/checked-out branch before reporting success.

### 3. Outcomes and manual recovery

Structured outcomes are `succeeded`, `rejected`, `failed`, and `partial_failure`; `--json` emits a strict schema:

- `succeeded` (exit `0`): linked worktree and branch exist at the pinned commit. Normal owner Git, Workmux, and DevContainer usability is preserved; no agent/container/Workmux/Pi launch occurs. The Dashboard discovers the worktree after the collector/publisher's next read-only refresh.
- `rejected` (exit `2`): blockers are reported with no mutation attempted (including confirmation/fingerprint mismatch, collisions, invalid/non-canonical paths, protected branch, unsafe config/hooks, or unsupported identity).
- `failed` (exit `1`): Git failed without observed branch/worktree artifacts, with manual recovery guidance and no automatic retry.
- `partial_failure` (exit `3`): branch/worktree artifacts may exist or postcondition verification failed. The CLI never retries, deletes, force-removes, or modifies branches/worktrees automatically. Inspect manually with `git worktree list`, `git branch --list`, and the target path before deliberate owner action.

Example JSON output fields: `action`, `outcome`, `plan` (when available), `blockers` (`code`, bounded `message`), `message`, and `recovery_guidance`.

## Dashboard and API behavior

- Projects and Worktrees pages prioritize discovery/worktree tables and place a compact, **collapsed-by-default** native disclosure after the primary content. Its summary shows a short manual CLI description; expanding it reveals the full preview and confirmation commands plus safety/recovery notes. The guidance clearly distinguishes manual creation from automatic Dashboard operations and invokes the release binary by explicit absolute path, not `PATH`.
- Guidance is entirely static and execution-free: no forms, inputs, buttons, click handlers, fetch calls, or browser-to-host invocation; it supports keyboard/screen-reader use, responsive overflow-safe code blocks, and existing light/dark theme tokens.
- No `/api/workspace-operations/*` routes, executor protocol/socket, creation endpoints, cleanup preview endpoint, or cleanup execution endpoint exist.
- Existing read-only project/worktree metadata, lifecycle assessment, lifecycle filters, cleanup-readiness blockers, tasks/agents/OpenSpec views, and host/container provenance remain unchanged.
- Lifecycle readiness is informational and never authorization; cleanup remains read-only preview/blockers with no execution control.
- The Dashboard remains CSRF-not-authentication/single-operator as previously documented for existing features; no authentication/user controls were added.

## Isolated preview and tests

Use only temporary fixture repositories and local services:

```bash
just workspace-preview         # interactive fixture preview: CLI preview + read-only UI
just workspace-preview-verify  # starts/stops fixture stack and verifies preview/create/discovery/read-only endpoints
```

The preview script builds the CLI/API/collector, creates temporary fixture repositories under a private `0700` directory, runs a read-only CLI preview, starts fixture collector/API/web services, verifies only read-only lifecycle/project routes exist, and prints the exact manual `create` command. It never reads or mutates real repositories, production state, Docker, tmux, agents, `/srv/pi`, services, accounts, or permissions.

### Native-host acceptance script (Python 3, release binary only)

A small fixture-only acceptance script is provided for execution by the operator on the native host as the non-root workspace owner. It uses the reviewed release binary via an explicit path (`/opt/moto-dev-center/current/bin/moto-workspace-operator` by default, or `--release-dir`/`--operator-bin`), verifies `release.json`/`SHA256SUMS`, and uses Python 3 stdlib plus temporary Git repositories only — no `jq`, Cargo, sudo, or `PATH` lookup:

```bash
python3 scripts/workspace-operator-native-acceptance.py \
  --release-dir /opt/moto-dev-center/current
# Or verify a retained release directory directly:
python3 scripts/workspace-operator-native-acceptance.py \
  --release-dir /opt/moto-dev-center/releases/<version>-<short-sha>
```

The script creates a private owner-only `0700` temporary fixture root (`moto-workspace-operator-native.*`), verifies all Git mutations stay under that fixture, and runs fixture Git/operator commands with a freshly constructed sanitized environment (no inherited `GIT_DIR`/`GIT_WORK_TREE`, system/global config disabled, hooks/fsmonitor disabled, no prompts). It verifies read-only preview, explicit fingerprint confirmation, successful creation, duplicate branch rejection, stale fingerprint rejection, protected/unsafe path rejection, existing repository/branch/worktree preservation, and owner Git workflow compatibility. Cleanup is guarded: it removes only the exact owner-owned `0700` fixture directory inside the validated temporary parent (refusing symlinks/unexpected paths) and exits non-zero on failure. It never modifies real workspaces/permissions/services. Running it on a host remains an explicit operator acceptance action; repository/local fixture checks do not claim native acceptance passed.

Automated fixture tests:

```bash
cargo test -p moto-dev-center-workspace-ops
bun test tests/manual-workspace-operations.test.ts
```

Rust fixture integration tests cover preview readability, exact fingerprint/confirmation gating, revalidation after base branch changes, protected/invalid/injected/remote-tracking branch rejection, path canonicality/symlink/overlap/collision checks, unsafe Git config/hooks rejection, owner Git usability after creation, structured failed/partial recovery guidance, and arbitrary CLI option rejection. Frontend/deployment tests assert manual guidance presence and absence of executable routes/assets.

## Operator-confirmed acceptance (2026-12-25)

The separate native-host and visual acceptance was completed for this change:

- Native Arch Linux acceptance as non-root user `moto` with the reviewed acceptance-only release artifact reported `ALL_NATIVE_ACCEPTANCE_CHECKS_PASSED`.
- Release manifest and `SHA256SUMS` (including `bin/moto-workspace-operator`) verified; seven manual CLI checks passed (preview, confirmation, creation/preservation, duplicate branch, stale fingerprint, protected/unsafe path, owner Git workflow).
- Projects and Worktrees visual acceptance passed for collapsed-by-default guidance, expand/collapse, explicit release paths, light/dark themes, and read-only Dashboard behavior.
- No production service/account/socket/ACL/privilege or workspace-mutation API was added. Deferred executor/ACL/safe.directory and cleanup-execution limitations remain unverified/deferred; root/sudo/wrong-owner refusal, native failure recovery, and host Workmux/DevContainer usability were not separately native-exercised in the confirmed run.

## Dedicated executor automation: deferred future work

A dedicated least-privilege executor identity (`moto-workspace-executor`), account/group provisioning, per-project ACL/default grants, exact per-worktree `safe.directory` handling, systemd sandbox units, grant lifecycle scripts, and native verification harnesses are **not implemented, deployed, or activated in this change**. They are deferred future work.

A fixture-only feasibility spike found two unresolved blockers before safe automatic Dashboard/API creation can be implemented:

1. Git requires exact per-worktree `safe.directory` entries for dynamically created paths; parent-prefix trust is not honored and wildcard trust is policy-forbidden. A sandboxed executor cannot automatically register every unknown future worktree path without wildcard trust or ownership changes.
2. Distinct-UID/ACL/sticky-bit enforcement and Workmux/DevContainer owner usability for executor-created files cannot be proven in this unprivileged fixture environment. They require separate explicit operator-approved native verification with real distinct identities and host/container config review.

No production activation path, account, ACL, permission, service, or native acceptance claim is authorized by this change. Any future executor proposal must resolve exact per-worktree registration and native distinct-UID enforcement before adoption.
