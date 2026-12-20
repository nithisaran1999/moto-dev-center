#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd -P)"
WORKSPACE_DIR="$(pwd -P)"
SHARED_DIR="${PI_SHARED_DIR:-/srv/pi}"
errors=0

ok() {
  printf 'OK: %s\n' "$*"
}

fail() {
  printf 'ERROR: %s\n' "$*" >&2
  errors=$((errors + 1))
}

check_dir() {
  local label="$1"
  local path="$2"
  if [[ ! -d "$path" ]]; then
    fail "$label is missing or not a directory: $path"
    return 1
  fi
  if [[ ! -r "$path" || ! -w "$path" || ! -x "$path" ]]; then
    fail "$label is not readable, writable, and searchable by $(id -un): $path"
    return 1
  fi
  ok "$label: $path"
  return 0
}

resolve_git_path() {
  local raw="$1"
  if [[ "$raw" == /* ]]; then
    realpath -m -- "$raw"
  else
    realpath -m -- "$WORKSPACE_DIR/$raw"
  fi
}

if ! git -C "$WORKSPACE_DIR" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  fail "not inside a Git worktree: $WORKSPACE_DIR"
  printf 'Workspace verification failed with %d error(s).\n' "$errors" >&2
  exit 1
fi

workspace_root="$(git -C "$WORKSPACE_DIR" rev-parse --show-toplevel 2>/dev/null)" || {
  fail "unable to resolve Git top-level directory from $WORKSPACE_DIR"
  printf 'Workspace verification failed with %d error(s).\n' "$errors" >&2
  exit 1
}
workspace_root="$(realpath -m -- "$workspace_root")"
ok "Workspace path: $workspace_root"

if [[ "$workspace_root" != "$WORKSPACE_DIR" ]]; then
  fail "run workspace verification from the workspace root; current directory is $WORKSPACE_DIR"
fi

if git_dir_raw="$(git -C "$workspace_root" rev-parse --git-dir 2>/dev/null)"; then
  git_dir="$(resolve_git_path "$git_dir_raw")"
else
  fail "unable to resolve Git directory from $workspace_root"
  git_dir=""
fi

if common_dir_raw="$(git -C "$workspace_root" rev-parse --git-common-dir 2>/dev/null)"; then
  common_dir="$(resolve_git_path "$common_dir_raw")"
else
  fail "unable to resolve Git common directory from $workspace_root"
  common_dir=""
fi

if [[ -n "$git_dir" ]]; then
  if [[ -d "$git_dir" && -r "$git_dir" && -w "$git_dir" && -x "$git_dir" ]]; then
    ok "Git directory: $git_dir"
  else
    fail "Git directory is not accessible: $git_dir"
  fi
fi

if [[ -n "$common_dir" ]]; then
  if [[ -d "$common_dir" && -r "$common_dir" && -w "$common_dir" && -x "$common_dir" ]]; then
    ok "Git common directory: $common_dir"
  else
    fail "Git common directory is not accessible: $common_dir"
  fi
fi

if ! git -C "$workspace_root" status --porcelain >/dev/null 2>&1; then
  fail "git status failed in $workspace_root"
else
  ok "git status succeeds in workspace"
fi

if ! git -C "$workspace_root" worktree list --porcelain >/dev/null 2>&1; then
  fail "git worktree list failed in $workspace_root"
else
  ok "git worktree metadata is readable"
fi

main_root=""
if [[ -n "$common_dir" ]]; then
  if [[ "$(basename -- "$common_dir")" != ".git" ]]; then
    fail "unexpected Git common directory layout: $common_dir"
  else
    main_root="$(dirname -- "$common_dir")"
    if [[ -d "$main_root" ]] && git -C "$main_root" rev-parse --show-toplevel >/dev/null 2>&1; then
      main_root="$(git -C "$main_root" rev-parse --show-toplevel)"
      main_root="$(realpath -m -- "$main_root")"
    else
      fail "main repository root is not accessible: $main_root"
    fi
  fi
fi

if [[ -n "$main_root" ]]; then
  check_dir "Main repository" "$main_root" || true
  check_dir "Current workspace" "$workspace_root" || true

  sibling_root="$(realpath -m -- "$(dirname -- "$main_root")/moto-dev-center-worktrees")"
  check_dir "Sibling worktree root" "$sibling_root" || true

  if [[ "$workspace_root" == "$main_root" ]]; then
    ok "Workspace mode: main repository"
  elif [[ "$workspace_root" == "$sibling_root"/* ]]; then
    ok "Workspace mode: linked worktree under sibling root"
  else
    fail "workspace $workspace_root is neither the main repository nor under $sibling_root"
  fi
fi

if [[ ! -d "$SHARED_DIR" ]]; then
  fail "shared Pi configuration directory is missing: $SHARED_DIR"
elif [[ ! -r "$SHARED_DIR" || ! -x "$SHARED_DIR" ]]; then
  fail "shared Pi configuration directory is not readable by $(id -un): $SHARED_DIR"
elif [[ -w "$SHARED_DIR" ]]; then
  fail "shared Pi configuration directory is writable inside the container; expected a read-only mount: $SHARED_DIR"
else
  ok "Shared Pi configuration (read-only): $SHARED_DIR"
fi

for assets_dir in "$workspace_root/.agents/skills" "$workspace_root/.pi/prompts"; do
  if [[ ! -d "$assets_dir" || ! -r "$assets_dir" || ! -x "$assets_dir" ]]; then
    fail "project Pi/OpenSpec assets are not readable: $assets_dir"
  elif ! find "$assets_dir" -mindepth 1 -maxdepth 1 -print -quit | grep -q .; then
    fail "project Pi/OpenSpec assets directory is empty: $assets_dir"
  else
    ok "Project assets: $assets_dir"
  fi
done

if [[ -z "${SSH_AUTH_SOCK:-}" ]]; then
  fail "SSH_AUTH_SOCK is not set; forwarded SSH agent is unavailable"
elif [[ ! -S "$SSH_AUTH_SOCK" ]]; then
  fail "SSH_AUTH_SOCK is not an accessible socket: $SSH_AUTH_SOCK"
elif ! command -v ssh-add >/dev/null 2>&1; then
  fail "ssh-add is unavailable; cannot verify forwarded SSH agent identities"
elif ! ssh-add -L >/dev/null 2>&1; then
  fail "forwarded SSH agent at $SSH_AUTH_SOCK has no accessible identities"
else
  ok "Forwarded SSH agent: $SSH_AUTH_SOCK"
fi

for forbidden_socket in /var/run/docker.sock /run/docker.sock; do
  if [[ -S "$forbidden_socket" ]]; then
    fail "forbidden Docker socket is present inside the container: $forbidden_socket"
  fi
done

if [[ -n "${MOTO_AI_USAGE_DIR:-}" && -n "${MOTO_AI_USAGE_GROUP:-}" ]]; then
  if bash "$SCRIPT_DIR/ai-usage-local-verify.sh" \
    --input-dir "${MOTO_AI_USAGE_DIR:-}" \
    --group "${MOTO_AI_USAGE_GROUP:-}" \
    --expected-uid "$(id -u)" >/dev/null; then
    ok "Local AI usage input verified (effective UID/groups and sanitized event permissions): ${MOTO_AI_USAGE_DIR:-}"
  else
    fail "Local AI usage input verification failed for ${MOTO_AI_USAGE_DIR:-unset}"
  fi
fi

if [[ "$errors" -ne 0 ]]; then
  printf 'Workspace verification failed with %d error(s); no automatic repair was attempted.\n' "$errors" >&2
  exit 1
fi

printf 'Workspace verification passed; host/container absolute path parity must match the host path above.\n'
