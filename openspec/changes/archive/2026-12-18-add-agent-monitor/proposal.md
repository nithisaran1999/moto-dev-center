# Proposal

## Why

Moto Dev Center can already discover projects and linked worktrees, but the Agents page is still demo data and there is no verified way to observe Pi agents running in the persistent DevContainer. Workmux 0.1.286 recognizes the project workspace, but its native agent status tracking is not usable in this containerized architecture: it requires a Pi extension that invokes host Workmux commands, and Workmux/tmux sockets are intentionally unavailable inside the container. A read-only, opt-in status bridge and collector/API pipeline are needed so agent lifecycle state can be shown truthfully without global configuration changes, shell execution, or conversation content exposure.

## What Changes

- Record the verified Workmux/Pi compatibility findings: native Workmux agent status remains unsupported in the containerized architecture; Pi program-status/OSC 7501 reporting is not forwarded by tmux by default.
- Add an opt-in, project-scoped Pi extension and metadata contract that reports only lifecycle metadata (agent type, session id, workspace path, state, status timestamp, heartbeat) into a dedicated restricted runtime directory shared between the DevContainer and host.
- Add collector support for reading bounded, validated agent metadata from that restricted directory, deriving stale/unknown states, and associating agents by exact canonical path with discovered projects and linked worktrees.
- Extend shared `crates/core` contracts and protocol v1 with an additive `get_agents` method and an agent monitoring snapshot, preserving `get_snapshot`, `get_projects`, and existing endpoint compatibility.
- Add an API agent collector client, cached snapshot with connectivity/freshness, and read-only `GET /api/agents`.
- Replace the Agents page placeholder with real API-backed data that clearly distinguishes disconnected, stale, unsupported/unknown, and genuinely idle agents.
- Document the opt-in host prerequisite, restricted bridge directory, configuration, and safety/privacy boundaries; add deterministic collector, protocol, API, and bridge tests using temporary fixtures.

## Capabilities

### New Capabilities

- `pi-agent-status-bridge`: Opt-in project-scoped Pi lifecycle status reporting into a dedicated restricted runtime directory, including metadata schema, lifecycle-to-state mapping, heartbeat/atomic write behavior, privacy exclusions, and non-mutation of global Workmux/Pi configuration.
- `agent-monitoring`: Read-only collector collection of bounded agent status metadata from the configured bridge directory, validation and unknown/stale state derivation, exact workspace-to-project/worktree association, integration support reporting, provenance, truncation, and failure isolation.
- `agents-api`: API collector client, agent snapshot cache/freshness/connectivity behavior, and the read-only `GET /api/agents` response contract including disconnected, stale, unavailable, and unsupported cases.
- `agents-dashboard`: Agents page backed by the real agents API with loading, empty, unavailable, disconnected, stale, unsupported/unknown, and genuinely idle states plus project/branch/worktree association display.

### Modified Capabilities

- `host-collector`: Extend shared contracts and protocol v1 with additive `get_agents`/agent snapshot support; permit fixed-path read-only reads of configured agent metadata while retaining the prohibition on shell/external commands, network, repository modification, Docker/tmux sockets, Workmux/tmux monitoring, and transcript/conversation reads.
- `workmux-agent-workspaces`: Update the agent status compatibility documentation requirement with verified Workmux/Pi findings, explicit unsupported native tracking, and the opt-in project-scoped bridge and host prerequisite.

## Impact

- Affects `crates/core` (agent status/snapshot/state/integration/protocol contracts), `crates/collector` (agent metadata configuration, reader, association, staleness, protocol handling, tests), `crates/api` (collector client, agent cache/refresh task, router state, `GET /api/agents`, tests), `web/` (Agents data store and page), `.pi/extensions/` (tracked project-scoped Pi extension), `.gitignore`, `scripts/`/`.devcontainer/` documentation or opt-in mount guidance, `README.md`, `docs/architecture.md`, and `/tests` fixtures.
- Adds collector/API configuration for the agent status directory, stale/retention thresholds, and bounded scan limits; defaults keep monitoring disabled until explicitly configured.
- Does not add agent assignment or control actions, global Workmux/Pi configuration changes, host package installation, Docker/tmux socket mounts, shell execution, conversation/transcript/prompt/credential reads, persistence, or deployment automation.
