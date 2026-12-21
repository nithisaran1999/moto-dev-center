# Spec Delta

## ADDED Requirements

### Requirement: Read-only worktree lifecycle Git signals
Project discovery SHALL collect additive optional lifecycle signals for linked worktrees using only local read-only Git metadata: resolved integration branch and source, merge state against that branch, local upstream unpushed state, and last observed activity timestamp. Missing, unsupported, shallow, timed-out, or malformed data SHALL be reported as explicit unknown rather than guessed or defaulted to safe values.

#### Scenario: Lifecycle fields are additive and optional
- **WHEN** a discovered project snapshot is serialized with lifecycle signals
- **THEN** existing project/worktree fields retain their meaning and snapshots without lifecycle fields remain decodable with those fields treated as unknown

#### Scenario: Partial or failed lifecycle inspection is isolated
- **WHEN** lifecycle inspection fails, times out, or encounters missing refs for one worktree
- **THEN** that worktree reports unknown lifecycle states with sanitized reasons while other projects/worktrees and existing discovery metadata are still returned

#### Scenario: Lifecycle inspection does not mutate repositories
- **WHEN** discovery collects lifecycle signals for repositories with worktrees, branches, upstreams, configured filters, stale indices, or hooks
- **THEN** no shell or external Git/helper runs, no network fetch occurs, and repository files, refs, index, and worktree state remain unchanged

### Requirement: Project-specific integration branch resolution
Project discovery SHALL resolve one project-specific integration branch using deterministic precedence: validated explicit override, safe bounded `.workmux.yaml` `base_branch`, local `origin/HEAD` target, then main worktree branch. Unresolved or missing refs SHALL report unknown with a reason and MUST NOT fall back to hardcoded `main`.

#### Scenario: Explicit per-project override wins
- **WHEN** a project has a valid explicit integration branch override
- **THEN** merge status is evaluated against that override even if `.workmux.yaml`, `origin/HEAD`, or the main worktree branch names another branch

#### Scenario: Workmux base branch is honored
- **WHEN** a project has a safe regular `.workmux.yaml` with a valid top-level `base_branch` and no explicit override
- **THEN** discovery resolves that branch as the project integration branch with source `workmux_base_branch`

#### Scenario: Missing or conflicting integration ref is unresolved
- **WHEN** no precedence source yields a valid branch, the resolved branch has no local ref, or `.workmux.yaml` is absent, symlinked, oversized, or lacks a valid scalar value
- **THEN** the higher-precedence invalid source is skipped or reported unresolved as appropriate, fallback sources are evaluated safely, and unresolved cases report merge state `unknown` without assuming `main`

### Requirement: Merge and unpushed comparison using local refs only
Discovery SHALL evaluate merged status by read-only ancestry comparison between a worktree HEAD and the resolved integration branch tip, and unpushed status against the branch's configured local upstream tracking ref. It MUST bound commit-graph traversal, MUST NOT fetch or contact remotes, and SHALL distinguish no unpushed commits from unknown/unsupported comparison.

#### Scenario: Merged ancestry comparison
- **WHEN** a worktree HEAD is an ancestor of or equal to the resolved integration branch tip in local metadata
- **THEN** merge state is `merged`; otherwise it is `unmerged` when comparison succeeded and `unknown` when comparison could not be performed

#### Scenario: Unpushed comparison requires a resolvable upstream
- **WHEN** a non-detached branch has a configured upstream and its local remote-tracking ref resolves
- **THEN** ahead commits are counted within the configured bound and reported as `some` or `none` without network access

#### Scenario: Shallow or missing metadata is unknown
- **WHEN** ancestry or ahead comparison cannot be bounded or completed because of shallow history, missing objects/refs, detached HEAD, or timeout
- **THEN** affected merge or unpushed state is `unknown` with a sanitized reason and never reported as `merged`/`unmerged` or `none`/`some` by guesswork

### Requirement: Last observed activity timestamp
Discovery SHALL collect a bounded read-only last-observed-activity timestamp for each worktree from Git metadata and filesystem metadata (HEAD commit committer time and worktree/index/HEAD metadata modification times) without reading file contents. When no reliable timestamp is available it SHALL report unknown rather than fabricating activity.

#### Scenario: Activity timestamp uses metadata only
- **WHEN** a worktree has a resolvable HEAD commit and readable Git metadata timestamps
- **THEN** discovery reports the latest observed timestamp from those metadata sources without reading repository source or content files

#### Scenario: Missing activity metadata is unknown
- **WHEN** timestamps are unreadable, invalid, or absent
- **THEN** last observed activity is absent/unknown with a reason so lifecycle classification does not infer inactivity

### Requirement: Lifecycle discovery test fixtures
Project discovery tests SHALL use temporary Git repositories and worktrees to cover project-specific integration branches (including non-`main`), merged/unmerged branches, dirty/untracked/conflicted worktrees, detached HEAD, upstream/unpushed/missing-upstream cases, shallow/missing refs, `.workmux.yaml` safety, override precedence, truncation/time bounds, and no-ref-mutation assertions.

#### Scenario: Temporary lifecycle fixtures cover required cases
- **WHEN** collector/workspace discovery tests run
- **THEN** they assert each lifecycle state and unknown reason against temporary fixtures without reading real host repositories or networks

#### Scenario: No-ref-mutation fixture verifies read-only behavior
- **WHEN** discovery inspects a fixture with branches, worktrees, and upstream refs
- **THEN** the test confirms refs, index bytes, working-tree files, and repository config are unchanged and no external process was invoked
