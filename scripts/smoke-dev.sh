#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd -P)"
cd -- "$REPO_ROOT"

API_HOST="${MOTO_DEV_CENTER_HOST:-127.0.0.1}"
API_PORT="${MOTO_DEV_CENTER_PORT:-3000}"
WEB_PORT="${MOTO_DEV_CENTER_WEB_PORT:-5173}"
CHECK_HOST="$API_HOST"
if [[ "$CHECK_HOST" == "0.0.0.0" || "$CHECK_HOST" == "::" ]]; then
  CHECK_HOST="127.0.0.1"
fi
HEALTH_URL="http://${CHECK_HOST}:${API_PORT}/api/health"
WEB_URL="http://127.0.0.1:${WEB_PORT}/"
LOG_FILE="$(mktemp "${TMPDIR:-/tmp}/moto-dev-smoke.XXXXXX.log")"
TASK_STATE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/moto-dev-smoke-tasks.XXXXXX")"
chmod 0700 "$TASK_STATE_DIR"
TASKS_TRUSTED_ORIGIN="${MOTO_TASKS_TRUSTED_ORIGIN:-http://localhost:5173}"
TASKS_URL="http://${CHECK_HOST}:${API_PORT}/api/tasks"
dev_pid=""

port_in_use() {
  local port="$1"
  if command -v ss >/dev/null 2>&1; then
    ss -H -ltn "sport = :$port" 2>/dev/null | grep -q .
  else
    timeout 1 bash -c "exec 3<>/dev/tcp/127.0.0.1/$port" >/dev/null 2>&1
  fi
}

cleanup() {
  local status=$?
  trap - EXIT INT TERM
  if [[ -n "$dev_pid" ]] && kill -0 "$dev_pid" 2>/dev/null; then
    kill -TERM -- "-$dev_pid" 2>/dev/null || kill -TERM "$dev_pid" 2>/dev/null || true
    for _ in $(seq 1 50); do
      if ! kill -0 "$dev_pid" 2>/dev/null; then
        break
      fi
      sleep 0.1
    done
    if kill -0 "$dev_pid" 2>/dev/null; then
      kill -KILL -- "-$dev_pid" 2>/dev/null || kill -KILL "$dev_pid" 2>/dev/null || true
    fi
    wait "$dev_pid" 2>/dev/null || true
  fi
  rm -f -- "$LOG_FILE"
  rm -rf -- "$TASK_STATE_DIR"
  exit "$status"
}

trap cleanup EXIT
trap 'exit 130' INT TERM

for port in "$API_PORT" "$WEB_PORT"; do
  if port_in_use "$port"; then
    printf 'ERROR: port %s is already in use.\n' "$port" >&2
    printf '       Workspaces share the container network; stop the other development stack or override MOTO_DEV_CENTER_PORT / MOTO_DEV_CENTER_WEB_PORT and MOTO_API_PROXY_TARGET.\n' >&2
    exit 1
  fi
done

setsid env \
  MOTO_DEV_CENTER_HOST="$API_HOST" \
  MOTO_DEV_CENTER_PORT="$API_PORT" \
  MOTO_DEV_CENTER_WEB_PORT="$WEB_PORT" \
  MOTO_API_PROXY_TARGET="http://127.0.0.1:${API_PORT}" \
  MOTO_TASKS_ENABLED=true \
  MOTO_TASKS_STATE_DIR="$TASK_STATE_DIR" \
  MOTO_TASKS_TRUSTED_ORIGIN="$TASKS_TRUSTED_ORIGIN" \
  just dev >"$LOG_FILE" 2>&1 &
dev_pid=$!

api_ready=0
api_deadline=$((SECONDS + 60))
while (( SECONDS < api_deadline )); do
  if ! kill -0 "$dev_pid" 2>/dev/null; then
    echo "ERROR: development stack exited before the API became ready." >&2
    tail -n 80 -- "$LOG_FILE" >&2 || true
    exit 1
  fi
  response="$(curl -sS --max-time 2 -w '\n%{http_code}' "$HEALTH_URL" 2>/dev/null || true)"
  http_code="${response##*$'\n'}"
  body="${response%$'\n'*}"
  if [[ "$http_code" == "200" ]] && jq -e '.status == "ok"' >/dev/null 2>&1 <<<"$body"; then
    api_ready=1
    break
  fi
  sleep 0.5
done

if [[ "$api_ready" -ne 1 ]]; then
  echo "ERROR: API health check did not return HTTP 200 with status \"ok\" at $HEALTH_URL within 60s." >&2
  tail -n 80 -- "$LOG_FILE" >&2 || true
  exit 1
fi

web_ready=0
web_deadline=$((SECONDS + 30))
while (( SECONDS < web_deadline )); do
  if ! kill -0 "$dev_pid" 2>/dev/null; then
    echo "ERROR: development stack exited before the frontend became reachable." >&2
    tail -n 80 -- "$LOG_FILE" >&2 || true
    exit 1
  fi
  if curl -fsS --max-time 2 "$WEB_URL" >/dev/null 2>&1; then
    web_ready=1
    break
  fi
  sleep 0.5
done

if [[ "$web_ready" -ne 1 ]]; then
  echo "ERROR: frontend did not respond at $WEB_URL within 30s." >&2
  tail -n 80 -- "$LOG_FILE" >&2 || true
  exit 1
fi

tasks_response="$(curl -sS --max-time 3 -w '\n%{http_code}' "$TASKS_URL?limit=1" 2>/dev/null || true)"
tasks_code="${tasks_response##*$'\n'}"
tasks_body="${tasks_response%$'\n'*}"
if [[ "$tasks_code" != "200" ]] || ! jq -e '.items | type == "array"' >/dev/null 2>&1 <<<"$tasks_body"; then
  echo "ERROR: task API read smoke check failed (HTTP $tasks_code)." >&2
  tail -n 80 -- "$LOG_FILE" >&2 || true
  exit 1
fi
created_response="$(curl -sS --max-time 3 -w '\n%{http_code}' -X POST "$TASKS_URL" \
  -H "Origin: $TASKS_TRUSTED_ORIGIN" -H 'Content-Type: application/json' \
  --data '{"title":"Smoke test task"}' 2>/dev/null || true)"
created_code="${created_response##*$'\n'}"
created_body="${created_response%$'\n'*}"
if [[ "$created_code" != "201" ]] || ! jq -e '.title == "Smoke test task" and .revision == 1' >/dev/null 2>&1 <<<"$created_body"; then
  echo "ERROR: isolated temporary task creation smoke check failed (HTTP $created_code)." >&2
  exit 1
fi
forged_code="$(curl -sS --max-time 3 -o /dev/null -w '%{http_code}' -X POST "$TASKS_URL" \
  -H 'Content-Type: application/json' --data '{}' 2>/dev/null || true)"
if [[ "$forged_code" != "403" ]]; then
  echo "ERROR: task mutation without canonical Origin was not rejected with HTTP 403 (got $forged_code)." >&2
  exit 1
fi

printf 'Smoke test passed: %s returned HTTP 200 with status "ok", %s responded, and isolated temporary task API read/create/origin checks passed.\n' "$HEALTH_URL" "$WEB_URL"
