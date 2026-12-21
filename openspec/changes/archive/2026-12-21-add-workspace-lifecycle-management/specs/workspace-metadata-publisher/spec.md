# Spec Delta

## ADDED Requirements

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
