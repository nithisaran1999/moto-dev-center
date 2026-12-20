#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd -P)"

SHARED_DIR="${PI_SHARED_DIR:-/srv/pi}"
LOCAL_AGENT_DIR="${PI_LOCAL_AGENT_DIR:-${HOME}/.pi/container-agent}"
SESSIONS_ROOT="${PI_WORKSPACE_SESSIONS_ROOT:-${HOME}/.pi/workspaces}"
WORKSPACE_DIR="$(pwd -P)"

if [[ ! -d "$WORKSPACE_DIR" ]]; then
  echo "ERROR: workspace directory '$WORKSPACE_DIR' is unavailable." >&2
  exit 1
fi

SHARED_REAL="$(realpath -m -- "$SHARED_DIR")"
REPO_REAL="$(realpath -m -- "$REPO_ROOT")"
SESSIONS_REAL="$(realpath -m -- "$SESSIONS_ROOT")"

if [[ "$SESSIONS_REAL" == "$SHARED_REAL" || "$SESSIONS_REAL" == "$SHARED_REAL"/* ]]; then
  echo "ERROR: Pi sessions root '$SESSIONS_ROOT' resolves inside shared configuration '$SHARED_DIR'." >&2
  exit 1
fi

if [[ "$SESSIONS_REAL" == "$REPO_REAL" || "$SESSIONS_REAL" == "$REPO_REAL"/* ]]; then
  echo "ERROR: Pi sessions root '$SESSIONS_ROOT' resolves inside the tracked repository '$REPO_ROOT'." >&2
  exit 1
fi

if [[ -n "${MOTO_AI_USAGE_DIR:-}" && -n "${MOTO_AI_USAGE_GROUP:-}" ]]; then
  if ! bash "$SCRIPT_DIR/ai-usage-local-verify.sh" \
    --input-dir "${MOTO_AI_USAGE_DIR:-}" \
    --group "${MOTO_AI_USAGE_GROUP:-}" \
    --expected-uid "$(id -u)" >/dev/null; then
    echo "ERROR: refusing to start Pi because local AI usage input verification failed; check the opt-in DevContainer mount, supplementary GID, UID match, and event file permissions." >&2
    exit 1
  fi
fi

PI_SHARED_DIR="$SHARED_DIR" PI_LOCAL_AGENT_DIR="$LOCAL_AGENT_DIR" "$SCRIPT_DIR/pi-profile-init.sh"

workspace_hash="$(printf '%s' "$WORKSPACE_DIR" | sha256sum)"
workspace_key="${workspace_hash%% *}"
workspace_key="${workspace_key:0:16}"
session_dir="${SESSIONS_ROOT}/${workspace_key}/sessions"

session_real="$(realpath -m -- "$session_dir")"
if [[ "$session_real" == "$SHARED_REAL" || "$session_real" == "$SHARED_REAL"/* || "$session_real" == "$REPO_REAL" || "$session_real" == "$REPO_REAL"/* ]]; then
  echo "ERROR: workspace session directory '$session_dir' resolves into a protected location." >&2
  exit 1
fi

(
  umask 077
  mkdir -p -- "$session_dir"
)
chmod 700 -- "$SESSIONS_ROOT/${workspace_key}"
chmod 700 -- "$session_dir"

export PI_CODING_AGENT_DIR="$LOCAL_AGENT_DIR"
export PI_CODING_AGENT_SESSION_DIR="$session_dir"

exec pi "$@"
