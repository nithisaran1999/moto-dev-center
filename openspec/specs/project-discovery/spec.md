# project-discovery Specification

## Purpose

Defines read-only discovery of local Git repositories and linked worktrees from explicitly configured roots in the host collector, including project metadata, remote classification, URL sanitization, provenance, bounds, and failure isolation.

## Requirements

### Requirement: Explicitly configured project roots
The collector SHALL discover projects only from roots configured through environment configuration (`MOTO_PROJECT_ROOTS`, using the platform path-list separator). No filesystem root is scanned implicitly, and an empty or unset configuration yields an empty project list. Invalid configuration values SHALL fail collector startup with a clear error.

#### Scenario: No roots configured
- **WHEN** the collector starts without project roots configured
- **THEN** project discovery returns an empty project list and does not scan the filesystem

#### Scenario: Multiple roots configured
- **WHEN** the collector is configured with more than one existing project root
- **THEN** repositories under all configured roots are discovered in one snapshot

#### Scenario: Invalid root configuration rejected
- **WHEN** a configured root is relative, empty, or contains NUL characters
- **THEN** collector startup fails with a configuration error

### Requirement: Bounded directory scanning
Discovery SHALL traverse configured roots with bounded depth, directory-entry count, repository count, and overall collection time. Directory symlinks MUST NOT be followed, and resolved repository or Git metadata paths outside the configured roots MUST be skipped rather than inspected.

#### Scenario: Symlinks outside roots are skipped
- **WHEN** a configured root contains a symlink pointing to a Git repository outside the configured roots
- **THEN** discovery does not follow the symlink and does not report that repository

#### Scenario: Discovery limits are exceeded
- **WHEN** a root contains more candidate repositories or depth than the configured bounds allow
- **THEN** discovery stops at the bound and returns the projects found so far with truncation reported

### Requirement: Read-only Git inspection
The collector SHALL inspect repositories using only read-only Git metadata and working-tree reads. It MUST NOT execute a shell, invoke external Git or helper programs, use the network, modify repository files or refs, write or refresh Git index data, or run filters, textconv, fsmonitor, hooks, or credential helpers.

#### Scenario: Repository remains unmodified
- **WHEN** discovery inspects a repository with modified files, a stale index, configured filters, or configured hooks
- **THEN** repository files, refs, config, and index bytes remain unchanged and no external helper runs

### Requirement: Project metadata collection
Each discovered project SHALL include its name, canonical path, current branch or detached-HEAD state, full HEAD commit identifier, working-tree status (clean or dirty with bounded change summary), and merge-conflict status. Repositories that are invalid, unreadable, or lack a usable HEAD SHALL be skipped without aborting discovery of other projects.

#### Scenario: Clean repository on a branch
- **WHEN** a repository has a branch checked out, a resolvable HEAD commit, and no working-tree changes
- **THEN** the project reports the branch, full commit identifier, clean working tree, and no conflicts

#### Scenario: Dirty repository
- **WHEN** a repository has staged, unstaged, or untracked changes
- **THEN** the project is reported with a dirty working-tree status and change summary

#### Scenario: Detached HEAD
- **WHEN** a repository HEAD points directly to a commit instead of a branch
- **THEN** the project reports detached HEAD and still reports the full HEAD commit identifier

#### Scenario: Conflicted repository
- **WHEN** a repository has unresolved merge conflicts in its index
- **THEN** the project reports merge conflicts and is treated as not clean

#### Scenario: Invalid repository does not stop discovery
- **WHEN** one candidate directory contains broken or unreadable Git metadata while another candidate is valid
- **THEN** the invalid candidate is skipped and the valid project is still returned

### Requirement: Linked worktree discovery and deduplication
Discovery SHALL detect linked Git worktrees and attach them to their owning repository rather than reporting them as separate projects. A repository reachable through multiple roots or worktree paths SHALL appear once in the project list.

#### Scenario: Main repository with linked worktrees
- **WHEN** a configured root contains a repository and linked worktrees created from it
- **THEN** one project is reported for the repository with its linked worktrees listed as worktree entries

#### Scenario: Duplicate discovery paths
- **WHEN** the same repository or worktree is reachable from multiple configured roots or scan paths
- **THEN** it is reported once in the project list

#### Scenario: Worktree metadata outside roots
- **WHEN** a discovered worktree's common Git metadata resolves outside all configured roots
- **THEN** that worktree is skipped without following the external path

### Requirement: Remote provider classification
Each project SHALL classify its remote as `github`, `gitlab`, `other`, or `unknown`. GitHub and gitlab.com remotes SHALL be recognized automatically, hosts configured through `MOTO_GITLAB_HOSTS` SHALL be classified as GitLab, recognized non-GitHub/non-GitLab remote hosts SHALL be `other`, and repositories without a usable remote SHALL be `unknown`.

#### Scenario: GitHub and GitLab remotes recognized
- **WHEN** a repository remote points to `github.com` or `gitlab.com`
- **THEN** the project reports provider `github` or `gitlab` respectively

#### Scenario: Self-hosted GitLab recognized
- **WHEN** a repository remote host matches a host configured in `MOTO_GITLAB_HOSTS`
- **THEN** the project reports provider `gitlab`

#### Scenario: Other and unknown remotes
- **WHEN** a repository remote points to another remote host or has no usable remote URL
- **THEN** the project reports provider `other` or `unknown` respectively

### Requirement: Remote URL sanitization
Reported remote URLs SHALL be sanitized before leaving the collector by removing embedded credentials, userinfo, query strings, and fragments. Credentials MUST NOT appear in protocol responses, logs, API responses, or UI rendering.

#### Scenario: HTTPS URL with credentials sanitized
- **WHEN** a `origin` URL contains a username, token, or password in userinfo
- **THEN** the reported URL omits credentials and userinfo while retaining the host and repository path

#### Scenario: SSH remote URL sanitized
- **WHEN** a remote uses an SSH or SCP-like Git URL
- **THEN** the reported URL retains the host and repository path without exposing credentials or userinfo

### Requirement: Discovery provenance and sensitive data exclusion
Project snapshots SHALL include collection timestamp and host-or-container provenance from the collector. Responses MUST NOT include repository file contents, environment files, configuration file contents, credentials, or remote secrets.

#### Scenario: Container discovery is labeled
- **WHEN** the collector runs inside the DevContainer and discovers fixture repositories
- **THEN** the project snapshot reports `environment: "container"` and never host provenance

#### Scenario: No repository contents exposed
- **WHEN** a discovered repository contains environment files, credentials, or source files
- **THEN** the project snapshot exposes only project metadata, paths, sanitized remote information, and worktree summaries

### Requirement: Truncated result reporting
Project snapshots SHALL report whether results were truncated due to scan, time, count, or response-size bounds. Truncated snapshots SHALL remain valid protocol responses containing the projects collected before the limit was reached.

#### Scenario: Result truncated by bounds
- **WHEN** discovery stops early because a configured bound or response-size limit is reached
- **THEN** the response includes `truncated: true` and a valid partial project list

### Requirement: Additive project protocol method
The collector SHALL support an additive `get_projects` method on the existing version 1 JSON protocol returning a project snapshot. Existing `get_snapshot` requests and responses SHALL remain compatible, and failed project collection SHALL return a structured protocol error without terminating the collector.

#### Scenario: Projects request succeeds
- **WHEN** a client sends a valid version 1 `get_projects` request
- **THEN** the collector responds with the matching request identifier and a project snapshot including provenance and truncation state

#### Scenario: Existing snapshot request still works
- **WHEN** a client sends a version 1 `get_snapshot` request to the extended collector
- **THEN** the collector returns the same basic host snapshot contract as before

#### Scenario: Project collection error is structured
- **WHEN** project discovery cannot proceed due to an unrecoverable collection configuration error
- **THEN** the collector returns a structured protocol error and remains able to serve subsequent requests

### Requirement: Project discovery test fixtures
Project discovery tests SHALL create temporary Git repositories and fixtures covering multiple projects, clean, dirty, detached HEAD, conflicted, invalid, and worktree cases without reading host project directories.

#### Scenario: Temporary fixture suite covers discovery cases
- **WHEN** collector project discovery tests run
- **THEN** they exercise temporary repositories for all required repository states and never assert against real host repositories
