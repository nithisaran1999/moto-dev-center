# Proposal

## Why

Native-host Docker visibility is already implemented behind a disabled collector opt-in, but production deliberately withholds Docker socket access from the API, collector, and workspace publisher because that socket is effectively root-equivalent on the host. This change evaluates and designs the separately approved isolated path: a dedicated Docker metadata publisher that is the only process with socket access and publishes a minimized, strictly validated snapshot over a one-way restricted bridge. Production Docker monitoring remains disabled by default and can be activated only by explicit operator decision after accepting the documented residual risk.

## What Changes

- Add a dedicated `moto-docker-publisher` service and binary running under its own service account, separate from the API, collector, workspace publisher, and workspace owner. It is the only production process with Docker socket access.
- Restrict the publisher to fixed Docker API v1.41 read-only GET operations (ping, complete container list, limited inspect state, one-shot stats), bounded frequency, time, size, concurrency, and container count. It performs no shell execution, general network access, container actions, log/env/mount/secret reads, or arbitrary Docker API forwarding.
- Add a dedicated one-way Docker metadata bridge directory/group outside home and repositories. The publisher writes a strict versioned snapshot atomically with restrictive permissions; the collector has read-only access and never receives Docker socket or Docker group access.
- Extend the existing container snapshot contract and dashboard additively with container ports, running/stopped counts, and bridge source/freshness/partial-failure visibility, while reusing the existing `/api/containers` endpoint, cache, protocol method, and Containers page.
- Preserve existing workspace metadata bridge and Pi monitoring boundaries, directories, groups, and service isolation unchanged.
- Keep production Docker monitoring disabled by default. Add explicit operator-approved deployment configuration, packaging, systemd isolation, verification, and rollback for the Docker publisher and bridge, including safe downgrade to systems without Docker monitoring.
- Document Docker socket root-equivalence, the remaining residual risk, and rejected alternatives, including no access, generic Docker socket proxy, and granting API/collector/publisher socket access.

## Capabilities

### New Capabilities

- `docker-metadata-publisher`: Dedicated least-function Docker metadata publisher service and fixed read-only Docker API boundary with bounded collection, minimized fields, strict snapshot generation, and failure isolation.
- `docker-metadata-bridge`: Restricted one-way Docker metadata bridge directory, group, strict snapshot validation, atomic publication, collector consumption, freshness/partial/unavailable/recovery reporting, host provenance, and preservation of existing workspace/Pi bridges.

### Modified Capabilities

- `docker-inventory`: Production bridge-sourced Docker monitoring without collector socket access, plus allowlisted container ports, running/stopped counts, and bounded sampling/freshness semantics.
- `containers-api`: Preserve additive Docker metadata source/freshness/partial state, ports, and counts in the existing snapshots and endpoint contract.
- `containers-dashboard`: Render ports, running/stopped counts, and bridge freshness/partial/stale/unavailable states without adding container controls.
- `production-docker-isolation`: Define the dedicated Docker metadata publisher as the sole approved production socket holder while keeping API, collector, and workspace publisher free of Docker privilege; document residual risk and alternatives.
- `production-collector-isolation`: Allow optional validated bridge-sourced Docker metadata while preserving collector home isolation, no direct Docker socket access, and default disabled state.
- `systemd-services`: Add the hardened dedicated Docker metadata publisher unit, service account, socket access, restricted bridge runtime directory/group, lifecycle, and journald logging.
- `deployment-operations`: Add explicit operator-approved enable/disable, packaging validation, status/verify checks, rollback/uninstall, and tests for the Docker publisher and bridge while preserving all existing deployment boundaries.
- `production-packaging`: Package and verify the Docker metadata publisher binary in versioned releases and support safe rollback to releases without it.

## Impact

Affected code: `crates/core` shared contracts and status fields; new/existing publisher code for the Docker metadata publisher; `crates/collector` bridge-source configuration and validation; `crates/api` container response handling; `web` container types/dashboard; `deploy/systemd`, environment templates, packaging, and deployment scripts; tests and documentation (`README.md`, `AGENTS.md`, `docs/architecture.md`, `docs/production-deployment.md`).

No database, message broker, authentication, generic Docker proxy, remote gateway, or container-control surface is added. Production activation remains manual, explicit, and disabled by default; repository automation and tests never mount Docker sockets, grant Docker group membership, deploy, or claim live native-host verification.
