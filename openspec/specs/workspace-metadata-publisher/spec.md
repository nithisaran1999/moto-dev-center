# workspace-metadata-publisher Specification

## Purpose

Defines the standalone unprivileged workspace publisher that discovers configured Git projects and linked worktrees, collects bounded sanitized OpenSpec and Pi lifecycle metadata by reusing shared collection logic, and atomically publishes versioned snapshots for the restricted bridge.

## Requirements

### Requirement: Standalone workspace-owner publisher
The system SHALL provide a standalone `moto-workspace-publisher` executable that runs as the unprivileged workspace owner (not root and not the API or collector service users), performs only read-only filesystem inspection and local snapshot writes, and executes no shell commands, external programs, or network requests.

#### Scenario: Publisher runs as workspace owner
- **WHEN** the production publisher service starts
- **THEN** the process runs as the workspace owner and not as root, the API user, or the collector user

#### Scenario: Publisher performs no external actions
- **WHEN** the publisher collects and publishes a snapshot cycle
- **THEN** it uses only local file reads, local timers, and local file writes without spawning processes, invoking Git helpers, or opening network sockets

### Requirement: Explicit unified project discovery
The publisher SHALL discover Git repositories only from explicitly configured absolute roots, with the production root `/home/moto/projects`, and SHALL automatically include newly added repositories on subsequent refresh cycles. GitHub, GitLab, configured self-hosted GitLab hosts, personal projects, and company projects SHALL be reported together without separate environment or access-category modes.

#### Scenario: Production root discovers multiple provider projects
- **WHEN** the publisher is configured with `/home/moto/projects` containing GitHub, gitlab.com, self-hosted GitLab, personal, and company repositories
- **THEN** all eligible repositories are reported in one unified snapshot with their provider classifications

#### Scenario: New repository appears without restart
- **WHEN** a new Git repository is created under a configured root before a later refresh cycle
- **THEN** the next published snapshot includes that repository without changing publisher configuration

#### Scenario: No configured roots scans nothing
- **WHEN** no project roots are configured
- **THEN** the publisher reports zero projects because no discovery occurred rather than scanning an implicit filesystem root

### Requirement: Reused discovery and metadata collection
The publisher SHALL reuse the existing bounded project discovery, read-only Git inspection, OpenSpec progress collection, and Pi agent lifecycle metadata validation logic through shared code also used by the collector. It MUST NOT implement a duplicate repository scan, Git status inspection, OpenSpec parser, or agent record validator.

#### Scenario: Shared collection behavior matches collector
- **WHEN** the publisher and the collector evaluate the same fixture repositories, OpenSpec workspaces, and agent metadata records
- **THEN** both produce equivalent discovered project, worktree, OpenSpec, and validated agent metadata semantics

#### Scenario: Linked worktrees are included and deduplicated
- **WHEN** configured roots contain a main repository and linked worktrees reachable through multiple scan paths
- **THEN** the repository is reported once with its linked worktrees attached rather than as duplicate projects

### Requirement: Bounded scanning and path safety
Publisher collection SHALL enforce bounded directory depth, visited entries, project count, OpenSpec change count, agent record count, file sizes, and total collection time. It MUST NOT follow symlinks, MUST keep resolved repository and Git metadata within configured roots, and MUST skip invalid, unreadable, or out-of-root candidates without aborting other results.

#### Scenario: Out-of-root symlink is ignored
- **WHEN** a configured root contains a symlink to a Git repository outside the configured roots
- **THEN** the publisher does not follow or report that repository

#### Scenario: Bounds produce truthful truncation
- **WHEN** a scan exceeds configured depth, entry, project, change, record, or time limits
- **THEN** collection stops at the bound and marks the affected domain snapshot as truncated

### Requirement: Sensitive data exclusion
Published snapshots SHALL contain only bounded metadata already defined for projects, linked worktrees, OpenSpec changes, and agent lifecycle records. They MUST NOT contain repository source contents, environment variables, environment files, credentials, remote secrets or unsanitized remote URLs, prompts, transcripts, tool payloads, model output, Pi configuration, or Pi session files.

#### Scenario: Remote credentials are sanitized
- **WHEN** a discovered repository remote URL contains embedded credentials, userinfo, query, or fragment data
- **THEN** the published remote URL omits those parts and includes only sanitized provider metadata

#### Scenario: Private repository and Pi contents are not published
- **WHEN** repositories contain source files, `.env` files, credentials, and Pi sessions and configuration
- **THEN** the published snapshot contains none of those contents

### Requirement: Versioned bounded atomic publication
The publisher SHALL write a strict schema-versioned snapshot containing publication timestamp, monotonic sequence, publisher version, and per-domain status, data, truncation, and sanitized failure reason. It SHALL enforce a maximum snapshot size, write to a same-directory temporary regular file, set restrictive permissions, fsync, and atomically rename so readers never observe a partial snapshot.

#### Scenario: Atomic replacement prevents partial reads
- **WHEN** the publisher replaces an existing snapshot while a reader reads concurrently
- **THEN** the reader observes either a complete previous snapshot or a complete new snapshot and never a partially written file

#### Scenario: Oversized result is bounded
- **WHEN** encoded snapshot data exceeds the configured maximum snapshot size
- **THEN** the publisher deterministically trims eligible entries, marks the affected domain truncated, and publishes a schema-valid bounded snapshot

#### Scenario: Publisher does not expose temporary files as snapshots
- **WHEN** the publisher is writing a replacement temporary file
- **THEN** the bridge exposes only the fixed snapshot filename as the readable snapshot

### Requirement: Publisher output directory boundary
The publisher SHALL write only into an explicitly configured existing absolute bridge directory that is not a symlink, is outside the user's home directory, outside configured repositories, and outside `/srv/pi`. It SHALL refuse unsafe ownership, group, or mode and MUST NOT create or repair directories or permissions.

#### Scenario: Valid bridge directory is accepted
- **WHEN** the configured bridge directory is an existing real directory with the expected publisher owner and mode/group policy
- **THEN** the publisher writes snapshots there and nowhere else

#### Scenario: Unsafe or missing bridge directory is refused
- **WHEN** the configured output directory is missing, relative, a symlink, inside the home directory, or has unexpected ownership, group, or permissions
- **THEN** the publisher fails clearly without creating directories or writing outside the allowed location

### Requirement: Domain isolation and partial failure reporting
The publisher SHALL collect projects, OpenSpec metadata, and optional Pi agent metadata independently within a cycle and report each domain as available, partial, or unavailable with a sanitized reason. Failure of one domain SHALL NOT fabricate empty successful data for that domain or prevent other domains from being published.

#### Scenario: One domain fails while others succeed
- **WHEN** project discovery succeeds but OpenSpec or agent metadata collection fails in one cycle
- **THEN** the snapshot marks the failed domain unavailable or partial with a sanitized reason while other domains retain their own status and data

#### Scenario: Failed domain is not reported as empty
- **WHEN** a domain collection fails entirely
- **THEN** its published status is unavailable rather than an available empty list

### Requirement: Bounded refresh and graceful shutdown
The publisher SHALL publish immediately at startup and then at a configured validated positive refresh interval bounded to a documented range, without overlapping cycles. On SIGINT or SIGTERM it SHALL stop scheduling new cycles, finish or clean up any temporary write, exit promptly, and log only lifecycle metadata and sanitized failures without paths, contents, credentials, or records.

#### Scenario: Graceful shutdown cleans temporary state
- **WHEN** the publisher receives SIGTERM or SIGINT during operation
- **THEN** it exits within the configured shutdown bound without leaving a partial snapshot or temporary files that readers could treat as snapshots

#### Scenario: Slow cycle does not overlap refresh
- **WHEN** one collection cycle takes longer than the refresh interval
- **THEN** the publisher does not start a concurrent overlapping cycle

### Requirement: Publisher test fixtures
Automated tests SHALL use temporary roots, temporary Git repositories and worktrees, OpenSpec fixtures, agent metadata fixtures, and temporary bridge directories to verify unified discovery, linked worktrees, bounds, sanitization, atomic writes, permissions, partial failures, and lifecycle behavior without reading real host repositories, Pi data, or `/home/moto/projects`.

#### Scenario: Fixture suite covers publisher behavior
- **WHEN** the publisher test suite runs
- **THEN** it verifies all required discovery, sanitization, publication, bounds, and shutdown cases using only temporary fixtures

### Requirement: Published lifecycle metadata remains additive
The workspace publisher SHALL include optional worktree lifecycle metadata collected by the shared read-only discovery implementation in published project snapshots while keeping the existing workspace metadata snapshot schema version and domain structure. Snapshots without lifecycle fields and consumers that do not understand them SHALL remain compatible, and missing lifecycle metadata SHALL classify as unknown rather than a fabricated state.

#### Scenario: Lifecycle metadata is published for discovered worktrees
- **WHEN** the publisher discovers projects and linked worktrees with lifecycle metadata available
- **THEN** the published project domain includes those additive worktree lifecycle fields alongside all existing project and worktree fields without changing domain status semantics

#### Scenario: Older snapshots remain compatible
- **WHEN** a schema-v1 publisher snapshot contains projects without optional lifecycle fields
- **THEN** the snapshot remains valid and consumers report lifecycle information as unknown instead of failing or assuming clean/merged/no-unpushed status

#### Scenario: Publisher does not widen scope or privileged access
- **WHEN** the publisher collects lifecycle metadata
- **THEN** it performs only bounded local read-only Git/metadata inspection already authorized for the publisher, with no shell, external commands, network fetch, Docker/tmux/SSH socket access, task database access, repository mutation, or new file access; invalid/unavailable lifecycle data is reported unknown or unknown/partial without failing the project domain

#### Scenario: Publisher bounds and isolation are preserved
- **WHEN** lifecycle collection exceeds existing discovery time, entry, or snapshot byte bounds
- **THEN** the publisher stops within existing bounds, marks truncation/partial state truthfully, and preserves existing atomic publication, permissions, directory validation, and least-privilege startup checks

### Requirement: Publisher lifecycle regression coverage
Publisher tests SHALL cover additive lifecycle metadata publication, backward-compatible decoding of snapshots without lifecycle fields, bounded/truncated lifecycle collection, and unchanged isolation/permission validation using temporary roots and bridge directories.

#### Scenario: Publisher lifecycle fixture matrix passes
- **WHEN** publisher tests run
- **THEN** they verify lifecycle metadata presence/absence compatibility, bounded/truncated publication, ownership/mode validation, and no shell/network/privileged access using temporary fixtures only
