# Design

## Context

See `proposal.md` for motivation and the capability specs for observable requirements. The current collector (`crates/collector`) is a read-only process that reads fixed local files (`/proc`, `/etc`) and serves `get_snapshot` over a Unix domain socket using protocol version 1 from `crates/core`. The API (`crates/api`) owns the collector client, an in-memory host snapshot cache with freshness/connectivity reporting, and `GET /api/collector/status`. `web/src/routes/projects/+page.svelte` currently renders a demo placeholder.

The existing collector safety boundary forbids shell execution, external program invocation, network access, Docker/tmux socket access, and repository modification. The DevContainer is used for development and tests, so collected data must carry `host` or `container` provenance. The protocol response limit is `MAX_RESPONSE_BYTES = 65_536` and the default API request timeout is 1000 ms.

## Goals / Non-Goals

**Goals:**

- Add bounded, read-only repository and linked-worktree discovery to the existing collector process without invoking `git` or a shell and without adding network access.
- Keep protocol v1 wire compatibility: existing `get_snapshot` exchanges remain valid in either deployment order.
- Reuse the existing cache/freshness model for project data and expose one read-only endpoint, `GET /api/projects`.
- Replace the Projects demo placeholder with real data and explicit states for loading, empty, unavailable, disconnected, stale, truncated, and provenance.
- Make every security bound (roots, symlink containment, depth, count, time, response size, URL sanitization) testable with temporary repositories.

**Non-Goals:**

- GitHub/GitLab API calls, authentication, cloning, fetching, or remote validation.
- Repository management, worktree creation/removal, commit/stage operations, or any write to Git metadata or the working tree.
- Persistence, background indexing, or a database for project data.
- Agent monitoring, container control, or host infrastructure/deployment changes.
- General-purpose filesystem browsing or discovery outside explicitly configured roots.

## Decisions

### Explicit roots, configurable GitLab hosts, and bounds

- Add collector configuration variables:
  - `MOTO_PROJECT_ROOTS`: path-list of absolute roots (platform path separator, `:` on Unix). Unset/empty means discovery is disabled and returns an empty list. No implicit default root is assumed. Relative paths, empty entries, and NUL bytes are rejected at startup. Syntax-valid roots that do not exist or are unreadable are skipped at runtime with a bounded warning rather than crashing collection.
  - `MOTO_GITLAB_HOSTS`: comma-separated host identifiers (`host` or `host:port`), normalized to lowercase without scheme, path, query, or userinfo. Entries with unsupported syntax are rejected at startup.
  - Optional bounded-scan overrides for tests and tuning (`MOTO_PROJECT_DISCOVERY_MAX_DEPTH`, `..._MAX_ENTRIES`, `..._MAX_PROJECTS`, `..._TIMEOUT_MS`) with conservative defaults. Defaults: depth 4, 2000 visited entries, 100 projects, and a 750 ms total discovery budget, kept below the default API request timeout.
- Rationale: explicit configuration prevents accidental full-filesystem scans and makes test roots deterministic. A path-list matches standard Unix tooling and keeps multiple roots simple. Runtime skipping of stale/unmounted roots keeps the collector usable when one configured path is temporarily unavailable, while syntax errors still fail fast.
- Alternative considered: defaulting to `/home/moto/projects`. Rejected because discovery roots must be explicit and host-specific.

### Bounded root scanning and repository/worktree identity

- Traverse each configured root with a deterministic, bounded directory walk (sorted entries for stable output). Do not follow directory symlinks. Prune `.git` internals and heavy/irrelevant directories (`node_modules`, `target`, and hidden cache directories) so scanning cannot balloon.
- A directory is a repository candidate when it contains a `.git` directory or a `.git` file. Symlinked paths and files are not followed. Resolve every candidate working-tree path and every metadata path with `canonicalize`; skip candidates whose resolved worktree or Git metadata escapes all configured roots. Skip bare repositories that have no working tree.
- Identify repositories by their canonical common Git directory. Linked worktrees created from one repository share that common directory, so discovery groups them into one project instead of counting them twice. A linked worktree is discovered from its `.git` file's `gitdir` pointer and the referenced `commondir`, not by treating its checkout as a new project. If the same repository is reached through multiple configured roots or scan paths, deduplicate by canonical common directory.
- The owning project path is the canonical main worktree path when it is inside an authorized root; otherwise the candidate is skipped (consistent with the no-external-path rule). Linked worktrees are recorded as child entries on the project.
- Scan bounds terminate traversal, record `truncated = true`, and return the partial result already collected rather than an error.
- Rationale: candidate detection plus common-directory identity is cheap and correctly handles worktrees, duplicate roots, and symlink escapes.

### Read-only Git inspection without external processes

- Use a pure-Rust, read-only Git inspection library (gitoxide/`gix`, pinned to a Rust 1.85-compatible version with only read-only repository/status/config features and no network/transport features) rather than spawning `git`. Spawning the `git` binary, even without a shell, would violate the collector's no-external-program boundary and could trigger configured filters/fsmonitor/credential processes.
- Open repositories only through read-only APIs. Never call index write, refresh, checkout, reset, or lock APIs. Configure status inspection so it does not refresh/write the index and does not execute attributes-driven filters, textconv, fsmonitor, hooks, or credential helpers. Do not load remote transports or network features.
- Inspect:
  - `HEAD` state: branch name from `HEAD` symbolic ref or detached commit; full hex HEAD commit identifier.
  - Working tree: staged, unstaged, untracked, and conflicted entry counts using read-only status/index inspection, with counts capped; `clean = no changes`, `has_conflicts = conflicted > 0`, and conflicts are never reported clean.
  - Remotes: read the read-only config snapshot, prefer `origin` and otherwise use the first configured remote in deterministic order. Extract the URL only for classification; never read refs/remote credentials or contact the remote.
- Invalid, unreadable, missing-HEAD, or transiently changing repositories fail inspection and are skipped without aborting the scan. No `git` subprocess is used in runtime code.
- Implementation must verify with tests that inspection leaves index bytes, config, refs, and working files unchanged even when filters/hooks are configured.
- Alternative considered: running `git --no-optional-locks ...` subprocesses. Rejected because it invokes an external program, relies on a host binary, and can still engage configured helpers/filters unless aggressively sandboxed.

### Remote provider classification and sanitization

- Parse both URL-style remotes (`scheme://[userinfo@]host[:port]/path`) and SCP-like remotes (`[userinfo@]host:path`). For any network remote, produce a normalized sanitized display value of `host[:port]/path` with userinfo/credentials, scheme, query string, and fragment removed. Local/file-path remotes are classified `unknown` and publish no remote URL.
- Provider classification:
  - `github` for `github.com` (case-insensitive; default ports normalized).
  - `gitlab` for `gitlab.com` and hosts matching `MOTO_GITLAB_HOSTS` (host or host:port).
  - `other` for any other valid network remote host.
  - `unknown` when there is no usable remote or the remote is local/unparseable.
- Sanitization happens in the collector before model serialization; logs omit full remote URLs. Tests assert credentials in HTTPS and SSH/SCP forms never appear in snapshots or protocol responses.

### Shared models and additive protocol extension

- Add project contracts to `crates/core`:
  - `ProjectDiscoverySnapshot { collected_at_unix_ms, environment, projects, truncated }`
  - `DiscoveredProject { name, path, branch, detached_head, head_commit, working_tree, remote, worktrees }`
  - `WorkingTreeStatus { clean, staged, unstaged, untracked, conflicted, has_conflicts }`
  - `ProjectWorktree { path, branch, detached_head, head_commit, working_tree }`
  - `RemoteInfo { provider, sanitized_url }` and `RemoteProvider { Github, Gitlab, Other, Unknown }`
  - `ProjectsStatusResponse { collector, freshness, snapshot_age_seconds, snapshot }` reusing existing `CollectorConnectivity` and `SnapshotFreshness`.
- Keep `PROTOCOL_VERSION = 1`. Add `ProtocolMethod::GetProjects` (`get_projects`). Extend the success result so it can carry either payload while serializing only the present one:
  - `get_snapshot` continues to emit `result.status = "ok"` with only `snapshot`, byte-compatible with existing schema.
  - `get_projects` emits `result.status = "ok"` with only `projects`.
  - `snapshot` and `projects` are optional/`default` with `skip_serializing_if = "Option::is_none"`, so new code decodes old snapshot responses and old code ignores new project responses it never requests.
- Keep `MAX_RESPONSE_BYTES = 65_536`. Before encoding a project response, check encoded size and trim trailing projects/worktrees while setting `truncated = true` until the response fits; an empty list with `truncated: true` is acceptable. Existing protocol error fallback remains for other oversized errors.
- Rationale: additive method and omitted fields preserve both deployment orders without a protocol version bump. Alternative considered: protocol v2 or a separate socket; rejected as unnecessary breaking change.

### API project client, cache, and endpoint

- Add `CollectorClient::fetch_projects()` using the same bounded write/read, request-id matching, version check, and response-size logic as `fetch_snapshot()`, returning `ProjectDiscoverySnapshot`.
- Add a project cache mirroring host cache semantics: connectivity (connected, last attempt/success timestamps, last error), freshness (`fresh`/`stale`/`unavailable` from age vs configured stale threshold), snapshot age, and last successful snapshot retained across failures. Reuse the existing collector socket/refresh interval/request timeout/stale threshold configuration; no new API environment variables are required.
- Keep the existing host refresh task and cache behavior unchanged. Run project refresh on its own task using the same refresh cadence so project failures (including an older collector returning `unsupported_method`) do not delay or break host snapshot refresh.
- Router state becomes a struct holding both caches. Keep `app_with_collector(cache)` compatible for existing tests by pairing it with an empty project cache, and add a constructor for tests that injects both caches. `GET /api/projects` always returns HTTP 200 with `ProjectsStatusResponse`, matching `/api/collector/status` behavior for unavailable/disconnected data.
- Log the project refresh result with counts/truncation/provenance and error messages, never remote URLs or credentials.

### Frontend Projects page

- Add `web/src/lib/projects.svelte.ts` (Svelte 5 runes) that calls `${apiBaseUrl()}/api/projects` with a request timeout and abort, exposing loading, last response, last error, and refresh/retry. Load on mount, poll at the existing dashboard cadence or allow manual retry, and never synthesize project data.
- Page states:
  - Initial load: loading indicator, no empty claim.
  - API request failure or `freshness: unavailable` with no snapshot: unavailable state with error and retry action.
  - Fresh snapshot with zero projects: empty state explaining that no repositories were found in configured project roots.
  - Snapshot with data: project list/cards; if `collector.connected === false` show disconnected indicator while retaining cached data; if `freshness === "stale"` show stale badge and snapshot age; if `truncated` show truncation notice.
- Each project shows name, path, branch or detached-HEAD label, short HEAD commit (full value available), clean/dirty/conflicted status, provider badge, sanitized URL when present, and nested linked worktrees. Linked worktrees are never rendered as separate projects.
- Always show collection timestamp and provenance badge: `host` or `container`. Container data uses a distinct container label/warning and is never presented as host data.
- Remove all demo metrics/lists/demo badges from the Projects page only; other placeholder pages remain unchanged.

### Testing strategy

- Core unit tests cover model round-trips, enum serialization, and old/new protocol JSON compatibility for both method payloads.
- Collector unit tests cover config parsing/validation, URL sanitization/provider classification, bound enforcement, symlink escape rejection, worktree/duplicate deduplication, and response-size truncation.
- Collector fixture tests create temporary directories and Git fixtures without touching host repositories and without invoking a shell. A test-support fixture builder initializes repositories, refs, index entries (including conflict stages), dirty/untracked files, detached HEAD, and linked worktrees (using the same read-only library's test/fixture APIs or minimal fixture writers compiled only for tests). They assert clean, dirty, detached, conflicted, invalid, multiple-root, duplicate, worktree, and truncation cases, plus unchanged index/repo bytes after inspection.
- Collector socket integration tests exercise `get_projects` and `get_snapshot` on a real temporary Unix socket and keep existing failure-mode coverage.
- API tests use fake collector Unix sockets serving project payloads, malformed/oversized/timeout responses, and `unsupported_method`, plus time-controlled cache tests for fresh/stale/disconnected/unavailable states and endpoint contract tests using in-process `oneshot` requests.
- Frontend verification uses `svelte-check`, ESLint/Prettier, production build, and a development smoke check that `/api/projects` returns HTTP 200 and the Projects page renders loading/empty/unavailable states without demo content.

## Risks / Trade-offs

- **Pure-Rust Git library size and MSRV** → pin a Rust 1.85-compatible `gix` release, enable only required read-only/status/config features, and verify `just check`/`just build`; avoid network/transport features.
- **Status inspection correctness across index versions/submodules** → rely on the library's read-only status/index parsing with bounded summaries, handle unsupported cases by skipping the repository, and cover conflicted/dirty/detached fixtures in tests.
- **Discovery time versus API request timeout** → default discovery budget is below the default 1000 ms API request timeout, scanning is bounded, and overflow yields a valid truncated response; timeouts are configurable.
- **Response limit with many projects** → deterministic trimming to `MAX_RESPONSE_BYTES` with `truncated: true`; no silent oversized responses.
- **TOCTOU or concurrent repository changes** → failures during inspection skip the repository for that snapshot; collector never locks or writes to stabilize results.
- **Symlink or Git metadata pointer escapes** → canonicalize and require worktree and Git metadata paths under configured roots before reading; skip otherwise.
- **Container data mistaken for host data** → provenance is carried in the snapshot model, preserved by API caching, and rendered as an explicit host/container badge; tests use container provenance for fixture runs.
- **Deployment compatibility during rollout** → additive protocol method and optional payload fields allow either component to be upgraded first; old collector yields `unsupported_method` and an unavailable projects view while host status keeps working.

## Migration Plan

Additive change with no data or schema migration. Implementation order: core models/protocol, collector configuration and discovery, API client/cache/endpoint, frontend Projects page, documentation and verification. Rollout is safe in either order: an old API ignores the new collector method while continuing to use `get_snapshot`; a new API against an old collector reports projects unavailable with the protocol error while host status continues. Rollback removes the project discovery modules, route, page store/UI, and configuration; no repository or host state is modified by the feature, and existing snapshot behavior remains intact.
