# Proposal

## Why

The dashboard shell already exposes a Projects page, but it only shows explicitly labeled demo placeholders. Before project-centric control-plane features can be built, the system needs a real, read-only way to discover local Git repositories and linked worktrees from the host collector and display that data through the API without granting HTTP handlers filesystem, shell, or Git access.

## What Changes

- Extend the read-only collector with configured project-root discovery using bounded, non-symlink-following scans and read-only Git metadata inspection (no shell, no external Git commands, no network, no repository modifications, no index writes, no external filters/helpers).
- Discover repositories and linked Git worktrees, collect name, current branch or detached HEAD, HEAD commit, working-tree status, merge-conflict status, and remote provider classification, deduplicate worktrees under their owning project, and report truncation.
- Sanitize remote URLs so embedded credentials and userinfo are never exposed, and identify GitHub, GitLab (including configurable self-hosted GitLab hosts), other, and unknown remotes.
- Extend shared Rust models in `crates/core` and the version 1 collector JSON protocol with an additive `get_projects` request/result while keeping `get_snapshot` responses and existing clients compatible.
- Add API-side collector client support, a project snapshot cache with connectivity, timestamps, freshness, stale, and disconnected states, and a read-only `GET /api/projects` endpoint.
- Replace the Projects page placeholder with real API-backed data, clearly showing loading, empty, unavailable, stale, truncated, and host-versus-container provenance states.
- Document the new environment configuration, endpoint, and security constraints; add deterministic tests using temporary repositories and fixtures.

## Capabilities

### New Capabilities

- `project-discovery`: Configured-root Git repository and linked-worktree discovery in the collector, read-only inspection fields, remote provider classification and URL sanitization, provenance, scan bounds/truncation, and failure isolation.
- `projects-api`: API collector client method, project snapshot caching/freshness/connectivity behavior, and the `GET /api/projects` response contract including unavailable and disconnected states.
- `projects-dashboard`: Projects page backed by the real projects API with loading, empty, unavailable, stale, truncated, and provenance-aware rendering, without demo data.

### Modified Capabilities

- `host-collector`: Extend shared protocol/models with additive project discovery support, confirm project inspection remains read-only and non-external without regressing basic host snapshot collection, and extend protocol compatibility expectations.

## Impact

- Affects `crates/core` (project snapshot, project, worktree, provider, and projects status contracts), `crates/collector` (configuration, bounded root scanning, read-only Git inspection, protocol method handling, tests), `crates/api` (collector client, project cache/refresh task, router state and `GET /api/projects`, tests), `web/src/routes/projects` plus a new project data client, and documentation (`README.md`, `docs/architecture.md`).
- Adds a pure-Rust read-only Git inspection dependency or equivalent internal reader; no git binary or shell invocation is added to collector runtime code.
- New environment configuration in the collector for project roots, self-hosted GitLab hosts, and bounded discovery limits; existing collector socket/protocol version 1 behavior and API host/port/collector configuration remain compatible.
- Does not add GitHub/GitLab API integration, agent monitoring, repository management, persistence, authentication, host infrastructure changes, or deployment automation.
