# openspec-discovery Specification

## Purpose

Defines read-only collector discovery of active and archived OpenSpec changes in discovered project worktrees, including bounded artifact and task parsing, lifecycle states, project/worktree association, archived-change deduplication, privacy limits, and snapshot provenance.

## Requirements

### Requirement: OpenSpec discovery from discovered workspaces
The collector SHALL inspect OpenSpec files only inside the canonical main worktree and linked worktrees already returned by project discovery for authorized roots. A workspace is OpenSpec-enabled only when it contains a readable `openspec/changes` directory; workspaces outside configured roots, bare repositories, and paths escaping authorized roots MUST NOT be inspected.

#### Scenario: Project and linked worktrees are inspected
- **WHEN** project discovery returns a project and linked worktrees that contain `openspec/changes`
- **THEN** the OpenSpec snapshot includes changes associated with each inspected workspace

#### Scenario: Workspace without OpenSpec is ignored
- **WHEN** a discovered project or worktree has no `openspec/changes` directory
- **THEN** it contributes no OpenSpec changes and does not cause collection failure

### Requirement: Active and archived change detection
The collector SHALL detect active changes as direct child directories of `openspec/changes` other than `archive`, and archived changes as direct child directories of `openspec/changes/archive`. Files, hidden entries, symlinks, nested directories beyond this fixed layout, and unreadable or malformed change directories MUST be ignored or skipped without aborting other changes.

#### Scenario: Active change is detected
- **WHEN** a workspace contains `openspec/changes/add-auth/proposal.md`
- **THEN** the snapshot reports the active change named `add-auth`

#### Scenario: Archived change is detected
- **WHEN** a workspace contains `openspec/changes/archive/2026-01-02-add-auth/tasks.md`
- **THEN** the snapshot reports the archived change named `2026-01-02-add-auth`

#### Scenario: Malformed or inaccessible change is isolated
- **WHEN** one change directory or artifact cannot be read or is malformed while other changes are valid
- **THEN** the affected change is skipped or reported with partial metadata and the remaining changes are still returned

### Requirement: Planning artifact and task progress metadata
For each detected change the collector SHALL report availability of proposal, design, specs, and tasks artifacts, total task count, completed task count, and an integer progress percentage. Task counts SHALL come only from Markdown checkbox items in `tasks.md`, with `[x]` or `[X]` counted completed and `[ ]` counted incomplete; missing or unreadable task files report zero tasks and zero progress.

#### Scenario: Task counts and progress are accurate
- **WHEN** `tasks.md` contains four checkbox items with two marked `[x]`
- **THEN** the change reports total tasks `4`, completed tasks `2`, and progress percentage `50`

#### Scenario: Artifact availability is reported
- **WHEN** a change has `proposal.md`, `design.md`, and `tasks.md` but no `specs` artifact
- **THEN** the snapshot reports proposal, design, and tasks as available and specs as unavailable

#### Scenario: Missing task file reports no progress
- **WHEN** a change has no `tasks.md` or its task file cannot be read
- **THEN** the change reports total tasks `0`, completed tasks `0`, progress percentage `0`, and tasks unavailable

#### Scenario: Zero-task progress is stable
- **WHEN** a task file exists but contains no Markdown checkbox items
- **THEN** progress percentage is `0` and the change is not reported as tasks complete

### Requirement: Change lifecycle states
The collector SHALL derive each change state as `archived`, `planning`, `implementation`, or `tasks_complete`. Archived directory entries SHALL be `archived` regardless of task counts; active changes with no tasks or no completed tasks SHALL be `planning`; active changes with some but not all tasks completed SHALL be `implementation`; active changes with at least one task and all tasks completed SHALL be `tasks_complete`.

#### Scenario: Planning and implementation states
- **WHEN** active changes have zero completed tasks and some completed tasks respectively
- **THEN** the first is reported as `planning` and the second as `implementation`

#### Scenario: Tasks complete is distinct from archived
- **WHEN** an active change has all tasks checked but remains under `openspec/changes`
- **THEN** it is reported as `tasks_complete`, not `archived`

#### Scenario: Archived state overrides task progress
- **WHEN** a change under `openspec/changes/archive` has incomplete tasks
- **THEN** it is reported as `archived` and its task counts are preserved as metadata

### Requirement: Project, worktree, and branch association
Every reported change SHALL include its owning project name and canonical project path, the canonical workspace/worktree path where it was found, whether that workspace is the main worktree or a linked worktree, and the branch name or detached-HEAD state for that workspace. Associations MUST come from project discovery metadata rather than path-name guessing.

#### Scenario: Change associated with linked worktree branch
- **WHEN** an active change exists in a linked worktree checked out on branch `feat-tracker`
- **THEN** the change reports the owning project, linked worktree path, linked-worktree kind, and branch `feat-tracker`

#### Scenario: Detached worktree association is truthful
- **WHEN** a change exists in a linked worktree whose HEAD is detached
- **THEN** the change reports detached-HEAD state and does not invent a branch name

### Requirement: Archived change deduplication across linked worktrees
Within an owning project, the collector SHALL report an archived change once when identical archived entries with the same directory name and equivalent artifact and task metadata appear in multiple worktrees. It SHALL use a deterministic representative association, preferring the main worktree, otherwise the lexicographically smallest canonical worktree path. Active changes and archived entries with differing metadata MUST NOT be collapsed.

#### Scenario: Identical archived change appears in main and linked worktrees
- **WHEN** the main worktree and a linked worktree contain the same archived change directory with identical metadata
- **THEN** the snapshot reports that archived change once for the owning project, associated with the main worktree

#### Scenario: Different archived metadata is preserved
- **WHEN** two worktrees contain archived entries with the same directory name but different task counts
- **THEN** both entries remain reported with their respective worktree associations

#### Scenario: Active changes are not deduplicated across worktrees
- **WHEN** the same active change name and progress exist in two linked worktrees
- **THEN** each workspace-specific active change is reported separately

### Requirement: Bounded read-only filesystem inspection
The collector SHALL use only direct, read-only filesystem reads of known OpenSpec paths and SHALL enforce configured bounds for change count, artifact file size, and total collection time. It MUST NOT execute the OpenSpec CLI, invoke shell commands or external programs, use the network, modify files, write caches, refresh indexes, or archive or delete changes.

#### Scenario: Collection bounds are exceeded
- **WHEN** a workspace has more changes or larger artifacts than the configured bounds allow
- **THEN** collection stops at the bound, returns the metadata already collected, and reports `truncated: true`

#### Scenario: Oversized artifact is skipped
- **WHEN** a `tasks.md` file exceeds the configured maximum read size
- **THEN** its contents are not read fully, the change reports unavailable task metadata or partial metadata, and other artifacts are unaffected

#### Scenario: Discovered changes are never modified
- **WHEN** OpenSpec collection runs against a workspace
- **THEN** OpenSpec files, directories, and archive contents remain byte-for-byte unchanged

### Requirement: Symlink containment and privacy
The collector SHALL reject symlinks for the `openspec` root, `changes`, `archive`, change directories, artifact directories, and artifact files, and MUST verify resolved paths remain inside the authorized workspace root before reading. Reported data MUST contain only bounded metadata and task counts, never task descriptions, specification contents, proposal or design text, credentials, environment files, or private project documents.

#### Scenario: Symlink outside workspace is not followed
- **WHEN** `openspec/changes/escape` is a symlink pointing outside the authorized workspace root
- **THEN** the collector does not follow or report it and continues inspecting valid changes

#### Scenario: Sensitive document contents are not exposed
- **WHEN** OpenSpec artifacts contain arbitrary prose, task text, or secret-like values
- **THEN** the snapshot and API response contain only change names, artifact availability flags, task counts, progress, state, provenance, and project/worktree associations

### Requirement: OpenSpec snapshot contract and provenance
The collector SHALL return an OpenSpec snapshot containing collection timestamp, host-or-container provenance, deterministically ordered changes, and a truncation flag. Empty discovery results SHALL be valid snapshots, and container-collected data MUST remain labeled `container` rather than host data.

#### Scenario: Snapshot reports provenance and deterministic order
- **WHEN** OpenSpec collection runs inside the DevContainer against fixture workspaces
- **THEN** the snapshot reports `environment: "container"`, a collection timestamp, and changes sorted deterministically by project, workspace, and change name

#### Scenario: No OpenSpec changes yields a valid empty snapshot
- **WHEN** no project roots are configured or no discovered workspace contains OpenSpec changes
- **THEN** the snapshot is valid with an empty changes list and `truncated: false`
