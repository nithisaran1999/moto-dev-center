#!/usr/bin/env bash
# Isolated manual-operator CLI and read-only UI preview using temporary fixture
# repositories only. Never contacts production services, executor sockets,
# production state, real workspaces, Docker, tmux, agents, or /srv/pi. The
# loopback HTTP origin is for local preview only; production deployment remains
# HTTPS-only and disabled by default.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd -P)"
cd -- "$REPO_ROOT"

VERIFY_STARTUP=0
if [[ "${1:-}" == "--verify-startup" ]]; then
  VERIFY_STARTUP=1
elif [[ $# -gt 0 ]]; then
  echo "usage: scripts/workspace-preview.sh [--verify-startup]" >&2
  exit 2
fi

API_PORT="${MOTO_PREVIEW_API_PORT:-3100}"
WEB_PORT="${MOTO_PREVIEW_WEB_PORT:-5180}"
ROOT="$(mktemp -d "${TMPDIR:-/tmp}/moto-workspace-preview.XXXXXX")"
ROOT="$(readlink -f -- "$ROOT")"
chmod 0700 "$ROOT"
mkdir -p "$ROOT/projects/worktrees" "$ROOT/agent-status" "$ROOT/tasks" "$ROOT/run"
chmod 0700 "$ROOT/agent-status" "$ROOT/tasks"
chmod 0750 "$ROOT/run"

PROJECT="$ROOT/projects/demo"
WORKTREE_ROOT="$ROOT/projects/worktrees"
WORKTREE="$WORKTREE_ROOT/fixture-worktree"
mkdir -p "$PROJECT"
git -C "$PROJECT" init -b main >/dev/null
git -C "$PROJECT" config user.name "Fixture Owner"
git -C "$PROJECT" config user.email "fixture@example.test"
printf 'fixture repository for isolated manual CLI/UI preview\n' > "$PROJECT/README.md"
git -C "$PROJECT" add README.md
git -C "$PROJECT" commit -m "fixture initial" >/dev/null
git -C "$PROJECT" worktree add -b fixture/existing "$WORKTREE" main >/dev/null

NOW_MS="$(date +%s)000"
SESSION_ID="preview-session"
FILE_HASH="$(printf 'pi\0%s' "$SESSION_ID" | sha256sum | cut -d' ' -f1)"
cat > "$ROOT/agent-status/pi-${FILE_HASH}.json" <<JSON
{"schema_version":1,"agent_type":"pi","session_id":"${SESSION_ID}","workspace_path":"${WORKTREE}","state":"completed","status_updated_at_unix_ms":${NOW_MS},"heartbeat_unix_ms":${NOW_MS}}
JSON
chmod 0600 "$ROOT/agent-status/pi-${FILE_HASH}.json"

PIDS=()
CLEANED_UP=0
cleanup() {
  local status=$?
  if [[ "$CLEANED_UP" -eq 1 ]]; then
    return
  fi
  CLEANED_UP=1
  trap - EXIT INT TERM
  for pid in "${PIDS[@]:-}"; do
    if [[ -n "$pid" ]]; then
      kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
    fi
  done
  for _ in $(seq 1 40); do
    alive=0
    for pid in "${PIDS[@]:-}"; do
      if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        alive=1
      fi
    done
    [[ "$alive" -eq 0 ]] && break
    sleep 0.1
  done
  local marker="MOTO_PREVIEW_RUN_ID=$ROOT"
  local proc pid match_pids=()
  for proc in /proc/[0-9]*; do
    [[ -d "$proc" && -r "$proc/environ" ]] || continue
    pid="${proc#/proc/}"
    if tr '\0' '\n' 2>/dev/null < "$proc/environ" | grep -Fxq "$marker"; then
      match_pids+=("$pid")
    fi
  done
  for pid in "${match_pids[@]:-}"; do
    [[ -n "$pid" ]] && kill -TERM "$pid" 2>/dev/null || true
  done
  for _ in $(seq 1 20); do
    still=0
    for pid in "${match_pids[@]:-}"; do
      if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then still=1; fi
    done
    [[ "$still" -eq 0 ]] && break
    sleep 0.1
  done
  for pid in "${match_pids[@]:-}"; do
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
      kill -KILL "$pid" 2>/dev/null || true
    fi
  done
  for pid in "${PIDS[@]:-}"; do
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
      kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
    fi
  done
  for pid in "${PIDS[@]:-}"; do
    [[ -n "$pid" ]] && wait "$pid" 2>/dev/null || true
  done
  if [[ "${MOTO_PREVIEW_KEEP:-0}" == "1" ]]; then
    echo "Preview fixture preserved at: $ROOT" >&2
  else
    rm -rf -- "$ROOT"
  fi
  exit "$status"
}
trap cleanup EXIT INT TERM

echo "Building manual operator CLI, API, and collector binaries for preview..."
cargo build -q -p moto-dev-center-workspace-ops -p moto-dev-center-api -p moto-dev-center-collector
API_BIN="$REPO_ROOT/target/debug/moto-dev-center-api"
OPERATOR_BIN="$REPO_ROOT/target/debug/moto-workspace-operator"
COLLECTOR_BIN="$REPO_ROOT/target/debug/moto-collector"
for bin in "$API_BIN" "$OPERATOR_BIN" "$COLLECTOR_BIN"; do
  [[ -x "$bin" ]] || { echo "ERROR: missing preview binary $bin" >&2; exit 1; }
done
for tool in curl jq; do
  command -v "$tool" >/dev/null 2>&1 || { echo "ERROR: preview requires $tool" >&2; exit 1; }
done

ORIGIN="http://localhost:${WEB_PORT}"
API_BASE="http://127.0.0.1:${API_PORT}"
COLLECTOR_SOCKET="$ROOT/run/collector.sock"
PREVIEW_BRANCH="manual-preview"
TARGET="$WORKTREE_ROOT/$PREVIEW_BRANCH"

# Demonstrate the CLI preview read-only before starting services. This creates
# no branch, path, state, or permission change.
preview_json="$("$OPERATOR_BIN" preview \
  --project-path "$PROJECT" \
  --worktree-root "$WORKTREE_ROOT" \
  --base-branch main \
  --new-branch "$PREVIEW_BRANCH" \
  --json)"
jq -e '.plan != null and (.blockers | length == 0)' >/dev/null <<<"$preview_json"
FINGERPRINT="$(jq -r '.plan.fingerprint' <<<"$preview_json")"
TARGET_PLANNED="$(jq -r '.plan.worktree_path' <<<"$preview_json")"
[[ "$TARGET_PLANNED" == "$TARGET" ]]
[[ ! -e "$TARGET" ]]
if git -C "$PROJECT" show-ref --verify --quiet "refs/heads/${PREVIEW_BRANCH}"; then
  echo "ERROR: read-only CLI preview unexpectedly created a branch" >&2
  exit 1
fi

setsid env -u MOTO_COLLECTOR_SOCKET_GROUP -u MOTO_COLLECTOR_SOCKET_MODE \
  MOTO_PREVIEW_RUN_ID="$ROOT" \
  MOTO_COLLECTOR_SOCKET="$COLLECTOR_SOCKET" \
  MOTO_PROJECT_ROOTS="$ROOT/projects" \
  MOTO_AGENT_STATUS_DIR="$ROOT/agent-status" \
  MOTO_DOCKER_ENABLED=false \
  MOTO_SYSTEM_MOUNTS=/ \
  "$COLLECTOR_BIN" >"$ROOT/collector.log" 2>&1 &
PIDS+=("$!")

setsid env \
  MOTO_PREVIEW_RUN_ID="$ROOT" \
  MOTO_DEV_CENTER_HOST=127.0.0.1 \
  MOTO_DEV_CENTER_PORT="$API_PORT" \
  MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true \
  MOTO_COLLECTOR_SOCKET="$COLLECTOR_SOCKET" \
  MOTO_COLLECTOR_REFRESH_INTERVAL_SECS=1 \
  MOTO_COLLECTOR_STALE_AFTER_SECS=10 \
  MOTO_TASKS_ENABLED=true \
  MOTO_TASKS_STATE_DIR="$ROOT/tasks" \
  MOTO_TASKS_TRUSTED_ORIGIN="$ORIGIN" \
  "$API_BIN" >"$ROOT/api.log" 2>&1 &
PIDS+=("$!")

setsid bash -c 'cd "$1/web" && exec env MOTO_PREVIEW_RUN_ID="$4" MOTO_API_PROXY_TARGET="$2" bun run dev -- --host 127.0.0.1 --port "$3" --bypass-lock' _ \
  "$REPO_ROOT" "http://127.0.0.1:${API_PORT}" "$WEB_PORT" "$ROOT" >"$ROOT/web.log" 2>&1 &
PIDS+=("$!")

dump_logs() {
  for log in collector api web; do
    echo "--- $log ---" >&2
    tail -n 40 "$ROOT/$log.log" >&2 || true
  done
}

wait_ready() {
  local deadline=$((SECONDS + 90)) body lifecycle_body
  while (( SECONDS < deadline )); do
    if curl -fsS --max-time 1 "$API_BASE/api/health" >/dev/null 2>&1 \
      && curl -fsS --max-time 1 "http://localhost:${WEB_PORT}/" >/dev/null 2>&1 \
      && curl -fsS --max-time 2 "http://localhost:${WEB_PORT}/projects" >/dev/null 2>&1 \
      && curl -fsS --max-time 2 "http://localhost:${WEB_PORT}/worktrees" >/dev/null 2>&1; then
      body="$(curl -fsS --max-time 2 "$API_BASE/api/projects" 2>/dev/null || true)"
      lifecycle_body="$(curl -fsS --max-time 2 "$API_BASE/api/workspace-lifecycle" 2>/dev/null || true)"
      if jq -e --arg project "$PROJECT" --arg worktree "$WORKTREE" '
        .collector.connected == true
        and .freshness == "fresh"
        and .snapshot != null
        and .snapshot.environment == "container"
        and ([.snapshot.projects[]? | select(.path == $project)] | length) == 1
        and ([.snapshot.projects[]? | select(.path == $project) | .worktrees[]? | select(.path == $worktree)] | length) == 1
      ' >/dev/null 2>&1 <<<"$body" \
      && jq -e --arg worktree "$WORKTREE" '
        ([.worktrees[]? | select(.kind == "linked_worktree" and .worktree_path == $worktree)] | length) == 1
      ' >/dev/null 2>&1 <<<"$lifecycle_body"; then
        return 0
      fi
    fi
    sleep 0.5
  done
  return 1
}

if ! wait_ready; then
  echo "ERROR: preview did not become ready (collector projects + read-only lifecycle + web). Logs:" >&2
  dump_logs
  exit 1
fi

# Workspace mutation endpoints must not exist: the Dashboard is read-only.
ops_status="$(curl -sS --max-time 2 -o /dev/null -w '%{http_code}' "$API_BASE/api/workspace-operations/status" || true)"
if [[ "$ops_status" != "404" ]]; then
  echo "ERROR: unexpected workspace-operations status endpoint (HTTP $ops_status); Dashboard must be read-only" >&2
  exit 1
fi
cleanup_exec_code="$(curl -sS --max-time 2 -o /dev/null -w '%{http_code}' -X POST "$API_BASE/api/workspace-operations/cleanup/execute" -H "Origin: $ORIGIN" -H 'Content-Type: application/json' --data '{}' || true)"
if [[ "$cleanup_exec_code" != "404" ]]; then
  echo "ERROR: unexpected cleanup execution endpoint (HTTP $cleanup_exec_code)" >&2
  exit 1
fi

if [[ "$VERIFY_STARTUP" -eq 1 ]]; then
  create_json="$("$OPERATOR_BIN" create \
    --project-path "$PROJECT" \
    --worktree-root "$WORKTREE_ROOT" \
    --base-branch main \
    --new-branch "$PREVIEW_BRANCH" \
    --expected-fingerprint "$FINGERPRINT" \
    --confirm \
    --json)"
  jq -e --arg branch "$PREVIEW_BRANCH" '.outcome == "succeeded" and .plan.new_branch == $branch and (.blockers | length == 0)' >/dev/null <<<"$create_json"
  test -d "$TARGET"
  [[ "$(git -C "$TARGET" branch --show-current)" == "$PREVIEW_BRANCH" ]]
  test -z "$(git -C "$TARGET" status --porcelain)"

  created_visible=0
  for _ in $(seq 1 40); do
    body="$(curl -fsS --max-time 2 "$API_BASE/api/projects" 2>/dev/null || true)"
    lifecycle_body="$(curl -fsS --max-time 2 "$API_BASE/api/workspace-lifecycle" 2>/dev/null || true)"
    if jq -e --arg project "$PROJECT" --arg created "$TARGET" '
      ([.snapshot.projects[]? | select(.path == $project) | .worktrees[]? | select(.path == $created)] | length) == 1
    ' >/dev/null 2>&1 <<<"$body" \
      && jq -e --arg created "$TARGET" '
        ([.worktrees[]? | select(.kind == "linked_worktree" and .worktree_path == $created)] | length) == 1
      ' >/dev/null 2>&1 <<<"$lifecycle_body"; then
      created_visible=1
      break
    fi
    sleep 0.5
  done
  if [[ "$created_visible" -ne 1 ]]; then
    echo "ERROR: CLI-created worktree did not appear in read-only project/lifecycle feeds after collector refresh" >&2
    dump_logs
    exit 1
  fi
  echo "PREVIEW_STARTUP_VERIFICATION_OK"
  exit 0
fi

echo ""
echo "Isolated manual-operator CLI + read-only UI preview is ready."
echo "Open: ${ORIGIN}/projects and ${ORIGIN}/worktrees"
echo "Fixture project: $PROJECT"
echo "Fixture worktree root: $WORKTREE_ROOT"
echo "Fixture linked worktree: $WORKTREE"
echo "Preview state/logs: $ROOT"
echo "Collector socket: $COLLECTOR_SOCKET (connected; fixture projects/lifecycle visible)"
echo ""
echo "Read-only CLI preview succeeded; no branch/worktree was created by preview."
echo "Create manually (as this non-root owner, fixed non-force Git):"
echo "  $OPERATOR_BIN create \\"
echo "    --project-path \"$PROJECT\" \\"
echo "    --worktree-root \"$WORKTREE_ROOT\" \\"
echo "    --base-branch main \\"
echo "    --new-branch \"$PREVIEW_BRANCH\" \\"
echo "    --expected-fingerprint \"$FINGERPRINT\" \\"
echo "    --confirm"
echo ""
echo "The Dashboard remains read-only: no create/cleanup execution endpoint or control,"
echo "no browser-to-host execution, and cleanup is read-only lifecycle evidence only."
echo "Dedicated executor/account/ACL automation is deferred and not active."
echo "No production service, real repository, Docker, tmux, agent, sudo, or ACL change was used."
echo "Press Ctrl-C to stop and remove the temporary fixture."
wait
