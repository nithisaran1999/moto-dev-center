# Proposal

## Why

The current production deployment is deliberately system-monitoring-only: the hardened collector runs with `ProtectHome=yes` and has no direct access to `/home/moto/projects`, Pi configuration, or Pi sessions. That preserves isolation but leaves Projects, Worktrees, Agents, OpenSpec, and Overview without production workspace metadata, because granting the collector direct repository/home access would expose source code, credentials, transcripts, and require per-repository ACL provisioning.

A separate unprivileged publisher running as the workspace owner can read the explicitly authorized project root and publish only sanitized, bounded metadata into a dedicated restricted bridge. The production collector then reads only validated snapshots from that bridge, preserving `ProtectHome=yes` isolation and Docker disablement while enabling unified production workspace monitoring.

## What Changes

- Add a standalone `moto-workspace-publisher` executable running as the workspace owner, reusing the existing Git/project, linked-worktree, OpenSpec, and Pi agent metadata collection logic through a shared library without duplicating scanning implementations.
- Publish unified metadata for `/home/moto/projects` (GitHub, GitLab, self-hosted, personal and company repositories) with automatic discovery of new repositories, linked-worktree inclusion/deduplication, bounded scanning/path safety, strict schema versioning, sanitization, atomic writes, restrictive permissions, and no shell or network access.
- Add a dedicated runtime bridge directory outside the user's home and a dedicated restricted communication group where the publisher can write and the collector can only read. Reject malformed, oversized, symlinked, hard-linked, wrong-owner/group/mode, or otherwise unsafe snapshots.
- Extend the collector to read validated publisher snapshots for projects, OpenSpec, and agent metadata when configured, report publisher availability/freshness/staleness/truncation/partial failures, preserve provenance, never fabricate zero values when publisher data is unavailable, never read source repositories/home directly in production, and keep Docker monitoring disabled.
- Route production Pi lifecycle metadata from the existing opt-in project-scoped extension through the publisher's metadata collection; preserve owner-only Pi configuration/sessions, support multiple participating projects, document extension and bridge prerequisites, and never claim visibility of non-opted-in agents or modify global Pi/Workmux configuration.
- Preserve existing API contracts with additive publisher/bridge status where needed, and update Projects, Worktrees, Agents, OpenSpec, and Overview to display real published metadata while clearly distinguishing disabled, unavailable, stale, partial, and genuinely empty data with accurate host/container provenance.
- Add a dedicated hardened systemd publisher service, release packaging for the publisher binary, deployment install/upgrade/status/verify/rollback/uninstall support, dedicated bridge group/runtime directory validation, and safe rollback to retained legacy releases without changing `/home` permissions, per-repository ACLs, or enabling Docker.
- Add fixture-based unit/integration tests for multi-project discovery, linked worktrees, sanitization, malformed/unsafe snapshots, publisher restart/stale/recovery, collector isolation, API/UI states, and deployment validation, plus a separate manually approved native-host verification procedure.

## Capabilities

### New Capabilities

- `workspace-metadata-publisher`: standalone workspace-owner publisher process, unified repository/worktree/OpenSpec/Pi metadata collection reuse, bounded scanning, sanitization, schema versioning, atomic publication, and graceful lifecycle.
- `workspace-metadata-bridge`: dedicated out-of-home bridge directory and restricted communication group, write/read permission boundary, strict snapshot validation/rejection, collector bridge-source consumption, and availability/freshness/staleness/partial-failure reporting without false zeros or provenance loss.
- `workspace-metadata-api`: additive publisher/bridge status on existing project, agent, OpenSpec, and worktree-facing API contracts, preserving existing fields and distinguishing disabled, unavailable, stale, partial, and genuinely empty states.
- `workspace-metadata-ui`: real published workspace metadata rendered by Projects, Worktrees, Agents, OpenSpec, and Overview with truthful publisher/collector availability, stale/partial/empty distinctions, read-only presentation, and provenance labels.

### Modified Capabilities

- `production-collector-isolation`: production collector consumes only validated bridge snapshots for workspace metadata, remains isolated from repositories/home/Pi direct directories, preserves `ProtectHome=yes`, leaves direct project/agent sources unconfigured in production, and keeps Docker disabled.
- `pi-agent-status-bridge`: existing minimal lifecycle metadata remains opt-in and project-scoped, production metadata is collected by the publisher for publication through the bridge, multiple participating projects are supported, and global Pi configuration is never modified.
- `production-packaging`: releases package and compatibility-check the publisher binary alongside API/collector, record it in release metadata/checksums, and preserve safe rollback to retained releases including legacy releases without the publisher.
- `systemd-services`: add a hardened workspace-owner publisher service, dedicated bridge group/runtime directory, automatic startup/graceful shutdown, collector read-only bridge access, and no Docker/tmux/SSH socket access.
- `deployment-operations`: install/upgrade/status/verify/rollback/uninstall manage deployment-owned publisher/bridge/group/env/unit artifacts and validate isolation without modifying `/home` permissions, per-repository ACLs, global Pi/Workmux configuration, or enabling Docker; native-host verification remains separately approved/manual.

## Impact

- New Rust crate/binary `moto-workspace-publisher` and shared collection library reused by the collector; updates to `crates/core` contracts, `crates/collector` bridge reader/protocol, and `crates/api` caches/responses.
- Frontend updates in `web/src/lib/*` and `web/src/routes/{projects,worktrees,agents,openspec,index}` for publisher states/Worktrees data.
- Deployment assets: `deploy/systemd/moto-dev-center-workspace-publisher.service`, updated collector/API unit templates, publisher env template, `deploy/scripts/{package-release,deploy-production,access-manage}.sh`, and `docs/production-deployment.md`/`docs/architecture.md`.
- OpenSpec specs and documentation; no SQLx/database, authentication, microservices, network transport, Docker enablement, shell execution, or mutation capabilities.
- Existing development workflow (direct collector project/Pi configuration, `just check/build/smoke-dev`) remains compatible; production deployment changes require explicit operator install/upgrade and separate manually approved native-host verification.
