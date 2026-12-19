# production-collector-isolation Specification

## Purpose

Defines the system-monitoring-only isolation boundary of the production collector, the prohibition on direct repository/workspace access in this change, and the deferred requirements handed to the separate workspace metadata bridge change.

## Requirements

### Requirement: System-monitoring-only production profile
The production deployment SHALL default to system-monitoring-only operation: project roots unconfigured, Pi agent bridge unconfigured, Docker monitoring disabled, collector sandboxed with `ProtectHome=yes`, and no changes to `/home` permissions or ACLs. Native host system metrics and provenance/freshness reporting SHALL remain available.

#### Scenario: Fresh production installation stays system-only
- **WHEN** the production release is installed and started on the native host
- **THEN** project discovery and Pi agent monitoring report disabled, Docker reports disabled, system metrics report native host provenance, and `/home` permissions/ACLs remain unchanged

#### Scenario: System-only behavior survives upgrade and restart
- **WHEN** the system-only deployment is restarted or upgraded without explicit workspace bridge configuration
- **THEN** no project roots, agent bridge, Docker access, or home ACL grants are added automatically

### Requirement: No direct repository access in secure deployment
The production collector SHALL NOT receive direct access to source repositories, `.git` metadata, OpenSpec working files, agent transcripts, or per-repository ACL provisioning as part of this change. Deployment helpers SHALL NOT be documented or enabled as an approved production path for direct workspace metadata collection.

#### Scenario: Repository and agent sources remain inaccessible
- **WHEN** the production collector service runs under the secure deployment
- **THEN** it cannot read repository source files, `.git` metadata, Pi credentials/transcripts, or arbitrary home paths through deployment-provisioned access

#### Scenario: Per-repository ACLs are not provisioned
- **WHEN** operators follow the secure deployment procedures for this change
- **THEN** no POSIX ACL or bind mount is added for project repositories or agent workspace directories

### Requirement: Workspace metadata integration deferred
Direct workspace metadata collection SHALL be deferred to a separate `add-workspace-metadata-bridge` change. This change SHALL record the future requirements without implementing or enabling them.

#### Scenario: Deferred change owns workspace integration
- **WHEN** future workspace discovery is planned or implemented
- **THEN** it is scoped to `add-workspace-metadata-bridge`, including discovery under `/home/moto/projects`, linked worktrees, GitHub/GitLab support, unified personal/company projects with no separate environments or access categories, Git/Worktree/OpenSpec/Pi metadata publishing, no per-repository ACL provisioning, collector isolation from source/credentials/transcripts, and read-only freshness reporting

#### Scenario: Current deployment does not claim deferred capability
- **WHEN** the current secure deployment verification or documentation is reviewed
- **THEN** it does not claim live project, worktree, OpenSpec, or Pi agent discovery and records those capabilities as deferred

### Requirement: Read-only system monitoring and freshness preserved
The system-monitoring-only production collector SHALL remain read-only and SHALL continue reporting native host metrics with collection timestamps, independent metric availability, and API freshness/disconnection/staleness behavior without fabricating data when the collector is unavailable.

#### Scenario: Collector disconnect retains truthful system status
- **WHEN** the production collector stops or becomes unreachable
- **THEN** the API remains available, marks collector connectivity false, and retains last system snapshot with stale/unavailable freshness semantics

#### Scenario: Host provenance is preserved
- **WHEN** system metrics are collected natively on the Arch host
- **THEN** snapshots and API status report host provenance and never present container data as host data
