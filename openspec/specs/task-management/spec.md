# task-management Specification

## Purpose

Defines manually managed development tasks, their lifecycle and reversible retention, dedicated owner-only SQLite persistence and migrations, concurrency control, associations with discovered projects, worktrees, and OpenSpec changes, and read-only contextual boundaries.

## Requirements

### Requirement: Task record and domain values
Each task SHALL have an opaque id, bounded title, optional description, status (`backlog`, `todo`, `in_progress`, `review`, `done`), priority (`low`, `medium`, `high`, `urgent`), optional calendar due date, optional project/worktree/OpenSpec references, monotonic revision, UTC millisecond timestamps, and optional archive timestamp. Inputs SHALL reject unknown fields, invalid values, control characters, and oversized data without partial writes.

#### Scenario: Valid task is stored with normalized fields
- **WHEN** a client creates a task with a trimmed title, valid status and priority, a valid due date, and supported associations
- **THEN** the task is returned with an opaque identifier, revision `1`, UTC created and updated timestamps, and the normalized stored values

#### Scenario: Invalid task input is rejected without change
- **WHEN** a create or edit request has a blank title, unsupported status or priority, malformed or impossible due date, control characters, unknown fields, or values beyond configured bounds
- **THEN** the operation fails with a validation error and no task row or timestamp is created or modified

### Requirement: Task lifecycle and reversible archive
Tasks SHALL support create, edit, explicit transitions among the five statuses, soft archive, and restore. Archiving SHALL hide a task from default active views while preserving its data and prior status; restoring SHALL clear the archive timestamp and return it to that status. Archived tasks MUST NOT be edited or transitioned until restored, and no hard delete or automatic purge SHALL exist in the MVP; archived tasks remain retained indefinitely.

#### Scenario: Status transitions update lifecycle state
- **WHEN** an active task transitions to another valid status with the current revision
- **THEN** its status updates, its revision increments, and its updated timestamp is refreshed while created and archived timestamps are preserved

#### Scenario: Archive hides but preserves a task
- **WHEN** an active task is archived with the current revision
- **THEN** it is excluded from default active lists, retains its prior status and data, records an archived timestamp, and can still be requested explicitly in archived views

#### Scenario: Archived task is immutable until restored
- **WHEN** a client edits, transitions, or archives an already archived task
- **THEN** the operation returns a state-conflict error and the stored task remains unchanged

#### Scenario: Restore returns the prior status
- **WHEN** an archived task is restored with the current revision
- **THEN** the archived timestamp is cleared, the task returns to its stored prior status, its revision increments, and it is visible in default active views again

#### Scenario: Archived tasks are retained without automatic deletion
- **WHEN** time passes or the service restarts, upgrades, or rolls back without an operator-initiated data removal
- **THEN** archived tasks remain stored and restorable and no background purge deletes them

### Requirement: Dedicated owner-only SQLite persistence
Tasks SHALL use only a dedicated SQLite database configured for the API process, separate from AI usage and other services. Storage paths and files SHALL be API-user-owned and owner-only; unsafe, symlinked, wrongly owned, or group/world-accessible paths MUST be refused without repair. When storage is unconfigured or unavailable, existing read-only endpoints MUST continue serving and task endpoints SHALL report disabled/unavailable rather than an empty list.

#### Scenario: Dedicated database is separate from AI usage
- **WHEN** task persistence and AI usage persistence are both configured
- **THEN** tasks are stored in a separate SQLite database file owned by the API user, no task table is added to AI usage storage, and neither service reads the other service's database

#### Scenario: Unsafe task storage is refused
- **WHEN** the configured task state directory is relative, a symlink, wrongly owned, group/world accessible, or inside a forbidden repository, home, or shared Pi path
- **THEN** task storage fails closed, no task data is created or modified, and the existing read-only API endpoints remain available

#### Scenario: Disabled task storage is not an empty task list
- **WHEN** task storage is not configured or startup validation rejects it
- **THEN** task endpoints report explicit disabled or unavailable state and never return an empty successful list as if no tasks existed

#### Scenario: Disabled or misconfigured task feature does not open storage
- **WHEN** task management is disabled by default or enabled without a valid trusted canonical origin
- **THEN** no task database is opened, created, migrated, or modified and task endpoints fail closed with explicit disabled or configuration-unavailable state

### Requirement: Versioned migrations and data preservation
The database SHALL use ordered versioned migrations applied transactionally at startup with the schema version recorded. Migrations MUST preserve existing task rows and fail closed without partial schema change. A binary encountering a newer schema than it supports SHALL refuse task reads/writes and leave the database unchanged, allowing recovery via documented backup/restore or a compatible release.

#### Scenario: Compatible migration preserves tasks
- **WHEN** the API starts against an older supported task schema containing existing tasks
- **THEN** it applies the pending migration transactionally, retains all existing task identities, fields, associations, and timestamps, and records the new schema version

#### Scenario: Failed migration leaves database unchanged
- **WHEN** a migration fails or finds an inconsistent schema
- **THEN** the transaction is rolled back, the previous schema and task rows remain intact, and the API reports task storage unavailable without serving another task endpoint as if empty

#### Scenario: Newer schema fails closed
- **WHEN** an older task-capable API release opens a database whose schema version is newer than it supports
- **THEN** it refuses task reads and writes, does not alter the database, and the task UI shows an explicit incompatible-storage error

### Requirement: Concurrency and lost-update protection
Every task mutation SHALL be transactional and require the caller's expected revision, incrementing the stored revision exactly once on success. A stale expected revision or conflicting concurrent mutation MUST fail with a conflict error and MUST NOT partially apply changes, while successful mutations MUST be immediately visible to subsequent reads. SQLite busy/lock failures SHALL be bounded and reported as retryable storage errors rather than panicking or returning success.

#### Scenario: Concurrent edits produce one winner
- **WHEN** two clients edit the same task revision concurrently
- **THEN** exactly one mutation succeeds with a new revision and the other returns a conflict containing the current state without overwriting the winner

#### Scenario: Stale revision is rejected
- **WHEN** a client submits an edit, transition, archive, or restore using a revision older than the stored task revision
- **THEN** the request fails with a conflict and the stored task remains unchanged

#### Scenario: Storage lock does not corrupt or panic
- **WHEN** the SQLite database is temporarily busy beyond the configured busy timeout
- **THEN** the API returns a structured retryable storage-unavailable error and the database remains consistent

### Requirement: Project and worktree association validation
A task MAY be associated with zero or one discovered project and zero or one linked worktree belonging to that project. Associations SHALL be stored by canonical path, and create/edit SHALL validate supplied references against the current project snapshot; a worktree reference without a matching owning project or a path that is not a discovered main/linked worktree SHALL be rejected. Associations MUST NOT be stored by display name or path guessing.

#### Scenario: Valid project and linked worktree association is stored
- **WHEN** a client associates a task with a discovered project and one of its discovered linked worktrees
- **THEN** the task stores the canonical project and worktree paths and resolves them as current associations

#### Scenario: Invalid worktree or mismatched project is rejected
- **WHEN** a client supplies a worktree path that is not a discovered linked worktree of the selected project or a project path that is not currently discovered
- **THEN** the create or edit fails with a validation error and no association is stored

#### Scenario: Project-only and unassociated tasks are valid
- **WHEN** a client creates a task with only a discovered project path or with no project or worktree association
- **THEN** the task is stored and reported as project-associated or unassociated respectively without fabricating a worktree

### Requirement: Stale and missing association handling
Task reads SHALL resolve stored project, worktree, and OpenSpec references against the latest available snapshots and report each association as resolved, stale/missing, or unavailable context without mutating or deleting the task. Snapshot disconnection, staleness, truncation, or later disappearance of a project, worktree, or OpenSpec change MUST degrade contextual resolution gracefully and preserve the stored canonical paths.

#### Scenario: Disappeared project or worktree is reported stale
- **WHEN** a task references a project or worktree that is absent from the latest available project snapshot
- **THEN** the task still returns its stored paths and is marked with a stale or missing association rather than being deleted, reassigned, or hidden

#### Scenario: Snapshot unavailable is not stale reference proof
- **WHEN** no project or OpenSpec snapshot is currently available
- **THEN** association resolution reports context unavailable and does not claim the referenced project, worktree, or change no longer exists

### Requirement: Optional OpenSpec change linking and separation
A task MAY optionally reference one discovered OpenSpec change identified by its directory name and canonical workspace path. Linking SHALL require a matching change in the current OpenSpec snapshot and MUST remain a separate manual link; the system MUST NOT import OpenSpec checkbox items as tasks, create or toggle OpenSpec tasks, modify OpenSpec files, invoke the OpenSpec CLI, or rewrite the linked change when the task lifecycle changes.

#### Scenario: Valid OpenSpec change is linked without mutation
- **WHEN** a client links a task to a discovered OpenSpec change name and workspace path
- **THEN** the task stores that reference and returns the change progress as contextual metadata while repository and OpenSpec files remain unchanged

#### Scenario: Task completion does not change OpenSpec state
- **WHEN** a linked task moves to Done or is archived
- **THEN** no OpenSpec file, checkbox, change directory, or task count is modified and the OpenSpec snapshot remains independent

#### Scenario: Unknown OpenSpec change link is rejected
- **WHEN** a create or edit references an OpenSpec change name and workspace path not present in the current OpenSpec snapshot
- **THEN** the request fails with a validation error rather than storing an unverified link

### Requirement: Read-only contextual data boundaries
Task presentation MAY include contextual project/worktree metadata, related agent status, linked OpenSpec progress, and locally observed AI usage for the associated project or worktree, but MUST preserve existing snapshot provenance, freshness, and availability semantics. AI usage context SHALL remain aggregated at project/worktree or broader scope and MUST NOT be attributed to an individual task or claimed as task-level token usage.

#### Scenario: Related agent status is contextual only
- **WHEN** an associated worktree or project matches records in the latest agent snapshot
- **THEN** the task detail displays those agents as read-only contextual status with existing freshness/provenance and offers no agent control, assignment, or execution action

#### Scenario: AI usage is not task-attributed
- **WHEN** local AI usage exists for an associated project or worktree
- **THEN** the UI labels it as project/worktree-level locally observed context and does not divide, assign, or claim token counts for the task

#### Scenario: Missing context is truthful
- **WHEN** agent, OpenSpec, or AI usage snapshots are disabled, unavailable, stale, disconnected, or truncated
- **THEN** the task context shows the corresponding existing degraded state and does not fabricate zero activity or fresh live data
