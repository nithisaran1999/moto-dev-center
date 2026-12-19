#!/usr/bin/env bash
set -euo pipefail

COLLECTOR_USER="${MOTO_SERVICE_USER_COLLECTOR:-moto-dev-center-collector}"
BRIDGE_GROUP="${MOTO_AGENT_GROUP:-moto-dev-center-agent-status}"
HUMAN_USER="${MOTO_HUMAN_USER:-${SUDO_USER:-$(id -un)}}"
BRIDGE_DIR=""
ROOTS=()
DENIED_PATHS=()
CONFIRM=0
ACCEPT_EFFECTIVE_READ_RISK=0

usage() {
  cat <<'USAGE'
usage: access-manage.sh <plan|verify|apply|plan-revoke|revoke> [options]
  --root DIR              explicit project/worktree root (repeatable)
  --bridge DIR            explicit restricted Pi status bridge directory
  --collector-user USER   collector service account
  --bridge-group GROUP    restricted Pi bridge group
  --human-user USER       owner of the Pi bridge directory
  --denied PATH           sensitive path that must stay denied (repeatable)
  --confirm               required for apply/revoke
  --accept-effective-read-risk
                          explicitly accept effective read access (not isolation)

The helper never grants ACLs on home or ancestor directories and never sets
default ACLs. It attempts metadata-only repository ACLs, but POSIX ACLs do not
override existing group/other read permissions: readable files inside
accessible directories may still be readable by the collector. Verification
checks effective read access and does not claim metadata-only isolation unless
it passes.
USAGE
}

ACTION="${1:-}"
[[ -n "$ACTION" ]] || { usage >&2; exit 2; }
shift || true

while [[ $# -gt 0 ]]; do
  case "$1" in
    --root) ROOTS+=("$2"); shift 2 ;;
    --bridge) BRIDGE_DIR="$2"; shift 2 ;;
    --collector-user) COLLECTOR_USER="$2"; shift 2 ;;
    --bridge-group) BRIDGE_GROUP="$2"; shift 2 ;;
    --human-user) HUMAN_USER="$2"; shift 2 ;;
    --denied) DENIED_PATHS+=("$2"); shift 2 ;;
    --confirm) CONFIRM=1; shift ;;
    --accept-effective-read-risk) ACCEPT_EFFECTIVE_READ_RISK=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ ${#DENIED_PATHS[@]} -eq 0 ]]; then
  human_home="$(getent passwd "$HUMAN_USER" 2>/dev/null | cut -d: -f6 || true)"
  [[ -n "$human_home" ]] && DENIED_PATHS+=("$human_home/.ssh" "$human_home/.pi" "$human_home/.gnupg")
  DENIED_PATHS+=("/srv/pi")
fi

fail() { echo "ERROR: $*" >&2; exit 1; }

path_has_symlink_component() {
  local path="$1" current="" part
  local parts=()
  local IFS='/'
  read -r -a parts <<<"${path#/}"
  for part in "${parts[@]}"; do
    [[ -z "$part" ]] && continue
    current="${current}/${part}"
    if [[ -L "$current" ]]; then
      return 0
    fi
  done
  return 1
}

validate_root_path() {
  local raw="$1"
  [[ "$raw" == /* ]] || fail "root must be absolute: $raw"
  [[ "$raw" != *$'\n'* ]] || fail "root contains invalid control characters"
  [[ -d "$raw" ]] || fail "root does not exist as a directory: $raw"
  if path_has_symlink_component "$raw"; then
    fail "root path must not contain symlink components: $raw"
  fi
  local canonical
  canonical="$(readlink -f -- "$raw")"
  [[ "$canonical" != "/" ]] || fail "refusing broad root /"
  [[ "$canonical" != "/home" ]] || fail "refusing broad root /home"
  [[ "$canonical" != "/root" ]] || fail "refusing broad root /root"
  local human_home
  human_home="$(getent passwd "$HUMAN_USER" 2>/dev/null | cut -d: -f6 || true)"
  if [[ -n "$human_home" && "$canonical" == "$human_home" ]]; then
    fail "refusing broad home root: $raw"
  fi
  printf '%s\n' "$canonical"
}

resolve_gid() {
  local group="$1"
  local gid
  gid="$(getent group "$group" 2>/dev/null | cut -d: -f3 || true)"
  [[ -n "$gid" ]] || fail "bridge group does not exist: $group"
  printf '%s\n' "$gid"
}

validate_bridge_dir() {
  local raw="$1"
  [[ "$raw" == /* ]] || fail "bridge must be absolute: $raw"
  [[ "$raw" != *$'\n'* ]] || fail "bridge contains invalid control characters"
  [[ "$raw" != "/" ]] || fail "refusing root as bridge"
  if path_has_symlink_component "$raw"; then
    fail "bridge path must not contain symlink components: $raw"
  fi
  [[ -d "$raw" ]] || fail "bridge directory does not exist: $raw"
}

# Metadata files that may receive file-content read access. Everything else in
# a working tree remains unreadable (directories are only listable/traversable).
metadata_read_allowed() {
  local rel="$1"
  [[ "$rel" == ".git" ]] && return 0
  [[ "$rel" == *"/.git" ]] && return 0
  [[ "$rel" == *"/.git/"* || "$rel" == ".git/"* ]] && return 0
  [[ "$rel" == openspec/changes/*/tasks.md || "$rel" == */openspec/changes/*/tasks.md ]] && return 0
  return 1
}

ancestor_lacks_other_execute() {
  local ancestor="$1" mode
  mode="$(stat -c '%a' -- "$ancestor" 2>/dev/null || echo 0)"
  [[ $(( 8#$mode & 8#001 )) -eq 0 ]]
}

print_root_grants() {
  local canonical="$1" collector="$2"
  local ancestor
  ancestor="$(dirname -- "$canonical")"
  while [[ "$ancestor" != "/" && "$ancestor" != "." ]]; do
    if ancestor_lacks_other_execute "$ancestor"; then
      printf '# ancestor %q lacks other-execute; do NOT grant home/ancestor ACLs; use systemd BindReadOnlyPaths (deploy-production.sh configure)\n' "$ancestor"
    fi
    ancestor="$(dirname -- "$ancestor")"
  done
  printf '# remove any legacy collector ACLs before re-granting restricted access\n'
  printf 'find %q -type f -exec setfacl -x u:%s -- {} +\n' "$canonical" "$collector"
  printf 'find %q -type d -exec setfacl -x u:%s -- {} +\n' "$canonical" "$collector"
  printf '# remove legacy default ACL entries (never grant default ACLs)\n'
  printf 'find %q -type d -exec sh -c '\''for d do getfacl -d -p -- "$d" 2>/dev/null | grep -q "^user:%s:" && setfacl -d -x u:%s -- "$d"; done'\'' sh {} +\n' "$canonical" "$collector" "$collector"
  printf '# working-tree directories: list/traverse only (no file-content read)\n'
  printf 'find %q -type d \\( -name node_modules -o -name target -o -name .git -o -name '\''.*'\'' \\) -prune -o -type d -exec setfacl -m u:%s:r-x -- {} +\n' "$canonical" "$collector"
  printf '# Git metadata directories: read/traverse only inside .git\n'
  printf 'find %q -type d \\( -name node_modules -o -name target \\) -prune -o -type d -name .git -print0 | while IFS= read -r -d "" g; do find "$g" -type d -exec setfacl -m u:%s:r-x -- {} +; find "$g" -type f -exec setfacl -m u:%s:r-- -- {} +; done\n' "$canonical" "$collector" "$collector"
  printf '# linked-worktree .git pointer files and OpenSpec tasks.md metadata only\n'
  printf 'find %q -type d \\( -name node_modules -o -name target -o -name .git \\) -prune -o -type f -name .git -exec setfacl -m u:%s:r-- -- {} +\n' "$canonical" "$collector"
  printf 'find %q -type d \\( -name node_modules -o -name target -o -name .git \\) -prune -o -type f -path '\''*/openspec/changes/*/tasks.md'\'' -exec setfacl -m u:%s:r-- -- {} +\n' "$canonical" "$collector"
}

remove_legacy_root_acls() {
  local canonical="$1" path acl dacl
  while IFS= read -r -d '' path; do
    if ! acl="$(getfacl -p -- "$path" 2>/dev/null)"; then
      fail "cannot inspect ACL for ${path}"
    fi
    if grep -Eq "^user:${COLLECTOR_USER}:" <<<"$acl"; then
      setfacl -x "u:${COLLECTOR_USER}" -- "$path"
    fi
    if [[ -d "$path" ]]; then
      if ! dacl="$(getfacl -d -p -- "$path" 2>/dev/null)"; then
        fail "cannot inspect default ACL for ${path}"
      fi
      if grep -Eq "^default:user:${COLLECTOR_USER}:" <<<"$dacl"; then
        setfacl -d -x "u:${COLLECTOR_USER}" -- "$path"
      fi
    fi
  done < <(find "$canonical" -type f -print0; find "$canonical" -type d -print0)
}

apply_root_grants() {
  local canonical="$1"
  remove_legacy_root_acls "$canonical"
  setfacl -m "u:${COLLECTOR_USER}:r-x" -- "$canonical"

  while IFS= read -r -d '' dir; do
    setfacl -m "u:${COLLECTOR_USER}:r-x" -- "$dir"
  done < <(find "$canonical" -type d \( -name node_modules -o -name target -o -name .git -o -name '.*' \) -prune -o -type d -print0)

  while IFS= read -r -d '' gitdir; do
    find "$gitdir" -type d -exec setfacl -m "u:${COLLECTOR_USER}:r-x" -- {} +
    find "$gitdir" -type f -exec setfacl -m "u:${COLLECTOR_USER}:r--" -- {} +
  done < <(find "$canonical" -type d \( -name node_modules -o -name target \) -prune -o -type d -name .git -print0)

  while IFS= read -r -d '' marker; do
    setfacl -m "u:${COLLECTOR_USER}:r--" -- "$marker"
  done < <(find "$canonical" -type d \( -name node_modules -o -name target -o -name .git \) -prune -o -type f -name .git -print0)

  while IFS= read -r -d '' tasks; do
    setfacl -m "u:${COLLECTOR_USER}:r--" -- "$tasks"
  done < <(find "$canonical" -type d \( -name node_modules -o -name target -o -name .git \) -prune -o -type f -path '*/openspec/changes/*/tasks.md' -print0)
}

print_bridge_grants() {
  if [[ -e "$BRIDGE_DIR" ]]; then
    printf 'chgrp %q -- %q\n' "$BRIDGE_GROUP" "$BRIDGE_DIR"
    printf 'chmod 0750 -- %q\n' "$BRIDGE_DIR"
  else
    printf 'install -d -m 0750 -o %q -g %q -- %q\n' "$HUMAN_USER" "$BRIDGE_GROUP" "$BRIDGE_DIR"
  fi
  printf 'find %q -maxdepth 1 -type f -name '\''*.json'\'' -exec chgrp %q {} + -exec chmod 0640 {} +\n' "$BRIDGE_DIR" "$BRIDGE_GROUP"
  printf 'usermod -aG %q %q\n' "$BRIDGE_GROUP" "$COLLECTOR_USER"
  printf 'usermod -aG %q %q\n' "$BRIDGE_GROUP" "$HUMAN_USER"
  printf '# records/ownership are preserved; rollback: access-manage.sh plan-revoke\n'
}

print_plan() {
  local root canonical
  if [[ ${#ROOTS[@]} -gt 0 ]]; then
    command -v setfacl >/dev/null 2>&1 || echo "# prerequisite: install ACL tools manually (setfacl/getfacl)"
  fi
  for root in "${ROOTS[@]}"; do
    canonical="$(validate_root_path "$root")"
    print_root_grants "$canonical" "$COLLECTOR_USER"
  done
  if [[ -n "$BRIDGE_DIR" ]]; then
    resolve_gid "$BRIDGE_GROUP" >/dev/null
    if [[ -e "$BRIDGE_DIR" ]]; then
      validate_bridge_dir "$BRIDGE_DIR"
    else
      local parent
      parent="$(dirname -- "$BRIDGE_DIR")"
      [[ -d "$parent" && ! -L "$parent" ]] || fail "bridge parent directory must already exist and not be a symlink: $parent"
    fi
    print_bridge_grants
  fi
}

print_revoke_plan() {
  local root canonical ancestor
  for root in "${ROOTS[@]}"; do
    canonical="$(validate_root_path "$root")"
    printf 'find %q -type f -exec setfacl -x u:%s -- {} +\n' "$canonical" "$COLLECTOR_USER"
    printf 'find %q -type d -exec setfacl -x u:%s -- {} +\n' "$canonical" "$COLLECTOR_USER"
    printf 'find %q -type d -exec sh -c '\''for d do getfacl -d -p -- "$d" 2>/dev/null | grep -q "^user:%s:" && setfacl -d -x u:%s -- "$d"; done'\'' sh {} +\n' "$canonical" "$COLLECTOR_USER" "$COLLECTOR_USER"
    ancestor="$(dirname -- "$canonical")"
    while [[ "$ancestor" != "/" && "$ancestor" != "." ]]; do
      printf 'setfacl -x u:%s -- %q\n' "$COLLECTOR_USER" "$ancestor"
      ancestor="$(dirname -- "$ancestor")"
    done
  done
  if [[ -n "$BRIDGE_DIR" ]]; then
    printf 'usermod -rG %q %q\n' "$BRIDGE_GROUP" "$COLLECTOR_USER"
    printf '# manual optional rollback after disabling Pi bridge config: usermod -rG %s %s\n' "$BRIDGE_GROUP" "$HUMAN_USER"
    printf '# bridge directory/records are preserved; restore any pre-change owner/mode manually if needed\n'
  fi
}

apply_plan() {
  [[ "$(id -u)" -eq 0 ]] || fail "apply requires root (manual approval)"
  [[ "$CONFIRM" -eq 1 ]] || fail "apply requires --confirm after reviewing plan"
  local root canonical bridge_gid
  if [[ ${#ROOTS[@]} -gt 0 ]]; then
    command -v setfacl >/dev/null 2>&1 || fail "setfacl is required (manual host prerequisite)"
    command -v getfacl >/dev/null 2>&1 || fail "getfacl is required (manual host prerequisite)"
  fi
  for root in "${ROOTS[@]}"; do
    canonical="$(validate_root_path "$root")"
    apply_root_grants "$canonical"
  done
  if [[ -n "$BRIDGE_DIR" ]]; then
    bridge_gid="$(resolve_gid "$BRIDGE_GROUP")"
    if [[ ! -e "$BRIDGE_DIR" ]]; then
      local parent
      parent="$(dirname -- "$BRIDGE_DIR")"
      [[ -d "$parent" && ! -L "$parent" ]] || fail "bridge parent directory must already exist and not be a symlink: $parent"
      install -d -m 0750 -o "$HUMAN_USER" -g "$BRIDGE_GROUP" -- "$BRIDGE_DIR"
    else
      validate_bridge_dir "$BRIDGE_DIR"
      chgrp "$BRIDGE_GROUP" -- "$BRIDGE_DIR"
      chmod 0750 -- "$BRIDGE_DIR"
    fi
    find "$BRIDGE_DIR" -maxdepth 1 -type f -name '*.json' -exec chgrp "$BRIDGE_GROUP" {} + -exec chmod 0640 {} +
    usermod -aG "$BRIDGE_GROUP" "$COLLECTOR_USER"
    usermod -aG "$BRIDGE_GROUP" "$HUMAN_USER"
    printf 'configured bridge %s with restricted gid %s\n' "$BRIDGE_DIR" "$bridge_gid"
  fi
}

revoke_plan() {
  [[ "$(id -u)" -eq 0 ]] || fail "revoke requires root (manual approval)"
  [[ "$CONFIRM" -eq 1 ]] || fail "revoke requires --confirm after reviewing plan"
  local root canonical ancestor
  if [[ ${#ROOTS[@]} -gt 0 ]]; then
    command -v setfacl >/dev/null 2>&1 || fail "setfacl is required (manual host prerequisite)"
    command -v getfacl >/dev/null 2>&1 || fail "getfacl is required (manual host prerequisite)"
  fi
  for root in "${ROOTS[@]}"; do
    canonical="$(validate_root_path "$root")"
    remove_legacy_root_acls "$canonical"
    ancestor="$(dirname -- "$canonical")"
    while [[ "$ancestor" != "/" && "$ancestor" != "." ]]; do
      if getfacl -p -- "$ancestor" 2>/dev/null | grep -Eq "^user:${COLLECTOR_USER}:"; then
        setfacl -x "u:${COLLECTOR_USER}" -- "$ancestor"
      fi
      ancestor="$(dirname -- "$ancestor")"
    done
  done
  if [[ -n "$BRIDGE_DIR" ]]; then
    usermod -rG "$BRIDGE_GROUP" "$COLLECTOR_USER"
  fi
  printf 'collector access revoked; bridge records and directory were preserved\n'
}

verify_acl_grant_for_root() {
  local canonical="$1"
  if ! command -v getfacl >/dev/null 2>&1; then
    echo "getfacl unavailable; install ACL tools manually to verify ${canonical}" >&2
    return 1
  fi
  local acl path rel
  local COLLECTOR_GROUPS=""
  COLLECTOR_GROUPS="$(id -G "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | paste -sd' ' - || true)"
  acl="$(getfacl -p -- "$canonical" 2>/dev/null || true)"
  if ! grep -Eq "^user:${COLLECTOR_USER}:r-x([[:space:]]|$)" <<<"$acl"; then
    echo "missing metadata-only r-x ACL for ${COLLECTOR_USER} on root directory ${canonical}" >&2
    return 1
  fi
  if grep -Eq "^user:${COLLECTOR_USER}:.*w" <<<"$acl"; then
    echo "collector has write ACL on ${canonical}" >&2
    return 1
  fi

  local failures=0
  while IFS= read -r -d '' path; do
    rel="${path#"$canonical"/}"
    if [[ -d "$path" ]]; then
      acl="$(getfacl -p -- "$path" 2>/dev/null || true)"
      if grep -Eq "^user:${COLLECTOR_USER}:.*w" <<<"$acl"; then
        echo "collector has write ACL on ${path}" >&2
        failures=$((failures + 1))
      fi
      local dacl
      dacl="$(getfacl -d -p -- "$path" 2>/dev/null || true)"
      if grep -Eq "^default:user:${COLLECTOR_USER}:" <<<"$dacl"; then
        echo "default ACL grants collector access on ${path}" >&2
        failures=$((failures + 1))
      fi
    elif [[ -f "$path" ]]; then
      acl="$(getfacl -p -- "$path" 2>/dev/null || true)"
      if grep -Eq "^user:${COLLECTOR_USER}:.*w" <<<"$acl"; then
        echo "collector has write ACL on ${path}" >&2
        failures=$((failures + 1))
      fi
      if ! metadata_read_allowed "$rel"; then
        local effective_read=0
        if grep -Eq "^user:${COLLECTOR_USER}:r" <<<"$acl"; then
          effective_read=1
        fi
        local file_mode file_gid
        file_mode="$(stat -c '%a' -- "$path" 2>/dev/null || echo 0)"
        file_gid="$(stat -c '%g' -- "$path" 2>/dev/null || echo 0)"
        if [[ $(( 8#$file_mode & 8#004 )) -ne 0 ]]; then
          effective_read=1
        fi
        if [[ $(( 8#$file_mode & 8#040 )) -ne 0 ]]; then
          if [[ " ${COLLECTOR_GROUPS:-} " == *" ${file_gid} "* ]]; then
            effective_read=1
          fi
        fi
        if [[ "$effective_read" -eq 1 ]]; then
          if [[ "$ACCEPT_EFFECTIVE_READ_RISK" -eq 1 ]]; then
            echo "warning: effective read access to non-metadata file (risk accepted, not metadata-isolated): ${path}" >&2
          else
            echo "effective read access to non-metadata file (existing group/other mode or ACL exposes it; not metadata-isolated): ${path}" >&2
            failures=$((failures + 1))
          fi
        fi
      fi
    fi
  done < <(find "$canonical" -type f -print0; find "$canonical" -type d -print0)
  local ancestor ancestor_acl ancestor_mode
  ancestor="$(dirname -- "$canonical")"
  while [[ "$ancestor" != "/" && "$ancestor" != "." ]]; do
    ancestor_acl="$(getfacl -p -- "$ancestor" 2>/dev/null || true)"
    if grep -Eq "^user:${COLLECTOR_USER}:" <<<"$ancestor_acl"; then
      echo "collector ACL must not be granted on ancestor ${ancestor}; remove it and use systemd BindReadOnlyPaths" >&2
      failures=$((failures + 1))
    fi
    ancestor_mode="$(stat -c '%a' -- "$ancestor" 2>/dev/null || echo 0)"
    if [[ $(( 8#$ancestor_mode & 8#001 )) -eq 0 ]]; then
      echo "note: ancestor ${ancestor} lacks other-execute; configure systemd BindReadOnlyPaths with ProtectHome=tmpfs rather than granting home ACLs" >&2
    fi
    ancestor="$(dirname -- "$ancestor")"
  done
  [[ "$failures" -eq 0 ]]
}

verify_read_only() {
  local failures=0 root canonical human_uid bridge_gid dir_mode dir_uid dir_gid file mode gid
  for root in "${ROOTS[@]}"; do
    canonical="$(validate_root_path "$root")" || { failures=$((failures + 1)); continue; }
    if ! verify_acl_grant_for_root "$canonical"; then
      failures=$((failures + 1))
    fi
  done

  if [[ -n "$BRIDGE_DIR" ]]; then
    if [[ ! -e "$BRIDGE_DIR" ]]; then
      echo "bridge directory is missing: $BRIDGE_DIR" >&2
      failures=$((failures + 1))
    elif ! validate_bridge_dir "$BRIDGE_DIR"; then
      failures=$((failures + 1))
    else
      human_uid="$(id -u "$HUMAN_USER" 2>/dev/null || true)"
      bridge_gid="$(resolve_gid "$BRIDGE_GROUP" 2>/dev/null || true)"
      if [[ -z "$human_uid" || -z "$bridge_gid" ]]; then
        echo "bridge owner/group does not resolve: human=$HUMAN_USER group=$BRIDGE_GROUP" >&2
        failures=$((failures + 1))
      else
        dir_mode="$(stat -c '%a' -- "$BRIDGE_DIR")"
        dir_uid="$(stat -c '%u' -- "$BRIDGE_DIR")"
        dir_gid="$(stat -c '%g' -- "$BRIDGE_DIR")"
        if [[ "$dir_mode" != "750" || "$dir_uid" != "$human_uid" || "$dir_gid" != "$bridge_gid" ]]; then
          echo "bridge directory must be owner=$human_uid group=$bridge_gid mode=750; found owner=$dir_uid group=$dir_gid mode=$dir_mode" >&2
          failures=$((failures + 1))
        fi
        if ! id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$BRIDGE_GROUP"; then
          echo "collector user $COLLECTOR_USER is not a member of $BRIDGE_GROUP" >&2
          failures=$((failures + 1))
        fi
        while IFS= read -r -d '' file; do
          if [[ -L "$file" ]]; then
            echo "bridge must not contain symlinks: $file" >&2
            failures=$((failures + 1))
            continue
          fi
          if [[ -d "$file" ]]; then
            echo "bridge must contain only direct regular metadata files: $file" >&2
            failures=$((failures + 1))
            continue
          fi
          mode="$(stat -c '%a' -- "$file")"
          gid="$(stat -c '%g' -- "$file")"
          if [[ "$mode" != "640" || "$gid" != "$bridge_gid" ]]; then
            echo "bridge record must be group=$bridge_gid mode=640: $file (mode=$mode group=$gid)" >&2
            failures=$((failures + 1))
          fi
        done < <(find "$BRIDGE_DIR" -mindepth 1 -maxdepth 1 -print0)
      fi
    fi
  fi

  local denied
  for denied in "${DENIED_PATHS[@]}"; do
    [[ -e "$denied" ]] || continue
    if command -v getfacl >/dev/null 2>&1; then
      local dacl
      dacl="$(getfacl -p -- "$denied" 2>/dev/null || true)"
      if grep -Eq "^user:${COLLECTOR_USER}:" <<<"$dacl"; then
        echo "denied path has an explicit ACL for collector: $denied" >&2
        failures=$((failures + 1))
      fi
      if [[ -d "$denied" ]]; then
        local ddacl
        ddacl="$(getfacl -d -p -- "$denied" 2>/dev/null || true)"
        if grep -Eq "^user:${COLLECTOR_USER}:" <<<"$ddacl"; then
          echo "denied path has a default ACL for collector: $denied" >&2
          failures=$((failures + 1))
        fi
      fi
    fi
    if [[ "$(stat -c '%U' -- "$denied" 2>/dev/null || true)" == "$COLLECTOR_USER" ]]; then
      echo "denied path is owned by collector: $denied" >&2
      failures=$((failures + 1))
    fi
  done

  if [[ "$failures" -ne 0 ]]; then
    echo "access verification failed with $failures issue(s)" >&2
    return 1
  fi
  echo "access verification passed"
}

case "$ACTION" in
  plan) print_plan ;;
  apply) apply_plan ;;
  plan-revoke) print_revoke_plan ;;
  revoke) revoke_plan ;;
  verify) verify_read_only ;;
  *) echo "unknown action: $ACTION" >&2; usage >&2; exit 2 ;;
esac
