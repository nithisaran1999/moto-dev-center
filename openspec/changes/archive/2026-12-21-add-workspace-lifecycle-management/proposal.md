# Proposal

## Why

Developers and future orchestration features need to know which Git worktrees and coding agents are active, inactive, merged, dirty, conflicted, unmerged, unpushed, stale, or potentially abandoned without guessing from names or deleting anything. Existing discovery exposes working-tree summaries and agent states, but it does not resolve project-specific integration branches, merge/unpushed status, activity heuristics, or task-aware cleanup readiness. This change establishes a safe, read-only lifecycle foundation that explains every classification and blocker before any future mutation capability is considered.

## What Changes

- Extend the existing read-only workspace publisher/project discovery path with additive, optional worktree lifecycle signals collected from local Git metadata only: project-specific integration branch resolution, merged/unmerged status, unpushed commits where upstream refs exist, last observed activity, and explicit unknown reasons when local refs or metadata are missing, stale, shallow, truncated, or unsupported.
- Add a read-only lifecycle assessment capability that classifies linked worktrees, classifies agents as working/idle/stale/unknown (preserving existing waiting/completed/error states), associates agents by canonical workspace only, and derives conservative cleanup readiness with explicit reasons and blockers.
- Account for task associations, uncommitted/untracked changes, conflicts, active or idle agents, unresolved/stale merge status, missing agent context, and disabled/unavailable task storage. Never treat an idle agent as safe to terminate.
- Expose `GET /api/workspace-lifecycle` as a read-only API endpoint composed only from existing cached project/agent snapshots and read-only task storage access; preserve existing endpoint contracts and security boundaries.
- Extend the existing Worktrees and Agents pages with lifecycle filters, reasons, cleanup readiness details, and actionable read-only navigation to filtered Agents/Worktrees/Tasks views while preserving the compact design system and themes.
- Add regression tests and manual acceptance criteria covering discovery fixtures, bridge compatibility, API states, cleanup blockers, UI filters/navigation, and isolation/no-mutation guarantees.

## Capabilities

### New Capabilities

- `workspace-lifecycle`: Read-only classification of worktree lifecycle, agent lifecycle, and cleanup readiness derived from published snapshots and task associations, including explicit unknown/stale handling, blocker explanations, and no-mutation guarantees.

### Modified Capabilities

- `project-discovery`: Collect additive optional Git lifecycle signals for discovered worktrees using only local read-only Git metadata, with project-specific integration branch resolution and explicit unknown handling.
- `workspace-metadata-publisher`: Publish optional worktree lifecycle metadata in schema-v1 snapshots with backward/forward compatibility, bounded collection, and unchanged publisher isolation.
- `workspace-metadata-bridge`: Validate optional lifecycle metadata in bridge snapshots as a strict additive schema-v1 extension while preserving fail-closed validation and isolation.
- `workspace-metadata-api`: Add the read-only lifecycle assessment endpoint derived from cached snapshots and task context, with explicit disabled/unavailable/stale/unknown states and no repository/shell access.
- `workspace-metadata-ui`: Extend Worktrees and Agents pages with lifecycle filters, classification/blocker explanations, cleanup candidate presentation, actionable read-only navigation, and truthful degraded states.

## Impact

- Shared contracts in `crates/core` (optional worktree lifecycle metadata and lifecycle assessment types), read-only Git inspection in `crates/workspace`, collector/publisher passthrough and bridge validation, a new read-only API module/endpoint in `crates/api`, and lifecycle stores/helpers/views in `web/`.
- Existing `/api/projects`, `/api/agents`, `/api/openspec`, task APIs, publisher/bridge files, permissions, and service isolation remain compatible; lifecycle metadata is additive and optional.
- No new privileged access, no shell or external Git/Network execution, no Docker/tmux/Pi-content access, no repository/OpenSpec/branch/worktree/session deletion, no automatic cleanup, no task/session/agent control, no authentication changes, and no deployment or production mutation.
- Documentation updates describe lifecycle semantics, unknown/stale/abandonment heuristics, cleanup-readiness conservatism, and manual acceptance checks.
