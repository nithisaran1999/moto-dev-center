#!/usr/bin/env bash
set -euo pipefail

TARGET_DIR="${1:-$PWD}"
errors=0

ok() {
  printf 'OK: %s\n' "$*"
}

fail() {
  printf 'ERROR: %s\n' "$*" >&2
  errors=$((errors + 1))
}

if [[ ! -d "$TARGET_DIR" ]]; then
  printf 'ERROR: target directory does not exist: %s\n' "$TARGET_DIR" >&2
  exit 1
fi

target_real="$(cd -- "$TARGET_DIR" && pwd -P)"

if ! git -C "$target_real" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  printf 'ERROR: not inside a Git worktree: %s\n' "$target_real" >&2
  exit 1
fi

workspace_root="$(git -C "$target_real" rev-parse --show-toplevel 2>/dev/null)" || {
  printf 'ERROR: unable to resolve Git worktree top-level from %s\n' "$target_real" >&2
  exit 1
}
workspace_root="$(realpath -m -- "$workspace_root")"
ok "Workspace: $workspace_root"

resolve_git_path() {
  local raw="$1"
  if [[ "$raw" == /* ]]; then
    realpath -m -- "$raw"
  else
    realpath -m -- "$workspace_root/$raw"
  fi
}

git_dir_raw="$(git -C "$workspace_root" rev-parse --git-dir 2>/dev/null)" || {
  printf 'ERROR: unable to resolve Git directory from %s\n' "$workspace_root" >&2
  exit 1
}
common_dir_raw="$(git -C "$workspace_root" rev-parse --git-common-dir 2>/dev/null)" || {
  printf 'ERROR: unable to resolve Git common directory from %s\n' "$workspace_root" >&2
  exit 1
}

git_dir="$(resolve_git_path "$git_dir_raw")"
common_dir="$(resolve_git_path "$common_dir_raw")"

if [[ ! -d "$git_dir" || ! -r "$git_dir" || ! -x "$git_dir" ]]; then
  fail "Git directory is not accessible: $git_dir"
else
  ok "Git directory: $git_dir"
fi

if [[ ! -d "$common_dir" || ! -r "$common_dir" || ! -x "$common_dir" ]]; then
  fail "Git common directory is not accessible: $common_dir"
else
  ok "Git common directory: $common_dir"
fi

if [[ "$git_dir" == "$common_dir" ]]; then
  ok "Worktree mode: main repository"
else
  ok "Worktree mode: linked worktree"
fi

if ! git -C "$workspace_root" rev-parse --verify HEAD >/dev/null 2>&1; then
  fail "Git HEAD cannot be resolved in $workspace_root"
else
  ok "Git HEAD resolves in workspace"
fi

if ! status_output="$(git -C "$workspace_root" status --porcelain 2>/dev/null)"; then
  fail "git status failed in $workspace_root"
else
  ok "git status succeeds in workspace"
fi

if ! worktree_list="$(git -C "$workspace_root" worktree list --porcelain 2>/dev/null)"; then
  fail "git worktree list failed in $workspace_root"
else
  found=0
  while IFS= read -r line; do
    if [[ "$line" == "worktree "* ]]; then
      listed_path="${line#worktree }"
      listed_real="$(realpath -m -- "$listed_path")"
      if [[ "$listed_real" == "$workspace_root" ]]; then
        found=1
        break
      fi
    fi
  done <<<"$worktree_list"
  if [[ "$found" -eq 0 ]]; then
    fail "current workspace is not listed by git worktree list: $workspace_root"
  else
    ok "git worktree list includes current workspace"
  fi
fi

if [[ "$errors" -ne 0 ]]; then
  printf 'Worktree validation failed with %d error(s); no automatic repair or cleanup was attempted.\n' "$errors" >&2
  exit 1
fi

printf 'Worktree validation passed for %s.\n' "$workspace_root"
