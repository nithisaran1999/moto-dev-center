#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
DEPLOY_ROOT="${MOTO_DEPLOY_ROOT:-/opt/moto-dev-center}"
SYSTEMD_DIR="${MOTO_DEPLOY_SYSTEMD_DIR:-/etc/systemd/system}"
ETC_DIR="${MOTO_DEPLOY_ETC_DIR:-/etc/moto-dev-center}"
RUNTIME_DIR="${MOTO_DEPLOY_RUNTIME_DIR:-/run/moto-dev-center}"
API_USER="${MOTO_SERVICE_USER_API:-moto-dev-center-api}"
COLLECTOR_USER="${MOTO_SERVICE_USER_COLLECTOR:-moto-dev-center-collector}"
SOCKET_GROUP="${MOTO_SOCKET_GROUP:-moto-dev-center-collector}"
AGENT_GROUP="${MOTO_AGENT_GROUP:-moto-dev-center-agent-status}"
WORKSPACE_METADATA_GROUP="${MOTO_WORKSPACE_METADATA_GROUP:-moto-dev-center-workspace}"
HUMAN_USER="${MOTO_HUMAN_USER:-${SUDO_USER:-$(id -un)}}"
PUBLISHER_USER="${MOTO_SERVICE_USER_PUBLISHER:-$HUMAN_USER}"
PUBLISHER_PROJECT_ROOT="${MOTO_PUBLISHER_PROJECT_ROOT:-/home/${HUMAN_USER}/projects}"
WORKSPACE_METADATA_DIR="${MOTO_DEPLOY_WORKSPACE_METADATA_DIR:-$(dirname -- "$RUNTIME_DIR")/moto-dev-center-workspace}"
SOCKET_PATH="$RUNTIME_DIR/collector.sock"
API_ENV="$ETC_DIR/api.env"
COLLECTOR_ENV="$ETC_DIR/collector.env"
PUBLISHER_ENV="$ETC_DIR/publisher.env"
UNIT_API="$SYSTEMD_DIR/moto-dev-center-api.service"
UNIT_COLLECTOR="$SYSTEMD_DIR/moto-dev-center-collector.service"
UNIT_PUBLISHER="$SYSTEMD_DIR/moto-dev-center-workspace-publisher.service"

ACTION="${1:-}"
[[ -n "$ACTION" ]] || { echo "usage: deploy-production.sh <package|validate|install|upgrade|status|verify|rollback|uninstall> [options]" >&2; exit 2; }
shift || true

DRY_RUN=0
NO_START=0
ARTIFACT_ONLY=0
RELEASE_ARG=""
PURGE_RELEASE_ROOT=0
REMOVE_ACCOUNTS=0
CONFIG_PROJECT_ROOTS=""
CONFIG_PROJECT_ROOTS_SET=0
CONFIG_AGENT_DIR=""
CONFIG_AGENT_GROUP=""
CONFIG_AGENT_SET=0
CLEAR_PROJECTS=0
CLEAR_AGENT=0
ENABLE_DOCKER=0
ACCEPT_EFFECTIVE_READ_RISK=0
SOURCE_ROOT=""
SOURCE_ROOT_SET=0
STAGING_ROOT=""
INSTALL_TX_ACTIVE=0
TX_CURRENT_EXISTED=0
TX_PREVIOUS_CURRENT=""
TX_NEW_RELEASE_DIR=""
TX_CREATED_ENV_API=0
TX_CREATED_ENV_COLLECTOR=0
TX_CREATED_ENV_PUBLISHER=0
TX_CREATED_RUNTIME_DIR=0
TX_CREATED_WORKSPACE_METADATA_DIR=0
TX_CREATED_DEPLOY_ROOT=0
TX_CREATED_RELEASES_DIR=0
TX_CREATED_ETC_DIR=0
TX_CREATED_SYSTEMD_DIR=0
STAGED_RELEASE_DIR=""
TX_CREATED_USERS=()
TX_CREATED_GROUPS=()
TX_API_UNIT_EXISTED=0
TX_COLLECTOR_UNIT_EXISTED=0
TX_PUBLISHER_UNIT_EXISTED=0
TX_UNIT_BACKUP_DIR=""
TX_ENV_BACKUP_DIR=""
TX_SERVICE_STATE_CAPTURED=0
TX_SERVICE_STATE_MODIFIED=0
TX_PREV_API_ENABLED=0
TX_PREV_COLLECTOR_ENABLED=0
TX_PREV_PUBLISHER_ENABLED=0
TX_PREV_API_ACTIVE=0
TX_PREV_COLLECTOR_ACTIVE=0
TX_PREV_PUBLISHER_ACTIVE=0
TX_API_USER_EXISTED=0
TX_API_PREV_PRIMARY_GROUP=""
TX_API_PREV_SUPP_GROUPS=""
TX_COLLECTOR_USER_EXISTED=0
TX_COLLECTOR_PREV_PRIMARY_GROUP=""
TX_COLLECTOR_PREV_SUPP_GROUPS=""

usage() {
  cat <<'USAGE'
usage: deploy-production.sh <action> [options]
Actions:
  validate   Validate release, loopback/static config, socket and Docker policy
  install    Install release, accounts, runtime directory, units, env files
  upgrade    Validate and atomically switch to a new release, then restart
  status     Read-only deployment status summary
  verify     Read-only production security and health verification
  rollback   Switch back to a retained compatible release and restart
  uninstall  Stop/disable units and remove deployment-owned unit files
  configure  Explicit later opt-in/clear for project roots or Pi bridge
Options:
  --release NAME|DIR   release to validate/install/upgrade/rollback
  --source-root DIR    for install: packaged deployment root (with releases/<name>)
  --dry-run            print planned changes without modifying host
  --no-start           install/activate files without starting services
  --artifact-only      validate packaged release artifacts only (with --source-root; no production env access)
  --purge-release-root explicitly remove deployment release root on uninstall
  --remove-accounts    explicitly remove service accounts/groups on uninstall
  --project-roots LIST Explicit colon-separated project roots opt-in (configure)
  --clear-project-roots Clear project roots opt-in (configure)
  --agent-status-dir DIR Explicit Pi bridge directory opt-in (configure)
  --agent-status-group GID Explicit Pi bridge numeric GID opt-in (configure)
  --clear-agent-bridge Clear Pi bridge opt-in (configure)
  --enable-docker      Explicitly rejected: Docker opt-in requires separate approval
  --accept-effective-read-risk
                       Explicitly accept detected non-metadata read risk (verify)
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --release) RELEASE_ARG="$2"; shift 2 ;;
    --source-root) SOURCE_ROOT="$2"; SOURCE_ROOT_SET=1; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    --no-start) NO_START=1; shift ;;
    --artifact-only) ARTIFACT_ONLY=1; shift ;;
    --purge-release-root) PURGE_RELEASE_ROOT=1; shift ;;
    --remove-accounts) REMOVE_ACCOUNTS=1; shift ;;
    --project-roots) CONFIG_PROJECT_ROOTS="$2"; CONFIG_PROJECT_ROOTS_SET=1; shift 2 ;;
    --clear-project-roots) CLEAR_PROJECTS=1; shift ;;
    --agent-status-dir) CONFIG_AGENT_DIR="$2"; CONFIG_AGENT_SET=1; shift 2 ;;
    --agent-status-group) CONFIG_AGENT_GROUP="$2"; CONFIG_AGENT_SET=1; shift 2 ;;
    --clear-agent-bridge) CLEAR_AGENT=1; shift ;;
    --enable-docker) ENABLE_DOCKER=1; shift ;;
    --accept-effective-read-risk) ACCEPT_EFFECTIVE_READ_RISK=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

fail() { echo "ERROR: $*" >&2; exit 1; }
info() { printf '%s\n' "$*"; }
run_or_print() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    printf '[dry-run] %s\n' "$*"
  else
    "$@"
  fi
}

cleanup_staging() {
  if [[ -n "${STAGING_ROOT:-}" && -d "$STAGING_ROOT" && "$STAGING_ROOT" == "$DEPLOY_ROOT/releases/.staging."* ]]; then
    rm -rf -- "$STAGING_ROOT"
  fi
}

supplementary_groups_for_user() {
  local user="$1" primary="$2"
  id -nG "$user" 2>/dev/null | tr ' ' '\n' | grep -vx "$primary" | paste -sd, - || true
}

begin_install_tx() {
  INSTALL_TX_ACTIVE=1
  TX_CURRENT_EXISTED=0
  TX_PREVIOUS_CURRENT=""
  TX_NEW_RELEASE_DIR=""
  TX_CREATED_ENV_API=0
  TX_CREATED_ENV_COLLECTOR=0
  TX_CREATED_ENV_PUBLISHER=0
  TX_CREATED_RUNTIME_DIR=0
  TX_CREATED_WORKSPACE_METADATA_DIR=0
  TX_CREATED_USERS=()
  TX_CREATED_GROUPS=()
  TX_API_UNIT_EXISTED=0
  TX_COLLECTOR_UNIT_EXISTED=0
  TX_PUBLISHER_UNIT_EXISTED=0
  TX_UNIT_BACKUP_DIR=""
  TX_ENV_BACKUP_DIR=""
  TX_SERVICE_STATE_CAPTURED=0
  TX_SERVICE_STATE_MODIFIED=0
  TX_PREV_API_ENABLED=0
  TX_PREV_COLLECTOR_ENABLED=0
  TX_PREV_PUBLISHER_ENABLED=0
  TX_PREV_API_ACTIVE=0
  TX_PREV_COLLECTOR_ACTIVE=0
  TX_PREV_PUBLISHER_ACTIVE=0
  if [[ -L "$DEPLOY_ROOT/current" ]]; then
    TX_CURRENT_EXISTED=1
    TX_PREVIOUS_CURRENT="$(readlink -- "$DEPLOY_ROOT/current")"
  fi
  if [[ ! -e "$DEPLOY_ROOT" && ! -L "$DEPLOY_ROOT" ]]; then TX_CREATED_DEPLOY_ROOT=1; else TX_CREATED_DEPLOY_ROOT=0; fi
  if [[ ! -e "$DEPLOY_ROOT/releases" && ! -L "$DEPLOY_ROOT/releases" ]]; then TX_CREATED_RELEASES_DIR=1; else TX_CREATED_RELEASES_DIR=0; fi
  if [[ ! -e "$ETC_DIR" && ! -L "$ETC_DIR" ]]; then TX_CREATED_ETC_DIR=1; else TX_CREATED_ETC_DIR=0; fi
  if [[ ! -e "$SYSTEMD_DIR" && ! -L "$SYSTEMD_DIR" ]]; then TX_CREATED_SYSTEMD_DIR=1; else TX_CREATED_SYSTEMD_DIR=0; fi
  if [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]]; then
    TX_API_UNIT_EXISTED=1
  fi
  if [[ -f "$UNIT_COLLECTOR" && ! -L "$UNIT_COLLECTOR" ]]; then
    TX_COLLECTOR_UNIT_EXISTED=1
  fi
  if [[ -f "$UNIT_PUBLISHER" && ! -L "$UNIT_PUBLISHER" ]]; then
    TX_PUBLISHER_UNIT_EXISTED=1
  fi
  if [[ "$TX_API_UNIT_EXISTED" -eq 1 || "$TX_COLLECTOR_UNIT_EXISTED" -eq 1 || "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 ]]; then
    TX_UNIT_BACKUP_DIR="$(mktemp -d)"
    [[ "$TX_API_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_API" "$TX_UNIT_BACKUP_DIR/moto-dev-center-api.service"
    [[ "$TX_COLLECTOR_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_COLLECTOR" "$TX_UNIT_BACKUP_DIR/moto-dev-center-collector.service"
    [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_PUBLISHER" "$TX_UNIT_BACKUP_DIR/moto-dev-center-workspace-publisher.service"
  fi
  if [[ -f "$API_ENV" || -f "$COLLECTOR_ENV" || -f "$PUBLISHER_ENV" ]]; then
    TX_ENV_BACKUP_DIR="$(mktemp -d)"
    [[ -f "$API_ENV" && ! -L "$API_ENV" ]] && cp -a "$API_ENV" "$TX_ENV_BACKUP_DIR/api.env"
    [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] && cp -a "$COLLECTOR_ENV" "$TX_ENV_BACKUP_DIR/collector.env"
    [[ -f "$PUBLISHER_ENV" && ! -L "$PUBLISHER_ENV" ]] && cp -a "$PUBLISHER_ENV" "$TX_ENV_BACKUP_DIR/publisher.env"
  fi
  if id -u "$API_USER" >/dev/null 2>&1; then
    TX_API_USER_EXISTED=1
    TX_API_PREV_PRIMARY_GROUP="$(id -gn "$API_USER")"
    TX_API_PREV_SUPP_GROUPS="$(supplementary_groups_for_user "$API_USER" "$TX_API_PREV_PRIMARY_GROUP")"
  fi
  if id -u "$COLLECTOR_USER" >/dev/null 2>&1; then
    TX_COLLECTOR_USER_EXISTED=1
    TX_COLLECTOR_PREV_PRIMARY_GROUP="$(id -gn "$COLLECTOR_USER")"
    TX_COLLECTOR_PREV_SUPP_GROUPS="$(supplementary_groups_for_user "$COLLECTOR_USER" "$TX_COLLECTOR_PREV_PRIMARY_GROUP")"
  fi
}

mark_install_tx_success() {
  INSTALL_TX_ACTIVE=0
  if [[ -n "${TX_UNIT_BACKUP_DIR:-}" && -d "$TX_UNIT_BACKUP_DIR" ]]; then
    rm -rf -- "$TX_UNIT_BACKUP_DIR"
  fi
  TX_UNIT_BACKUP_DIR=""
  if [[ -n "${TX_ENV_BACKUP_DIR:-}" && -d "$TX_ENV_BACKUP_DIR" ]]; then
    rm -rf -- "$TX_ENV_BACKUP_DIR"
  fi
  TX_ENV_BACKUP_DIR=""
  TX_SERVICE_STATE_CAPTURED=0
  TX_SERVICE_STATE_MODIFIED=0
}

service_is_enabled() {
  command -v systemctl >/dev/null 2>&1 && systemctl is-enabled --quiet "$1" 2>/dev/null
}

service_is_active() {
  command -v systemctl >/dev/null 2>&1 && systemctl is-active --quiet "$1" 2>/dev/null
}

capture_service_state_for_upgrade() {
  command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to manage production services"
  TX_SERVICE_STATE_CAPTURED=1
  TX_PREV_API_ENABLED=0
  TX_PREV_COLLECTOR_ENABLED=0
  TX_PREV_PUBLISHER_ENABLED=0
  TX_PREV_API_ACTIVE=0
  TX_PREV_COLLECTOR_ACTIVE=0
  TX_PREV_PUBLISHER_ACTIVE=0
  if service_is_enabled moto-dev-center-api.service; then TX_PREV_API_ENABLED=1; fi
  if service_is_enabled moto-dev-center-collector.service; then TX_PREV_COLLECTOR_ENABLED=1; fi
  if service_is_enabled moto-dev-center-workspace-publisher.service; then TX_PREV_PUBLISHER_ENABLED=1; fi
  if service_is_active moto-dev-center-api.service; then TX_PREV_API_ACTIVE=1; fi
  if service_is_active moto-dev-center-collector.service; then TX_PREV_COLLECTOR_ACTIVE=1; fi
  if service_is_active moto-dev-center-workspace-publisher.service; then TX_PREV_PUBLISHER_ACTIVE=1; fi
}

restore_service_state_after_failed_upgrade() {
  [[ "${TX_SERVICE_STATE_MODIFIED:-0}" -eq 1 ]] || return 0
  command -v systemctl >/dev/null 2>&1 || return 0
  systemctl daemon-reload >/dev/null 2>&1 || true
  if [[ "$TX_PREV_API_ENABLED" -eq 1 ]]; then
    systemctl enable moto-dev-center-api.service >/dev/null 2>&1 || true
  else
    systemctl disable moto-dev-center-api.service >/dev/null 2>&1 || true
    if [[ "$TX_PREV_API_ACTIVE" -eq 0 ]]; then systemctl stop moto-dev-center-api.service >/dev/null 2>&1 || true; fi
  fi
  if [[ "$TX_PREV_COLLECTOR_ENABLED" -eq 1 ]]; then
    systemctl enable moto-dev-center-collector.service >/dev/null 2>&1 || true
  else
    systemctl disable moto-dev-center-collector.service >/dev/null 2>&1 || true
    if [[ "$TX_PREV_COLLECTOR_ACTIVE" -eq 0 ]]; then systemctl stop moto-dev-center-collector.service >/dev/null 2>&1 || true; fi
  fi
  if [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 && "$TX_PREV_PUBLISHER_ENABLED" -eq 1 ]]; then
    systemctl enable moto-dev-center-workspace-publisher.service >/dev/null 2>&1 || true
  else
    systemctl disable moto-dev-center-workspace-publisher.service >/dev/null 2>&1 || true
    systemctl stop moto-dev-center-workspace-publisher.service >/dev/null 2>&1 || true
  fi
}

restore_service_activity_after_rollback() {
  [[ "${TX_SERVICE_STATE_MODIFIED:-0}" -eq 1 ]] || return 0
  command -v systemctl >/dev/null 2>&1 || return 0
  systemctl daemon-reload >/dev/null 2>&1 || true
  if [[ "$TX_PREV_API_ACTIVE" -eq 1 ]]; then
    systemctl start moto-dev-center-api.service >/dev/null 2>&1 || true
  else
    systemctl stop moto-dev-center-api.service >/dev/null 2>&1 || true
  fi
  if [[ "$TX_PREV_COLLECTOR_ACTIVE" -eq 1 ]]; then
    systemctl start moto-dev-center-collector.service >/dev/null 2>&1 || true
  else
    systemctl stop moto-dev-center-collector.service >/dev/null 2>&1 || true
  fi
  if [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 ]]; then
    if [[ "$TX_PREV_PUBLISHER_ACTIVE" -eq 1 ]]; then
      systemctl start moto-dev-center-workspace-publisher.service >/dev/null 2>&1 || true
    else
      systemctl stop moto-dev-center-workspace-publisher.service >/dev/null 2>&1 || true
    fi
  fi
}

rollback_failed_install() {
  local tmp_link dir user group
  echo "ERROR: installation failed; rolling back deployment changes" >&2
  restore_service_state_after_failed_upgrade
  if [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]]; then
    if [[ "$TX_API_UNIT_EXISTED" -eq 1 && -n "$TX_UNIT_BACKUP_DIR" && -f "$TX_UNIT_BACKUP_DIR/moto-dev-center-api.service" ]]; then
      install -m 0644 -o 0 -g 0 "$TX_UNIT_BACKUP_DIR/moto-dev-center-api.service" "$UNIT_API" || true
    else
      rm -f -- "$UNIT_API" || true
    fi
  fi
  if [[ -f "$UNIT_COLLECTOR" && ! -L "$UNIT_COLLECTOR" ]]; then
    if [[ "$TX_COLLECTOR_UNIT_EXISTED" -eq 1 && -n "$TX_UNIT_BACKUP_DIR" && -f "$TX_UNIT_BACKUP_DIR/moto-dev-center-collector.service" ]]; then
      install -m 0644 -o 0 -g 0 "$TX_UNIT_BACKUP_DIR/moto-dev-center-collector.service" "$UNIT_COLLECTOR" || true
    else
      rm -f -- "$UNIT_COLLECTOR" || true
    fi
  fi
  if [[ -f "$UNIT_PUBLISHER" && ! -L "$UNIT_PUBLISHER" ]]; then
    if [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 && -n "$TX_UNIT_BACKUP_DIR" && -f "$TX_UNIT_BACKUP_DIR/moto-dev-center-workspace-publisher.service" ]]; then
      install -m 0644 -o 0 -g 0 "$TX_UNIT_BACKUP_DIR/moto-dev-center-workspace-publisher.service" "$UNIT_PUBLISHER" || true
    else
      rm -f -- "$UNIT_PUBLISHER" || true
    fi
  fi
  if [[ "$TX_CURRENT_EXISTED" -eq 1 && -n "$TX_PREVIOUS_CURRENT" ]]; then
    tmp_link="$DEPLOY_ROOT/.current.rollback.$$"
    ln -s "$TX_PREVIOUS_CURRENT" "$tmp_link" || true
    [[ "$(id -u)" -eq 0 ]] && chown -h 0:0 "$tmp_link" || true
    mv -Tf "$tmp_link" "$DEPLOY_ROOT/current" || true
  else
    rm -f -- "$DEPLOY_ROOT/current" || true
  fi
  if [[ -n "${TX_ENV_BACKUP_DIR:-}" && -d "$TX_ENV_BACKUP_DIR" ]]; then
    if [[ -f "$TX_ENV_BACKUP_DIR/api.env" ]]; then
      install -m 0644 -o 0 -g 0 "$TX_ENV_BACKUP_DIR/api.env" "$API_ENV" || true
    elif [[ "$TX_CREATED_ENV_API" -eq 1 ]]; then
      rm -f -- "$API_ENV" || true
    fi
    if [[ -f "$TX_ENV_BACKUP_DIR/collector.env" ]]; then
      install -m 0644 -o 0 -g 0 "$TX_ENV_BACKUP_DIR/collector.env" "$COLLECTOR_ENV" || true
    elif [[ "$TX_CREATED_ENV_COLLECTOR" -eq 1 ]]; then
      rm -f -- "$COLLECTOR_ENV" || true
    fi
    if [[ -f "$TX_ENV_BACKUP_DIR/publisher.env" ]]; then
      install -m 0644 -o 0 -g 0 "$TX_ENV_BACKUP_DIR/publisher.env" "$PUBLISHER_ENV" || true
    elif [[ "$TX_CREATED_ENV_PUBLISHER" -eq 1 ]]; then
      rm -f -- "$PUBLISHER_ENV" || true
    fi
  else
    [[ "$TX_CREATED_ENV_API" -eq 1 ]] && rm -f -- "$API_ENV" || true
    [[ "$TX_CREATED_ENV_COLLECTOR" -eq 1 ]] && rm -f -- "$COLLECTOR_ENV" || true
    [[ "$TX_CREATED_ENV_PUBLISHER" -eq 1 ]] && rm -f -- "$PUBLISHER_ENV" || true
  fi
  if [[ "$TX_API_USER_EXISTED" -eq 1 ]]; then
    usermod -g "$TX_API_PREV_PRIMARY_GROUP" "$API_USER" >/dev/null 2>&1 || true
    usermod -G "$TX_API_PREV_SUPP_GROUPS" "$API_USER" >/dev/null 2>&1 || true
  fi
  if [[ "$TX_COLLECTOR_USER_EXISTED" -eq 1 ]]; then
    usermod -g "$TX_COLLECTOR_PREV_PRIMARY_GROUP" "$COLLECTOR_USER" >/dev/null 2>&1 || true
    usermod -G "$TX_COLLECTOR_PREV_SUPP_GROUPS" "$COLLECTOR_USER" >/dev/null 2>&1 || true
  fi
  for ((idx=${#TX_CREATED_USERS[@]}-1; idx>=0; idx--)); do
    user="${TX_CREATED_USERS[$idx]}"
    userdel "$user" >/dev/null 2>&1 || true
  done
  for ((idx=${#TX_CREATED_GROUPS[@]}-1; idx>=0; idx--)); do
    group="${TX_CREATED_GROUPS[$idx]}"
    groupdel "$group" >/dev/null 2>&1 || true
  done
  if [[ "$TX_CREATED_RUNTIME_DIR" -eq 1 ]]; then
    rmdir "$RUNTIME_DIR" >/dev/null 2>&1 || true
  fi
  if [[ "$TX_CREATED_WORKSPACE_METADATA_DIR" -eq 1 ]]; then
    rmdir "$WORKSPACE_METADATA_DIR" >/dev/null 2>&1 || true
  fi
  if [[ -n "${TX_NEW_RELEASE_DIR:-}" && -d "$TX_NEW_RELEASE_DIR" && "$TX_NEW_RELEASE_DIR" == "$DEPLOY_ROOT/releases/"* ]]; then
    rm -rf -- "$TX_NEW_RELEASE_DIR" || true
  fi
  restore_service_activity_after_rollback
  cleanup_staging
  if [[ -n "${TX_UNIT_BACKUP_DIR:-}" && -d "$TX_UNIT_BACKUP_DIR" ]]; then
    rm -rf -- "$TX_UNIT_BACKUP_DIR" || true
  fi
  if [[ -n "${TX_ENV_BACKUP_DIR:-}" && -d "$TX_ENV_BACKUP_DIR" ]]; then
    rm -rf -- "$TX_ENV_BACKUP_DIR" || true
  fi
  rmdir "$DEPLOY_ROOT/releases" >/dev/null 2>&1 || true
  rmdir "$ETC_DIR" >/dev/null 2>&1 || true
  rmdir "$SYSTEMD_DIR" >/dev/null 2>&1 || true
  rmdir "$DEPLOY_ROOT" >/dev/null 2>&1 || true
}

on_exit() {
  local status=$?
  trap - EXIT
  if [[ "$status" -ne 0 && "${INSTALL_TX_ACTIVE:-0}" -eq 1 ]]; then
    rollback_failed_install || true
  fi
  cleanup_staging
  exit "$status"
}
trap on_exit EXIT

require_root() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    return 0
  fi
  if [[ -n "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
    local test_root canonical p
    test_root="$MOTO_DEPLOY_TEST_NONROOT_ROOT"
    [[ "$test_root" == /* && "$test_root" != "/" ]] || fail "invalid non-root test root"
    canonical="$(readlink -f -- "$test_root")"
    [[ -d "$canonical" ]] || fail "non-root test root does not exist: $test_root"
    for p in "$DEPLOY_ROOT" "$ETC_DIR" "$SYSTEMD_DIR" "$RUNTIME_DIR" "$WORKSPACE_METADATA_DIR"; do
      [[ "$(readlink -m -- "$p")" == "$canonical/"* ]] || fail "non-root test mode paths must remain under $canonical"
    done
    return 0
  fi
  [[ "$(id -u)" -eq 0 ]] || fail "$ACTION requires root; run with --dry-run to preview"
}

human_home() {
  getent passwd "$HUMAN_USER" 2>/dev/null | cut -d: -f6 || true
}

path_has_symlink_component() {
  local path="$1" current="" part
  local parts=()
  local IFS='/'
  read -r -a parts <<<"${path#/}"
  for part in "${parts[@]}"; do
    [[ -z "$part" ]] && continue
    current="${current}/${part}"
    [[ -L "$current" ]] && return 0
  done
  return 1
}

validate_deploy_paths() {
  local path label label_path
  if [[ -e "$DEPLOY_ROOT/current" || -L "$DEPLOY_ROOT/current" ]]; then
    [[ -L "$DEPLOY_ROOT/current" ]] || fail "current release path must be a symlink: $DEPLOY_ROOT/current"
    local current_target
    current_target="$(readlink -- "$DEPLOY_ROOT/current")"
    [[ "$current_target" == releases/* && "$current_target" != *..* ]] || fail "current release symlink must point inside releases/: $current_target"
  fi
  for label_path in "DEPLOY_ROOT:$DEPLOY_ROOT" "ETC_DIR:$ETC_DIR" "SYSTEMD_DIR:$SYSTEMD_DIR" "RUNTIME_DIR:$RUNTIME_DIR" "WORKSPACE_METADATA_DIR:$WORKSPACE_METADATA_DIR"; do
    label="${label_path%%:*}"
    path="${label_path#*:}"
    [[ -n "$path" && "$path" == /* ]] || fail "$label must be an absolute path"
    [[ "$path" != *$'\n'* && "$path" != *$'\r'* ]] || fail "$label contains control characters"
    [[ "$path" != */../* && "$path" != */.. ]] || fail "$label must not contain .."
    if path_has_symlink_component "$path"; then
      fail "$label must not contain symlink components: $path"
    fi
    [[ ! -L "$path" ]] || fail "$label must not be a symlink: $path"
  done
  case "$DEPLOY_ROOT" in
    "/"|"/home"|"/root"|"/usr"|"/etc"|"/var"|"/opt") fail "refusing unsafe deployment root: $DEPLOY_ROOT" ;;
  esac
  case "$ETC_DIR" in
    "/"|"/home"|"/root"|"/usr"|"/etc"|"/var"|"/opt"|"/run") fail "refusing unsafe environment directory: $ETC_DIR" ;;
  esac
  case "$SYSTEMD_DIR" in
    "/"|"/home"|"/root"|"/usr"|"/etc"|"/var"|"/opt"|"/run") fail "refusing unsafe systemd directory: $SYSTEMD_DIR" ;;
  esac
  case "$RUNTIME_DIR" in
    "/"|"/home"|"/root"|"/usr"|"/etc"|"/var"|"/opt"|"/run"|"/tmp") fail "refusing unsafe runtime directory: $RUNTIME_DIR" ;;
  esac
  case "$WORKSPACE_METADATA_DIR" in
    "/"|"/home"*|"/root"*|"/usr"*|"/etc"*|"/var"*|"/opt"*|"/run"|"/tmp") fail "refusing unsafe workspace bridge directory: $WORKSPACE_METADATA_DIR" ;;
  esac
}

validate_service_config() {
  local service_users=("$API_USER" "$COLLECTOR_USER")
  local name
  for name in "${service_users[@]}"; do
    [[ "$name" =~ ^[a-z_][a-z0-9_-]*$ ]] || fail "invalid service user name: $name"
    [[ "$name" != "root" ]] || fail "service users must not be root"
  done
  [[ "$API_USER" != "$COLLECTOR_USER" ]] || fail "API and collector service users must be distinct"
  for group in "$SOCKET_GROUP" "$AGENT_GROUP" "$WORKSPACE_METADATA_GROUP"; do
    [[ "$group" =~ ^[a-z_][a-z0-9_-]*$ ]] || fail "invalid group name: $group"
    [[ ${#group} -le 32 ]] || fail "group name must be at most 32 characters for portable Linux groupadd: $group"
    [[ "$group" != "docker" ]] || fail "production groups must not be docker"
  done
  [[ "$SOCKET_GROUP" != "$AGENT_GROUP" ]] || fail "socket and agent bridge groups must be distinct"
  [[ "$WORKSPACE_METADATA_GROUP" != "$SOCKET_GROUP" && "$WORKSPACE_METADATA_GROUP" != "$AGENT_GROUP" ]] || fail "workspace metadata bridge group must be distinct"
  [[ "$PUBLISHER_USER" == "$HUMAN_USER" ]] || fail "workspace publisher must run as the workspace owner ($HUMAN_USER)"
  [[ "$PUBLISHER_PROJECT_ROOT" == /* && "$PUBLISHER_PROJECT_ROOT" != "/" && "$PUBLISHER_PROJECT_ROOT" != "/home" && "$PUBLISHER_PROJECT_ROOT" != "/home/"*"/../"* ]] || fail "invalid publisher project root: $PUBLISHER_PROJECT_ROOT"
  [[ "$PUBLISHER_PROJECT_ROOT" != */../* && "$PUBLISHER_PROJECT_ROOT" != */.. ]] || fail "publisher project root must not contain .."
  [[ "$HUMAN_USER" != "root" ]] || fail "human Pi owner must not be root"
  id -u "$HUMAN_USER" >/dev/null 2>&1 || fail "human user does not exist: $HUMAN_USER"
  local home
  home="$(human_home)"
  [[ -n "$home" && "$home" == /* ]] || fail "human user home must be absolute: $home"
  [[ "$home" != *$'\n'* && "$home" != *$'\r'* && "$home" != *'|'* && "$home" != *'&'* ]] || fail "human user home contains unsafe characters"
}

validate_env_path_existing() {
  local path="$1" label="$2"
  if [[ -e "$path" || -L "$path" ]]; then
    [[ ! -L "$path" ]] || fail "$label must not be a symlink: $path"
    [[ -f "$path" ]] || fail "$label must be a regular file: $path"
    [[ "$(stat -c '%u' -- "$path")" == "$(id -u)" ]] || fail "$label must be owned by the deploying user: $path"
    local mode
    mode="$(stat -c '%a' -- "$path")"
    [[ $(( 8#$mode & 8#022 )) -eq 0 ]] || fail "$label must not be group/world writable: $path"
  fi
}

require_single_line_value() {
  local label="$1" value="$2"
  [[ "$value" != *$'\n'* && "$value" != *$'\r'* ]] || fail "$label must be a single line"
}

api_env_content() {
  local host="${MOTO_DEV_CENTER_HOST:-127.0.0.1}"
  local port="${MOTO_DEV_CENTER_PORT:-3000}"
  require_single_line_value "MOTO_DEV_CENTER_HOST" "$host"
  require_single_line_value "MOTO_DEV_CENTER_PORT" "$port"
  cat <<ENV
# Generated by deploy/scripts/deploy-production.sh; root-owned, mode 0644.
MOTO_DEV_CENTER_HOST=${host}
MOTO_DEV_CENTER_PORT=${port}
MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true
MOTO_DEV_CENTER_STATIC_DIR=${DEPLOY_ROOT}/current/share/web
MOTO_COLLECTOR_SOCKET=${SOCKET_PATH}
MOTO_COLLECTOR_REFRESH_INTERVAL_SECS=5
MOTO_COLLECTOR_STALE_AFTER_SECS=30
MOTO_COLLECTOR_REQUEST_TIMEOUT_MS=1000
RUST_LOG=moto_dev_center_api=info,tower_http=info
ENV
}

collector_env_content() {
  local mounts="${MOTO_SYSTEM_MOUNTS:-/}"
  local publisher_uid
  publisher_uid="$(id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  require_single_line_value "MOTO_SYSTEM_MOUNTS" "$mounts"
  cat <<ENV
# Generated by deploy/scripts/deploy-production.sh; root-owned, mode 0644.
# The collector reads only validated workspace publisher snapshots from the
# restricted bridge; direct project roots and raw Pi bridge stay unconfigured.
MOTO_COLLECTOR_SOCKET=${SOCKET_PATH}
MOTO_COLLECTOR_SOCKET_GROUP=${SOCKET_GROUP}
MOTO_COLLECTOR_SOCKET_MODE=0660
MOTO_PROJECT_ROOTS=
MOTO_GITLAB_HOSTS=
MOTO_AGENT_STATUS_DIR=
MOTO_AGENT_STATUS_GROUP=
MOTO_WORKSPACE_METADATA_DIR=${WORKSPACE_METADATA_DIR}
MOTO_WORKSPACE_METADATA_GROUP=${WORKSPACE_METADATA_GROUP}
MOTO_WORKSPACE_METADATA_OWNER_UID=${publisher_uid}
MOTO_WORKSPACE_METADATA_STALE_AFTER_SECS=30
MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES=262144
MOTO_SYSTEM_MOUNTS=${mounts}
MOTO_DOCKER_ENABLED=false
RUST_LOG=moto_dev_center_collector=info,moto_collector=info
ENV
}

publisher_env_content() {
  local publisher_uid
  publisher_uid="$(id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  cat <<ENV
# Generated by deploy/scripts/deploy-production.sh; root-owned, mode 0644.
# Publisher runs as the workspace owner and reads only explicitly configured roots.
MOTO_PROJECT_ROOTS=${PUBLISHER_PROJECT_ROOT}
MOTO_GITLAB_HOSTS=
MOTO_WORKSPACE_METADATA_DIR=${WORKSPACE_METADATA_DIR}
MOTO_WORKSPACE_METADATA_GROUP=${WORKSPACE_METADATA_GROUP}
MOTO_WORKSPACE_REQUIRE_ISOLATION=true
MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS=5
MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES=262144
MOTO_AGENT_STATUS_DIR=
MOTO_AGENT_STATUS_GROUP=
MOTO_AGENT_STALE_AFTER_SECS=30
MOTO_AGENT_RETENTION_SECS=3600
MOTO_AGENT_MAX_RECORDS=200
MOTO_AGENT_MAX_FILE_BYTES=4096
MOTO_AGENT_TIMEOUT_MS=250
MOTO_PROJECT_DISCOVERY_MAX_DEPTH=4
MOTO_PROJECT_DISCOVERY_MAX_ENTRIES=2000
MOTO_PROJECT_DISCOVERY_MAX_PROJECTS=100
MOTO_PROJECT_DISCOVERY_TIMEOUT_MS=750
MOTO_OPENSPEC_MAX_CHANGES=200
MOTO_OPENSPEC_MAX_FILE_BYTES=32768
MOTO_OPENSPEC_TIMEOUT_MS=750
# Publisher UID placeholder for reference: ${publisher_uid}
RUST_LOG=moto_dev_center_publisher=info,moto_workspace_publisher=info
ENV
}

migrate_collector_env_content() {
  local content="$1" publisher_uid
  publisher_uid="$(id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_DIR)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_DIR "$WORKSPACE_METADATA_DIR")"
  fi
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_GROUP)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_GROUP "$WORKSPACE_METADATA_GROUP")"
  fi
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_OWNER_UID)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_OWNER_UID "$publisher_uid")"
  fi
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_STALE_AFTER_SECS)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_STALE_AFTER_SECS "30")"
  fi
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES "262144")"
  fi
  printf '%s\n' "$content"
}

migrate_api_env_content() {
  local content="$1"
  printf '%s\n' "$content"
}

migrate_publisher_env_content() {
  local content="$1"
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_DIR)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_DIR "$WORKSPACE_METADATA_DIR")"
  fi
  if [[ -z "$(env_value "$content" MOTO_WORKSPACE_METADATA_GROUP)" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_METADATA_GROUP "$WORKSPACE_METADATA_GROUP")"
  fi
  if [[ "$(env_value "$content" MOTO_WORKSPACE_REQUIRE_ISOLATION)" != "true" ]]; then
    content="$(replace_env_key "$content" MOTO_WORKSPACE_REQUIRE_ISOLATION true)"
  fi
  printf '%s\n' "$content"
}

env_value() {
  local content="$1" key="$2"
  grep -E "^${key}=" <<<"$content" | tail -n1 | cut -d= -f2- || true
}

validate_release_structure() {
  local release_dir="$1" allow_legacy="${2:-0}"
  [[ -d "$release_dir" ]] || fail "release directory missing: $release_dir"
  [[ ! -L "$release_dir" ]] || fail "release directory must not be a symlink: $release_dir"
  if [[ -n "$(find "$release_dir" -type l -print -quit)" ]]; then
    fail "release must not contain symlinks: $release_dir"
  fi
  [[ -f "$release_dir/release.json" ]] || fail "release.json missing: $release_dir"
  [[ -f "$release_dir/SHA256SUMS" ]] || fail "SHA256SUMS missing: $release_dir"
  awk 'NF != 2 { exit 1 } { p=$2; if (p ~ /^\// || p ~ /(^|\/)\.\.($|\/)/) exit 1; if (!(p == "release.json" || p == "README.md" || p ~ /^(bin|share)\//)) exit 1 }' "$release_dir/SHA256SUMS" || fail "SHA256SUMS contains an unsafe path"
  (cd "$release_dir" && sha256sum -c --status SHA256SUMS) || fail "release checksum verification failed: $release_dir"
  grep -q '"compatibility_verified": true' "$release_dir/release.json" || fail "release manifest lacks compatibility verification"
  [[ -x "$release_dir/bin/moto-dev-center-api" ]] || fail "missing executable API binary"
  [[ -x "$release_dir/bin/moto-collector" ]] || fail "missing executable collector binary"
  if [[ "$allow_legacy" -ne 1 ]]; then
    [[ -x "$release_dir/bin/moto-workspace-publisher" ]] || fail "missing executable workspace publisher binary"
  fi
  [[ -f "$release_dir/share/web/index.html" ]] || fail "missing static SPA index.html"
}

validate_release_dir() {
  local release_dir="$1" allow_legacy="${2:-0}"
  validate_release_structure "$release_dir" "$allow_legacy"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-dev-center-api" >/dev/null || fail "API binary compatibility failed"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-collector" >/dev/null || fail "collector binary compatibility failed"
  if [[ -x "$release_dir/bin/moto-workspace-publisher" ]]; then
    "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-workspace-publisher" >/dev/null || fail "workspace publisher binary compatibility failed"
  fi
  if [[ "$(id -u)" -eq 0 || "$DEPLOY_ROOT" == "/opt/moto-dev-center" ]]; then
    if [[ -n "$(find "$release_dir" \( ! -uid 0 -o ! -gid 0 \) -print -quit)" ]]; then
      fail "production release must be entirely root-owned: $release_dir"
    fi
    if [[ -n "$(find "$release_dir" -perm /022 -print -quit)" ]]; then
      fail "production release must not be group/world writable: $release_dir"
    fi
  fi
  info "release validation passed: $release_dir"
}

validate_artifact_release() {
  local release_dir="$1"
  validate_release_structure "$release_dir"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-dev-center-api" >/dev/null || fail "API binary compatibility failed"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-collector" >/dev/null || fail "collector binary compatibility failed"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-workspace-publisher" >/dev/null || fail "workspace publisher binary compatibility failed"
  info "artifact validation passed: $release_dir"
}

resolve_source_release() {
  local source_root="$1" canonical releases name candidate
  [[ -d "$source_root" ]] || fail "source root does not exist: $source_root"
  [[ ! -L "$source_root" ]] || fail "source root must not be a symlink: $source_root"
  canonical="$(readlink -f -- "$source_root")"
  releases="$canonical/releases"
  [[ -d "$releases" && ! -L "$releases" ]] || fail "source root has no releases directory: $source_root"
  if [[ -n "$RELEASE_ARG" ]]; then
    name="$RELEASE_ARG"
    [[ "$name" =~ ^[A-Za-z0-9._-]+$ ]] || fail "--release must be a plain release name with --source-root: $RELEASE_ARG"
  else
    local names=()
    while IFS= read -r line; do [[ -n "$line" ]] && names+=("$line"); done < <(
      find "$releases" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -printf '%f\n' | sort
    )
    [[ ${#names[@]} -eq 1 ]] || fail "source root must contain exactly one release or specify --release"
    name="${names[0]}"
  fi
  candidate="$releases/$name"
  [[ -d "$candidate" && ! -L "$candidate" ]] || fail "source release not found or symlinked: $candidate"
  candidate="$(readlink -f -- "$candidate")"
  [[ "$candidate" == "$releases/"* ]] || fail "source release escapes releases directory: $name"
  printf '%s\n' "$candidate"
}

stage_source_release() {
  local source_release="$1" name dest_dir staging
  name="$(basename -- "$source_release")"
  dest_dir="$DEPLOY_ROOT/releases/$name"
  [[ ! -e "$dest_dir" && ! -L "$dest_dir" ]] || fail "release already installed at $dest_dir; use upgrade/rollback instead"
  validate_release_structure "$source_release"
  install -d -m 0755 -o 0 -g 0 "$DEPLOY_ROOT" "$DEPLOY_ROOT/releases" "$ETC_DIR"
  staging="$(mktemp -d "$DEPLOY_ROOT/releases/.staging.XXXXXX")"
  chmod 0755 "$staging"
  STAGING_ROOT="$staging"
  cp -a "$source_release/." "$staging/"
  find "$staging" -type d -exec chmod 0755 {} +
  find "$staging" -type f -exec chmod go-w {} +
  chown -R 0:0 "$staging"
  if ! validate_release_dir "$staging"; then
    rm -rf -- "$staging"
    STAGING_ROOT=""
    fail "staged release validation failed"
  fi
  mv "$staging" "$dest_dir"
  STAGING_ROOT=""
  TX_NEW_RELEASE_DIR="$dest_dir"
  STAGED_RELEASE_DIR="$dest_dir"
}

validate_api_env_content() {
  local content="$1" check_files="${2:-0}"
  local host port static_dir socket_path require_loopback
  host="$(env_value "$content" MOTO_DEV_CENTER_HOST)"
  port="$(env_value "$content" MOTO_DEV_CENTER_PORT)"
  static_dir="$(env_value "$content" MOTO_DEV_CENTER_STATIC_DIR)"
  socket_path="$(env_value "$content" MOTO_COLLECTOR_SOCKET)"
  require_loopback="$(env_value "$content" MOTO_DEV_CENTER_REQUIRE_LOOPBACK)"
  [[ "$host" != *$'\n'* && "$port" != *$'\n'* && "$static_dir" != *$'\n'* && "$socket_path" != *$'\n'* ]] || fail "API environment values must be single-line"
  [[ "$host" == "127.0.0.1" || "$host" == "::1" ]] || fail "production API host must be loopback only, got: ${host:-unset}"
  [[ "$require_loopback" == "true" ]] || fail "MOTO_DEV_CENTER_REQUIRE_LOOPBACK must be true in production"
  [[ "$port" =~ ^[0-9]+$ ]] || fail "invalid production API port: ${port:-unset}"
  [[ "$static_dir" == "$DEPLOY_ROOT/current/share/web" ]] || fail "production static dir must be $DEPLOY_ROOT/current/share/web, got: ${static_dir:-unset}"
  [[ "$socket_path" == "$SOCKET_PATH" ]] || fail "production socket must be $SOCKET_PATH, got: ${socket_path:-unset}"
  if [[ "$check_files" -eq 1 ]]; then
    [[ -d "$static_dir" && ! -L "$static_dir" ]] || fail "production static dir is missing or symlinked: $static_dir"
    [[ -f "$static_dir/index.html" && ! -L "$static_dir/index.html" ]] || fail "production static dir is missing index.html: $static_dir"
    if [[ -n "$(find "$static_dir" -type l -print -quit)" ]]; then
      fail "production static dir must not contain symlinks: $static_dir"
    fi
  fi
}

validate_collector_env_content() {
  local content="$1" check_files="${2:-0}"
  local socket_path group mode docker_enabled roots agent_dir agent_group root_abs
  local ws_dir ws_group ws_uid
  socket_path="$(env_value "$content" MOTO_COLLECTOR_SOCKET)"
  group="$(env_value "$content" MOTO_COLLECTOR_SOCKET_GROUP)"
  mode="$(env_value "$content" MOTO_COLLECTOR_SOCKET_MODE)"
  docker_enabled="$(env_value "$content" MOTO_DOCKER_ENABLED)"
  roots="$(env_value "$content" MOTO_PROJECT_ROOTS)"
  agent_dir="$(env_value "$content" MOTO_AGENT_STATUS_DIR)"
  agent_group="$(env_value "$content" MOTO_AGENT_STATUS_GROUP)"
  ws_dir="$(env_value "$content" MOTO_WORKSPACE_METADATA_DIR)"
  ws_group="$(env_value "$content" MOTO_WORKSPACE_METADATA_GROUP)"
  ws_uid="$(env_value "$content" MOTO_WORKSPACE_METADATA_OWNER_UID)"

  [[ "$socket_path" != *$'\n'* && "$group" != *$'\n'* && "$mode" != *$'\n'* && "$roots" != *$'\n'* && "$agent_dir" != *$'\n'* && "$agent_group" != *$'\n'* && "$ws_dir" != *$'\n'* && "$ws_group" != *$'\n'* && "$ws_uid" != *$'\n'* ]] || fail "collector environment values must be single-line"
  [[ "$socket_path" == "$SOCKET_PATH" ]] || fail "collector socket must be $SOCKET_PATH, got: ${socket_path:-unset}"
  [[ "$group" == "$SOCKET_GROUP" ]] || fail "MOTO_COLLECTOR_SOCKET_GROUP must be $SOCKET_GROUP, got: ${group:-unset}"
  [[ "$group" != "docker" ]] || fail "socket group must not be docker"
  [[ "$mode" == "0660" ]] || fail "MOTO_COLLECTOR_SOCKET_MODE must be 0660 in production, got: ${mode:-unset}"
  case "${docker_enabled,,}" in
    ""|false) ;;
    *) fail "MOTO_DOCKER_ENABLED must remain false in production" ;;
  esac

  if [[ -n "$roots" ]]; then
    local home
    home="$(human_home)"
    IFS=':' read -r -a root_array <<<"$roots"
    for root_abs in "${root_array[@]}"; do
      [[ "$root_abs" == /* ]] || fail "MOTO_PROJECT_ROOTS entries must be absolute: $root_abs"
      [[ "$root_abs" != "/" && "$root_abs" != "/home" && "$root_abs" != "/root" ]] || fail "refusing broad project root: $root_abs"
      if [[ -n "$home" && "$root_abs" == "$home" ]]; then
        fail "refusing broad home project root: $root_abs"
      fi
      if path_has_symlink_component "$root_abs"; then
        fail "project root must not contain symlink components: $root_abs"
      fi
      if [[ "$check_files" -eq 1 && ! -d "$root_abs" ]]; then
        fail "configured project root is missing or not a directory: $root_abs"
      fi
    done
  fi

  if [[ -n "$agent_dir" ]]; then
    [[ "$agent_dir" == /* ]] || fail "MOTO_AGENT_STATUS_DIR must be absolute"
    [[ "$agent_group" =~ ^[0-9]+$ && "$agent_group" != "0" ]] || fail "production MOTO_AGENT_STATUS_GROUP must be a numeric non-zero GID for the Pi bridge"
    if path_has_symlink_component "$agent_dir"; then
      fail "agent bridge path must not contain symlink components: $agent_dir"
    fi
    if [[ "$check_files" -eq 1 ]]; then
      [[ -d "$agent_dir" && ! -L "$agent_dir" ]] || fail "agent bridge directory is missing: $agent_dir"
      [[ "$(stat -c '%a' "$agent_dir")" == "750" ]] || fail "agent bridge directory must have mode 0750: $agent_dir"
      [[ "$(stat -c '%g' "$agent_dir")" == "$agent_group" ]] || fail "agent bridge directory group must be $agent_group: $agent_dir"
    fi
  fi

  if [[ -n "$ws_dir" ]]; then
    [[ -n "$roots" || -n "$agent_dir" ]] && fail "collector cannot combine workspace metadata bridge with direct project roots or raw Pi status directory"
    [[ "$ws_dir" == /* && "$ws_dir" != /home* && "$ws_dir" != /srv/pi* ]] || fail "workspace metadata bridge directory must be an absolute path outside home and /srv/pi: ${ws_dir:-unset}"
    [[ "$ws_group" == "$WORKSPACE_METADATA_GROUP" && "$ws_group" != "docker" ]] || fail "MOTO_WORKSPACE_METADATA_GROUP must be $WORKSPACE_METADATA_GROUP"
    [[ "$ws_uid" =~ ^[0-9]+$ && "$ws_uid" != "0" ]] || fail "MOTO_WORKSPACE_METADATA_OWNER_UID must be a numeric non-zero publisher UID"
    if path_has_symlink_component "$ws_dir"; then
      fail "workspace metadata bridge path must not contain symlink components: $ws_dir"
    fi
    if [[ "$check_files" -eq 1 ]]; then
      [[ -d "$ws_dir" && ! -L "$ws_dir" ]] || fail "workspace metadata bridge directory is missing: $ws_dir"
      [[ "$(stat -c '%a' "$ws_dir")" == "750" ]] || fail "workspace metadata bridge directory must have mode 0750: $ws_dir"
      [[ "$(stat -c '%U' "$ws_dir")" == "$PUBLISHER_USER" && "$(stat -c '%G' "$ws_dir")" == "$WORKSPACE_METADATA_GROUP" ]] || fail "workspace metadata bridge directory must be owned by $PUBLISHER_USER:$WORKSPACE_METADATA_GROUP: $ws_dir"
    fi
  elif [[ "$check_files" -eq 1 && -z "$roots" && -z "$agent_dir" ]]; then
    fail "collector must configure MOTO_WORKSPACE_METADATA_DIR for production workspace metadata isolation"
  fi
}

validate_publisher_env_content() {
  local content="$1" check_files="${2:-0}"
  local roots gitlab bridge_dir bridge_group interval max_bytes agent_dir agent_group root_abs require_isolation
  roots="$(env_value "$content" MOTO_PROJECT_ROOTS)"
  gitlab="$(env_value "$content" MOTO_GITLAB_HOSTS)"
  bridge_dir="$(env_value "$content" MOTO_WORKSPACE_METADATA_DIR)"
  bridge_group="$(env_value "$content" MOTO_WORKSPACE_METADATA_GROUP)"
  interval="$(env_value "$content" MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS)"
  max_bytes="$(env_value "$content" MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES)"
  agent_dir="$(env_value "$content" MOTO_AGENT_STATUS_DIR)"
  agent_group="$(env_value "$content" MOTO_AGENT_STATUS_GROUP)"
  require_isolation="$(env_value "$content" MOTO_WORKSPACE_REQUIRE_ISOLATION)"
  [[ "$roots" != *$'\n'* && "$gitlab" != *$'\n'* && "$bridge_dir" != *$'\n'* && "$bridge_group" != *$'\n'* && "$interval" != *$'\n'* && "$max_bytes" != *$'\n'* && "$agent_dir" != *$'\n'* && "$agent_group" != *$'\n'* && "$require_isolation" != *$'\n'* ]] || fail "publisher environment values must be single-line"
  [[ "$require_isolation" == "true" ]] || fail "publisher MOTO_WORKSPACE_REQUIRE_ISOLATION must be true in production"
  [[ -n "$roots" ]] || fail "publisher MOTO_PROJECT_ROOTS must be explicitly configured"
  IFS=':' read -r -a root_array <<<"$roots"
  local expected_root
  expected_root="${PUBLISHER_PROJECT_ROOT%/}"
  for root_abs in "${root_array[@]}"; do
    [[ "$root_abs" == /* ]] || fail "publisher project root must be absolute: $root_abs"
    [[ "$root_abs" != "/" && "$root_abs" != "/home" && "$root_abs" != "/root" && "$root_abs" != "$expected_root" && "$root_abs" != "$expected_root/"* ]] && fail "publisher project root must stay within explicit production root $expected_root: $root_abs"
    if path_has_symlink_component "$root_abs"; then
      fail "publisher project root must not contain symlink components: $root_abs"
    fi
    if [[ "$check_files" -eq 1 && ! -d "$root_abs" ]]; then
      fail "publisher project root is missing or not a directory: $root_abs"
    fi
  done
  [[ "$bridge_dir" == "$WORKSPACE_METADATA_DIR" ]] || fail "publisher bridge directory must be $WORKSPACE_METADATA_DIR, got: ${bridge_dir:-unset}"
  [[ "$bridge_group" == "$WORKSPACE_METADATA_GROUP" && "$bridge_group" != "docker" ]] || fail "publisher bridge group must be $WORKSPACE_METADATA_GROUP"
  [[ "$interval" =~ ^[0-9]+$ && "$interval" -ge 1 && "$interval" -le 300 ]] || fail "publisher refresh interval must be between 1 and 300 seconds"
  [[ "$max_bytes" =~ ^[0-9]+$ && "$max_bytes" -gt 0 && "$max_bytes" -le 1048576 ]] || fail "publisher max snapshot bytes must be between 1 and 1048576"
  if [[ -n "$agent_dir" ]]; then
    [[ "$agent_dir" == /* && "$agent_dir" != /srv/pi* ]] || fail "publisher MOTO_AGENT_STATUS_DIR must be absolute and outside /srv/pi"
    if [[ "$agent_dir" == "$PUBLISHER_PROJECT_ROOT" || "$agent_dir" == "$PUBLISHER_PROJECT_ROOT"/* ]]; then
      fail "publisher MOTO_AGENT_STATUS_DIR must be outside the configured project root: $agent_dir"
    fi
    if [[ -n "$agent_group" ]]; then
      [[ "$agent_group" =~ ^[0-9]+$ && "$agent_group" != "0" ]] || fail "publisher MOTO_AGENT_STATUS_GROUP must be a numeric non-zero GID when configured"
    fi
    if path_has_symlink_component "$agent_dir"; then
      fail "publisher agent status directory must not contain symlink components: $agent_dir"
    fi
    if [[ "$check_files" -eq 1 ]]; then
      [[ -d "$agent_dir" && ! -L "$agent_dir" ]] || fail "publisher agent status directory is missing: $agent_dir"
    fi
    if [[ -d "$agent_dir" && ! -L "$agent_dir" ]]; then
      [[ "$(stat -c '%U' "$agent_dir")" == "$PUBLISHER_USER" ]] || fail "publisher agent status directory must be owned by $PUBLISHER_USER: $agent_dir"
      if [[ -z "$agent_group" ]]; then
        [[ "$(stat -c '%a' "$agent_dir")" == "700" ]] || fail "publisher owner-only MOTO_AGENT_STATUS_DIR must have mode 0700: $agent_dir"
      else
        [[ "$(stat -c '%a' "$agent_dir")" == "750" ]] || fail "publisher group-mode MOTO_AGENT_STATUS_DIR must have mode 0750: $agent_dir"
        [[ "$(stat -c '%g' "$agent_dir")" == "$agent_group" ]] || fail "publisher group-mode MOTO_AGENT_STATUS_DIR must belong to group $agent_group: $agent_dir"
      fi
    fi
  elif [[ -n "$agent_group" ]]; then
    fail "publisher MOTO_AGENT_STATUS_GROUP requires MOTO_AGENT_STATUS_DIR"
  fi
  if [[ "$check_files" -eq 1 ]]; then
    [[ -d "$bridge_dir" && ! -L "$bridge_dir" ]] || fail "publisher workspace bridge directory is missing: $bridge_dir"
    [[ "$(stat -c '%a' "$bridge_dir")" == "750" ]] || fail "publisher workspace bridge directory must have mode 0750: $bridge_dir"
    [[ "$(stat -c '%U' "$bridge_dir")" == "$PUBLISHER_USER" && "$(stat -c '%G' "$bridge_dir")" == "$WORKSPACE_METADATA_GROUP" ]] || fail "publisher workspace bridge directory must be owned by $PUBLISHER_USER:$WORKSPACE_METADATA_GROUP: $bridge_dir"
  fi
}

release_names() {
  local dir="$DEPLOY_ROOT/releases"
  [[ -d "$dir" ]] || return 0
  find "$dir" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -printf '%f\n' | sort
}

resolve_current_release() {
  local link="$DEPLOY_ROOT/current"
  [[ -L "$link" ]] || fail "current release symlink missing: $link"
  local target
  target="$(readlink -- "$link")"
  [[ "$target" == releases/* ]] || fail "current release symlink must be relative to releases/: $target"
  [[ "$target" != *..* ]] || fail "current release symlink contains traversal: $target"
  local resolved="$DEPLOY_ROOT/$target"
  [[ -d "$resolved" && ! -L "$resolved" ]] || fail "current release target missing: $resolved"
  printf '%s\n' "$resolved"
}

resolve_requested_release() {
  local releases_root
  releases_root="$(readlink -f -- "$DEPLOY_ROOT/releases")"
  if [[ -n "$RELEASE_ARG" ]]; then
    local candidate
    if [[ "$RELEASE_ARG" == */* || "$RELEASE_ARG" == "." || "$RELEASE_ARG" == ".." ]]; then
      candidate="$(readlink -f -- "$RELEASE_ARG")"
    else
      candidate="$(readlink -f -- "$DEPLOY_ROOT/releases/$RELEASE_ARG")"
    fi
    [[ "$candidate" == "$releases_root/"* ]] || fail "release must be inside $DEPLOY_ROOT/releases: $RELEASE_ARG"
    [[ -d "$candidate" && ! -L "$candidate" ]] || fail "release not found or symlinked: $RELEASE_ARG"
    printf '%s\n' "$candidate"
    return 0
  fi
  local names=()
  while IFS= read -r line; do
    [[ -n "$line" ]] && names+=("$line")
  done < <(release_names)
  if [[ ${#names[@]} -eq 1 ]]; then
    printf '%s\n' "$DEPLOY_ROOT/releases/${names[0]}"
  elif [[ -L "$DEPLOY_ROOT/current" ]]; then
    resolve_current_release
  else
    fail "multiple or no releases found; specify --release"
  fi
}

validate_installed_units() {
  [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]] || fail "API unit not installed or is symlink: $UNIT_API"
  [[ -f "$UNIT_COLLECTOR" && ! -L "$UNIT_COLLECTOR" ]] || fail "collector unit not installed or is symlink: $UNIT_COLLECTOR"
  [[ -f "$UNIT_PUBLISHER" && ! -L "$UNIT_PUBLISHER" ]] || fail "publisher unit not installed or is symlink: $UNIT_PUBLISHER"
  [[ "$(stat -c '%u:%g' "$UNIT_API")" == "0:0" ]] || fail "API unit must be root-owned"
  [[ "$(stat -c '%u:%g' "$UNIT_COLLECTOR")" == "0:0" ]] || fail "collector unit must be root-owned"
  [[ "$(stat -c '%u:%g' "$UNIT_PUBLISHER")" == "0:0" ]] || fail "publisher unit must be root-owned"
  for directive in NoNewPrivileges=yes PrivateTmp=yes ProtectSystem=strict ProtectHome=; do
    grep -q "^${directive}" "$UNIT_API" || fail "API unit missing $directive"
    grep -q "^${directive}" "$UNIT_COLLECTOR" || fail "collector unit missing $directive"
    grep -q "^${directive}" "$UNIT_PUBLISHER" || fail "publisher unit missing $directive"
  done
  grep -q '^ProtectHome=yes' "$UNIT_API" || fail "API unit must use ProtectHome=yes"
  grep -q '^ProtectHome=yes' "$UNIT_COLLECTOR" || fail "collector base unit must use ProtectHome=yes"
  grep -q '^ProtectHome=read-only' "$UNIT_PUBLISHER" || fail "publisher unit must restrict home to read-only"
  grep -q '^PrivateNetwork=yes' "$UNIT_PUBLISHER" || fail "publisher unit must disable network access"
  grep -q '^Environment=MOTO_WORKSPACE_REQUIRE_ISOLATION=1$' "$UNIT_PUBLISHER" || fail "publisher unit must require startup isolation"
  grep -q '^CapabilityBoundingSet=CAP_SETGID CAP_SETPCAP$' "$UNIT_PUBLISHER" || fail "publisher unit must bound capabilities to CAP_SETGID CAP_SETPCAP"
  grep -q '^AmbientCapabilities=CAP_SETGID CAP_SETPCAP$' "$UNIT_PUBLISHER" || fail "publisher unit must grant only transient CAP_SETGID CAP_SETPCAP"
  if grep -q '^SupplementaryGroups=' "$UNIT_PUBLISHER"; then
    fail "publisher unit must not rely on SupplementaryGroups= to remove user groups"
  fi
  grep -q '^RestrictAddressFamilies=AF_UNIX' "$UNIT_COLLECTOR" || fail "collector unit must restrict address families"
  grep -q '^RuntimeDirectory=moto-dev-center' "$UNIT_COLLECTOR" || fail "collector unit missing RuntimeDirectory"
  grep -q '^RuntimeDirectoryMode=0750' "$UNIT_COLLECTOR" || fail "collector unit missing 0750 runtime mode"
  if grep -q '^RuntimeDirectoryGroup=' "$UNIT_API" "$UNIT_COLLECTOR"; then
    fail "installed units must not use unsupported RuntimeDirectoryGroup directive"
  fi
  grep -q '^UMask=0077' "$UNIT_API" || fail "API unit must use restrictive UMask"
  grep -q '^UMask=0077' "$UNIT_COLLECTOR" || fail "collector unit must use restrictive UMask"
  grep -q "^User=${API_USER}$" "$UNIT_API" || fail "API unit user mismatch"
  grep -q "^Group=${API_USER}$" "$UNIT_API" || fail "API unit group mismatch"
  grep -q "^SupplementaryGroups=${SOCKET_GROUP}$" "$UNIT_API" || fail "API unit socket group mismatch"
  grep -q "^User=${COLLECTOR_USER}$" "$UNIT_COLLECTOR" || fail "collector unit user mismatch"
  grep -q "^Group=${SOCKET_GROUP}$" "$UNIT_COLLECTOR" || fail "collector unit socket group mismatch"
  grep -q "^SupplementaryGroups=${WORKSPACE_METADATA_GROUP}$" "$UNIT_COLLECTOR" || fail "collector unit workspace bridge group mismatch"
  grep -q "^User=${PUBLISHER_USER}$" "$UNIT_PUBLISHER" || fail "publisher unit user mismatch"
  grep -q "^Group=${WORKSPACE_METADATA_GROUP}$" "$UNIT_PUBLISHER" || fail "publisher unit group mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-workspace-publisher$" "$UNIT_PUBLISHER" || fail "publisher unit ExecStart mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-dev-center-api$" "$UNIT_API" || fail "API unit ExecStart mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-collector$" "$UNIT_COLLECTOR" || fail "collector unit ExecStart mismatch"
  if grep -Eq '^User=root|^Group=root' "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"; then
    fail "production units must not run as root"
  fi
  if grep -q 'docker.sock' "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"; then
    fail "production units must not reference a Docker socket"
  fi
  if grep -Eq '^SupplementaryGroups=.*\bdocker\b|^Group=docker' "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"; then
    fail "production units must not grant docker group membership"
  fi
  if grep -q "$AGENT_GROUP" "$UNIT_COLLECTOR"; then
    fail "collector unit must not use raw agent bridge group in bridge mode"
  fi
}

validate_installed_env_files() {
  local path label label_path
  for label_path in "API_ENV:$API_ENV" "COLLECTOR_ENV:$COLLECTOR_ENV" "PUBLISHER_ENV:$PUBLISHER_ENV"; do
    label="${label_path%%:*}"
    path="${label_path#*:}"
    [[ -f "$path" && ! -L "$path" ]] || fail "$label missing or symlink: $path"
    [[ "$(stat -c '%u:%g' "$path")" == "0:0" ]] || fail "$label must be root-owned: $path"
    [[ "$(stat -c '%a' "$path")" == "644" ]] || fail "$label must have mode 0644: $path"
  done
}

integration_dropin_path() {
  printf '%s/%s.d/10-integrations.conf\n' "$SYSTEMD_DIR" "moto-dev-center-collector.service"
}

validate_integration_dropin() {
  local content="$1" roots agent_dir path dropin expected=()
  roots="$(env_value "$content" MOTO_PROJECT_ROOTS)"
  agent_dir="$(env_value "$content" MOTO_AGENT_STATUS_DIR)"
  dropin="$(integration_dropin_path)"
  if [[ -n "$roots" ]]; then
    IFS=':' read -r -a root_array <<<"$roots"
    for path in "${root_array[@]}"; do expected+=("$path"); done
  fi
  [[ -n "$agent_dir" ]] && expected+=("$agent_dir")

  if [[ ${#expected[@]} -eq 0 ]]; then
    if [[ -e "$dropin" ]]; then
      fail "integration drop-in must be absent for system-monitoring-only config: $dropin"
    fi
    return 0
  fi
  [[ -f "$dropin" && ! -L "$dropin" ]] || fail "missing integration isolation drop-in: $dropin"
  [[ "$(stat -c '%u:%g' "$dropin")" == "0:0" ]] || fail "integration drop-in must be root-owned: $dropin"
  if grep -Eq '^BindPaths=' "$dropin"; then
    fail "integration drop-in must not use read-write BindPaths"
  fi
  local bound_path
  while IFS= read -r bound_path; do
    [[ -z "$bound_path" ]] && continue
    local allowed=0 item
    for item in "${expected[@]}"; do
      [[ "$bound_path" == "$item" ]] && allowed=1
    done
    [[ "$allowed" -eq 1 ]] || fail "integration drop-in binds unexpected path: $bound_path"
  done < <(awk -F= '/^BindReadOnlyPaths=/ {print $2}' "$dropin")
  local needs_home_tmpfs=0
  for path in "${expected[@]}"; do
    if [[ "$path" == /home/* || "$path" == /root/* ]]; then
      needs_home_tmpfs=1
    fi
    grep -Fxq "BindReadOnlyPaths=$path" "$dropin" || fail "integration drop-in is missing bind for $path"
  done
  if [[ "$needs_home_tmpfs" -eq 1 ]]; then
    grep -Fxq 'ProtectHome=tmpfs' "$dropin" || fail "integration drop-in must use ProtectHome=tmpfs for home paths (no home ACLs)"
  fi
}


render_unit() {
  local template="$1" output="$2" current_path="${3:-$DEPLOY_ROOT/current}"
  local home value
  home="$(human_home)"
  for value in "$DEPLOY_ROOT" "$ETC_DIR" "$RUNTIME_DIR" "$COLLECTOR_USER" "$API_USER" "$SOCKET_GROUP" "$AGENT_GROUP" "$WORKSPACE_METADATA_GROUP" "$PUBLISHER_USER" "$current_path" "${home:-/nonexistent}"; do
    [[ "$value" != *$'\n'* && "$value" != *$'\r'* && "$value" != *'|'* && "$value" != *'&'* ]] || fail "unsafe unit template substitution value: $value"
  done
  sed \
    -e "s|@DEPLOY_ROOT@/current|${current_path}|g" \
    -e "s|@DEPLOY_ROOT@|${DEPLOY_ROOT}|g" \
    -e "s|@ETC_DIR@|${ETC_DIR}|g" \
    -e "s|@RUNTIME_DIR@|${RUNTIME_DIR}|g" \
    -e "s|@COLLECTOR_USER@|${COLLECTOR_USER}|g" \
    -e "s|@API_USER@|${API_USER}|g" \
    -e "s|@SOCKET_GROUP@|${SOCKET_GROUP}|g" \
    -e "s|@AGENT_GROUP@|${AGENT_GROUP}|g" \
    -e "s|@WORKSPACE_METADATA_GROUP@|${WORKSPACE_METADATA_GROUP}|g" \
    -e "s|@PUBLISHER_USER@|${PUBLISHER_USER}|g" \
    -e "s|@USER_HOME@|${home:-/nonexistent}|g" \
    "$template" > "$output"
}

validate_existing_unit_paths() {
  [[ ! -L "$UNIT_API" ]] || fail "existing API unit must not be a symlink: $UNIT_API"
  [[ ! -L "$UNIT_COLLECTOR" ]] || fail "existing collector unit must not be a symlink: $UNIT_COLLECTOR"
  [[ ! -L "$UNIT_PUBLISHER" ]] || fail "existing publisher unit must not be a symlink: $UNIT_PUBLISHER"
}

validate_unit_templates() {
  local tmp_dir api_tmp collector_tmp publisher_tmp
  tmp_dir="$(mktemp -d)"
  api_tmp="$tmp_dir/moto-dev-center-api.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  publisher_tmp="$tmp_dir/moto-dev-center-workspace-publisher.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-workspace-publisher.service" "$publisher_tmp"
  # Full systemd-analyze verification requires the activated ExecStart path and
  # runs transactionally after release activation (with rollback on failure).
  rm -rf -- "$tmp_dir"
}

validate_units_for_release() {
  local release_dir="$1" tmp_dir api_tmp collector_tmp publisher_tmp
  command -v systemd-analyze >/dev/null 2>&1 || return 0
  tmp_dir="$(mktemp -d)"
  api_tmp="$tmp_dir/moto-dev-center-api.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  publisher_tmp="$tmp_dir/moto-dev-center-workspace-publisher.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_tmp" "$release_dir"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp" "$release_dir"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-workspace-publisher.service" "$publisher_tmp" "$release_dir"
  if ! systemd-analyze verify "$api_tmp" "$collector_tmp" "$publisher_tmp"; then
    rm -rf -- "$tmp_dir"
    fail "systemd unit verification failed before activation"
  fi
  rm -rf -- "$tmp_dir"
}

activate_release() {
  local release_dir="$1"
  local release_name
  release_name="$(basename -- "$release_dir")"
  local tmp_link="$DEPLOY_ROOT/.current.tmp.$$"
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] atomically switch $DEPLOY_ROOT/current -> releases/$release_name"
    return 0
  fi
  ln -s "releases/$release_name" "$tmp_link"
  [[ "$(id -u)" -eq 0 ]] && chown -h 0:0 "$tmp_link"
  mv -Tf "$tmp_link" "$DEPLOY_ROOT/current"
}

ensure_group() {
  local group="$1"
  if ! getent group "$group" >/dev/null 2>&1; then
    run_or_print groupadd --system "$group"
    if [[ "$DRY_RUN" -ne 1 ]]; then TX_CREATED_GROUPS+=("$group"); fi
  fi
}

ensure_user() {
  local user="$1" primary_group="$2"
  if ! id -u "$user" >/dev/null 2>&1; then
    local shell="/usr/sbin/nologin"
    [[ -x "$shell" ]] || shell="/bin/false"
    run_or_print useradd --system --no-create-home --home-dir /nonexistent --shell "$shell" --gid "$primary_group" "$user"
    if [[ "$DRY_RUN" -ne 1 ]]; then TX_CREATED_USERS+=("$user"); fi
  fi
}

install_env_file_if_missing() {
  local path="$1" content="$2"
  if [[ -e "$path" || -L "$path" ]]; then
    [[ ! -L "$path" && -f "$path" ]] || fail "existing environment path must be a regular non-symlink file: $path"
    [[ "$(stat -c '%u' "$path")" == "$(id -u)" ]] || fail "existing environment file must be owned by the deploying user: $path"
    local mode
    mode="$(stat -c '%a' -- "$path")"
    [[ $(( 8#$mode & 8#022 )) -eq 0 ]] || fail "existing environment file must not be group/world writable: $path"
    info "preserving existing environment file: $path"
    return 0
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] write $path (0644 root:root)"
    return 0
  fi
  local tmp
  tmp="$(mktemp --tmpdir="$ETC_DIR" .env.XXXXXX)"
  printf '%s\n' "$content" > "$tmp"
  chmod 0600 "$tmp"
  if [[ "$path" == "$API_ENV" ]]; then TX_CREATED_ENV_API=1
  elif [[ "$path" == "$COLLECTOR_ENV" ]]; then TX_CREATED_ENV_COLLECTOR=1
  elif [[ "$path" == "$PUBLISHER_ENV" ]]; then TX_CREATED_ENV_PUBLISHER=1
  fi
  install -m 0644 -o 0 -g 0 "$tmp" "$path"
  rm -f -- "$tmp"
}

write_root_env_file() {
  local path="$1" content="$2" label="$3" existed=0
  if [[ -e "$path" || -L "$path" ]]; then
    existed=1
    [[ ! -L "$path" && -f "$path" ]] || fail "$label must be a regular non-symlink file: $path"
    [[ "$(stat -c '%u' "$path")" == "$(id -u)" ]] || fail "$label must be owned by the deploying user: $path"
    local mode
    mode="$(stat -c '%a' -- "$path")"
    [[ $(( 8#$mode & 8#022 )) -eq 0 ]] || fail "$label must not be group/world writable: $path"
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] update $path ($label)"
    return 0
  fi
  local tmp
  tmp="$(mktemp --tmpdir="$ETC_DIR" .env.XXXXXX)"
  printf '%s\n' "$content" > "$tmp"
  chmod 0600 "$tmp"
  if [[ "$existed" -eq 0 ]]; then
    if [[ "$path" == "$API_ENV" ]]; then TX_CREATED_ENV_API=1
    elif [[ "$path" == "$COLLECTOR_ENV" ]]; then TX_CREATED_ENV_COLLECTOR=1
    elif [[ "$path" == "$PUBLISHER_ENV" ]]; then TX_CREATED_ENV_PUBLISHER=1
    fi
  fi
  install -m 0644 -o 0 -g 0 "$tmp" "$path"
  rm -f -- "$tmp"
}

install_units() {
  local skip_verify="${1:-0}" tmp_dir api_tmp collector_tmp publisher_tmp
  tmp_dir="$(mktemp -d)"
  api_tmp="$tmp_dir/moto-dev-center-api.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  publisher_tmp="$tmp_dir/moto-dev-center-workspace-publisher.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-workspace-publisher.service" "$publisher_tmp"
  if [[ "$skip_verify" -ne 1 ]] && command -v systemd-analyze >/dev/null 2>&1; then
    # Keep all diagnostics/warnings visible; never suppress verification output.
    if ! systemd-analyze verify "$api_tmp" "$collector_tmp" "$publisher_tmp"; then
      rm -rf -- "$tmp_dir"
      fail "systemd unit verification failed"
    fi
  fi
  if [[ -L "$UNIT_API" || -L "$UNIT_COLLECTOR" || -L "$UNIT_PUBLISHER" ]]; then
    rm -rf -- "$tmp_dir"
    fail "existing unit paths must not be symlinks"
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] install $UNIT_API and $UNIT_COLLECTOR and $UNIT_PUBLISHER"
  else
    install -m 0644 -o 0 -g 0 "$api_tmp" "$UNIT_API"
    install -m 0644 -o 0 -g 0 "$collector_tmp" "$UNIT_COLLECTOR"
    install -m 0644 -o 0 -g 0 "$publisher_tmp" "$UNIT_PUBLISHER"
  fi
  rm -rf -- "$tmp_dir"
}

status_summary() {
  echo "deployment_root=${DEPLOY_ROOT}"
  if [[ -L "$DEPLOY_ROOT/current" ]]; then
    echo "current_release=$(readlink -f -- "$DEPLOY_ROOT/current")"
  else
    echo "current_release=missing"
  fi
  if [[ -f "$API_ENV" ]]; then
    echo "api_host=$(env_value "$(cat "$API_ENV")" MOTO_DEV_CENTER_HOST)"
    echo "api_port=$(env_value "$(cat "$API_ENV")" MOTO_DEV_CENTER_PORT)"
    echo "static_dir=$(env_value "$(cat "$API_ENV")" MOTO_DEV_CENTER_STATIC_DIR)"
  fi
  if [[ -f "$COLLECTOR_ENV" ]]; then
    echo "collector_socket=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_COLLECTOR_SOCKET)"
    echo "collector_socket_group=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_COLLECTOR_SOCKET_GROUP)"
    echo "docker_enabled=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_DOCKER_ENABLED)"
    echo "project_roots=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_PROJECT_ROOTS)"
    echo "agent_status_dir=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_AGENT_STATUS_DIR)"
    echo "workspace_metadata_dir=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_WORKSPACE_METADATA_DIR)"
    echo "workspace_metadata_group=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_WORKSPACE_METADATA_GROUP)"
    echo "workspace_metadata_owner_uid=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_WORKSPACE_METADATA_OWNER_UID)"
  fi
  if [[ -f "$PUBLISHER_ENV" ]]; then
    echo "publisher_project_roots=$(env_value "$(cat "$PUBLISHER_ENV")" MOTO_PROJECT_ROOTS)"
    echo "publisher_metadata_dir=$(env_value "$(cat "$PUBLISHER_ENV")" MOTO_WORKSPACE_METADATA_DIR)"
    echo "publisher_agent_status_dir=$(env_value "$(cat "$PUBLISHER_ENV")" MOTO_AGENT_STATUS_DIR)"
  fi
  if [[ -e "$RUNTIME_DIR" ]]; then
    echo "runtime_dir_mode=$(stat -c '%a' "$RUNTIME_DIR") owner=$(stat -c '%U:%G' "$RUNTIME_DIR")"
  fi
  if [[ -S "$SOCKET_PATH" ]]; then
    echo "socket_mode=$(stat -c '%a' "$SOCKET_PATH") owner=$(stat -c '%U:%G' "$SOCKET_PATH")"
  fi
  if [[ -e "$WORKSPACE_METADATA_DIR" ]]; then
    echo "workspace_metadata_dir_mode=$(stat -c '%a' "$WORKSPACE_METADATA_DIR") owner=$(stat -c '%U:%G' "$WORKSPACE_METADATA_DIR")"
  fi
  for unit in moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service; do
    if command -v systemctl >/dev/null 2>&1; then
      echo "unit_${unit}_enabled=$(systemctl is-enabled "$unit" 2>/dev/null || echo unknown)"
      echo "unit_${unit}_active=$(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
    fi
  done
  if [[ -n "$(human_home)" ]]; then
    echo "human_user=${HUMAN_USER} home=$(human_home)"
  fi
}

verify_production() {
  local release_dir api_content collector_content publisher_content failures=0
  release_dir="$(resolve_requested_release)"
  validate_deploy_paths || failures=$((failures + 1))
  validate_service_config || failures=$((failures + 1))
  validate_release_dir "$release_dir" || failures=$((failures + 1))
  validate_installed_env_files || failures=$((failures + 1))
  [[ -f "$API_ENV" ]] || fail "missing installed API env: $API_ENV"
  [[ -f "$COLLECTOR_ENV" ]] || fail "missing installed collector env: $COLLECTOR_ENV"
  [[ -f "$PUBLISHER_ENV" ]] || fail "missing installed publisher env: $PUBLISHER_ENV"
  api_content="$(cat "$API_ENV")"
  collector_content="$(cat "$COLLECTOR_ENV")"
  publisher_content="$(cat "$PUBLISHER_ENV")"
  validate_api_env_content "$api_content" 1 || failures=$((failures + 1))
  validate_collector_env_content "$collector_content" 1 || failures=$((failures + 1))
  validate_publisher_env_content "$publisher_content" 1 || failures=$((failures + 1))
  validate_integration_dropin "$collector_content" || failures=$((failures + 1))
  validate_installed_units || failures=$((failures + 1))

  local api_bin collector_bin publisher_bin port
  api_bin="$DEPLOY_ROOT/current/bin/moto-dev-center-api"
  collector_bin="$DEPLOY_ROOT/current/bin/moto-collector"
  publisher_bin="$DEPLOY_ROOT/current/bin/moto-workspace-publisher"
  [[ -x "$api_bin" && -x "$collector_bin" && -x "$publisher_bin" ]] || { echo "current release binaries missing" >&2; failures=$((failures + 1)); }
  port="$(env_value "$api_content" MOTO_DEV_CENTER_PORT)"

  local user
  for user in "$API_USER" "$COLLECTOR_USER"; do
    if ! id -u "$user" >/dev/null 2>&1; then
      echo "missing service user: $user" >&2; failures=$((failures + 1)); continue
    fi
    if [[ "$(id -u "$user")" -eq 0 ]]; then
      echo "service user must not be root: $user" >&2; failures=$((failures + 1))
    fi
    if id -nG "$user" | tr ' ' '\n' | grep -Fxq docker; then
      echo "service user has forbidden docker group membership: $user" >&2; failures=$((failures + 1))
    fi
  done
  if ! id -u "$PUBLISHER_USER" >/dev/null 2>&1; then
    echo "missing workspace publisher user: $PUBLISHER_USER" >&2; failures=$((failures + 1))
  elif [[ "$(id -u "$PUBLISHER_USER")" -eq 0 ]]; then
    echo "workspace publisher must not be root: $PUBLISHER_USER" >&2; failures=$((failures + 1))
  fi
  if [[ "$API_USER" == "$COLLECTOR_USER" || "$PUBLISHER_USER" == "$API_USER" || "$PUBLISHER_USER" == "$COLLECTOR_USER" ]]; then
    echo "API, collector, and publisher must use distinct running identities" >&2; failures=$((failures + 1))
  fi
  local socket_members agent_members
  socket_members="$(getent group "$SOCKET_GROUP" 2>/dev/null | cut -d: -f4 || true)"
  while IFS= read -r member; do
    [[ -z "$member" ]] && continue
    if [[ "$member" != "$API_USER" && "$member" != "$COLLECTOR_USER" ]]; then
      echo "unexpected member in socket group $SOCKET_GROUP: $member" >&2; failures=$((failures + 1))
    fi
  done <<<"$(tr ',' '\n' <<<"$socket_members")"
  agent_members="$(getent group "$AGENT_GROUP" 2>/dev/null | cut -d: -f4 || true)"
  while IFS= read -r member; do
    [[ -z "$member" ]] && continue
    if [[ "$member" != "$COLLECTOR_USER" && "$member" != "$HUMAN_USER" ]]; then
      echo "unexpected member in agent bridge group $AGENT_GROUP: $member" >&2; failures=$((failures + 1))
    fi
  done <<<"$(tr ',' '\n' <<<"$agent_members")"
  if id -u "$API_USER" >/dev/null 2>&1 && ! id -nG "$API_USER" | tr ' ' '\n' | grep -Fxq "$SOCKET_GROUP"; then
    echo "API user is not in restricted socket group $SOCKET_GROUP" >&2; failures=$((failures + 1))
  fi
  if id -u "$COLLECTOR_USER" >/dev/null 2>&1; then
    if [[ "$(id -gn "$COLLECTOR_USER")" != "$SOCKET_GROUP" ]]; then
      echo "collector primary group must be $SOCKET_GROUP" >&2; failures=$((failures + 1))
    fi
    if id -nG "$API_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AGENT_GROUP"; then
      echo "API user must not be in agent bridge group $AGENT_GROUP" >&2; failures=$((failures + 1))
    fi
  fi

  if [[ ! -d "$RUNTIME_DIR" ]]; then
    echo "runtime directory missing: $RUNTIME_DIR" >&2; failures=$((failures + 1))
  else
    [[ "$(stat -c '%a' "$RUNTIME_DIR")" == "750" ]] || { echo "runtime directory must be 0750" >&2; failures=$((failures + 1)); }
    [[ "$(stat -c '%U' "$RUNTIME_DIR")" == "$COLLECTOR_USER" ]] || { echo "runtime directory owner must be $COLLECTOR_USER" >&2; failures=$((failures + 1)); }
    [[ "$(stat -c '%G' "$RUNTIME_DIR")" == "$SOCKET_GROUP" ]] || { echo "runtime directory group must be $SOCKET_GROUP" >&2; failures=$((failures + 1)); }
  fi
  if [[ ! -S "$SOCKET_PATH" ]]; then
    echo "collector socket missing: $SOCKET_PATH" >&2; failures=$((failures + 1))
  else
    [[ "$(stat -c '%a' "$SOCKET_PATH")" == "660" ]] || { echo "collector socket must be 0660" >&2; failures=$((failures + 1)); }
    [[ "$(stat -c '%U' "$SOCKET_PATH")" == "$COLLECTOR_USER" ]] || { echo "socket owner must be $COLLECTOR_USER" >&2; failures=$((failures + 1)); }
    [[ "$(stat -c '%G' "$SOCKET_PATH")" == "$SOCKET_GROUP" ]] || { echo "socket group must be $SOCKET_GROUP" >&2; failures=$((failures + 1)); }
    if [[ "$(id -u)" -eq 0 ]] && command -v runuser >/dev/null 2>&1; then
      if runuser -u nobody -- test -e "$SOCKET_PATH" 2>/dev/null; then
        echo "unauthorized local user can traverse/access collector socket" >&2; failures=$((failures + 1))
      fi
    fi
  fi

  if [[ ! -d "$WORKSPACE_METADATA_DIR" ]]; then
    echo "workspace metadata bridge directory missing: $WORKSPACE_METADATA_DIR" >&2; failures=$((failures + 1))
  else
    [[ "$(stat -c '%a' "$WORKSPACE_METADATA_DIR")" == "750" ]] || { echo "workspace bridge directory must be 0750" >&2; failures=$((failures + 1)); }
    [[ "$(stat -c '%U' "$WORKSPACE_METADATA_DIR")" == "$PUBLISHER_USER" ]] || { echo "workspace bridge owner must be $PUBLISHER_USER" >&2; failures=$((failures + 1)); }
    [[ "$(stat -c '%G' "$WORKSPACE_METADATA_DIR")" == "$WORKSPACE_METADATA_GROUP" ]] || { echo "workspace bridge group must be $WORKSPACE_METADATA_GROUP" >&2; failures=$((failures + 1)); }
    if [[ -e "$WORKSPACE_METADATA_DIR/snapshot.json" || -L "$WORKSPACE_METADATA_DIR/snapshot.json" ]]; then
      [[ -f "$WORKSPACE_METADATA_DIR/snapshot.json" && ! -L "$WORKSPACE_METADATA_DIR/snapshot.json" ]] || { echo "workspace bridge snapshot must be a regular non-symlink file" >&2; failures=$((failures + 1)); }
      if [[ -f "$WORKSPACE_METADATA_DIR/snapshot.json" && ! -L "$WORKSPACE_METADATA_DIR/snapshot.json" ]]; then
        [[ "$(stat -c '%a' "$WORKSPACE_METADATA_DIR/snapshot.json")" == "640" ]] || { echo "workspace bridge snapshot must have mode 0640" >&2; failures=$((failures + 1)); }
        [[ "$(stat -c '%U' "$WORKSPACE_METADATA_DIR/snapshot.json")" == "$PUBLISHER_USER" ]] || { echo "workspace bridge snapshot owner must be $PUBLISHER_USER" >&2; failures=$((failures + 1)); }
        [[ "$(stat -c '%G' "$WORKSPACE_METADATA_DIR/snapshot.json")" == "$WORKSPACE_METADATA_GROUP" ]] || { echo "workspace bridge snapshot group must be $WORKSPACE_METADATA_GROUP" >&2; failures=$((failures + 1)); }
      fi
    fi
  fi
  if ! id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$WORKSPACE_METADATA_GROUP"; then
    echo "collector must be in workspace metadata bridge group $WORKSPACE_METADATA_GROUP" >&2; failures=$((failures + 1))
  fi
  if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AGENT_GROUP"; then
    echo "collector must not retain raw agent bridge group $AGENT_GROUP in workspace bridge mode" >&2; failures=$((failures + 1))
  fi
  if command -v systemctl >/dev/null 2>&1; then
    for unit in moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service; do
      systemctl is-enabled --quiet "$unit" || { echo "unit is not enabled: $unit" >&2; failures=$((failures + 1)); }
      systemctl is-active --quiet "$unit" || { echo "unit is not active: $unit" >&2; failures=$((failures + 1)); }
    done
  fi

  if command -v ss >/dev/null 2>&1; then
    local listeners
    listeners="$(ss -H -ltn "sport = :$port" 2>/dev/null || true)"
    [[ -n "$listeners" ]] || { echo "no API listener found on port $port" >&2; failures=$((failures + 1)); }
    while read -r _ _ _ local_addr _; do
      [[ -n "$local_addr" ]] || continue
      case "$local_addr" in
        127.0.0.1:*|"[::1]:"*) ;;
        *) echo "API listener is not loopback-only: $local_addr" >&2; failures=$((failures + 1)) ;;
      esac
    done <<<"$listeners"
  else
    echo "ss unavailable; cannot verify loopback listener" >&2; failures=$((failures + 1))
  fi

  if command -v curl >/dev/null 2>&1; then
    local health collector_status
    health="$(curl -fsS --max-time 3 "http://127.0.0.1:${port}/api/health" 2>/dev/null || true)"
    if ! grep -q '"status":"ok"' <<<"$health"; then
      echo "API health check failed on loopback" >&2; failures=$((failures + 1))
    fi
    collector_status="$(curl -fsS --max-time 3 "http://127.0.0.1:${port}/api/collector/status" 2>/dev/null || true)"
    if ! grep -q '"environment":"host"' <<<"$collector_status"; then
      echo "native host provenance not confirmed by collector status" >&2; failures=$((failures + 1))
    fi
  else
    echo "curl unavailable; cannot verify API health" >&2; failures=$((failures + 1))
  fi

  if command -v tailscale >/dev/null 2>&1; then
    local serve funnel
    serve="$(tailscale serve status 2>&1 || true)"
    if ! grep -q 'https://' <<<"$serve"; then
      echo "Tailscale Serve HTTPS is not configured/active" >&2; failures=$((failures + 1))
    fi
    funnel="$(tailscale funnel status 2>&1 || true)"
    if grep -qi 'funnel on\|funnel is on' <<<"$funnel"; then
      echo "Tailscale Funnel must remain disabled" >&2; failures=$((failures + 1))
    fi
  else
    echo "tailscale CLI unavailable; HTTPS tailnet access is an explicit host prerequisite" >&2
    failures=$((failures + 1))
  fi

  local access_args=()
  local roots agent_dir
  roots="$(env_value "$collector_content" MOTO_PROJECT_ROOTS)"
  agent_dir="$(env_value "$collector_content" MOTO_AGENT_STATUS_DIR)"
  if [[ -n "$roots" ]]; then
    IFS=':' read -r -a root_array <<<"$roots"
    for r in "${root_array[@]}"; do access_args+=(--root "$r"); done
  fi
  [[ -n "$agent_dir" ]] && access_args+=(--bridge "$agent_dir")
  if [[ "$ACCEPT_EFFECTIVE_READ_RISK" -eq 1 ]]; then
    access_args+=(--accept-effective-read-risk)
  fi
  "$SCRIPT_DIR/access-manage.sh" verify --collector-user "$COLLECTOR_USER" --human-user "$HUMAN_USER" --bridge-group "$AGENT_GROUP" "${access_args[@]}" || failures=$((failures + 1))

  bash "$SCRIPT_DIR/verify-publisher-isolation.sh" \
    --publisher-user "$PUBLISHER_USER" \
    --bridge-group "$WORKSPACE_METADATA_GROUP" || failures=$((failures + 1))

  if [[ "$failures" -ne 0 ]]; then
    fail "production verification failed with $failures issue(s)"
  fi
  info "production verification passed"
}

do_validate() {
  if [[ "$SOURCE_ROOT_SET" -eq 1 || "$ARTIFACT_ONLY" -eq 1 ]]; then
    [[ "$SOURCE_ROOT_SET" -eq 1 ]] || fail "--artifact-only requires --source-root"
    local source_release
    source_release="$(resolve_source_release "$SOURCE_ROOT")"
    validate_artifact_release "$source_release"
    return 0
  fi
  local release_dir api_content collector_content
  validate_deploy_paths
  validate_service_config
  release_dir="$(resolve_requested_release)"
  validate_env_path_existing "$API_ENV" "API environment file"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  validate_env_path_existing "$PUBLISHER_ENV" "publisher environment file"
  if [[ -f "$API_ENV" ]]; then api_content="$(cat "$API_ENV")"; else api_content="$(api_env_content)"; fi
  if [[ -f "$COLLECTOR_ENV" ]]; then collector_content="$(cat "$COLLECTOR_ENV")"; else collector_content="$(collector_env_content)"; fi
  local publisher_content
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(migrate_publisher_env_content "$(cat "$PUBLISHER_ENV")")"; else publisher_content="$(publisher_env_content)"; fi
  validate_release_dir "$release_dir"
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_content" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_integration_dropin "$collector_content"
  info "configuration validation passed"
}
do_install() {
  [[ "$ARTIFACT_ONLY" -eq 0 ]] || fail "--artifact-only is only valid with validate"
  require_root
  validate_deploy_paths
  validate_service_config
  local release_dir api_content collector_content source_release=""
  if [[ "$SOURCE_ROOT_SET" -eq 1 ]]; then
    source_release="$(resolve_source_release "$SOURCE_ROOT")"
    validate_release_structure "$source_release"
    release_dir="$DEPLOY_ROOT/releases/$(basename -- "$source_release")"
    if [[ -e "$release_dir" || -L "$release_dir" ]]; then
      fail "release already installed at $release_dir; use upgrade/rollback instead"
    fi
  else
    release_dir="$(resolve_requested_release)"
    validate_release_dir "$release_dir"
  fi
  validate_env_path_existing "$API_ENV" "API environment file"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  validate_env_path_existing "$PUBLISHER_ENV" "publisher environment file"
  if [[ -f "$API_ENV" ]]; then api_content="$(cat "$API_ENV")"; else api_content="$(api_env_content)"; fi
  if [[ -f "$COLLECTOR_ENV" ]]; then collector_content="$(cat "$COLLECTOR_ENV")"; else collector_content="$(collector_env_content)"; fi
  local publisher_content
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(migrate_publisher_env_content "$(cat "$PUBLISHER_ENV")")"; else publisher_content="$(publisher_env_content)"; fi
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_content" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_integration_dropin "$collector_content"
  validate_existing_unit_paths
  validate_unit_templates
  if [[ ! -f "$COLLECTOR_ENV" ]]; then
    info "collector direct workspace sources remain system-monitoring-only (blank roots/Pi); publisher bridge configured"
  fi

  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] validate before service changes passed"
    if [[ "$SOURCE_ROOT_SET" -eq 1 ]]; then
      info "[dry-run] copy $source_release root-owned into $release_dir before activation"
    fi
    info "[dry-run] verify rendered units with systemd-analyze after release activation"
  else
    begin_install_tx
    for cmd in install useradd usermod groupadd getent sha256sum cp chown find mktemp; do
      command -v "$cmd" >/dev/null 2>&1 || fail "host prerequisite command missing: $cmd"
    done
    install -d -m 0755 -o 0 -g 0 "$DEPLOY_ROOT" "$DEPLOY_ROOT/releases" "$ETC_DIR" "$SYSTEMD_DIR"
    if [[ "$SOURCE_ROOT_SET" -eq 1 ]]; then
      stage_source_release "$source_release"
      release_dir="$STAGED_RELEASE_DIR"
    fi
    if [[ ! -e "$RUNTIME_DIR" ]]; then TX_CREATED_RUNTIME_DIR=1; fi
  fi
  ensure_group "$SOCKET_GROUP"
  ensure_group "$AGENT_GROUP"
  ensure_group "$WORKSPACE_METADATA_GROUP"
  ensure_group "$API_USER"
  ensure_user "$COLLECTOR_USER" "$SOCKET_GROUP"
  ensure_user "$API_USER" "$API_USER"
  run_or_print usermod -g "$SOCKET_GROUP" "$COLLECTOR_USER"
  run_or_print usermod -aG "$SOCKET_GROUP" "$API_USER"
  run_or_print usermod -aG "$WORKSPACE_METADATA_GROUP" "$COLLECTOR_USER"
  run_or_print install -d -m 0750 -o "$COLLECTOR_USER" -g "$SOCKET_GROUP" "$RUNTIME_DIR"
  if [[ ! -e "$WORKSPACE_METADATA_DIR" && ! -L "$WORKSPACE_METADATA_DIR" ]]; then
    TX_CREATED_WORKSPACE_METADATA_DIR=1
  fi
  run_or_print install -d -m 0750 -o "$PUBLISHER_USER" -g "$WORKSPACE_METADATA_GROUP" "$WORKSPACE_METADATA_DIR"
  install_env_file_if_missing "$API_ENV" "$api_content"
  install_env_file_if_missing "$COLLECTOR_ENV" "$collector_content"
  install_env_file_if_missing "$PUBLISHER_ENV" "$publisher_content"
  activate_release "$release_dir"
  install_units
  if [[ "$NO_START" -ne 1 && "$DRY_RUN" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to enable services"
    systemctl daemon-reload
    systemctl enable --now moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service
  elif [[ "$DRY_RUN" -eq 1 ]]; then
    if [[ "$NO_START" -eq 1 ]]; then
      info "[dry-run] --no-start: skip systemctl daemon-reload/enable/start"
    else
      info "[dry-run] systemctl daemon-reload; systemctl enable --now moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service"
    fi
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "dry-run complete for $(basename -- "$release_dir")"
  else
    mark_install_tx_success
    info "install complete for $(basename -- "$release_dir")"
  fi
}

do_upgrade() {
  [[ "$ARTIFACT_ONLY" -eq 0 ]] || fail "--artifact-only is only valid with validate"
  require_root
  validate_deploy_paths
  validate_service_config
  local release_dir source_release="" api_content collector_content publisher_content
  [[ -f "$API_ENV" ]] || fail "not installed: missing $API_ENV"
  [[ -f "$COLLECTOR_ENV" ]] || fail "not installed: missing $COLLECTOR_ENV"
  validate_env_path_existing "$API_ENV" "API environment file"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  validate_env_path_existing "$PUBLISHER_ENV" "publisher environment file"
  if [[ "$SOURCE_ROOT_SET" -eq 1 ]]; then
    source_release="$(resolve_source_release "$SOURCE_ROOT")"
    validate_release_structure "$source_release"
    release_dir="$DEPLOY_ROOT/releases/$(basename -- "$source_release")"
    if [[ -e "$release_dir" || -L "$release_dir" ]]; then
      fail "release already installed at $release_dir; use rollback or a distinct new release"
    fi
  else
    release_dir="$(resolve_requested_release)"
    validate_release_dir "$release_dir"
  fi
  api_content="$(cat "$API_ENV")"
  collector_content="$(migrate_collector_env_content "$(cat "$COLLECTOR_ENV")")"
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(migrate_publisher_env_content "$(cat "$PUBLISHER_ENV")")"; else publisher_content="$(publisher_env_content)"; fi
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_content" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_integration_dropin "$collector_content"
  validate_existing_unit_paths
  validate_unit_templates

  if [[ "$DRY_RUN" -eq 1 ]]; then
    if [[ "$SOURCE_ROOT_SET" -eq 1 ]]; then
      info "[dry-run] stage unprivileged packaged release $source_release root-owned into $release_dir"
      info "[dry-run] validate staged release assets/checksums/binary compatibility before activation"
    else
      info "[dry-run] validate release $release_dir before activation"
    fi
    info "[dry-run] migrate collector/publisher env with managed bridge/isolation keys (preserve existing keys)"
    info "[dry-run] verify rendered units for $release_dir with systemd-analyze before activation"
    info "[dry-run] atomically activate $(basename -- "$release_dir") only after validation passes"
    if [[ "$NO_START" -ne 1 ]]; then
      info "[dry-run] systemctl daemon-reload; systemctl restart moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service"
    fi
    info "dry-run upgrade complete for $(basename -- "$release_dir")"
    return 0
  fi

  begin_install_tx
  if [[ "$SOURCE_ROOT_SET" -eq 1 ]]; then
    stage_source_release "$source_release"
    release_dir="$STAGED_RELEASE_DIR"
  fi
  validate_release_dir "$release_dir"
  ensure_group "$WORKSPACE_METADATA_GROUP"
  run_or_print usermod -aG "$WORKSPACE_METADATA_GROUP" "$COLLECTOR_USER"
  if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AGENT_GROUP"; then
    run_or_print usermod -rG "$AGENT_GROUP" "$COLLECTOR_USER" || true
  fi
  if [[ ! -e "$WORKSPACE_METADATA_DIR" && ! -L "$WORKSPACE_METADATA_DIR" ]]; then
    TX_CREATED_WORKSPACE_METADATA_DIR=1
  fi
  install -d -m 0750 -o "$PUBLISHER_USER" -g "$WORKSPACE_METADATA_GROUP" "$WORKSPACE_METADATA_DIR"
  # Bridge/isolation keys are added additively while preserving existing operator keys.
  write_root_env_file "$COLLECTOR_ENV" "$collector_content" "collector environment file"
  write_root_env_file "$PUBLISHER_ENV" "$publisher_content" "publisher environment file"
  # Validate all rendered units against the staged release before touching current.
  validate_units_for_release "$release_dir"
  activate_release "$release_dir"
  install_units 1
  if [[ "$NO_START" -ne 1 ]]; then
    capture_service_state_for_upgrade
    TX_SERVICE_STATE_MODIFIED=1
    systemctl daemon-reload
    if [[ "$TX_PREV_COLLECTOR_ENABLED" -eq 1 && "$TX_PREV_API_ENABLED" -eq 1 ]]; then
      systemctl enable moto-dev-center-workspace-publisher.service
    fi
    systemctl restart moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service
  fi
  mark_install_tx_success
  info "upgrade complete to $(basename -- "$release_dir"); previous releases retained"
}
do_rollback() {
  [[ "$ARTIFACT_ONLY" -eq 0 ]] || fail "--artifact-only is only valid with validate"
  [[ "$SOURCE_ROOT_SET" -eq 0 ]] || fail "--source-root is not supported by rollback"
  require_root
  validate_deploy_paths
  validate_service_config
  local target=""
  if [[ -n "$RELEASE_ARG" ]]; then
    target="$(resolve_requested_release)"
  else
    local current_name=""
    if [[ -L "$DEPLOY_ROOT/current" ]]; then current_name="$(basename -- "$(readlink -f -- "$DEPLOY_ROOT/current")")"; fi
    while IFS= read -r line; do
      if [[ -n "$line" && "$line" != "$current_name" ]]; then
        target="$DEPLOY_ROOT/releases/$line"
        break
      fi
    done < <(find "$DEPLOY_ROOT/releases" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -printf '%T@ %f\n' 2>/dev/null | sort -rn | awk '{print $2}')
  fi
  [[ -n "$target" && -d "$target" ]] || fail "no retained rollback release found"
  local target_has_publisher=0
  if [[ -x "$target/bin/moto-workspace-publisher" ]]; then target_has_publisher=1; fi
  if [[ "$target_has_publisher" -eq 1 ]]; then
    validate_release_dir "$target"
  else
    validate_release_dir "$target" 1
  fi
  local api_content collector_content publisher_content collector_validation_content
  [[ -f "$API_ENV" ]] && api_content="$(cat "$API_ENV")" || api_content="$(api_env_content)"
  [[ -f "$COLLECTOR_ENV" ]] && collector_content="$(cat "$COLLECTOR_ENV")" || collector_content="$(collector_env_content)"
  collector_validation_content="$collector_content"
  if [[ "$target_has_publisher" -eq 1 ]]; then
    collector_validation_content="$(migrate_collector_env_content "$collector_content")"
  elif [[ -z "$(env_value "$collector_content" MOTO_WORKSPACE_METADATA_DIR)" ]]; then
    collector_validation_content="$(migrate_collector_env_content "$collector_content")"
  fi
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(cat "$PUBLISHER_ENV")"; else publisher_content="$(publisher_env_content)"; fi
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_validation_content" 0
  if [[ "$target_has_publisher" -eq 1 ]]; then
    validate_publisher_env_content "$publisher_content" 0
  fi
  if [[ "$target_has_publisher" -eq 0 ]]; then
    if [[ "$DRY_RUN" -eq 1 ]]; then
      info "[dry-run] stop and disable moto-dev-center-workspace-publisher.service for legacy system-only release"
    elif [[ "$NO_START" -eq 1 ]]; then
      info "no-start: skipping publisher stop/disable for legacy system-only rollback"
    else
      if command -v systemctl >/dev/null 2>&1; then
        systemctl disable --now moto-dev-center-workspace-publisher.service 2>/dev/null || true
      fi
    fi
  fi
  activate_release "$target"
  if [[ "$NO_START" -ne 1 ]]; then
    if [[ "$DRY_RUN" -eq 1 ]]; then
      if [[ "$target_has_publisher" -eq 1 ]]; then
        info "[dry-run] systemctl daemon-reload; systemctl restart moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service"
      else
        info "[dry-run] systemctl daemon-reload; systemctl restart moto-dev-center-collector.service moto-dev-center-api.service"
      fi
    else
      systemctl daemon-reload
      systemctl restart moto-dev-center-collector.service moto-dev-center-api.service
      if [[ "$target_has_publisher" -eq 1 ]]; then
        systemctl restart moto-dev-center-workspace-publisher.service
      fi
    fi
  fi
  if [[ "$target_has_publisher" -eq 0 ]]; then
    info "rollback complete to $(basename -- "$target") (legacy system-only release; workspace publisher disabled, workspace metadata unavailable)"
  else
    info "rollback complete to $(basename -- "$target")"
  fi
}
replace_env_key() {
  local content="$1" key="$2" value="$3"
  if grep -q "^${key}=" <<<"$content"; then
    awk -v key="$key" -v value="$value" 'BEGIN{FS="="} $1==key {print key "=" value; next} {print}' <<<"$content"
  else
    printf '%s\n%s=%s\n' "$content" "$key" "$value"
  fi
}

do_configure() {
  [[ "$SOURCE_ROOT_SET" -eq 0 ]] || fail "--source-root is only supported by install"
  [[ "$ENABLE_DOCKER" -eq 0 ]] || fail "Docker opt-in is not supported by configure; it requires a separate approved isolated integration change"
  require_root
  validate_deploy_paths
  validate_service_config
  [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] || fail "collector env is not installed: $COLLECTOR_ENV"
  [[ -f "$API_ENV" && ! -L "$API_ENV" ]] || fail "API env is not installed: $API_ENV"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  local content roots agent_dir agent_group new_roots new_agent_dir new_agent_group
  content="$(cat "$COLLECTOR_ENV")"
  roots="$(env_value "$content" MOTO_PROJECT_ROOTS)"
  agent_dir="$(env_value "$content" MOTO_AGENT_STATUS_DIR)"
  agent_group="$(env_value "$content" MOTO_AGENT_STATUS_GROUP)"

  if [[ "$CONFIG_PROJECT_ROOTS_SET" -eq 1 && "$CLEAR_PROJECTS" -eq 1 ]]; then
    fail "cannot combine --project-roots and --clear-project-roots"
  fi
  if [[ "$CONFIG_AGENT_SET" -eq 1 && "$CLEAR_AGENT" -eq 1 ]]; then
    fail "cannot combine --agent-status-* and --clear-agent-bridge"
  fi
  if [[ "$CLEAR_PROJECTS" -eq 1 ]]; then roots=""; fi
  if [[ "$CONFIG_PROJECT_ROOTS_SET" -eq 1 ]]; then roots="$CONFIG_PROJECT_ROOTS"; fi
  if [[ "$CLEAR_AGENT" -eq 1 ]]; then agent_dir=""; agent_group=""; fi
  if [[ "$CONFIG_AGENT_SET" -eq 1 ]]; then agent_dir="$CONFIG_AGENT_DIR"; agent_group="$CONFIG_AGENT_GROUP"; fi

  # Validate resulting integration configuration before changing files/services.
  local temp_content="$content"
  temp_content="$(replace_env_key "$temp_content" MOTO_PROJECT_ROOTS "$roots")"
  temp_content="$(replace_env_key "$temp_content" MOTO_AGENT_STATUS_DIR "$agent_dir")"
  temp_content="$(replace_env_key "$temp_content" MOTO_AGENT_STATUS_GROUP "$agent_group")"
  validate_collector_env_content "$temp_content" 1
  validate_api_env_content "$(cat "$API_ENV")" 1

  local dropin dropin_dir bind_paths=() path needs_home_tmpfs=0
  dropin="$(integration_dropin_path)"
  dropin_dir="$(dirname -- "$dropin")"
  if [[ -n "$roots" ]]; then
    IFS=':' read -r -a root_array <<<"$roots"
    for path in "${root_array[@]}"; do bind_paths+=("$path"); done
  fi
  [[ -n "$agent_dir" ]] && bind_paths+=("$agent_dir")
  for path in "${bind_paths[@]}"; do
    if [[ "$path" == /home/* || "$path" == /root/* ]]; then needs_home_tmpfs=1; fi
  done

  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] update $COLLECTOR_ENV (project roots/bridge opt-in)"
    if [[ ${#bind_paths[@]} -eq 0 ]]; then
      info "[dry-run] remove deployment integration drop-in $dropin (system-monitoring-only)"
    else
      info "[dry-run] write $dropin with BindReadOnlyPaths for: ${bind_paths[*]}"
      [[ "$needs_home_tmpfs" -eq 1 ]] && info "[dry-run] drop-in uses ProtectHome=tmpfs (no /home ACL changes)"
    fi
    info "[dry-run] systemctl daemon-reload; systemctl restart moto-dev-center-collector.service"
    return 0
  fi

  if path_has_symlink_component "$dropin_dir"; then
    fail "integration drop-in directory must not contain symlinks: $dropin_dir"
  fi
  install -d -m 0755 -o 0 -g 0 "$dropin_dir"
  if [[ ${#bind_paths[@]} -eq 0 ]]; then
    rm -f -- "$dropin"
  else
    local tmp_dropin
    tmp_dropin="$(mktemp --tmpdir="$dropin_dir" .dropin.XXXXXX)"
    {
      printf '[Service]\n'
      printf '# Deployment-owned opt-in isolation: exact paths only; no home ACL changes.\n'
      if [[ "$needs_home_tmpfs" -eq 1 ]]; then
        printf 'ProtectHome=tmpfs\n'
      fi
      for path in "${bind_paths[@]}"; do
        printf 'BindReadOnlyPaths=%s\n' "$path"
      done
    } > "$tmp_dropin"
    chmod 0600 "$tmp_dropin"
    install -m 0644 -o 0 -g 0 "$tmp_dropin" "$dropin"
    rm -f -- "$tmp_dropin"
  fi
  local tmp_env
  tmp_env="$(mktemp --tmpdir="$ETC_DIR" .env.XXXXXX)"
  printf '%s\n' "$temp_content" > "$tmp_env"
  chmod 0600 "$tmp_env"
  install -m 0644 -o 0 -g 0 "$tmp_env" "$COLLECTOR_ENV"
  rm -f -- "$tmp_env"
  validate_integration_dropin "$temp_content"
  if [[ "$NO_START" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to apply configuration"
    systemctl daemon-reload
    systemctl restart moto-dev-center-collector.service
  fi
  info "configuration updated; system-monitoring-only: $([[ ${#bind_paths[@]} -eq 0 ]] && echo yes || echo no)"
}

do_uninstall() {
  require_root
  validate_deploy_paths
  validate_service_config
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] stop/disable and remove deployment units only; preserve releases/env/accounts unless explicitly requested"
  else
    if command -v systemctl >/dev/null 2>&1; then
      systemctl disable --now moto-dev-center-workspace-publisher.service moto-dev-center-api.service moto-dev-center-collector.service 2>/dev/null || true
    fi
    rm -f -- "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"
    rmdir "$WORKSPACE_METADATA_DIR" >/dev/null 2>&1 || true
    if command -v systemctl >/dev/null 2>&1; then systemctl daemon-reload || true; fi
  fi
  if [[ "$PURGE_RELEASE_ROOT" -eq 1 ]]; then
    case "$DEPLOY_ROOT" in
      ""|"/"|"/home"|"/root"|"/usr"|"/etc"|"/var"|"/opt") fail "refusing unsafe release root purge: $DEPLOY_ROOT" ;;
    esac
    [[ ! -L "$DEPLOY_ROOT" && ! -L "$DEPLOY_ROOT/releases" ]] || fail "refusing to purge symlinked release paths"
    run_or_print rm -rf -- "$DEPLOY_ROOT/releases" "$DEPLOY_ROOT/current"
  fi
  if [[ "$REMOVE_ACCOUNTS" -eq 1 ]]; then
    run_or_print userdel "$API_USER"
    run_or_print userdel "$COLLECTOR_USER"
    run_or_print groupdel "$API_USER"
    run_or_print groupdel "$SOCKET_GROUP"
    run_or_print groupdel "$AGENT_GROUP"
    run_or_print groupdel "$WORKSPACE_METADATA_GROUP"
  fi
  info "uninstall complete; repositories, DevContainers, /srv/pi, ACLs, and Tailscale config were not modified"
}

case "$ACTION" in
  validate) do_validate ;;
  install) do_install ;;
  upgrade) do_upgrade ;;
  status) status_summary ;;
  verify) verify_production ;;
  rollback) do_rollback ;;
  configure) do_configure ;;
  uninstall) do_uninstall ;;
  package)
    exec "$SCRIPT_DIR/package-release.sh" "$@"
    ;;
  *) echo "unknown action: $ACTION" >&2; usage >&2; exit 2 ;;
esac
