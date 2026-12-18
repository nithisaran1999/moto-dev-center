#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd -P)"

SHARED_DIR="${PI_SHARED_DIR:-/srv/pi}"
LOCAL_DIR="${PI_LOCAL_AGENT_DIR:-${HOME}/.pi/container-agent}"
PRINT_PATH=0

if [[ "${1:-}" == "--print-path" ]]; then
  PRINT_PATH=1
  shift
fi

if [[ "$#" -gt 0 ]]; then
  echo "ERROR: unexpected arguments: $*" >&2
  exit 2
fi

if [[ ! -d "$SHARED_DIR" ]]; then
  echo "ERROR: shared Pi configuration directory '$SHARED_DIR' is missing or not a directory." >&2
  echo "       Mount the host shared Pi configuration at /srv/pi before starting Pi." >&2
  exit 1
fi

if [[ ! -r "$SHARED_DIR" || ! -x "$SHARED_DIR" ]]; then
  echo "ERROR: shared Pi configuration directory '$SHARED_DIR' is not readable by $(id -un)." >&2
  exit 1
fi

SHARED_REAL="$(realpath -m -- "$SHARED_DIR")"
LOCAL_REAL="$(realpath -m -- "$LOCAL_DIR")"
REPO_REAL="$(realpath -m -- "$REPO_ROOT")"

if [[ "$LOCAL_REAL" == "$SHARED_REAL" || "$LOCAL_REAL" == "$SHARED_REAL"/* ]]; then
  echo "ERROR: local Pi profile '$LOCAL_DIR' resolves inside shared configuration '$SHARED_DIR'." >&2
  echo "       Refusing to write to shared Pi configuration or credentials." >&2
  exit 1
fi

if [[ "$LOCAL_REAL" == "$REPO_REAL" || "$LOCAL_REAL" == "$REPO_REAL"/* ]]; then
  echo "ERROR: local Pi profile '$LOCAL_DIR' resolves inside the tracked repository '$REPO_ROOT'." >&2
  echo "       Choose a container-local path outside the workspace." >&2
  exit 1
fi

if [[ -e "$LOCAL_DIR" && ! -d "$LOCAL_DIR" ]]; then
  echo "ERROR: local Pi profile '$LOCAL_DIR' exists but is not a directory." >&2
  exit 1
fi

if [[ ! -d "$LOCAL_DIR" ]]; then
  (
    umask 077
    mkdir -p -- "$LOCAL_DIR"
  )
  chmod 700 -- "$LOCAL_DIR"
fi

if [[ ! -w "$LOCAL_DIR" || ! -x "$LOCAL_DIR" ]]; then
  echo "ERROR: local Pi profile '$LOCAL_DIR' is not writable by $(id -un)." >&2
  exit 1
fi

# Copy missing shared entries into the writable container-local profile.
# Existing local files are preserved; the shared source is never modified.
while IFS= read -r -d '' entry; do
  name="${entry##*/}"
  dest="$LOCAL_DIR/$name"
  if [[ ! -e "$dest" && ! -L "$dest" ]]; then
    cp -a --no-clobber -- "$entry" "$LOCAL_DIR/"
  fi
done < <(find "$SHARED_DIR" -mindepth 1 -maxdepth 1 -print0)

if [[ "$PRINT_PATH" -eq 1 ]]; then
  printf '%s\n' "$LOCAL_DIR"
fi
