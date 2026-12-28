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
AI_USAGE_PUBLISHER_USER="${MOTO_SERVICE_USER_AI_USAGE_PUBLISHER:-moto-dev-center-ai-usage}"
AI_USAGE_GROUP="${MOTO_AI_USAGE_GROUP:-moto-dev-center-ai-usage}"
AI_USAGE_LOCAL_GROUP="${MOTO_AI_USAGE_LOCAL_GROUP:-moto-dev-center-ai-usage-local}"
AI_USAGE_CREDENTIAL_GROUP="${MOTO_AI_USAGE_CREDENTIAL_GROUP:-moto-dev-center-ai-usage-creds}"
AI_USAGE_STATE_DIR="${MOTO_DEPLOY_AI_USAGE_STATE_DIR:-/var/lib/moto-dev-center-ai-usage}"
AI_USAGE_METADATA_DIR="${MOTO_DEPLOY_AI_USAGE_METADATA_DIR:-$(dirname -- "$RUNTIME_DIR")/moto-dev-center-ai-usage}"
AI_USAGE_LOCAL_DIR="${MOTO_DEPLOY_AI_USAGE_LOCAL_DIR:-/var/lib/moto-dev-center-ai-usage-local}"
AI_USAGE_CREDENTIAL_DIR="${ETC_DIR}/credentials"
AI_USAGE_OPENCODE_CREDENTIAL="${MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE:-${AI_USAGE_CREDENTIAL_DIR}/opencode-api-key}"
AI_USAGE_OPENCODE_CREDENTIAL_ID="opencode-api-key"
AI_USAGE_CODEX_BIN="${MOTO_AI_USAGE_CODEX_BIN:-/usr/local/bin/codex}"
AI_USAGE_ENV="$ETC_DIR/ai-usage-publisher.env"
UNIT_AI_USAGE="$SYSTEMD_DIR/moto-dev-center-ai-usage-publisher.service"
TASKS_STATE_DIR="${MOTO_DEPLOY_TASKS_STATE_DIR:-/var/lib/moto-dev-center-tasks}"
if [[ -z "${MOTO_DEPLOY_TASKS_STATE_DIR:-}" && -n "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
  TASKS_STATE_DIR="${MOTO_DEPLOY_TEST_NONROOT_ROOT}/var/lib/moto-dev-center-tasks"
fi
JOBS_STATE_DIR="${MOTO_DEPLOY_JOBS_STATE_DIR:-/var/lib/moto-dev-center-jobs}"
if [[ -z "${MOTO_DEPLOY_JOBS_STATE_DIR:-}" && -n "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
  JOBS_STATE_DIR="${MOTO_DEPLOY_TEST_NONROOT_ROOT}/var/lib/moto-dev-center-jobs"
fi
TASKS_DEFAULT_TRUSTED_ORIGIN=""
SOCKET_PATH="$RUNTIME_DIR/collector.sock"
API_ENV="$ETC_DIR/api.env"
COLLECTOR_ENV="$ETC_DIR/collector.env"
PUBLISHER_ENV="$ETC_DIR/publisher.env"
UNIT_API="$SYSTEMD_DIR/moto-dev-center-api.service"
UNIT_COLLECTOR="$SYSTEMD_DIR/moto-dev-center-collector.service"
UNIT_PUBLISHER="$SYSTEMD_DIR/moto-dev-center-workspace-publisher.service"
DOCKER_PUBLISHER_USER="${MOTO_SERVICE_USER_DOCKER_PUBLISHER:-moto-dev-center-docker-publisher}"
DOCKER_BRIDGE_GROUP="${MOTO_DOCKER_BRIDGE_GROUP:-moto-dev-center-docker}"
DOCKER_BRIDGE_DIR="${MOTO_DEPLOY_DOCKER_METADATA_DIR:-$(dirname -- "$RUNTIME_DIR")/moto-dev-center-docker}"
DOCKER_PUBLISHER_ENV="$ETC_DIR/docker-publisher.env"
UNIT_DOCKER_PUBLISHER="$SYSTEMD_DIR/moto-dev-center-docker-publisher.service"

ACTION="${1:-}"
[[ -n "$ACTION" ]] || { echo "usage: deploy-production.sh <package|validate|stage|install|upgrade|status|verify|rollback|uninstall|configure> [options]" >&2; exit 2; }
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
ENABLE_DOCKER_MONITORING=0
DISABLE_DOCKER_MONITORING=0
ENABLE_AI_USAGE_OPENCODE=0
DISABLE_AI_USAGE_OPENCODE=0
ENABLE_AI_USAGE_CHATGPT=0
DISABLE_AI_USAGE_CHATGPT=0
ENABLE_AI_USAGE_LOCAL=0
DISABLE_AI_USAGE_LOCAL=0
CONFIG_AI_USAGE_CREDENTIAL=""
ENABLE_TASKS=0
DISABLE_TASKS=0
CONFIG_TASKS_TRUSTED_ORIGIN=""
CONFIG_TASKS_TRUSTED_ORIGIN_SET=0
ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST=0
API_TASKS_ENABLED_RENDER_OVERRIDE=""
ENABLE_JOBS=0
DISABLE_JOBS=0
ROTATE_JOBS_CREDENTIAL=0
CONFIG_JOBS_TRUSTED_ORIGIN=""
CONFIG_JOBS_TRUSTED_ORIGIN_SET=0
CONFIG_JOBS_WORKTREE_ROOT=""
CONFIG_JOBS_WORKTREE_ROOT_SET=0
CONFIG_JOBS_CREDENTIAL_FILE=""
CONFIG_JOBS_CREDENTIAL_FILE_SET=0
API_JOBS_ENABLED_RENDER_OVERRIDE=""
JOBS_CONFIGURE_TX_ACTIVE=0
JOBS_CONFIGURE_TX_BACKUP_DIR=""
JOBS_CONFIGURE_TX_CREATED_DIR=0
JOBS_CONFIGURE_TX_PREV_API_ENABLED=0
JOBS_CONFIGURE_TX_PREV_API_ACTIVE=0
JOBS_TX_ENV_MODIFIED=0
JOBS_TX_UNIT_MODIFIED=0
JOBS_TX_SERVICE_MODIFIED=0
TASKS_CONFIGURE_TX_ACTIVE=0
TASKS_CONFIGURE_TX_BACKUP_DIR=""
TASKS_CONFIGURE_TX_CREATED_DIR=0
TASKS_CONFIGURE_TX_PREV_API_ENABLED=0
TASKS_CONFIGURE_TX_PREV_API_ACTIVE=0
ACCEPT_DOCKER_SOCKET_RISK=0
ACCEPT_EFFECTIVE_READ_RISK=0
SOURCE_ROOT=""
SOURCE_ROOT_SET=0
STAGING_ROOT=""
STAGE_TX_ACTIVE=0
STAGE_TX_CREATED_DEPLOY_ROOT=0
STAGE_TX_CREATED_RELEASES_DIR=0
STAGE_TX_PUBLISHED_DIR=""
INSTALL_TX_ACTIVE=0
TX_CURRENT_EXISTED=0
TX_PREVIOUS_CURRENT=""
TX_NEW_RELEASE_DIR=""
TX_CREATED_ENV_API=0
TX_CREATED_ENV_COLLECTOR=0
TX_CREATED_ENV_PUBLISHER=0
TX_CREATED_ENV_DOCKER_PUBLISHER=0
TX_CREATED_ENV_AI_USAGE=0
TX_CREATED_RUNTIME_DIR=0
TX_CREATED_WORKSPACE_METADATA_DIR=0
TX_CREATED_DOCKER_BRIDGE_DIR=0
TX_CREATED_AI_USAGE_METADATA_DIR=0
TX_CREATED_AI_USAGE_CREDENTIAL_DIR=0
TX_CREATED_TASKS_DIR=0
TASKS_TX_ENV_MODIFIED=0
TASKS_TX_UNIT_MODIFIED=0
TASKS_TX_SERVICE_MODIFIED=0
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
TX_DOCKER_PUBLISHER_UNIT_EXISTED=0
TX_AI_USAGE_UNIT_EXISTED=0
TX_UNIT_BACKUP_DIR=""
TX_ENV_BACKUP_DIR=""
TX_SERVICE_STATE_CAPTURED=0
TX_SERVICE_STATE_MODIFIED=0
TX_SERVICE_MODIFIED_API=0
TX_SERVICE_MODIFIED_COLLECTOR=0
TX_SERVICE_MODIFIED_PUBLISHER=0
TX_SERVICE_MODIFIED_DOCKER_PUBLISHER=0
TX_SERVICE_MODIFIED_AI_USAGE=0
TX_ROLLBACK_SCOPE="all"
TX_MODIFIED_UNIT_API=0
TX_MODIFIED_UNIT_COLLECTOR=0
TX_MODIFIED_UNIT_PUBLISHER=0
TX_MODIFIED_UNIT_DOCKER_PUBLISHER=0
TX_MODIFIED_UNIT_AI_USAGE=0
TX_MODIFIED_ENV_API=0
TX_MODIFIED_ENV_COLLECTOR=0
TX_MODIFIED_ENV_PUBLISHER=0
TX_MODIFIED_ENV_DOCKER_PUBLISHER=0
TX_MODIFIED_ENV_AI_USAGE=0
ROLLBACK_ERRORS=()
ROLLBACK_FAILURE_PHASE=""
ROLLBACK_HEALTH_LAST_REASON=""
TX_PREV_API_ENABLED=0
TX_PREV_COLLECTOR_ENABLED=0
TX_PREV_PUBLISHER_ENABLED=0
TX_PREV_DOCKER_PUBLISHER_ENABLED=0
TX_PREV_AI_USAGE_ENABLED=0
TX_PREV_API_ACTIVE=0
TX_PREV_COLLECTOR_ACTIVE=0
TX_PREV_PUBLISHER_ACTIVE=0
TX_PREV_DOCKER_PUBLISHER_ACTIVE=0
TX_PREV_AI_USAGE_ACTIVE=0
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
  stage      Validate and atomically stage an inactive release without activation
  install    Install release, accounts, runtime directory, units, env files
  upgrade    Validate and atomically switch to a new release, then restart
  status     Read-only deployment status summary
  verify     Read-only production security and health verification
  rollback   Switch back to a retained compatible release and restart
  uninstall  Stop/disable units and remove deployment-owned unit files
  configure  Explicit later opt-in/clear for project roots or Pi bridge
Options:
  --release NAME|DIR   release to validate/install/upgrade/rollback
  --source-root DIR    for stage/install/upgrade: packaged deployment root (with releases/<name>)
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
  --enable-ai-usage-opencode       Enable OpenCode Go/Go Plus adapter (configure; requires restricted Usage: Read credential)
  --disable-ai-usage-opencode      Disable OpenCode adapter (configure)
  --enable-ai-usage-chatgpt        Enable ChatGPT/Codex App Server adapter (configure; requires isolated Codex auth/binary)
  --disable-ai-usage-chatgpt       Disable ChatGPT/Codex adapter (configure)
  --enable-ai-usage-local          Enable local Pi usage input (configure; manually provisioned restricted group dir)
  --disable-ai-usage-local         Disable local Pi usage input (configure)
  --ai-usage-credential-file FILE  Restricted OpenCode credential file for enablement (optional; default /etc/moto-dev-center/credentials/opencode-api-key)
  --enable-docker      Rejected legacy flag; use explicit Docker monitoring flags
  --enable-docker-monitoring
                       Explicitly activate isolated Docker metadata publisher/bridge
  --accept-docker-socket-risk
                       Explicit operator acceptance of root-equivalent Docker socket risk
  --disable-docker-monitoring
                       Disable Docker monitoring and stop the Docker publisher
  --enable-tasks       Explicitly enable task management (disabled by default; requires --tasks-trusted-origin and --accept-single-operator-tailnet-trust)
  --disable-tasks      Disable task management and remove API task state-directory write access (preserves task data)
  --tasks-trusted-origin ORIGIN
                       Single canonical HTTPS browser origin trusted for task mutations (configure --enable-tasks)
  --accept-single-operator-tailnet-trust
                       Explicit confirmation of a restrictive Tailnet policy and localized single-operator trust assumptions for task or job activation
  --enable-jobs        Explicitly enable authenticated job intake (disabled by default; requires origin, worktree root, credential file and trust acceptance)
  --disable-jobs       Disable authenticated job intake and remove API job state-directory write access (preserves job data)
  --rotate-jobs-credential
                       Replace the managed Argon2id PHC hash from a root-owned 0600 file and restart only the API
  --jobs-trusted-origin ORIGIN
                       Single canonical HTTPS browser origin trusted for job sessions (configure --enable-jobs)
  --jobs-worktree-root DIR
                       Canonical absolute advisory preview worktree root (configure --enable-jobs)
  --jobs-credential-file FILE
                       Root-owned 0600 file containing a single Argon2id PHC hash (never passed as an argument)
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
    --enable-ai-usage-opencode) ENABLE_AI_USAGE_OPENCODE=1; shift ;;
    --disable-ai-usage-opencode) DISABLE_AI_USAGE_OPENCODE=1; shift ;;
    --enable-ai-usage-chatgpt) ENABLE_AI_USAGE_CHATGPT=1; shift ;;
    --disable-ai-usage-chatgpt) DISABLE_AI_USAGE_CHATGPT=1; shift ;;
    --enable-ai-usage-local) ENABLE_AI_USAGE_LOCAL=1; shift ;;
    --disable-ai-usage-local) DISABLE_AI_USAGE_LOCAL=1; shift ;;
    --ai-usage-credential-file) CONFIG_AI_USAGE_CREDENTIAL="$2"; shift 2 ;;
    --enable-docker) ENABLE_DOCKER=1; shift ;;
    --enable-docker-monitoring) ENABLE_DOCKER_MONITORING=1; shift ;;
    --disable-docker-monitoring) DISABLE_DOCKER_MONITORING=1; shift ;;
    --enable-tasks) ENABLE_TASKS=1; shift ;;
    --disable-tasks) DISABLE_TASKS=1; shift ;;
    --tasks-trusted-origin) CONFIG_TASKS_TRUSTED_ORIGIN="$2"; CONFIG_TASKS_TRUSTED_ORIGIN_SET=1; shift 2 ;;
    --accept-single-operator-tailnet-trust) ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST=1; shift ;;
    --enable-jobs) ENABLE_JOBS=1; shift ;;
    --disable-jobs) DISABLE_JOBS=1; shift ;;
    --rotate-jobs-credential) ROTATE_JOBS_CREDENTIAL=1; shift ;;
    --jobs-trusted-origin) CONFIG_JOBS_TRUSTED_ORIGIN="$2"; CONFIG_JOBS_TRUSTED_ORIGIN_SET=1; shift 2 ;;
    --jobs-worktree-root) CONFIG_JOBS_WORKTREE_ROOT="$2"; CONFIG_JOBS_WORKTREE_ROOT_SET=1; shift 2 ;;
    --jobs-credential-file) CONFIG_JOBS_CREDENTIAL_FILE="$2"; CONFIG_JOBS_CREDENTIAL_FILE_SET=1; shift 2 ;;
    --accept-docker-socket-risk) ACCEPT_DOCKER_SOCKET_RISK=1; shift ;;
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
  if [[ -n "${STAGING_ROOT:-}" && -d "$STAGING_ROOT" && ! -L "$STAGING_ROOT" && "$STAGING_ROOT" == "$DEPLOY_ROOT/releases/.staging."* ]]; then
    rm -rf -- "$STAGING_ROOT" || true
  fi
  if [[ "${STAGE_TX_ACTIVE:-0}" -eq 1 ]]; then
    if [[ -n "${STAGE_TX_PUBLISHED_DIR:-}" && -d "$STAGE_TX_PUBLISHED_DIR" && ! -L "$STAGE_TX_PUBLISHED_DIR" && "$STAGE_TX_PUBLISHED_DIR" == "$DEPLOY_ROOT/releases/"* ]]; then
      rm -rf -- "$STAGE_TX_PUBLISHED_DIR" || true
    fi
    if [[ "${STAGE_TX_CREATED_RELEASES_DIR:-0}" -eq 1 && -d "$DEPLOY_ROOT/releases" && ! -L "$DEPLOY_ROOT/releases" ]]; then
      rmdir "$DEPLOY_ROOT/releases" >/dev/null 2>&1 || true
    fi
    if [[ "${STAGE_TX_CREATED_DEPLOY_ROOT:-0}" -eq 1 && -d "$DEPLOY_ROOT" && ! -L "$DEPLOY_ROOT" ]]; then
      rmdir "$DEPLOY_ROOT" >/dev/null 2>&1 || true
    fi
    STAGE_TX_CREATED_DEPLOY_ROOT=0
    STAGE_TX_CREATED_RELEASES_DIR=0
    STAGE_TX_PUBLISHED_DIR=""
  fi
}

supplementary_groups_for_user() {
  local user="$1" primary="$2"
  id -nG "$user" 2>/dev/null | tr ' ' '\n' | grep -vx "$primary" | paste -sd, - || true
}

begin_install_tx() {
  INSTALL_TX_ACTIVE=1
  TX_CURRENT_EXISTED=0
  TX_RELEASE_ACTIVATED=0
  TX_PREVIOUS_CURRENT=""
  TX_NEW_RELEASE_DIR=""
  TX_CREATED_ENV_API=0
  TX_CREATED_ENV_COLLECTOR=0
  TX_CREATED_ENV_PUBLISHER=0
  TX_CREATED_ENV_DOCKER_PUBLISHER=0
  TX_CREATED_ENV_AI_USAGE=0
  TX_CREATED_RUNTIME_DIR=0
  TX_CREATED_WORKSPACE_METADATA_DIR=0
  TX_CREATED_DOCKER_BRIDGE_DIR=0
  TX_CREATED_AI_USAGE_METADATA_DIR=0
  TX_CREATED_AI_USAGE_CREDENTIAL_DIR=0
  TX_CREATED_TASKS_DIR=0
  TX_CREATED_USERS=()
  TX_CREATED_GROUPS=()
  TX_API_UNIT_EXISTED=0
  TX_COLLECTOR_UNIT_EXISTED=0
  TX_PUBLISHER_UNIT_EXISTED=0
  TX_DOCKER_PUBLISHER_UNIT_EXISTED=0
  TX_AI_USAGE_UNIT_EXISTED=0
  TX_UNIT_BACKUP_DIR=""
  TX_ENV_BACKUP_DIR=""
  TX_SERVICE_STATE_CAPTURED=0
  TX_SERVICE_STATE_MODIFIED=0
  TX_SERVICE_MODIFIED_API=0
  TX_SERVICE_MODIFIED_COLLECTOR=0
  TX_SERVICE_MODIFIED_PUBLISHER=0
  TX_SERVICE_MODIFIED_DOCKER_PUBLISHER=0
  TX_SERVICE_MODIFIED_AI_USAGE=0
  TX_ROLLBACK_SCOPE="all"
  TX_MODIFIED_UNIT_API=0
  TX_MODIFIED_UNIT_COLLECTOR=0
  TX_MODIFIED_UNIT_PUBLISHER=0
  TX_MODIFIED_UNIT_DOCKER_PUBLISHER=0
  TX_MODIFIED_UNIT_AI_USAGE=0
  TX_MODIFIED_ENV_API=0
  TX_MODIFIED_ENV_COLLECTOR=0
  TX_MODIFIED_ENV_PUBLISHER=0
  TX_MODIFIED_ENV_DOCKER_PUBLISHER=0
  TX_MODIFIED_ENV_AI_USAGE=0
  ROLLBACK_ERRORS=()
  ROLLBACK_FAILURE_PHASE=""
  ROLLBACK_HEALTH_LAST_REASON=""
  TX_PREV_API_ENABLED=0
  TX_PREV_COLLECTOR_ENABLED=0
  TX_PREV_PUBLISHER_ENABLED=0
  TX_PREV_DOCKER_PUBLISHER_ENABLED=0
  TX_PREV_AI_USAGE_ENABLED=0
  TX_PREV_API_ACTIVE=0
  TX_PREV_COLLECTOR_ACTIVE=0
  TX_PREV_PUBLISHER_ACTIVE=0
  TX_PREV_DOCKER_PUBLISHER_ACTIVE=0
  TX_PREV_AI_USAGE_ACTIVE=0
  TX_API_USER_EXISTED=0
  TX_API_PREV_PRIMARY_GROUP=""
  TX_API_PREV_SUPP_GROUPS=""
  TX_COLLECTOR_USER_EXISTED=0
  TX_COLLECTOR_PREV_PRIMARY_GROUP=""
  TX_COLLECTOR_PREV_SUPP_GROUPS=""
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
  if [[ -f "$UNIT_DOCKER_PUBLISHER" && ! -L "$UNIT_DOCKER_PUBLISHER" ]]; then
    TX_DOCKER_PUBLISHER_UNIT_EXISTED=1
  fi
  if [[ -f "$UNIT_AI_USAGE" && ! -L "$UNIT_AI_USAGE" ]]; then
    TX_AI_USAGE_UNIT_EXISTED=1
  fi
  if [[ "$TX_API_UNIT_EXISTED" -eq 1 || "$TX_COLLECTOR_UNIT_EXISTED" -eq 1 || "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 || "$TX_DOCKER_PUBLISHER_UNIT_EXISTED" -eq 1 || "$TX_AI_USAGE_UNIT_EXISTED" -eq 1 ]]; then
    TX_UNIT_BACKUP_DIR="$(mktemp -d)"
    [[ "$TX_API_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_API" "$TX_UNIT_BACKUP_DIR/moto-dev-center-api.service"
    [[ "$TX_COLLECTOR_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_COLLECTOR" "$TX_UNIT_BACKUP_DIR/moto-dev-center-collector.service"
    [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_PUBLISHER" "$TX_UNIT_BACKUP_DIR/moto-dev-center-workspace-publisher.service"
    [[ "$TX_DOCKER_PUBLISHER_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_DOCKER_PUBLISHER" "$TX_UNIT_BACKUP_DIR/moto-dev-center-docker-publisher.service"
    [[ "$TX_AI_USAGE_UNIT_EXISTED" -eq 1 ]] && cp -a "$UNIT_AI_USAGE" "$TX_UNIT_BACKUP_DIR/moto-dev-center-ai-usage-publisher.service"
  fi
  if [[ -f "$API_ENV" || -f "$COLLECTOR_ENV" || -f "$PUBLISHER_ENV" || -f "$DOCKER_PUBLISHER_ENV" || -f "$AI_USAGE_ENV" ]]; then
    TX_ENV_BACKUP_DIR="$(mktemp -d)"
    [[ -f "$API_ENV" && ! -L "$API_ENV" ]] && cp -a "$API_ENV" "$TX_ENV_BACKUP_DIR/api.env"
    [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] && cp -a "$COLLECTOR_ENV" "$TX_ENV_BACKUP_DIR/collector.env"
    [[ -f "$PUBLISHER_ENV" && ! -L "$PUBLISHER_ENV" ]] && cp -a "$PUBLISHER_ENV" "$TX_ENV_BACKUP_DIR/publisher.env"
    [[ -f "$DOCKER_PUBLISHER_ENV" && ! -L "$DOCKER_PUBLISHER_ENV" ]] && cp -a "$DOCKER_PUBLISHER_ENV" "$TX_ENV_BACKUP_DIR/docker-publisher.env"
    [[ -f "$AI_USAGE_ENV" && ! -L "$AI_USAGE_ENV" ]] && cp -a "$AI_USAGE_ENV" "$TX_ENV_BACKUP_DIR/ai-usage-publisher.env"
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
  TX_SERVICE_MODIFIED_API=0
  TX_SERVICE_MODIFIED_COLLECTOR=0
  TX_SERVICE_MODIFIED_PUBLISHER=0
  TX_SERVICE_MODIFIED_DOCKER_PUBLISHER=0
  TX_SERVICE_MODIFIED_AI_USAGE=0
  ROLLBACK_ERRORS=()
  ROLLBACK_FAILURE_PHASE=""
}

service_is_enabled() {
  command -v systemctl >/dev/null 2>&1 && systemctl is-enabled --quiet "$1" 2>/dev/null
}

service_is_active() {
  command -v systemctl >/dev/null 2>&1 && systemctl is-active --quiet "$1" 2>/dev/null
}

mark_service_modified() {
  case "$1" in
    api) TX_SERVICE_MODIFIED_API=1 ;;
    collector) TX_SERVICE_MODIFIED_COLLECTOR=1 ;;
    publisher) TX_SERVICE_MODIFIED_PUBLISHER=1 ;;
    docker_publisher) TX_SERVICE_MODIFIED_DOCKER_PUBLISHER=1 ;;
    ai_usage) TX_SERVICE_MODIFIED_AI_USAGE=1 ;;
    *) fail "unknown service key: $1" ;;
  esac
}

service_was_modified() {
  case "$1" in
    api) [[ "${TX_SERVICE_MODIFIED_API:-0}" -eq 1 ]] ;;
    collector) [[ "${TX_SERVICE_MODIFIED_COLLECTOR:-0}" -eq 1 ]] ;;
    publisher) [[ "${TX_SERVICE_MODIFIED_PUBLISHER:-0}" -eq 1 ]] ;;
    docker_publisher) [[ "${TX_SERVICE_MODIFIED_DOCKER_PUBLISHER:-0}" -eq 1 ]] ;;
    ai_usage) [[ "${TX_SERVICE_MODIFIED_AI_USAGE:-0}" -eq 1 ]] ;;
    *) return 1 ;;
  esac
}

any_service_modified() {
  service_was_modified api || service_was_modified collector || service_was_modified publisher || service_was_modified docker_publisher || service_was_modified ai_usage
}

capture_service_state_for_upgrade() {
  command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to manage production services"
  TX_SERVICE_STATE_CAPTURED=1
  TX_PREV_API_ENABLED=0
  TX_PREV_COLLECTOR_ENABLED=0
  TX_PREV_PUBLISHER_ENABLED=0
  TX_PREV_DOCKER_PUBLISHER_ENABLED=0
  TX_PREV_AI_USAGE_ENABLED=0
  TX_PREV_API_ACTIVE=0
  TX_PREV_COLLECTOR_ACTIVE=0
  TX_PREV_PUBLISHER_ACTIVE=0
  TX_PREV_DOCKER_PUBLISHER_ACTIVE=0
  TX_PREV_AI_USAGE_ACTIVE=0
  if service_is_enabled moto-dev-center-api.service; then TX_PREV_API_ENABLED=1; fi
  if service_is_enabled moto-dev-center-collector.service; then TX_PREV_COLLECTOR_ENABLED=1; fi
  if service_is_enabled moto-dev-center-workspace-publisher.service; then TX_PREV_PUBLISHER_ENABLED=1; fi
  if service_is_enabled moto-dev-center-docker-publisher.service; then TX_PREV_DOCKER_PUBLISHER_ENABLED=1; fi
  if service_is_enabled moto-dev-center-ai-usage-publisher.service; then TX_PREV_AI_USAGE_ENABLED=1; fi
  if service_is_active moto-dev-center-api.service; then TX_PREV_API_ACTIVE=1; fi
  if service_is_active moto-dev-center-collector.service; then TX_PREV_COLLECTOR_ACTIVE=1; fi
  if service_is_active moto-dev-center-workspace-publisher.service; then TX_PREV_PUBLISHER_ACTIVE=1; fi
  if service_is_active moto-dev-center-docker-publisher.service; then TX_PREV_DOCKER_PUBLISHER_ACTIVE=1; fi
  if service_is_active moto-dev-center-ai-usage-publisher.service; then TX_PREV_AI_USAGE_ACTIVE=1; fi
}

record_rollback_failure() {
  local message="$1"
  ROLLBACK_ERRORS+=("$message")
  echo "ERROR: rollback failed: $message" >&2
}

restore_service_enablement_for_tx() {
  local key="$1" unit="$2" prev_enabled="$3" prev_active="$4"
  service_was_modified "$key" || return 0
  if [[ "$prev_enabled" -eq 1 ]]; then
    if ! systemctl enable "$unit" >/dev/null 2>&1; then
      record_rollback_failure "enable previous state for $unit"
    fi
  else
    if ! systemctl disable "$unit" >/dev/null 2>&1; then
      record_rollback_failure "disable $unit"
    fi
  fi
  if [[ "$prev_active" -eq 0 ]]; then
    if ! systemctl stop "$unit" >/dev/null 2>&1; then
      record_rollback_failure "stop $unit"
    fi
  fi
}

restore_service_state_after_failed_upgrade() {
  [[ "${TX_SERVICE_STATE_MODIFIED:-0}" -eq 1 ]] || return 0
  any_service_modified || return 0
  if ! command -v systemctl >/dev/null 2>&1; then
    record_rollback_failure "systemctl unavailable while restoring service enablement"
    return 0
  fi
  restore_service_enablement_for_tx api moto-dev-center-api.service "$TX_PREV_API_ENABLED" "$TX_PREV_API_ACTIVE"
  restore_service_enablement_for_tx collector moto-dev-center-collector.service "$TX_PREV_COLLECTOR_ENABLED" "$TX_PREV_COLLECTOR_ACTIVE"
  if [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 || "$TX_SERVICE_MODIFIED_PUBLISHER" -eq 1 ]]; then
    restore_service_enablement_for_tx publisher moto-dev-center-workspace-publisher.service "$TX_PREV_PUBLISHER_ENABLED" "$TX_PREV_PUBLISHER_ACTIVE"
  fi
  if [[ "$TX_DOCKER_PUBLISHER_UNIT_EXISTED" -eq 1 || "$TX_SERVICE_MODIFIED_DOCKER_PUBLISHER" -eq 1 ]]; then
    restore_service_enablement_for_tx docker_publisher moto-dev-center-docker-publisher.service "$TX_PREV_DOCKER_PUBLISHER_ENABLED" "$TX_PREV_DOCKER_PUBLISHER_ACTIVE"
  fi
  if [[ "$TX_AI_USAGE_UNIT_EXISTED" -eq 1 || "$TX_SERVICE_MODIFIED_AI_USAGE" -eq 1 ]]; then
    restore_service_enablement_for_tx ai_usage moto-dev-center-ai-usage-publisher.service "$TX_PREV_AI_USAGE_ENABLED" "$TX_PREV_AI_USAGE_ACTIVE"
  fi
}

rollback_restart_active_service() {
  local unit="$1"
  if systemctl is-active --quiet "$unit" 2>/dev/null; then
    if ! systemctl restart "$unit" >/dev/null 2>&1; then
      record_rollback_failure "restart $unit with restored configuration"
      if ! systemctl start "$unit" >/dev/null 2>&1; then
        record_rollback_failure "start $unit after failed rollback restart"
      fi
    fi
  else
    if ! systemctl start "$unit" >/dev/null 2>&1; then
      record_rollback_failure "start $unit with restored configuration"
    fi
  fi
}

restore_service_activity_after_rollback() {
  [[ "${TX_SERVICE_STATE_MODIFIED:-0}" -eq 1 ]] || return 0
  any_service_modified || return 0
  if ! command -v systemctl >/dev/null 2>&1; then
    record_rollback_failure "systemctl unavailable while restoring service activity"
    return 0
  fi
  if ! systemctl daemon-reload >/dev/null 2>&1; then
    record_rollback_failure "daemon-reload after restoring unit files"
  fi
  if service_was_modified api && [[ "$TX_PREV_API_ACTIVE" -eq 1 ]]; then
    rollback_restart_active_service moto-dev-center-api.service
  fi
  if service_was_modified collector && [[ "$TX_PREV_COLLECTOR_ACTIVE" -eq 1 ]]; then
    rollback_restart_active_service moto-dev-center-collector.service
  fi
  if service_was_modified publisher && [[ "$TX_PUBLISHER_UNIT_EXISTED" -eq 1 && "$TX_PREV_PUBLISHER_ACTIVE" -eq 1 ]]; then
    rollback_restart_active_service moto-dev-center-workspace-publisher.service
  fi
  if service_was_modified docker_publisher && [[ "$TX_DOCKER_PUBLISHER_UNIT_EXISTED" -eq 1 && "$TX_PREV_DOCKER_PUBLISHER_ACTIVE" -eq 1 ]]; then
    rollback_restart_active_service moto-dev-center-docker-publisher.service
  fi
  if service_was_modified ai_usage && [[ "$TX_AI_USAGE_UNIT_EXISTED" -eq 1 && "$TX_PREV_AI_USAGE_ACTIVE" -eq 1 ]]; then
    rollback_restart_active_service moto-dev-center-ai-usage-publisher.service
  fi
}

restore_tx_artifact_needed() {
  local modified_flag="$1"
  case "${TX_ROLLBACK_SCOPE:-all}" in
    all) return 0 ;;
    *) [[ "$modified_flag" -eq 1 ]] ;;
  esac
}

restore_tx_unit_file() {
  local path="$1" backup_name="$2" existed="$3" modified="$4"
  restore_tx_artifact_needed "$modified" || return 0
  if [[ "$existed" -eq 1 ]]; then
    if [[ -n "${TX_UNIT_BACKUP_DIR:-}" && -f "$TX_UNIT_BACKUP_DIR/$backup_name" ]]; then
      if ! install -m 0644 -o 0 -g 0 "$TX_UNIT_BACKUP_DIR/$backup_name" "$path"; then
        record_rollback_failure "restore unit file $backup_name"
      fi
    else
      record_rollback_failure "missing unit backup for $backup_name"
    fi
  elif [[ -e "$path" || -L "$path" ]]; then
    if ! rm -f -- "$path"; then
      record_rollback_failure "remove unit file $backup_name"
    fi
  fi
}

restore_tx_env_file() {
  local path="$1" backup_name="$2" created="$3" modified="$4"
  restore_tx_artifact_needed "$modified" || return 0
  if [[ -n "${TX_ENV_BACKUP_DIR:-}" && -d "$TX_ENV_BACKUP_DIR" ]]; then
    if [[ -f "$TX_ENV_BACKUP_DIR/$backup_name" ]]; then
      if ! install -m 0644 -o 0 -g 0 "$TX_ENV_BACKUP_DIR/$backup_name" "$path"; then
        record_rollback_failure "restore environment file $backup_name"
      fi
    elif [[ "$created" -eq 1 ]]; then
      if ! rm -f -- "$path"; then
        record_rollback_failure "remove environment file $backup_name"
      fi
    elif [[ "${TX_ROLLBACK_SCOPE:-all}" != "all" && "$modified" -eq 1 ]]; then
      record_rollback_failure "missing environment backup for $backup_name"
    fi
  elif [[ "$created" -eq 1 ]]; then
    if ! rm -f -- "$path"; then
      record_rollback_failure "remove environment file $backup_name"
    fi
  elif [[ "${TX_ROLLBACK_SCOPE:-all}" != "all" && "$modified" -eq 1 ]]; then
    record_rollback_failure "missing environment backup for $backup_name"
  fi
}

check_jobs_transition_schema() {
  local expected="${JOBS_SCHEMA_PREFLIGHT:-${JOBS_SCHEMA_INITIAL:-}}"
  [[ -n "$expected" ]] || return 0
  local db="$JOBS_STATE_DIR/jobs.sqlite3" live
  if [[ ! -e "$db" && ! -L "$db" ]]; then
    [[ -z "$JOBS_SCHEMA_PREFLIGHT" ]] || fail "existing Jobs database disappeared during a non-migrating transition"
    return 0
  fi
  validate_jobs_state_directory_existing "$JOBS_STATE_DIR"
  live="$(read_jobs_schema_version "$db" "job")" || fail "cannot verify Jobs schema after non-migrating transition"
  if [[ "$live" != "$expected" ]]; then
    fail "unexpected Jobs schema $live after non-migrating transition (expected $expected); no database downgrade or restore performed"
  fi
}

verify_jobs_transition_after_start() {
  check_jobs_transition_schema
  if ! service_was_modified api || { [[ -z "${JOBS_SCHEMA_PREFLIGHT:-}" ]] && ! api_jobs_enabled_from_content "$1"; }; then
    return 0
  fi
  # Type=simple may return from restart before the API opens its Jobs store.
  # Recheck once the new process serves its loopback health endpoint.
  local host port url health attempt
  host="$(env_value "$1" MOTO_DEV_CENTER_HOST)"
  port="$(env_value "$1" MOTO_DEV_CENTER_PORT)"
  url="http://127.0.0.1:${port}/api/health"
  if [[ "$host" == "::1" ]]; then url="http://[::1]:${port}/api/health"; fi
  for ((attempt=0; attempt<10; attempt++)); do
    health="$(curl --noproxy '*' -fsS --max-time 1 "$url" 2>/dev/null || true)"
    if service_is_active moto-dev-center-api.service && grep -q '"status":"ok"' <<<"$health"; then
      check_jobs_transition_schema
      return 0
    fi
    sleep 1
  done
  fail "cannot verify the restarted API before confirming the Jobs schema"
}

verify_jobs_release_recovery() {
  local db="$JOBS_STATE_DIR/jobs.sqlite3" previous live policy low=0 high
  [[ "${TX_RELEASE_ACTIVATED:-0}" -eq 1 ]] || return 0
  if [[ ! -e "$db" && ! -L "$db" && -z "${JOBS_SCHEMA_PREFLIGHT:-}" ]] && ! jobs_render_enabled; then
    return 0
  fi
  # Quiesce the selected API before authorizing recovery. In particular, an
  # unsuccessful restart may otherwise still be retrying in the background.
  if service_was_modified api; then
    systemctl stop moto-dev-center-api.service || fail "cannot stop API before checking Jobs recovery"
  fi
  check_jobs_transition_schema
  [[ -e "$db" || -L "$db" ]] || return 0
  [[ "$TX_CURRENT_EXISTED" -eq 1 ]] || return 0
  [[ "$TX_PREVIOUS_CURRENT" == releases/* && "$TX_PREVIOUS_CURRENT" != *..* ]] || fail "invalid previous release path for Jobs recovery"
  previous="$DEPLOY_ROOT/$TX_PREVIOUS_CURRENT"
  validate_release_dir "$previous" 1 >&2
  live="$(read_jobs_schema_version "$db" "job")" || fail "cannot verify live Jobs schema before recovery"
  policy="$(read_jobs_schema_policy "$previous/release.json")" || fail "cannot verify previous Jobs schema policy"
  if [[ -n "$policy" ]]; then
    read -r low high <<< "$policy"
  else
    high="$(release_manifest_schema_version "$previous" job_schema_version)" || fail "previous release lacks Jobs recovery schema metadata"
    (( live >= high )) || fail "previous release may migrate live Jobs schema $live during recovery; startup migration is not authorized"
  fi
  (( live >= low && live <= high )) || fail "previous release cannot open live Jobs schema $live; incompatible API will not be activated"
}

rollback_failed_install() {
  local tmp_link user group err scope phase
  scope="${TX_ROLLBACK_SCOPE:-all}"
  phase="${ROLLBACK_FAILURE_PHASE:-activation}"
  if [[ "$scope" == "rollback" ]]; then
    echo "ERROR: rollback failed during ${phase}; recovering previous release, configuration, and service states" >&2
  else
    echo "ERROR: installation failed; rolling back deployment changes" >&2
  fi
  if ! (verify_jobs_release_recovery); then
    if ! systemctl disable --now moto-dev-center-api.service; then
      echo "ERROR: could not confirm the API was stopped and disabled; stop it manually" >&2
    fi
    echo "ERROR: recovery incomplete; previous release was not selected. Jobs state and release artifacts were retained. Inspect the live schema and select a verified compatible release manually; do not downgrade or restore automatically." >&2
    [[ -z "${TX_UNIT_BACKUP_DIR:-}" ]] || echo "Retained unit backups: $TX_UNIT_BACKUP_DIR" >&2
    [[ -z "${TX_ENV_BACKUP_DIR:-}" ]] || echo "Retained environment backups: $TX_ENV_BACKUP_DIR" >&2
    INSTALL_TX_ACTIVE=0
    return 1
  fi
  restore_service_state_after_failed_upgrade
  restore_tx_unit_file "$UNIT_API" "moto-dev-center-api.service" "$TX_API_UNIT_EXISTED" "$TX_MODIFIED_UNIT_API"
  restore_tx_unit_file "$UNIT_COLLECTOR" "moto-dev-center-collector.service" "$TX_COLLECTOR_UNIT_EXISTED" "$TX_MODIFIED_UNIT_COLLECTOR"
  restore_tx_unit_file "$UNIT_PUBLISHER" "moto-dev-center-workspace-publisher.service" "$TX_PUBLISHER_UNIT_EXISTED" "$TX_MODIFIED_UNIT_PUBLISHER"
  restore_tx_unit_file "$UNIT_DOCKER_PUBLISHER" "moto-dev-center-docker-publisher.service" "$TX_DOCKER_PUBLISHER_UNIT_EXISTED" "$TX_MODIFIED_UNIT_DOCKER_PUBLISHER"
  restore_tx_unit_file "$UNIT_AI_USAGE" "moto-dev-center-ai-usage-publisher.service" "$TX_AI_USAGE_UNIT_EXISTED" "$TX_MODIFIED_UNIT_AI_USAGE"
  if [[ "$scope" != "ai_configure" ]]; then
    if [[ "$TX_CURRENT_EXISTED" -eq 1 && -n "$TX_PREVIOUS_CURRENT" ]]; then
      tmp_link="$DEPLOY_ROOT/.current.rollback.$$"
      if ln -s "$TX_PREVIOUS_CURRENT" "$tmp_link"; then
        [[ "$(id -u)" -eq 0 ]] && chown -h 0:0 "$tmp_link" || true
        if ! mv -Tf "$tmp_link" "$DEPLOY_ROOT/current"; then
          rm -f -- "$tmp_link" || true
          record_rollback_failure "restore current release symlink"
        fi
      else
        record_rollback_failure "create rollback release symlink"
      fi
    else
      rm -f -- "$DEPLOY_ROOT/current" || record_rollback_failure "remove current release symlink"
    fi
  fi
  restore_tx_env_file "$API_ENV" "api.env" "$TX_CREATED_ENV_API" "$TX_MODIFIED_ENV_API"
  restore_tx_env_file "$COLLECTOR_ENV" "collector.env" "$TX_CREATED_ENV_COLLECTOR" "$TX_MODIFIED_ENV_COLLECTOR"
  restore_tx_env_file "$PUBLISHER_ENV" "publisher.env" "$TX_CREATED_ENV_PUBLISHER" "$TX_MODIFIED_ENV_PUBLISHER"
  restore_tx_env_file "$DOCKER_PUBLISHER_ENV" "docker-publisher.env" "$TX_CREATED_ENV_DOCKER_PUBLISHER" "$TX_MODIFIED_ENV_DOCKER_PUBLISHER"
  restore_tx_env_file "$AI_USAGE_ENV" "ai-usage-publisher.env" "$TX_CREATED_ENV_AI_USAGE" "$TX_MODIFIED_ENV_AI_USAGE"
  if [[ "$scope" == "all" ]]; then
    if [[ "$TX_API_USER_EXISTED" -eq 1 ]]; then
      usermod -g "$TX_API_PREV_PRIMARY_GROUP" "$API_USER" >/dev/null 2>&1 || record_rollback_failure "restore primary group for $API_USER"
      usermod -G "$TX_API_PREV_SUPP_GROUPS" "$API_USER" >/dev/null 2>&1 || record_rollback_failure "restore supplementary groups for $API_USER"
    fi
    if [[ "$TX_COLLECTOR_USER_EXISTED" -eq 1 ]]; then
      usermod -g "$TX_COLLECTOR_PREV_PRIMARY_GROUP" "$COLLECTOR_USER" >/dev/null 2>&1 || record_rollback_failure "restore primary group for $COLLECTOR_USER"
      usermod -G "$TX_COLLECTOR_PREV_SUPP_GROUPS" "$COLLECTOR_USER" >/dev/null 2>&1 || record_rollback_failure "restore supplementary groups for $COLLECTOR_USER"
    fi
    for ((idx=${#TX_CREATED_USERS[@]}-1; idx>=0; idx--)); do
      user="${TX_CREATED_USERS[$idx]}"
      userdel "$user" >/dev/null 2>&1 || record_rollback_failure "remove created user $user"
    done
    for ((idx=${#TX_CREATED_GROUPS[@]}-1; idx>=0; idx--)); do
      group="${TX_CREATED_GROUPS[$idx]}"
      groupdel "$group" >/dev/null 2>&1 || record_rollback_failure "remove created group $group"
    done
  fi
  if [[ "$scope" == "all" ]]; then
    if [[ "$TX_CREATED_RUNTIME_DIR" -eq 1 ]]; then
      rmdir "$RUNTIME_DIR" >/dev/null 2>&1 || record_rollback_failure "remove created runtime directory $RUNTIME_DIR"
    fi
    if [[ "$TX_CREATED_WORKSPACE_METADATA_DIR" -eq 1 ]]; then
      rmdir "$WORKSPACE_METADATA_DIR" >/dev/null 2>&1 || record_rollback_failure "remove created workspace metadata directory $WORKSPACE_METADATA_DIR"
    fi
    if [[ "$TX_CREATED_DOCKER_BRIDGE_DIR" -eq 1 ]]; then
      rmdir "$DOCKER_BRIDGE_DIR" >/dev/null 2>&1 || record_rollback_failure "remove created Docker bridge directory $DOCKER_BRIDGE_DIR"
    fi
    if [[ "$TX_CREATED_AI_USAGE_METADATA_DIR" -eq 1 ]]; then
      rmdir "$AI_USAGE_METADATA_DIR" >/dev/null 2>&1 || record_rollback_failure "remove created AI usage runtime directory $AI_USAGE_METADATA_DIR"
    fi
    if [[ "$TX_CREATED_AI_USAGE_CREDENTIAL_DIR" -eq 1 ]]; then
      rmdir "$AI_USAGE_CREDENTIAL_DIR" >/dev/null 2>&1 || record_rollback_failure "remove created AI usage credential directory $AI_USAGE_CREDENTIAL_DIR"
    fi
    if [[ "$TX_CREATED_TASKS_DIR" -eq 1 ]]; then
      rmdir "$TASKS_STATE_DIR" >/dev/null 2>&1 || record_rollback_failure "remove created empty task state directory $TASKS_STATE_DIR"
    fi
    if [[ -n "${TX_NEW_RELEASE_DIR:-}" && -d "$TX_NEW_RELEASE_DIR" && "$TX_NEW_RELEASE_DIR" == "$DEPLOY_ROOT/releases/"* ]]; then
      rm -rf -- "$TX_NEW_RELEASE_DIR" || record_rollback_failure "remove staged release $TX_NEW_RELEASE_DIR"
    fi
  fi
  restore_service_activity_after_rollback
  if [[ "$scope" == "rollback" && "${TX_SERVICE_STATE_MODIFIED:-0}" -eq 1 ]]; then
    verify_rollback_recovery_health
  fi
  cleanup_staging
  if [[ -n "${TX_UNIT_BACKUP_DIR:-}" && -d "$TX_UNIT_BACKUP_DIR" ]]; then
    rm -rf -- "$TX_UNIT_BACKUP_DIR" || true
  fi
  if [[ -n "${TX_ENV_BACKUP_DIR:-}" && -d "$TX_ENV_BACKUP_DIR" ]]; then
    rm -rf -- "$TX_ENV_BACKUP_DIR" || true
  fi
  if [[ "$scope" == "all" ]]; then
    rmdir "$DEPLOY_ROOT/releases" >/dev/null 2>&1 || true
    rmdir "$ETC_DIR" >/dev/null 2>&1 || true
    rmdir "$SYSTEMD_DIR" >/dev/null 2>&1 || true
    rmdir "$DEPLOY_ROOT" >/dev/null 2>&1 || true
  fi
  TX_UNIT_BACKUP_DIR=""
  TX_ENV_BACKUP_DIR=""
  INSTALL_TX_ACTIVE=0
  if (( ${#ROLLBACK_ERRORS[@]} > 0 )); then
    echo "ERROR: rollback recovery failed with ${#ROLLBACK_ERRORS[@]} issue(s)" >&2
    for err in "${ROLLBACK_ERRORS[@]}"; do
      echo "ERROR: rollback recovery: ${err}" >&2
    done
    echo "ERROR: recovery incomplete; previous release/configuration/service state could not be confirmed restored. Manual recovery required: stop affected deployment services, inspect retained releases and deployment-owned env/unit files against backups, restore previous service enablement/activity, then run read-only status/verify. Persistent task/AI usage state, credentials, and unrelated services were not modified by rollback recovery. See docs/production-deployment.md." >&2
  elif [[ "$scope" == "rollback" ]]; then
    info "rollback recovery complete: previous release reference, configuration, unit files, and service states restored"
  fi
}

on_exit() {
  local status=$?
  trap - EXIT
  if [[ "$status" -ne 0 && "${INSTALL_TX_ACTIVE:-0}" -eq 1 ]]; then
    rollback_failed_install || true
  fi
  if [[ "$status" -ne 0 && "${TASKS_CONFIGURE_TX_ACTIVE:-0}" -eq 1 ]]; then
    rollback_tasks_configure || true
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
    for p in "$DEPLOY_ROOT" "$ETC_DIR" "$SYSTEMD_DIR" "$RUNTIME_DIR" "$WORKSPACE_METADATA_DIR" "$TASKS_STATE_DIR"; do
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
  for label_path in "DEPLOY_ROOT:$DEPLOY_ROOT" "ETC_DIR:$ETC_DIR" "SYSTEMD_DIR:$SYSTEMD_DIR" "RUNTIME_DIR:$RUNTIME_DIR" "WORKSPACE_METADATA_DIR:$WORKSPACE_METADATA_DIR" "DOCKER_BRIDGE_DIR:$DOCKER_BRIDGE_DIR" "TASKS_STATE_DIR:$TASKS_STATE_DIR" "JOBS_STATE_DIR:$JOBS_STATE_DIR"; do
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
  case "$DOCKER_BRIDGE_DIR" in
    "/"|"/home"*|"/root"*|"/usr"*|"/etc"*|"/var"*|"/opt"*|"/run"|"/tmp") fail "refusing unsafe Docker bridge directory: $DOCKER_BRIDGE_DIR" ;;
  esac
  [[ "$DOCKER_BRIDGE_DIR" != "$WORKSPACE_METADATA_DIR" && "$DOCKER_BRIDGE_DIR" != "$RUNTIME_DIR" ]] || fail "Docker bridge directory must be separate from workspace/runtime directories"
  case "$TASKS_STATE_DIR" in
    "/"|"/home"*|"/root"*|"/usr"*|"/etc"*|"/var"|"/var/lib"|"/opt"*|"/run"|"/tmp") fail "refusing unsafe task state directory: $TASKS_STATE_DIR" ;;
  esac
  [[ "$TASKS_STATE_DIR" != "$WORKSPACE_METADATA_DIR" && "$TASKS_STATE_DIR" != "$RUNTIME_DIR" && "$TASKS_STATE_DIR" != "$DOCKER_BRIDGE_DIR" && "$TASKS_STATE_DIR" != "$AI_USAGE_STATE_DIR" && "$TASKS_STATE_DIR" != "$AI_USAGE_METADATA_DIR" && "$TASKS_STATE_DIR" != "$AI_USAGE_LOCAL_DIR" ]] || fail "task state directory must be separate from other deployment state/bridge directories"
  case "$JOBS_STATE_DIR" in
    "/"|"/home"*|"/root"*|"/usr"*|"/etc"*|"/var"|"/var/lib"|"/opt"*|"/run"|"/tmp") fail "refusing unsafe job state directory: $JOBS_STATE_DIR" ;;
  esac
  [[ "$JOBS_STATE_DIR" != "$TASKS_STATE_DIR" && "$JOBS_STATE_DIR" != "$WORKSPACE_METADATA_DIR" && "$JOBS_STATE_DIR" != "$RUNTIME_DIR" && "$JOBS_STATE_DIR" != "$DOCKER_BRIDGE_DIR" && "$JOBS_STATE_DIR" != "$AI_USAGE_STATE_DIR" && "$JOBS_STATE_DIR" != "$AI_USAGE_METADATA_DIR" && "$JOBS_STATE_DIR" != "$AI_USAGE_LOCAL_DIR" ]] || fail "job state directory must be separate from other deployment state/bridge directories"
}

validate_linux_identity_name() {
  local kind="$1" name="$2"
  if [[ "$kind" == "service user" ]]; then
    [[ "$name" =~ ^[a-z_][a-z0-9_-]*$ ]] || fail "invalid service user name: $name"
    [[ ${#name} -le 32 ]] || fail "service user name must be at most 32 characters for portable Linux useradd: $name"
    [[ "$name" != "root" ]] || fail "service users must not be root"
  else
    [[ "$name" =~ ^[a-z_][a-z0-9_-]*$ ]] || fail "invalid group name: $name"
    [[ ${#name} -le 32 ]] || fail "group name must be at most 32 characters for portable Linux groupadd: $name"
    [[ "$name" != "docker" ]] || fail "production groups must not be docker"
  fi
}

validate_service_config() {
  local service_users=("$API_USER" "$COLLECTOR_USER" "$DOCKER_PUBLISHER_USER" "$AI_USAGE_PUBLISHER_USER")
  local service_groups=("$SOCKET_GROUP" "$AGENT_GROUP" "$WORKSPACE_METADATA_GROUP" "$DOCKER_BRIDGE_GROUP" "$AI_USAGE_GROUP" "$AI_USAGE_LOCAL_GROUP" "$AI_USAGE_CREDENTIAL_GROUP")
  local name
  for name in "${service_users[@]}"; do
    validate_linux_identity_name "service user" "$name"
  done
  [[ "$API_USER" != "$COLLECTOR_USER" ]] || fail "API and collector service users must be distinct"
  for group in "${service_groups[@]}"; do
    validate_linux_identity_name "group" "$group"
  done
  [[ "$SOCKET_GROUP" != "$AGENT_GROUP" ]] || fail "socket and agent bridge groups must be distinct"
  [[ "$WORKSPACE_METADATA_GROUP" != "$SOCKET_GROUP" && "$WORKSPACE_METADATA_GROUP" != "$AGENT_GROUP" ]] || fail "workspace metadata bridge group must be distinct"
  [[ "$DOCKER_BRIDGE_GROUP" != "$SOCKET_GROUP" && "$DOCKER_BRIDGE_GROUP" != "$AGENT_GROUP" && "$DOCKER_BRIDGE_GROUP" != "$WORKSPACE_METADATA_GROUP" ]] || fail "Docker bridge group must be distinct"
  [[ "$DOCKER_PUBLISHER_USER" != "root" && "$DOCKER_PUBLISHER_USER" != "$HUMAN_USER" && "$DOCKER_PUBLISHER_USER" != "$API_USER" && "$DOCKER_PUBLISHER_USER" != "$COLLECTOR_USER" && "$DOCKER_PUBLISHER_USER" != "$PUBLISHER_USER" ]] || fail "Docker publisher identity must be distinct from root, human, API, collector, and workspace publisher"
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
MOTO_TASKS_ENABLED=false
MOTO_TASKS_STATE_DIR=
MOTO_TASKS_TRUSTED_ORIGIN=
MOTO_JOBS_ENABLED=false
MOTO_JOBS_STATE_DIR=
MOTO_JOBS_TRUSTED_ORIGIN=
MOTO_JOBS_WORKTREE_ROOT=
MOTO_JOBS_PASSPHRASE_HASH=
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
MOTO_DOCKER_METADATA_DIR=
MOTO_DOCKER_METADATA_GROUP=
MOTO_DOCKER_METADATA_OWNER_UID=
MOTO_DOCKER_METADATA_STALE_AFTER_SECS=30
MOTO_DOCKER_METADATA_MAX_FILE_BYTES=262144
MOTO_AI_USAGE_METADATA_DIR=
MOTO_AI_USAGE_METADATA_GROUP=
MOTO_AI_USAGE_METADATA_OWNER_UID=
MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS=30
MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES=262144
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

ai_usage_publisher_env_content() {
  local publisher_uid
  publisher_uid="$(id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  cat <<ENV
# Generated by deploy/scripts/deploy-production.sh; root-owned, mode 0644.
# Provider integrations and local Pi usage remain disabled until explicitly enabled.
MOTO_AI_USAGE_METADATA_DIR=${AI_USAGE_METADATA_DIR}
MOTO_AI_USAGE_METADATA_GROUP=${AI_USAGE_GROUP}
MOTO_AI_USAGE_STATE_DIR=${AI_USAGE_STATE_DIR}
MOTO_AI_USAGE_PUBLISH_INTERVAL_SECS=30
MOTO_AI_USAGE_MAX_SNAPSHOT_BYTES=262144
MOTO_AI_USAGE_RETENTION_DAYS=90
MOTO_AI_USAGE_MAX_RESPONSE_BYTES=2097152
MOTO_AI_USAGE_MAX_RETRIES=3
MOTO_AI_USAGE_BACKOFF_BASE_SECS=15
MOTO_AI_USAGE_BACKOFF_MAX_SECS=900
MOTO_AI_USAGE_OPENCODE_ENABLED=false
MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=${AI_USAGE_OPENCODE_CREDENTIAL_ID}
MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${AI_USAGE_OPENCODE_CREDENTIAL}
MOTO_AI_USAGE_OPENCODE_METER_INTERVAL_SECS=300
MOTO_AI_USAGE_OPENCODE_EXPORT_INTERVAL_SECS=900
MOTO_AI_USAGE_OPENCODE_EXPORT_RANGES=7d
MOTO_AI_USAGE_OPENCODE_TIMEOUT_MS=10000
MOTO_AI_USAGE_CODEX_ENABLED=false
MOTO_AI_USAGE_CODEX_BIN=${AI_USAGE_CODEX_BIN}
MOTO_AI_USAGE_CODEX_HOME=${AI_USAGE_STATE_DIR}/codex
MOTO_AI_USAGE_CODEX_POLL_INTERVAL_SECS=300
MOTO_AI_USAGE_CODEX_TIMEOUT_MS=5000
MOTO_AI_USAGE_LOCAL_ENABLED=false
MOTO_AI_USAGE_LOCAL_DIR=${AI_USAGE_LOCAL_DIR}
MOTO_AI_USAGE_LOCAL_OWNER_UID=${publisher_uid}
MOTO_AI_USAGE_LOCAL_GROUP=${AI_USAGE_LOCAL_GROUP}
MOTO_AI_USAGE_LOCAL_INTERVAL_SECS=60
MOTO_AI_USAGE_WORKSPACE_BRIDGE_DIR=${WORKSPACE_METADATA_DIR}
MOTO_AI_USAGE_WORKSPACE_BRIDGE_GROUP=${WORKSPACE_METADATA_GROUP}
MOTO_AI_USAGE_WORKSPACE_BRIDGE_OWNER_UID=${publisher_uid}
RUST_LOG=moto_dev_center_ai_usage_publisher=info,moto_ai_usage_publisher=info
ENV
}

docker_publisher_env_content() {
  cat <<ENV
# Generated by deploy/scripts/deploy-production.sh; root-owned, mode 0644.
# Docker socket access is root-equivalent; service remains disabled unless activated.
MOTO_DOCKER_METADATA_DIR=${DOCKER_BRIDGE_DIR}
MOTO_DOCKER_METADATA_GROUP=${DOCKER_BRIDGE_GROUP}
MOTO_DOCKER_PUBLISH_INTERVAL_SECS=5
MOTO_DOCKER_TIMEOUT_MS=750
MOTO_DOCKER_METADATA_MAX_FILE_BYTES=262144
MOTO_DOCKER_SHARED_SERVICES=
MOTO_DOCKER_REQUIRE_ISOLATION=true
RUST_LOG=moto_dev_center_docker_publisher=info,moto_docker_publisher=info
ENV
}

migrate_docker_publisher_env_content() {
  local content="$1"
  if [[ -z "$(env_value "$content" MOTO_DOCKER_METADATA_DIR)" ]]; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_DIR "$DOCKER_BRIDGE_DIR")"
  fi
  if [[ -z "$(env_value "$content" MOTO_DOCKER_METADATA_GROUP)" ]]; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_GROUP "$DOCKER_BRIDGE_GROUP")"
  fi
  if [[ "$(env_value "$content" MOTO_DOCKER_REQUIRE_ISOLATION)" != "true" ]]; then
    content="$(replace_env_key "$content" MOTO_DOCKER_REQUIRE_ISOLATION true)"
  fi
  printf '%s\n' "$content"
}

migrate_ai_usage_publisher_env_content() {
  local content="$1" publisher_uid defaults key pair
  publisher_uid="$(id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  local -a pairs=(
    "MOTO_AI_USAGE_METADATA_DIR=${AI_USAGE_METADATA_DIR}"
    "MOTO_AI_USAGE_METADATA_GROUP=${AI_USAGE_GROUP}"
    "MOTO_AI_USAGE_STATE_DIR=${AI_USAGE_STATE_DIR}"
    "MOTO_AI_USAGE_PUBLISH_INTERVAL_SECS=30"
    "MOTO_AI_USAGE_MAX_SNAPSHOT_BYTES=262144"
    "MOTO_AI_USAGE_RETENTION_DAYS=90"
    "MOTO_AI_USAGE_MAX_RESPONSE_BYTES=2097152"
    "MOTO_AI_USAGE_MAX_RETRIES=3"
    "MOTO_AI_USAGE_BACKOFF_BASE_SECS=15"
    "MOTO_AI_USAGE_BACKOFF_MAX_SECS=900"
    "MOTO_AI_USAGE_OPENCODE_ENABLED=false"
    "MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=${AI_USAGE_OPENCODE_CREDENTIAL_ID}"
    "MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${AI_USAGE_OPENCODE_CREDENTIAL}"
    "MOTO_AI_USAGE_OPENCODE_METER_INTERVAL_SECS=300"
    "MOTO_AI_USAGE_OPENCODE_EXPORT_INTERVAL_SECS=900"
    "MOTO_AI_USAGE_OPENCODE_EXPORT_RANGES=7d"
    "MOTO_AI_USAGE_OPENCODE_TIMEOUT_MS=10000"
    "MOTO_AI_USAGE_CODEX_ENABLED=false"
    "MOTO_AI_USAGE_CODEX_BIN=${AI_USAGE_CODEX_BIN}"
    "MOTO_AI_USAGE_CODEX_HOME=${AI_USAGE_STATE_DIR}/codex"
    "MOTO_AI_USAGE_CODEX_POLL_INTERVAL_SECS=300"
    "MOTO_AI_USAGE_CODEX_TIMEOUT_MS=5000"
    "MOTO_AI_USAGE_LOCAL_ENABLED=false"
    "MOTO_AI_USAGE_LOCAL_DIR=${AI_USAGE_LOCAL_DIR}"
    "MOTO_AI_USAGE_LOCAL_OWNER_UID=${publisher_uid}"
    "MOTO_AI_USAGE_LOCAL_GROUP=${AI_USAGE_LOCAL_GROUP}"
    "MOTO_AI_USAGE_LOCAL_INTERVAL_SECS=60"
    "MOTO_AI_USAGE_WORKSPACE_BRIDGE_DIR=${WORKSPACE_METADATA_DIR}"
    "MOTO_AI_USAGE_WORKSPACE_BRIDGE_GROUP=${WORKSPACE_METADATA_GROUP}"
    "MOTO_AI_USAGE_WORKSPACE_BRIDGE_OWNER_UID=${publisher_uid}"
    "RUST_LOG=moto_dev_center_ai_usage_publisher=info,moto_ai_usage_publisher=info"
  )
  for pair in "${pairs[@]}"; do
    key="${pair%%=*}"
    if ! grep -q "^${key}=" <<<"$content"; then
      content="$(replace_env_key "$content" "$key" "${pair#*=}")"
    fi
  done
  local opencode_ref opencode_source
  opencode_ref="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE)"
  opencode_source="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE)"
  if [[ "$opencode_ref" == /* ]]; then
    # Migrate legacy absolute source paths to systemd LoadCredential ID + explicit root-only source.
    if [[ -z "$opencode_source" ]]; then opencode_source="$opencode_ref"; fi
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE "$opencode_source")"
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE "$AI_USAGE_OPENCODE_CREDENTIAL_ID")"
  elif [[ "$opencode_ref" != "$AI_USAGE_OPENCODE_CREDENTIAL_ID" ]]; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE "$AI_USAGE_OPENCODE_CREDENTIAL_ID")"
  fi
  if [[ -z "$opencode_source" ]]; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE "$AI_USAGE_OPENCODE_CREDENTIAL")"
  fi
  local local_dir local_enabled
  local_dir="$(env_value "$content" MOTO_AI_USAGE_LOCAL_DIR)"
  local_enabled="$(env_value "$content" MOTO_AI_USAGE_LOCAL_ENABLED)"
  if [[ -n "$local_dir" && "$local_enabled" != "true" && "$local_dir" != "$AI_USAGE_LOCAL_DIR" ]]; then
    # Migrate disabled/local-disabled legacy home paths to the configured non-home input path.
    content="$(replace_env_key "$content" MOTO_AI_USAGE_LOCAL_DIR "$AI_USAGE_LOCAL_DIR")"
  fi
  printf '%s\n' "$content"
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
  if ! grep -q '^MOTO_DOCKER_METADATA_DIR=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_DIR "")"
  fi
  if ! grep -q '^MOTO_DOCKER_METADATA_GROUP=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_GROUP "")"
  fi
  if ! grep -q '^MOTO_DOCKER_METADATA_OWNER_UID=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_OWNER_UID "")"
  fi
  if ! grep -q '^MOTO_DOCKER_METADATA_STALE_AFTER_SECS=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_STALE_AFTER_SECS "30")"
  fi
  if ! grep -q '^MOTO_DOCKER_METADATA_MAX_FILE_BYTES=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_MAX_FILE_BYTES "262144")"
  fi
  if ! grep -q '^MOTO_AI_USAGE_METADATA_DIR=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_DIR "")"
  fi
  if ! grep -q '^MOTO_AI_USAGE_METADATA_GROUP=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_GROUP "")"
  fi
  if ! grep -q '^MOTO_AI_USAGE_METADATA_OWNER_UID=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_OWNER_UID "")"
  fi
  if ! grep -q '^MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS "30")"
  fi
  if ! grep -q '^MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES "262144")"
  fi
  printf '%s\n' "$content"
}

migrate_api_env_content() {
  local content="$1"
  if ! grep -q '^MOTO_TASKS_ENABLED=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_TASKS_ENABLED false)"
  fi
  if ! grep -q '^MOTO_TASKS_STATE_DIR=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_TASKS_STATE_DIR "")"
  fi
  if ! grep -q '^MOTO_TASKS_TRUSTED_ORIGIN=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_TASKS_TRUSTED_ORIGIN "")"
  fi
  if ! grep -q '^MOTO_JOBS_ENABLED=' <<<"$content"; then
    content="$(replace_env_key "$content" MOTO_JOBS_ENABLED false)"
  fi
  for key in MOTO_JOBS_STATE_DIR MOTO_JOBS_TRUSTED_ORIGIN MOTO_JOBS_WORKTREE_ROOT MOTO_JOBS_PASSPHRASE_HASH; do
    if ! grep -q "^${key}=" <<<"$content"; then
      content="$(replace_env_key "$content" "$key" "")"
    fi
  done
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

validate_release_name() {
  local name="$1"
  [[ -n "$name" && "$name" =~ ^[A-Za-z0-9_][A-Za-z0-9._-]*$ ]] || fail "invalid release name: ${name:-empty}"
  [[ "$name" != "." && "$name" != ".." && "$name" != *".."* ]] || fail "release name must not contain traversal or hidden path segments: $name"
}

validate_release_tree_permissions() {
  local release_dir="$1" label="$2"
  [[ -d "$release_dir" && ! -L "$release_dir" ]] || fail "$label must be a real directory: $release_dir"
  if [[ -n "$(find "$release_dir" -type l -print -quit)" ]]; then
    fail "$label must not contain symlinks: $release_dir"
  fi
  if [[ -n "$(find "$release_dir" ! -type d ! -type f -print -quit)" ]]; then
    fail "$label must contain only regular files and directories: $release_dir"
  fi
  if [[ -n "$(find "$release_dir" -perm /022 -print -quit)" ]]; then
    fail "$label must not contain group/world-writable entries: $release_dir"
  fi
}

validate_job_schema_manifest_field() {
  local manifest="$1" matches value
  matches="$(grep -c '"job_schema_version"[[:space:]]*:' "$manifest" || true)"
  if [[ "$matches" -eq 0 ]]; then
    return 0
  fi
  [[ "$matches" -eq 1 ]] || fail "release manifest contains duplicate job_schema_version: $manifest"
  if ! value="$(awk '
    /"job_schema_version"[[:space:]]*:/ {
      line=$0
      sub(/^[^:]*:[[:space:]]*/, "", line)
      sub(/[[:space:]]*[,}][[:space:]]*$/, "", line)
      print line
      found=1
    }
    END { if (!found) exit 1 }
  ' "$manifest")"; then
    fail "could not read job_schema_version from $manifest"
  fi
  [[ "$value" =~ ^[1-9][0-9]*$ ]] || fail "release manifest job_schema_version must be a single positive integer: $manifest"
  [[ ${#value} -le 7 ]] && (( 10#"$value" <= 1000000 )) || fail "release manifest job_schema_version is out of range: $manifest"
}

# Empty output means legacy metadata. The complete modern policy is validated
# together; a partial or ambiguous declaration must not relax the old guard.
read_jobs_schema_policy() {
  local manifest="$1"
  grep -Eq '"job_schema_(existing_min_version|startup_migration_target)"' "$manifest" || return 0
  python3 -I - "$manifest" <<'PY'
import json
import sys


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate field")
        result[key] = value
    return result


try:
    with open(sys.argv[1], encoding="utf-8") as manifest:
        data = json.load(manifest, object_pairs_hook=unique)
    low = data["job_schema_existing_min_version"]
    high = data["job_schema_version"]
    if (type(low) is not int or type(high) is not int
            or not 1 <= low <= high <= 1_000_000
            or data["job_schema_startup_migration_target"] is not None):
        raise ValueError("invalid Jobs policy")
    print(low, high)
except (OSError, ValueError, KeyError, TypeError, RecursionError):
    sys.exit(1)
PY
}

validate_release_manifest() {
  local release_dir="$1" manifest="$release_dir/release.json" key
  [[ -f "$manifest" && ! -L "$manifest" ]] || fail "release manifest missing, not regular, or symlinked: $manifest"
  grep -Eq '"name"[[:space:]]*:[[:space:]]*"moto-dev-center"' "$manifest" || fail "release manifest name must be moto-dev-center"
  for key in version git_commit release; do
    grep -Eq "\"${key}\"[[:space:]]*:[[:space:]]*\"[^\"]+\"" "$manifest" || fail "release manifest missing non-empty $key"
  done
  grep -Eq '"compatibility_verified"[[:space:]]*:[[:space:]]*true' "$manifest" || fail "release manifest lacks compatibility verification"
  local policy
  policy="$(read_jobs_schema_policy "$manifest")" || fail "release manifest has invalid Jobs startup/schema policy: $manifest"
  if [[ -z "$policy" ]]; then
    validate_job_schema_manifest_field "$manifest"
  fi
}

validate_release_structure() {
  local release_dir="$1" allow_legacy="${2:-0}"
  [[ -d "$release_dir" ]] || fail "release directory missing: $release_dir"
  [[ ! -L "$release_dir" ]] || fail "release directory must not be a symlink: $release_dir"
  if [[ -n "$(find "$release_dir" -type l -print -quit)" ]]; then
    fail "release must not contain symlinks: $release_dir"
  fi
  [[ -f "$release_dir/release.json" ]] || fail "release.json missing: $release_dir"
  validate_release_manifest "$release_dir"
  [[ -f "$release_dir/SHA256SUMS" ]] || fail "SHA256SUMS missing: $release_dir"
  awk 'NF != 2 { exit 1 } { p=$2; if (p ~ /^\// || p ~ /(^|\/)\.\.($|\/)/) exit 1; if (!(p == "release.json" || p == "README.md" || p ~ /^(bin|share)\//)) exit 1 }' "$release_dir/SHA256SUMS" || fail "SHA256SUMS contains an unsafe path"
  (cd "$release_dir" && sha256sum -c --status SHA256SUMS) || fail "release checksum verification failed: $release_dir"
  if [[ -n "$(read_jobs_schema_policy "$release_dir/release.json")" ]]; then
    awk '$2 == "release.json" { m++ } $2 == "bin/moto-dev-center-api" { a++ } END { exit !(m == 1 && a == 1) }' "$release_dir/SHA256SUMS" || fail "Jobs schema policy and API binary must be checksummed"
  fi
  [[ -x "$release_dir/bin/moto-dev-center-api" ]] || fail "missing executable API binary"
  [[ -x "$release_dir/bin/moto-collector" ]] || fail "missing executable collector binary"
  if [[ "$allow_legacy" -ne 1 ]]; then
    [[ -x "$release_dir/bin/moto-workspace-publisher" ]] || fail "missing executable workspace publisher binary"
    [[ -x "$release_dir/bin/moto-docker-publisher" ]] || fail "missing executable Docker publisher binary"
    [[ -x "$release_dir/bin/moto-ai-usage-publisher" ]] || fail "missing executable AI usage publisher binary"
  fi
  if grep -Eq '"has_workspace_operator"[[:space:]]*:[[:space:]]*true' "$release_dir/release.json"; then
    [[ -x "$release_dir/bin/moto-workspace-operator" ]] || fail "missing executable workspace operator binary"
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
  if [[ -x "$release_dir/bin/moto-docker-publisher" ]]; then
    "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-docker-publisher" >/dev/null || fail "Docker publisher binary compatibility failed"
  fi
  if [[ -x "$release_dir/bin/moto-ai-usage-publisher" ]]; then
    "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-ai-usage-publisher" >/dev/null || fail "AI usage publisher binary compatibility failed"
  fi
  if [[ -x "$release_dir/bin/moto-workspace-operator" ]]; then
    "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-workspace-operator" >/dev/null || fail "workspace operator binary compatibility failed"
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

release_manifest_schema_version() {
  local release_dir="$1" key="$2" json
  [[ -f "$release_dir/release.json" && ! -L "$release_dir/release.json" ]] || return 1
  json="$(tr -d '\n' < "$release_dir/release.json")"
  [[ "$json" =~ \"${key}\"[[:space:]]*:[[:space:]]*([0-9]+) ]] || return 1
  printf '%s' "${BASH_REMATCH[1]}"
}

read_sqlite_schema_version() {
  local db_path="$1" label="$2" version
  [[ -f "$db_path" && ! -L "$db_path" ]] || fail "$label database must be a regular non-symlink file: $db_path"
  command -v sqlite3 >/dev/null 2>&1 || fail "$label schema compatibility check requires sqlite3 host prerequisite"
  if ! version="$(sqlite3 -batch -readonly "$db_path" 'PRAGMA user_version;' 2>/dev/null)"; then
    fail "$label database schema version could not be read: $db_path"
  fi
  version="$(printf '%s' "$version" | tr -d '[:space:]')"
  [[ "$version" =~ ^[0-9]+$ ]] || fail "$label database returned an invalid schema version"
  printf '%s' "$version"
}

jobs_owner_account_name() {
  local owner_uid="$1" label="${2:-job}" entry reverse_entry account_name entry_uid
  [[ "$owner_uid" =~ ^[0-9]+$ && "$owner_uid" != "0" ]] || fail "$label database owner UID must be numeric and non-root for runuser"
  command -v getent >/dev/null 2>&1 || fail "$label schema compatibility check requires getent for runuser owner resolution"
  entry="$(getent passwd "$owner_uid")" || fail "$label database owner UID $owner_uid is missing from the system account database"
  [[ -n "$entry" && "$entry" != *$'\n'* ]] || fail "$label database owner UID $owner_uid must resolve to exactly one system account"
  IFS=: read -r account_name _ entry_uid _ <<< "$entry"
  [[ "$account_name" =~ ^[a-z_][a-z0-9_-]*$ && ${#account_name} -le 32 ]] || fail "$label database owner account name is malformed"
  [[ "$account_name" != "root" && "$entry_uid" == "$owner_uid" && "$entry_uid" != "0" ]] || fail "$label database owner account resolution is root or mismatched"
  reverse_entry="$(getent passwd "$account_name")" || fail "$label database owner account $account_name cannot be resolved by name"
  [[ -n "$reverse_entry" && "$reverse_entry" != *$'\n'* ]] || fail "$label database owner account $account_name must resolve to exactly one system account"
  [[ "$reverse_entry" == "$entry" ]] || fail "$label database owner account forward/reverse resolution is ambiguous or mismatched"
  printf '%s' "$account_name"
}

read_jobs_schema_version() {
  local db_path="$1" label="$2" owner_uid version helper="$SCRIPT_DIR/read-jobs-schema-version.py"
  local python_bin helper_mode owner_account
  [[ -f "$db_path" && ! -L "$db_path" ]] || fail "$label database must be a regular non-symlink file: $db_path"
  [[ -f "$helper" && ! -L "$helper" ]] || fail "missing reviewed $label schema helper: $helper"
  path_has_symlink_component "$helper" && fail "reviewed $label schema helper must not contain symlink components: $helper"
  helper_mode="$(stat -c '%a' "$helper")" || fail "reviewed $label schema helper mode could not be read"
  [[ "$helper_mode" =~ ^[0-7]+$ ]] || fail "reviewed $label schema helper has an invalid mode"
  [[ $(( 8#$helper_mode & 8#022 )) -eq 0 ]] || fail "reviewed $label schema helper must not be group/world writable"
  command -v python3 >/dev/null 2>&1 || fail "$label schema compatibility check requires python3 host prerequisite"
  python_bin="$(command -v python3)"
  owner_uid="$(stat -c '%u' "$db_path")"
  [[ "$owner_uid" =~ ^[0-9]+$ && "$owner_uid" != "0" ]] || fail "$label database must be owned by a non-root API user"
  if [[ "$(id -u)" -eq "$owner_uid" ]]; then
    version="$(env -i PATH=/usr/bin:/bin HOME=/tmp LANG=C "$python_bin" -I - --db "$db_path" --expected-uid "$owner_uid" < "$helper")" || fail "$label database schema version could not be read as its owner"
  elif command -v setpriv >/dev/null 2>&1; then
    version="$(env -i PATH=/usr/bin:/bin HOME=/tmp LANG=C setpriv --reuid "$owner_uid" --regid "$owner_uid" --clear-groups "$python_bin" -I - --db "$db_path" --expected-uid "$owner_uid" < "$helper")" || fail "$label database schema version could not be read as its owner"
  elif command -v runuser >/dev/null 2>&1; then
    owner_account="$(jobs_owner_account_name "$owner_uid" "$label")" || fail "$label database owner account could not be resolved safely for runuser"
    version="$(env -i PATH=/usr/bin:/bin HOME=/tmp LANG=C runuser --user "$owner_account" -- "$python_bin" -I - --db "$db_path" --expected-uid "$owner_uid" < "$helper")" || fail "$label database schema version could not be read as its owner"
  else
    fail "$label schema compatibility check requires owner UID $owner_uid execution (setpriv or runuser)"
  fi
  version="$(printf '%s' "$version" | tr -d '[:space:]')"
  [[ "$version" =~ ^[0-9]+$ ]] || fail "$label database returned an invalid schema version"
  printf '%s' "$version"
}

validate_release_schema_compatibility() {
  local release_dir="$1" target_has_ai_usage_publisher="$2" check_task_ai="${3:-0}"
  local previous_release_dir="" current_target
  if [[ -L "$DEPLOY_ROOT/current" ]]; then
    current_target="$(readlink -- "$DEPLOY_ROOT/current")"
    if [[ "$current_target" == releases/* && "$current_target" != *..* && -d "$DEPLOY_ROOT/$current_target" && ! -L "$DEPLOY_ROOT/$current_target" ]]; then
      previous_release_dir="$DEPLOY_ROOT/$current_target"
    fi
  fi
  if [[ "$check_task_ai" -eq 1 ]]; then
  local task_db="$TASKS_STATE_DIR/tasks.sqlite3"
  if [[ -e "$task_db" || -L "$task_db" ]]; then
    local task_version target_task_version previous_task_version
    task_version="$(read_sqlite_schema_version "$task_db" "task")"
    if ! target_task_version="$(release_manifest_schema_version "$release_dir" task_schema_version)"; then
      fail "rollback target $(basename -- "$release_dir") lacks task_schema_version metadata; refusing unsafe rollback across live task database schema version $task_version. Do not modify retained release manifests; prepare a compatible fallback release from the original source commit using deploy/scripts/package-release.sh with verified source schema constants."
    fi
    if (( task_version > target_task_version )); then
      fail "rollback target $(basename -- "$release_dir") supports task schema version $target_task_version, but live task database is schema version $task_version; refusing unsafe rollback (use a compatible release or documented backup/restore procedure)"
    fi
    if (( target_task_version > task_version )); then
      if [[ -z "$previous_release_dir" ]] || ! previous_task_version="$(release_manifest_schema_version "$previous_release_dir" task_schema_version)"; then
        fail "rollback target $(basename -- "$release_dir") may migrate task database from schema version $task_version to $target_task_version, but the previous release lacks task_schema_version metadata; refusing unsafe rollback because automatic recovery to the previous release could not be confirmed"
      fi
      if (( previous_task_version < target_task_version )); then
        fail "rollback target $(basename -- "$release_dir") may migrate task database from schema version $task_version to $target_task_version, but previous release $(basename -- "$previous_release_dir") supports only task schema version $previous_task_version; refusing unsafe rollback because automatic recovery to the previous release could not open the migrated database"
      fi
    fi
  fi
  if [[ "$target_has_ai_usage_publisher" -eq 1 ]]; then
    local ai_db="$AI_USAGE_STATE_DIR/usage.sqlite3"
    if [[ -e "$ai_db" || -L "$ai_db" ]]; then
      local ai_version target_ai_version previous_ai_version
      ai_version="$(read_sqlite_schema_version "$ai_db" "AI usage")"
      if ! target_ai_version="$(release_manifest_schema_version "$release_dir" ai_usage_schema_version)"; then
        fail "rollback target $(basename -- "$release_dir") lacks ai_usage_schema_version metadata; refusing unsafe rollback across live AI usage database schema version $ai_version. Do not modify retained release manifests; prepare a compatible fallback release from the original source commit using deploy/scripts/package-release.sh with verified source schema constants."
      fi
      if (( ai_version > target_ai_version )); then
        fail "rollback target $(basename -- "$release_dir") supports AI usage schema version $target_ai_version, but live AI usage database is schema version $ai_version; refusing unsafe rollback (use a compatible release or documented backup/restore procedure)"
      fi
      if (( target_ai_version > ai_version )); then
        if [[ -z "$previous_release_dir" ]] || ! previous_ai_version="$(release_manifest_schema_version "$previous_release_dir" ai_usage_schema_version)"; then
          fail "rollback target $(basename -- "$release_dir") may migrate AI usage database from schema version $ai_version to $target_ai_version, but the previous release lacks ai_usage_schema_version metadata; refusing unsafe rollback because automatic recovery to the previous release could not be confirmed"
        fi
        if (( previous_ai_version < target_ai_version )); then
          fail "rollback target $(basename -- "$release_dir") may migrate AI usage database from schema version $ai_version to $target_ai_version, but previous release $(basename -- "$previous_release_dir") supports only AI usage schema version $previous_ai_version; refusing unsafe rollback because automatic recovery to the previous release could not open the migrated database"
        fi
      fi
    fi
  fi
  fi
  if [[ -e "$JOBS_STATE_DIR" || -L "$JOBS_STATE_DIR" ]]; then
    validate_jobs_state_directory_existing "$JOBS_STATE_DIR"
  fi
  local jobs_db="$JOBS_STATE_DIR/jobs.sqlite3" policy min_schema target_jobs_version
  JOBS_SCHEMA_PREFLIGHT=""
  policy="$(read_jobs_schema_policy "$release_dir/release.json")" || fail "invalid target Jobs schema policy"
  JOBS_SCHEMA_INITIAL=""
  if [[ -n "$policy" ]]; then
    read -r JOBS_SCHEMA_INITIAL target_jobs_version <<< "$policy"
  fi
  if [[ -e "$jobs_db" || -L "$jobs_db" ]]; then
    local jobs_version previous_jobs_version
    jobs_version="$(read_jobs_schema_version "$jobs_db" "job")"
    JOBS_SCHEMA_PREFLIGHT="$jobs_version"
    if [[ -n "$policy" ]]; then
      read -r min_schema target_jobs_version <<< "$policy"
      if (( jobs_version < min_schema || jobs_version > target_jobs_version )); then
        fail "release $(basename -- "$release_dir") supports existing job schemas $min_schema through $target_jobs_version, but live job database is schema version $jobs_version; refusing unsafe transition"
      fi
      return 0
    fi
    if ! target_jobs_version="$(release_manifest_schema_version "$release_dir" job_schema_version)" || (( target_jobs_version < 1 )); then
      fail "release $(basename -- "$release_dir") lacks valid job_schema_version metadata; refusing unsafe transition across live job database schema version $jobs_version. Do not modify retained release manifests; prepare a compatible fallback release from the original source commit using deploy/scripts/package-release.sh with verified source schema constants."
    fi
    if (( jobs_version > target_jobs_version )); then
      fail "release $(basename -- "$release_dir") supports job schema version $target_jobs_version, but live job database is schema version $jobs_version; refusing unsafe transition (use a compatible release or documented backup/restore procedure)"
    fi
    if (( target_jobs_version > jobs_version )); then
      if [[ -z "$previous_release_dir" ]] || ! previous_jobs_version="$(release_manifest_schema_version "$previous_release_dir" job_schema_version)" || (( previous_jobs_version < 1 )); then
        fail "release $(basename -- "$release_dir") may migrate job database from schema version $jobs_version to $target_jobs_version, but the previous release lacks valid job_schema_version metadata; refusing unsafe transition because automatic recovery to the previous release could not be confirmed"
      fi
      if (( previous_jobs_version < target_jobs_version )); then
        fail "release $(basename -- "$release_dir") may migrate job database from schema version $jobs_version to $target_jobs_version, but previous release $(basename -- "$previous_release_dir") supports only job schema version $previous_jobs_version; refusing unsafe transition because automatic recovery to the previous release could not open the migrated database"
      fi
      fail "release $(basename -- "$release_dir") may migrate job database from schema version $jobs_version to $target_jobs_version; startup migration is not authorized by an ordinary release transition"
    fi
  fi
}

validate_artifact_release() {
  local release_dir="$1"
  validate_release_structure "$release_dir"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-dev-center-api" >/dev/null || fail "API binary compatibility failed"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-collector" >/dev/null || fail "collector binary compatibility failed"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-workspace-publisher" >/dev/null || fail "workspace publisher binary compatibility failed"
  [[ -x "$release_dir/bin/moto-docker-publisher" ]] || fail "missing executable Docker publisher binary"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-docker-publisher" >/dev/null || fail "Docker publisher binary compatibility failed"
  [[ -x "$release_dir/bin/moto-ai-usage-publisher" ]] || fail "missing executable AI usage publisher binary"
  "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-ai-usage-publisher" >/dev/null || fail "AI usage publisher binary compatibility failed"
  if grep -Eq '"has_workspace_operator"[[:space:]]*:[[:space:]]*true' "$release_dir/release.json"; then
    [[ -x "$release_dir/bin/moto-workspace-operator" ]] || fail "missing executable workspace operator binary"
    "$SCRIPT_DIR/check-binary-compat.sh" "$release_dir/bin/moto-workspace-operator" >/dev/null || fail "workspace operator binary compatibility failed"
  fi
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
    validate_release_name "$name"
  else
    local names=()
    while IFS= read -r line; do [[ -n "$line" ]] && names+=("$line"); done < <(
      find "$releases" -mindepth 1 -maxdepth 1 -type d ! -name '.*' -printf '%f\n' | sort
    )
    [[ ${#names[@]} -eq 1 ]] || fail "source root must contain exactly one release or specify --release"
    name="${names[0]}"
    validate_release_name "$name"
  fi
  candidate="$releases/$name"
  [[ -d "$candidate" && ! -L "$candidate" ]] || fail "source release not found or symlinked: $candidate"
  candidate="$(readlink -f -- "$candidate")"
  [[ "$candidate" == "$releases/"* && "$candidate" != "$releases" ]] || fail "source release escapes releases directory: $name"
  printf '%s\n' "$candidate"
}

stage_release_copy() {
  local source_release="$1" dest_dir="$2" name staging
  name="$(basename -- "$dest_dir")"
  validate_release_name "$name"
  [[ "$name" == "$(basename -- "$source_release")" ]] || fail "staged release name must match source release name: $name"
  [[ ! -e "$dest_dir" && ! -L "$dest_dir" ]] || fail "release already installed at $dest_dir; refusing to overwrite existing release"
  [[ -d "$DEPLOY_ROOT/releases" && ! -L "$DEPLOY_ROOT/releases" ]] || fail "releases directory must be a real directory: $DEPLOY_ROOT/releases"
  validate_release_tree_permissions "$source_release" "source release"
  validate_release_structure "$source_release"
  local cmd
  for cmd in mktemp cp find chmod chown mv; do
    command -v "$cmd" >/dev/null 2>&1 || fail "host prerequisite command missing: $cmd"
  done
  staging="$(mktemp -d "$DEPLOY_ROOT/releases/.staging.XXXXXX")" || fail "failed to create staging directory"
  chmod 0755 "$staging" || fail "failed to set staging directory permissions"
  STAGING_ROOT="$staging"
  cp -a "$source_release/." "$staging/" || fail "failed to copy source release into staging"
  find "$staging" -type d -exec chmod 0755 {} + || fail "failed to set staged directory permissions"
  find "$staging" -type f -exec chmod u=rwX,go=rX {} + || fail "failed to set staged file permissions"
  chown -R 0:0 "$staging" || fail "failed to set staged ownership"
  validate_release_tree_permissions "$staging" "staged release"
  validate_release_dir "$staging"
  if ! mv -T -n -- "$staging" "$dest_dir"; then
    fail "failed to atomically publish staged release at $dest_dir"
  fi
  if [[ -e "$staging" || -L "$staging" ]]; then
    fail "release already installed at $dest_dir; concurrent staging attempt refused"
  fi
  STAGING_ROOT=""
  STAGED_RELEASE_DIR="$dest_dir"
}

stage_source_release() {
  local source_release="$1" name dest_dir
  name="$(basename -- "$source_release")"
  dest_dir="$DEPLOY_ROOT/releases/$name"
  install -d -m 0755 -o 0 -g 0 "$DEPLOY_ROOT" "$DEPLOY_ROOT/releases" "$ETC_DIR"
  stage_release_copy "$source_release" "$dest_dir"
  TX_NEW_RELEASE_DIR="$dest_dir"
}

validate_production_task_origin() {
  local origin="$1" rest host port
  [[ -n "$origin" ]] || return 1
  [[ "$origin" != *$'\n'* && "$origin" != *$'\r'* ]] || return 1
  [[ "$origin" == https://* ]] || return 1
  rest="${origin#https://}"
  [[ -n "$rest" && "$rest" != *"/"* && "$rest" != *"?"* && "$rest" != *"#"* && "$rest" != *"@"* && "$rest" != *"*"* && "$rest" != *","* ]] || return 1
  [[ "$rest" != *[[:space:]]* ]] || return 1
  if [[ "$rest" == *:* ]]; then
    host="${rest%:*}"
    port="${rest##*:}"
    [[ "$port" =~ ^[0-9]+$ ]] || return 1
    [[ "$port" -ge 1 && "$port" -le 65535 ]] || return 1
  else
    host="$rest"
  fi
  [[ "$host" =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]] || return 1
  [[ "$host" != *".."* && "$host" != *"." ]] || return 1
  return 0
}

api_tasks_enabled_from_content() {
  local content="$1" enabled
  enabled="$(env_value "$content" MOTO_TASKS_ENABLED)"
  [[ -z "$enabled" ]] && enabled="false"
  [[ "$enabled" == "true" ]]
}

validate_task_state_directory_existing() {
  local path="$1"
  [[ -d "$path" && ! -L "$path" ]] || fail "task state directory missing, not a directory, or symlinked: $path"
  [[ "$(stat -c '%a' "$path")" == "700" ]] || fail "task state directory must have owner-only mode 0700: $path"
  [[ "$(stat -c '%U' "$path")" == "$API_USER" ]] || fail "task state directory owner must be $API_USER: $path"
  local item
  for item in "$path/tasks.sqlite3" "$path/tasks.sqlite3-wal" "$path/tasks.sqlite3-shm"; do
    if [[ -e "$item" || -L "$item" ]]; then
      [[ -f "$item" && ! -L "$item" ]] || fail "task database file must be a regular non-symlink file: $item"
      [[ "$(stat -c '%U' "$item")" == "$API_USER" ]] || fail "task database file owner must be $API_USER: $item"
      [[ "$(stat -c '%a' "$item")" == "600" ]] || fail "task database file must have owner-only mode 0600: $item"
    fi
  done
}

validate_jobs_state_directory_existing() {
  local path="$1"
  [[ -d "$path" && ! -L "$path" ]] || fail "job state directory missing, not a directory, or symlinked: $path"
  [[ "$(stat -c '%a' "$path")" == "700" ]] || fail "job state directory must have owner-only mode 0700: $path"
  [[ "$(stat -c '%U' "$path")" == "$API_USER" ]] || fail "job state directory owner must be $API_USER: $path"
  local item
  for item in "$path/jobs.sqlite3" "$path/jobs.sqlite3-wal" "$path/jobs.sqlite3-shm"; do
    if [[ -e "$item" || -L "$item" ]]; then
      [[ -f "$item" && ! -L "$item" ]] || fail "job database file must be a regular non-symlink file: $item"
      [[ "$(stat -c '%U' "$item")" == "$API_USER" ]] || fail "job database file owner must be $API_USER: $item"
      [[ "$(stat -c '%a' "$item")" == "600" ]] || fail "job database file must have owner-only mode 0600: $item"
    fi
  done
}

validate_jobs_worktree_root() {
  local path="$1"
  [[ -n "$path" && "$path" == /* && "$path" != */../* && "$path" != */.. ]] || return 1
  [[ "$path" != *$'\n'* && "$path" != *$'\r'* && "$path" != *' '* && "$path" != *'*'* && "$path" != *','* ]] || return 1
  [[ "$path" != "$JOBS_STATE_DIR" && "$path" != "$TASKS_STATE_DIR" && "$path" != "$ETC_DIR" && "$path" != "$RUNTIME_DIR" ]] || return 1
  if path_has_symlink_component "$path"; then return 1; fi
  [[ -d "$path" ]] || return 1
  return 0
}

validate_jobs_phc_value() {
  local phc="$1" m t p salt digest
  [[ -n "$phc" && ${#phc} -le 512 ]] || return 1
  [[ "$phc" != *$'\n'* && "$phc" != *$'\r'* ]] || return 1
  [[ "$phc" =~ ^\$argon2id\$v=19\$m=([0-9]+),t=([0-9]+),p=([0-9]+)\$([A-Za-z0-9+/=]+)\$([A-Za-z0-9+/=]+)$ ]] || return 1
  m="${BASH_REMATCH[1]}"; t="${BASH_REMATCH[2]}"; p="${BASH_REMATCH[3]}"
  salt="${BASH_REMATCH[4]}"; digest="${BASH_REMATCH[5]}"
  (( m >= 32768 && m <= 262144 && t >= 1 && t <= 10 && p >= 1 && p <= 4 )) || return 1
  (( ${#salt} >= 22 && ${#digest} >= 43 )) || return 1
  return 0
}

validate_jobs_credential_file() {
  local file="$1" content
  [[ -n "$file" && "$file" == /* && -f "$file" && ! -L "$file" ]] || fail "job credential file must be a regular non-symlink absolute path"
  [[ "$(stat -c '%a' "$file")" == "600" ]] || fail "job credential file must have owner-only mode 0600"
  if [[ "$(id -u)" -eq 0 ]]; then
    [[ "$(stat -c '%u:%g' "$file")" == "0:0" ]] || fail "job credential file must be root-owned 0600"
  else
    [[ "$(stat -c '%u' "$file")" == "$(id -u)" ]] || fail "job credential file must be owner-only 0600"
  fi
  content="$(cat "$file")"
  validate_jobs_phc_value "$content" || fail "job credential file must contain a single valid bounded Argon2id PHC hash"
  return 0
}

replace_jobs_credential_key() {
  local content="$1" file="$2"
  awk -v key="MOTO_JOBS_PASSPHRASE_HASH" '
    BEGIN { FS="="; if ((getline credential < "/dev/fd/3") <= 0) exit 1 }
    $1==key { print key "=" credential; seen=1; next }
    { print }
    END { if (!seen) print key "=" credential }
  ' 3<"$file" <<<"$content"
}

validate_jobs_api_env_content() {
  local content="$1" check_files="${2:-0}"
  local enabled state_dir origin worktree_root phc key value
  enabled="$(env_value "$content" MOTO_JOBS_ENABLED)"
  [[ -z "$enabled" ]] && enabled="false"
  [[ "$enabled" == "true" || "$enabled" == "false" ]] || fail "MOTO_JOBS_ENABLED must be true or false"
  state_dir="$(env_value "$content" MOTO_JOBS_STATE_DIR)"
  origin="$(env_value "$content" MOTO_JOBS_TRUSTED_ORIGIN)"
  worktree_root="$(env_value "$content" MOTO_JOBS_WORKTREE_ROOT)"
  phc="$(env_value "$content" MOTO_JOBS_PASSPHRASE_HASH)"
  if [[ "$enabled" == "false" ]]; then
    [[ -z "$state_dir" && -z "$origin" && -z "$worktree_root" && -z "$phc" ]] || fail "disabled job management requires blank MOTO_JOBS_STATE_DIR, MOTO_JOBS_TRUSTED_ORIGIN, MOTO_JOBS_WORKTREE_ROOT, and MOTO_JOBS_PASSPHRASE_HASH"
  else
    [[ "$state_dir" == "$JOBS_STATE_DIR" ]] || fail "enabled job state directory must be $JOBS_STATE_DIR"
    validate_production_task_origin "$origin" || fail "enabled job management requires a single valid HTTPS canonical trusted origin"
    validate_jobs_worktree_root "$worktree_root" || fail "enabled job management requires a canonical absolute worktree root"
    validate_jobs_phc_value "$phc" || fail "enabled job management requires a valid bounded Argon2id PHC credential hash"
    if [[ "$check_files" -eq 1 ]]; then
      validate_jobs_state_directory_existing "$state_dir"
    fi
  fi
  for key in MOTO_JOBS_IDLE_TTL_SECS MOTO_JOBS_ABS_TTL_SECS MOTO_JOBS_APPROVAL_TTL_SECS MOTO_JOBS_INTAKE_TTL_SECS MOTO_JOBS_MAX_FAILED_LOGINS MOTO_JOBS_LOCKOUT_SECS MOTO_JOBS_ARGON2_MAX_CONCURRENCY MOTO_JOBS_ARGON2_MAX_MEMORY_KIB MOTO_JOBS_ARGON2_TIMEOUT_MS; do
    value="$(env_value "$content" "$key")"
    if [[ -n "$value" ]]; then
      [[ "$value" =~ ^[0-9]+$ ]] || fail "$key must be a non-negative integer"
    fi
  done
  local bound
  for key_bound in "MOTO_JOBS_IDLE_TTL_SECS:3600" "MOTO_JOBS_ABS_TTL_SECS:86400" "MOTO_JOBS_APPROVAL_TTL_SECS:1800" "MOTO_JOBS_INTAKE_TTL_SECS:3600" "MOTO_JOBS_MAX_FAILED_LOGINS:20" "MOTO_JOBS_LOCKOUT_SECS:3600" "MOTO_JOBS_ARGON2_MAX_CONCURRENCY:4" "MOTO_JOBS_ARGON2_MAX_MEMORY_KIB:262144" "MOTO_JOBS_ARGON2_TIMEOUT_MS:10000"; do
    key="${key_bound%%:*}"; bound="${key_bound##*:}"
    value="$(env_value "$content" "$key")"
    if [[ -n "$value" ]]; then
      (( 10#"$value" <= bound )) || fail "$key exceeds its maximum bound of $bound"
    fi
  done
}

tasks_render_enabled() {
  if [[ -n "${API_TASKS_ENABLED_RENDER_OVERRIDE:-}" ]]; then
    [[ "$API_TASKS_ENABLED_RENDER_OVERRIDE" == "true" ]]
    return
  fi
  if [[ -f "$API_ENV" && ! -L "$API_ENV" ]]; then
    api_tasks_enabled_from_content "$(cat "$API_ENV")"
    return
  fi
  return 1
}

api_jobs_enabled_from_content() {
  local content="$1" enabled
  enabled="$(env_value "$content" MOTO_JOBS_ENABLED)"
  [[ -z "$enabled" ]] && enabled="false"
  [[ "$enabled" == "true" ]]
}

jobs_render_enabled() {
  if [[ -n "${API_JOBS_ENABLED_RENDER_OVERRIDE:-}" ]]; then
    [[ "$API_JOBS_ENABLED_RENDER_OVERRIDE" == "true" ]]
    return
  fi
  if [[ -f "$API_ENV" && ! -L "$API_ENV" ]]; then
    api_jobs_enabled_from_content "$(cat "$API_ENV")"
    return
  fi
  return 1
}

validate_api_env_content() {
  local content="$1" check_files="${2:-0}"
  local host port static_dir socket_path require_loopback
  local tasks_enabled tasks_state_dir tasks_origin
  host="$(env_value "$content" MOTO_DEV_CENTER_HOST)"
  port="$(env_value "$content" MOTO_DEV_CENTER_PORT)"
  static_dir="$(env_value "$content" MOTO_DEV_CENTER_STATIC_DIR)"
  socket_path="$(env_value "$content" MOTO_COLLECTOR_SOCKET)"
  require_loopback="$(env_value "$content" MOTO_DEV_CENTER_REQUIRE_LOOPBACK)"
  tasks_enabled="$(env_value "$content" MOTO_TASKS_ENABLED)"
  tasks_state_dir="$(env_value "$content" MOTO_TASKS_STATE_DIR)"
  tasks_origin="$(env_value "$content" MOTO_TASKS_TRUSTED_ORIGIN)"
  [[ -z "$tasks_enabled" ]] && tasks_enabled="false"
  [[ "$host" != *$'\n'* && "$port" != *$'\n'* && "$static_dir" != *$'\n'* && "$socket_path" != *$'\n'* ]] || fail "API environment values must be single-line"
  [[ "$host" == "127.0.0.1" || "$host" == "::1" ]] || fail "production API host must be loopback only, got: ${host:-unset}"
  [[ "$require_loopback" == "true" ]] || fail "MOTO_DEV_CENTER_REQUIRE_LOOPBACK must be true in production"
  [[ "$port" =~ ^[0-9]+$ ]] || fail "invalid production API port: ${port:-unset}"
  [[ "$static_dir" == "$DEPLOY_ROOT/current/share/web" ]] || fail "production static dir must be $DEPLOY_ROOT/current/share/web, got: ${static_dir:-unset}"
  [[ "$socket_path" == "$SOCKET_PATH" ]] || fail "production socket must be $SOCKET_PATH, got: ${socket_path:-unset}"
  case "$tasks_enabled" in
    true)
      [[ "$tasks_state_dir" == "$TASKS_STATE_DIR" ]] || fail "enabled task state directory must be $TASKS_STATE_DIR, got: ${tasks_state_dir:-unset}"
      validate_production_task_origin "$tasks_origin" || fail "enabled task management requires a single valid HTTPS canonical trusted origin"
      if [[ "$check_files" -eq 1 ]]; then
        validate_task_state_directory_existing "$tasks_state_dir"
      fi
      ;;
    false)
      [[ -z "$tasks_state_dir" ]] || fail "disabled task management requires blank MOTO_TASKS_STATE_DIR"
      [[ -z "$tasks_origin" ]] || fail "disabled task management requires blank MOTO_TASKS_TRUSTED_ORIGIN"
      ;;
    *)
      fail "MOTO_TASKS_ENABLED must be true or false"
      ;;
  esac
  validate_jobs_api_env_content "$content" "$check_files"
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
  if grep -Eq '^MOTO_AI_USAGE_(OPENCODE_CREDENTIAL_FILE|OPENCODE_CREDENTIAL_SOURCE|CODEX_HOME|STATE_DIR|LOCAL_DIR)=' <<<"$content"; then
    fail "collector environment must not include AI credential or private state configuration"
  fi
  if grep -q '^LoadCredential=' <<<"$content"; then
    fail "collector environment must not configure LoadCredential"
  fi
  local socket_path group mode docker_enabled roots agent_dir agent_group root_abs
  local ws_dir ws_group ws_uid
  local docker_dir docker_group docker_uid docker_stale docker_max
  local ai_dir ai_group ai_uid ai_stale ai_max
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
  docker_dir="$(env_value "$content" MOTO_DOCKER_METADATA_DIR)"
  docker_group="$(env_value "$content" MOTO_DOCKER_METADATA_GROUP)"
  docker_uid="$(env_value "$content" MOTO_DOCKER_METADATA_OWNER_UID)"
  docker_stale="$(env_value "$content" MOTO_DOCKER_METADATA_STALE_AFTER_SECS)"
  docker_max="$(env_value "$content" MOTO_DOCKER_METADATA_MAX_FILE_BYTES)"
  ai_dir="$(env_value "$content" MOTO_AI_USAGE_METADATA_DIR)"
  ai_group="$(env_value "$content" MOTO_AI_USAGE_METADATA_GROUP)"
  ai_uid="$(env_value "$content" MOTO_AI_USAGE_METADATA_OWNER_UID)"
  ai_stale="$(env_value "$content" MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS)"
  ai_max="$(env_value "$content" MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES)"

  [[ "$socket_path" != *$'\n'* && "$group" != *$'\n'* && "$mode" != *$'\n'* && "$roots" != *$'\n'* && "$agent_dir" != *$'\n'* && "$agent_group" != *$'\n'* && "$ws_dir" != *$'\n'* && "$ws_group" != *$'\n'* && "$ws_uid" != *$'\n'* && "$docker_dir" != *$'\n'* && "$docker_group" != *$'\n'* && "$docker_uid" != *$'\n'* && "$docker_stale" != *$'\n'* && "$docker_max" != *$'\n'* && "$ai_dir" != *$'\n'* && "$ai_group" != *$'\n'* && "$ai_uid" != *$'\n'* && "$ai_stale" != *$'\n'* && "$ai_max" != *$'\n'* ]] || fail "collector environment values must be single-line"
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

  if [[ -n "$ai_dir" ]]; then
    [[ "$ai_dir" == "$AI_USAGE_METADATA_DIR" && "$ai_dir" != "$ws_dir" && "$ai_dir" != "$docker_dir" ]] || fail "AI usage metadata bridge directory must be $AI_USAGE_METADATA_DIR and distinct from other bridges"
    [[ "$ai_group" == "$AI_USAGE_GROUP" && "$ai_group" != "docker" ]] || fail "MOTO_AI_USAGE_METADATA_GROUP must be $AI_USAGE_GROUP"
    [[ "$ai_uid" =~ ^[0-9]+$ && "$ai_uid" != "0" ]] || fail "MOTO_AI_USAGE_METADATA_OWNER_UID must be a numeric non-zero publisher UID"
    [[ "$ai_stale" =~ ^[0-9]+$ && "$ai_stale" -gt 0 ]] || fail "MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS must be positive"
    [[ "$ai_max" =~ ^[0-9]+$ && "$ai_max" -gt 0 && "$ai_max" -le 1048576 ]] || fail "MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES must be between 1 and 1048576"
    if path_has_symlink_component "$ai_dir"; then
      fail "AI usage metadata bridge path must not contain symlink components: $ai_dir"
    fi
    if [[ "$check_files" -eq 1 ]]; then
      [[ -d "$ai_dir" && ! -L "$ai_dir" ]] || fail "AI usage metadata bridge directory is missing: $ai_dir"
      [[ "$(stat -c '%a' "$ai_dir")" == "750" ]] || fail "AI usage metadata bridge directory must have mode 0750: $ai_dir"
      [[ "$(stat -c '%U' "$ai_dir")" == "$AI_USAGE_PUBLISHER_USER" && "$(stat -c '%G' "$ai_dir")" == "$AI_USAGE_GROUP" ]] || fail "AI usage metadata bridge directory ownership mismatch: $ai_dir"
      if [[ -e "$ai_dir/snapshot.json" || -L "$ai_dir/snapshot.json" ]]; then
        [[ -f "$ai_dir/snapshot.json" && ! -L "$ai_dir/snapshot.json" ]] || fail "AI usage bridge snapshot must be a regular non-symlink file"
        [[ "$(stat -c '%a' "$ai_dir/snapshot.json")" == "640" ]] || fail "AI usage bridge snapshot must have mode 0640"
        [[ "$(stat -c '%U' "$ai_dir/snapshot.json")" == "$AI_USAGE_PUBLISHER_USER" && "$(stat -c '%G' "$ai_dir/snapshot.json")" == "$AI_USAGE_GROUP" ]] || fail "AI usage bridge snapshot ownership mismatch"
      fi
    fi
  elif [[ "$ai_group" != "" || "$ai_uid" != "" ]]; then
    fail "AI usage metadata bridge group/owner UID require MOTO_AI_USAGE_METADATA_DIR"
  fi
  if [[ -n "$docker_dir" ]]; then
    [[ "$docker_dir" == /* && "$docker_dir" != /home* && "$docker_dir" != /srv/pi* ]] || fail "Docker metadata bridge directory must be outside home and /srv/pi: ${docker_dir:-unset}"
    [[ "$docker_dir" != "$ws_dir" ]] || fail "Docker metadata bridge directory must differ from workspace bridge directory"
    [[ "$docker_group" == "$DOCKER_BRIDGE_GROUP" && "$docker_group" != "docker" ]] || fail "MOTO_DOCKER_METADATA_GROUP must be $DOCKER_BRIDGE_GROUP"
    [[ "$docker_uid" =~ ^[0-9]+$ && "$docker_uid" != "0" ]] || fail "MOTO_DOCKER_METADATA_OWNER_UID must be a numeric non-zero publisher UID"
    [[ "$docker_stale" =~ ^[0-9]+$ && "$docker_stale" -gt 0 ]] || fail "MOTO_DOCKER_METADATA_STALE_AFTER_SECS must be positive"
    [[ "$docker_max" =~ ^[0-9]+$ && "$docker_max" -gt 0 && "$docker_max" -le 1048576 ]] || fail "MOTO_DOCKER_METADATA_MAX_FILE_BYTES must be between 1 and 1048576"
    if path_has_symlink_component "$docker_dir"; then
      fail "Docker metadata bridge path must not contain symlink components: $docker_dir"
    fi
    if [[ "$check_files" -eq 1 ]]; then
      [[ -d "$docker_dir" && ! -L "$docker_dir" ]] || fail "Docker metadata bridge directory is missing: $docker_dir"
      [[ "$(stat -c '%a' "$docker_dir")" == "750" ]] || fail "Docker metadata bridge directory must have mode 0750: $docker_dir"
      [[ "$(stat -c '%U' "$docker_dir")" == "$DOCKER_PUBLISHER_USER" && "$(stat -c '%G' "$docker_dir")" == "$DOCKER_BRIDGE_GROUP" ]] || fail "Docker bridge directory must be owned by $DOCKER_PUBLISHER_USER:$DOCKER_BRIDGE_GROUP: $docker_dir"
      if [[ -e "$docker_dir/snapshot.json" || -L "$docker_dir/snapshot.json" ]]; then
        [[ -f "$docker_dir/snapshot.json" && ! -L "$docker_dir/snapshot.json" ]] || fail "Docker bridge snapshot must be a regular non-symlink file"
        [[ "$(stat -c '%a' "$docker_dir/snapshot.json")" == "640" ]] || fail "Docker bridge snapshot must have mode 0640"
        [[ "$(stat -c '%U' "$docker_dir/snapshot.json")" == "$DOCKER_PUBLISHER_USER" && "$(stat -c '%G' "$docker_dir/snapshot.json")" == "$DOCKER_BRIDGE_GROUP" ]] || fail "Docker bridge snapshot ownership mismatch"
      fi
    fi
  elif [[ -n "$docker_group" || -n "$docker_uid" ]]; then
    fail "Docker metadata bridge group/owner configured without MOTO_DOCKER_METADATA_DIR"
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

ai_usage_env_enabled() {
  local content="$1" key
  for key in MOTO_AI_USAGE_OPENCODE_ENABLED MOTO_AI_USAGE_CODEX_ENABLED MOTO_AI_USAGE_LOCAL_ENABLED; do
    [[ "$(env_value "$content" "$key")" == "true" ]] && return 0
  done
  return 1
}

ai_usage_configured_for_collector() {
  if [[ -f "$AI_USAGE_ENV" && ! -L "$AI_USAGE_ENV" ]]; then
    ai_usage_env_enabled "$(cat "$AI_USAGE_ENV")"
  else
    return 1
  fi
}

ai_usage_opencode_enabled_for_publisher() {
  if [[ -f "$AI_USAGE_ENV" && ! -L "$AI_USAGE_ENV" ]]; then
    [[ "$(env_value "$(cat "$AI_USAGE_ENV")" MOTO_AI_USAGE_OPENCODE_ENABLED)" == "true" ]]
  else
    return 1
  fi
}

ai_usage_opencode_credential_source() {
  local content source legacy
  content="$(cat "$AI_USAGE_ENV")"
  source="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE)"
  if [[ -z "$source" ]]; then
    legacy="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE)"
    if [[ "$legacy" == /* ]]; then source="$legacy"; fi
  fi
  printf '%s\n' "$source"
}

validate_local_input_parent_traversal() {
  local local_dir="$1"
  case "$local_dir" in
    /home|/home/*) fail "Local Pi input dir must be outside /home (ProtectHome=yes; do not modify home permissions or grant ACLs): $local_dir" ;;
  esac
  local publisher_uid publisher_gid local_gid current uid gid mode
  publisher_uid="$(id -u "$AI_USAGE_PUBLISHER_USER" 2>/dev/null || id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  publisher_gid="$(id -g "$AI_USAGE_PUBLISHER_USER" 2>/dev/null || id -g "$HUMAN_USER" 2>/dev/null || echo 1000)"
  local_gid="$(getent group "$AI_USAGE_LOCAL_GROUP" 2>/dev/null | awk -F: '{print $3}')"
  [[ "$local_gid" =~ ^[0-9]+$ ]] || local_gid="$(id -g "$HUMAN_USER" 2>/dev/null || echo 1000)"
  current="$(dirname -- "$local_dir")"
  while true; do
    [[ -d "$current" && ! -L "$current" ]] || fail "Local Pi input parent directory is missing or a symlink: $current"
    read -r uid gid mode <<<"$(stat -c '%u %g %a' "$current")"
    if (( (8#$mode & 8#001) == 0 )) && ! { [[ "$uid" == "$publisher_uid" ]] && (( (8#$mode & 8#100) != 0 )); } && ! { [[ "$gid" == "$publisher_gid" || "$gid" == "$local_gid" ]] && (( (8#$mode & 8#010) != 0 )); }; then
      fail "Local Pi input parent directory $current is not traversable by $AI_USAGE_PUBLISHER_USER; use a dedicated path under root-owned 0750/0755 ancestors (for example $AI_USAGE_LOCAL_DIR) and do not modify /home permissions or grant ACLs"
    fi
    [[ "$current" == "/" ]] && break
    current="$(dirname -- "$current")"
  done
}

validate_ai_usage_env_content() {
  local content="$1" check_files="${2:-0}"
  local meta_dir meta_group state_dir retention snapshot_bytes response_bytes max_retries
  local backoff_base backoff_max opencode_enabled opencode_cred opencode_meter opencode_export
  local opencode_ranges opencode_timeout codex_enabled codex_bin codex_home codex_poll codex_timeout
  local opencode_source source_dir
  local local_enabled local_dir local_owner local_group local_interval
  local ws_dir ws_group ws_owner pub_uid
  meta_dir="$(env_value "$content" MOTO_AI_USAGE_METADATA_DIR)"
  meta_group="$(env_value "$content" MOTO_AI_USAGE_METADATA_GROUP)"
  state_dir="$(env_value "$content" MOTO_AI_USAGE_STATE_DIR)"
  retention="$(env_value "$content" MOTO_AI_USAGE_RETENTION_DAYS)"
  snapshot_bytes="$(env_value "$content" MOTO_AI_USAGE_MAX_SNAPSHOT_BYTES)"
  response_bytes="$(env_value "$content" MOTO_AI_USAGE_MAX_RESPONSE_BYTES)"
  max_retries="$(env_value "$content" MOTO_AI_USAGE_MAX_RETRIES)"
  backoff_base="$(env_value "$content" MOTO_AI_USAGE_BACKOFF_BASE_SECS)"
  backoff_max="$(env_value "$content" MOTO_AI_USAGE_BACKOFF_MAX_SECS)"
  opencode_enabled="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_ENABLED)"
  opencode_cred="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE)"
  opencode_source="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE)"
  opencode_meter="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_METER_INTERVAL_SECS)"
  opencode_export="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_EXPORT_INTERVAL_SECS)"
  opencode_ranges="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_EXPORT_RANGES)"
  opencode_timeout="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_TIMEOUT_MS)"
  codex_enabled="$(env_value "$content" MOTO_AI_USAGE_CODEX_ENABLED)"
  codex_bin="$(env_value "$content" MOTO_AI_USAGE_CODEX_BIN)"
  codex_home="$(env_value "$content" MOTO_AI_USAGE_CODEX_HOME)"
  codex_poll="$(env_value "$content" MOTO_AI_USAGE_CODEX_POLL_INTERVAL_SECS)"
  codex_timeout="$(env_value "$content" MOTO_AI_USAGE_CODEX_TIMEOUT_MS)"
  local_enabled="$(env_value "$content" MOTO_AI_USAGE_LOCAL_ENABLED)"
  local_dir="$(env_value "$content" MOTO_AI_USAGE_LOCAL_DIR)"
  local_owner="$(env_value "$content" MOTO_AI_USAGE_LOCAL_OWNER_UID)"
  local_group="$(env_value "$content" MOTO_AI_USAGE_LOCAL_GROUP)"
  local_interval="$(env_value "$content" MOTO_AI_USAGE_LOCAL_INTERVAL_SECS)"
  ws_dir="$(env_value "$content" MOTO_AI_USAGE_WORKSPACE_BRIDGE_DIR)"
  ws_group="$(env_value "$content" MOTO_AI_USAGE_WORKSPACE_BRIDGE_GROUP)"
  ws_owner="$(env_value "$content" MOTO_AI_USAGE_WORKSPACE_BRIDGE_OWNER_UID)"
  pub_uid="$(id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  [[ "$meta_dir" != *$'\n'* && "$state_dir" != *$'\n'* && "$opencode_cred" != *$'\n'* && "$opencode_source" != *$'\n'* && "$local_dir" != *$'\n'* ]] || fail "AI usage env values must be single-line"
  [[ "$meta_dir" == "$AI_USAGE_METADATA_DIR" ]] || fail "AI usage metadata dir must be $AI_USAGE_METADATA_DIR"
  [[ "$meta_group" == "$AI_USAGE_GROUP" ]] || fail "AI usage metadata group must be $AI_USAGE_GROUP"
  [[ "$state_dir" == "$AI_USAGE_STATE_DIR" ]] || fail "AI usage state dir must be $AI_USAGE_STATE_DIR"
  [[ "$state_dir" == /* && "$state_dir" != /home* && "$state_dir" != /srv/pi* ]] || fail "AI usage state dir must be absolute outside home and /srv/pi"
  [[ "$meta_dir" == /* && "$meta_dir" != /home* && "$meta_dir" != /srv/pi* ]] || fail "AI usage metadata dir must be absolute outside home and /srv/pi"
  [[ "$meta_dir" != "$state_dir" ]] || fail "AI usage metadata and state dirs must differ"
  [[ "$retention" =~ ^[0-9]+$ && "$retention" -ge 1 && "$retention" -le 3650 ]] || fail "AI usage retention must be 1..3650 days"
  [[ "$snapshot_bytes" =~ ^[0-9]+$ && "$snapshot_bytes" -ge 1 && "$snapshot_bytes" -le 1048576 ]] || fail "AI usage snapshot bytes must be 1..1048576"
  [[ "$response_bytes" =~ ^[0-9]+$ && "$response_bytes" -ge 1024 && "$response_bytes" -le 16777216 ]] || fail "AI usage response bytes must be 1024..16777216"
  [[ "$max_retries" =~ ^[0-9]+$ && "$max_retries" -ge 1 && "$max_retries" -le 10 ]] || fail "AI usage max retries must be 1..10"
  [[ "$backoff_base" =~ ^[0-9]+$ && "$backoff_base" -ge 1 && "$backoff_base" -le 86400 ]] || fail "AI usage backoff base out of range"
  [[ "$backoff_max" =~ ^[0-9]+$ && "$backoff_max" -ge "$backoff_base" && "$backoff_max" -le 86400 ]] || fail "AI usage backoff max out of range"
  [[ "$opencode_meter" =~ ^[0-9]+$ && "$opencode_meter" -ge 30 && "$opencode_meter" -le 3600 ]] || fail "OpenCode meter interval must be 30..3600s"
  [[ "$opencode_export" =~ ^[0-9]+$ && "$opencode_export" -ge 60 && "$opencode_export" -le 86400 ]] || fail "OpenCode export interval must be 60..86400s"
  [[ "$opencode_timeout" =~ ^[0-9]+$ && "$opencode_timeout" -ge 100 && "$opencode_timeout" -le 60000 ]] || fail "OpenCode timeout must be 100..60000ms"
  [[ "$opencode_ranges" =~ ^(7d|30d|90d)(,(7d|30d|90d))*$ ]] || fail "OpenCode export ranges must be 7d/30d/90d"
  [[ "$codex_poll" =~ ^[0-9]+$ && "$codex_poll" -ge 30 && "$codex_poll" -le 3600 ]] || fail "Codex poll interval must be 30..3600s"
  [[ "$codex_timeout" =~ ^[0-9]+$ && "$codex_timeout" -ge 100 && "$codex_timeout" -le 60000 ]] || fail "Codex timeout must be 100..60000ms"
  [[ "$local_interval" =~ ^[0-9]+$ && "$local_interval" -ge 5 && "$local_interval" -le 3600 ]] || fail "Local usage interval must be 5..3600s"
  [[ "$ws_dir" == "$WORKSPACE_METADATA_DIR" && "$ws_group" == "$WORKSPACE_METADATA_GROUP" ]] || fail "AI usage workspace bridge configuration mismatch"
  [[ "$ws_owner" == "$pub_uid" ]] || fail "AI usage workspace bridge owner UID mismatch"
  [[ "$(env_value "$content" MOTO_AI_USAGE_WORKSPACE_BRIDGE_OWNER_UID)" == "$pub_uid" ]] || fail "AI usage workspace bridge owner UID must be $pub_uid"
  if [[ "$opencode_enabled" == "true" ]]; then
    [[ "$opencode_cred" == "$AI_USAGE_OPENCODE_CREDENTIAL_ID" ]] || fail "OpenCode credential reference must be the systemd credential ID $AI_USAGE_OPENCODE_CREDENTIAL_ID"
    [[ -n "$opencode_source" && "$opencode_source" == /* && "$opencode_source" != /home* && "$opencode_source" != /srv/pi* ]] || fail "OpenCode credential source must be an absolute path outside home and /srv/pi"
    if path_has_symlink_component "$opencode_source"; then fail "OpenCode credential source must not contain symlink components: $opencode_source"; fi
    if [[ "$check_files" -eq 1 ]]; then
      source_dir="$(dirname -- "$opencode_source")"
      [[ -d "$source_dir" && ! -L "$source_dir" ]] || fail "OpenCode credential source directory is missing or a symlink: $source_dir"
      [[ "$(stat -c '%a' "$source_dir")" == "700" ]] || fail "OpenCode credential source directory must have mode 0700: $source_dir"
      if [[ -z "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
        [[ "$(stat -c '%U:%G' "$source_dir")" == "root:root" ]] || fail "OpenCode credential source directory must be owned root:root: $source_dir"
      else
        [[ "$(stat -c '%U' "$source_dir")" == "root" || "$(stat -c '%U' "$source_dir")" == "$HUMAN_USER" ]] || fail "OpenCode credential source directory must be owned by root or $HUMAN_USER in test mode: $source_dir"
      fi
      [[ -f "$opencode_source" && ! -L "$opencode_source" ]] || fail "OpenCode credential file is missing or a symlink: $opencode_source"
      [[ "$(stat -c '%a' "$opencode_source")" == "640" || "$(stat -c '%a' "$opencode_source")" == "400" ]] || fail "OpenCode credential file must have restricted mode 0640 or 0400"
      if [[ -z "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
        [[ "$(stat -c '%U' "$opencode_source")" == "root" ]] || fail "OpenCode credential source file owner must be root"
      else
        [[ "$(stat -c '%U' "$opencode_source")" == "root" || "$(stat -c '%U' "$opencode_source")" == "$HUMAN_USER" ]] || fail "OpenCode credential file owner must be root or workspace owner"
      fi
      if [[ "$(stat -c '%a' "$opencode_source")" == "640" ]]; then
        [[ "$(stat -c '%G' "$opencode_source")" == "$AI_USAGE_CREDENTIAL_GROUP" ]] || fail "OpenCode credential file group must be $AI_USAGE_CREDENTIAL_GROUP"
      fi
    fi
  elif [[ "$opencode_enabled" != "false" ]]; then
    fail "MOTO_AI_USAGE_OPENCODE_ENABLED must be true or false"
  fi
  if [[ "$codex_enabled" == "true" ]]; then
    [[ "$codex_bin" == /* && "$codex_bin" != /srv/pi* ]] || fail "Codex binary path must be absolute outside /srv/pi"
    [[ "$codex_home" == "$AI_USAGE_STATE_DIR/codex" ]] || fail "Codex home must be the isolated $AI_USAGE_STATE_DIR/codex path"
    if [[ "$check_files" -eq 1 ]]; then
      [[ -x "$codex_bin" && ! -L "$codex_bin" ]] || fail "Codex binary is missing or not executable: $codex_bin"
    fi
  elif [[ "$codex_enabled" != "false" ]]; then
    fail "MOTO_AI_USAGE_CODEX_ENABLED must be true or false"
  fi
  if [[ "$local_enabled" == "true" ]]; then
    [[ "$local_dir" == "$AI_USAGE_LOCAL_DIR" ]] || fail "Local Pi input dir must be $AI_USAGE_LOCAL_DIR"
    [[ "$local_owner" == "$pub_uid" ]] || fail "Local Pi input owner UID must be $pub_uid"
    [[ "$local_group" == "$AI_USAGE_LOCAL_GROUP" ]] || fail "Local Pi input group must be $AI_USAGE_LOCAL_GROUP"
    if path_has_symlink_component "$local_dir"; then fail "Local Pi input dir must not contain symlink components: $local_dir"; fi
    validate_local_input_parent_traversal "$local_dir"
    if [[ "$check_files" -eq 1 ]]; then
      [[ -d "$local_dir" && ! -L "$local_dir" ]] || fail "Local Pi input directory is missing: $local_dir"
      [[ "$(stat -c '%a' "$local_dir")" == "750" ]] || fail "Local Pi input directory must have mode 0750: $local_dir"
      [[ "$(stat -c '%U' "$local_dir")" == "$HUMAN_USER" ]] || fail "Local Pi input directory must be owned by $HUMAN_USER: $local_dir"
      [[ "$(stat -c '%G' "$local_dir")" == "$local_group" ]] || fail "Local Pi input directory must belong to group $local_group: $local_dir"
    fi
  elif [[ "$local_enabled" != "false" ]]; then
    fail "MOTO_AI_USAGE_LOCAL_ENABLED must be true or false"
  fi
  if [[ "$check_files" -eq 1 ]]; then
    if [[ -d "$AI_USAGE_METADATA_DIR" ]]; then
      [[ ! -L "$AI_USAGE_METADATA_DIR" ]] || fail "AI usage metadata runtime directory must not be a symlink"
      [[ "$(stat -c '%a' "$AI_USAGE_METADATA_DIR")" == "750" ]] || fail "AI usage metadata runtime directory must have mode 0750"
      [[ "$(stat -c '%U' "$AI_USAGE_METADATA_DIR")" == "$AI_USAGE_PUBLISHER_USER" ]] || fail "AI usage metadata runtime directory owner mismatch"
      [[ "$(stat -c '%G' "$AI_USAGE_METADATA_DIR")" == "$AI_USAGE_GROUP" ]] || fail "AI usage metadata runtime directory group mismatch"
    fi
    if [[ -e "$AI_USAGE_METADATA_DIR/snapshot.json" || -L "$AI_USAGE_METADATA_DIR/snapshot.json" ]]; then
      [[ -f "$AI_USAGE_METADATA_DIR/snapshot.json" && ! -L "$AI_USAGE_METADATA_DIR/snapshot.json" ]] || fail "AI usage bridge snapshot must be a regular non-symlink file"
      [[ "$(stat -c '%a' "$AI_USAGE_METADATA_DIR/snapshot.json")" == "640" ]] || fail "AI usage bridge snapshot must have mode 0640"
      [[ "$(stat -c '%U' "$AI_USAGE_METADATA_DIR/snapshot.json")" == "$AI_USAGE_PUBLISHER_USER" && "$(stat -c '%G' "$AI_USAGE_METADATA_DIR/snapshot.json")" == "$AI_USAGE_GROUP" ]] || fail "AI usage bridge snapshot ownership mismatch"
    fi
  fi
}

validate_docker_publisher_env_content() {
  local content="$1" check_files="${2:-0}"
  local dir group interval timeout max_bytes shared require
  dir="$(env_value "$content" MOTO_DOCKER_METADATA_DIR)"
  group="$(env_value "$content" MOTO_DOCKER_METADATA_GROUP)"
  interval="$(env_value "$content" MOTO_DOCKER_PUBLISH_INTERVAL_SECS)"
  timeout="$(env_value "$content" MOTO_DOCKER_TIMEOUT_MS)"
  max_bytes="$(env_value "$content" MOTO_DOCKER_METADATA_MAX_FILE_BYTES)"
  shared="$(env_value "$content" MOTO_DOCKER_SHARED_SERVICES)"
  require="$(env_value "$content" MOTO_DOCKER_REQUIRE_ISOLATION)"
  [[ "$dir" != *$'\n'* && "$group" != *$'\n'* && "$interval" != *$'\n'* && "$timeout" != *$'\n'* && "$max_bytes" != *$'\n'* && "$shared" != *$'\n'* && "$require" != *$'\n'* ]] || fail "Docker publisher environment values must be single-line"
  [[ "$dir" == "$DOCKER_BRIDGE_DIR" ]] || fail "Docker publisher bridge directory must be $DOCKER_BRIDGE_DIR, got: ${dir:-unset}"
  [[ "$group" == "$DOCKER_BRIDGE_GROUP" && "$group" != "docker" ]] || fail "Docker publisher bridge group must be $DOCKER_BRIDGE_GROUP"
  [[ "$interval" =~ ^[0-9]+$ && "$interval" -ge 1 && "$interval" -le 300 ]] || fail "Docker publisher interval must be between 1 and 300 seconds"
  [[ "$timeout" =~ ^[0-9]+$ && "$timeout" -ge 1 && "$timeout" -le 1500 ]] || fail "Docker publisher timeout must be between 1 and 1500 milliseconds"
  [[ "$max_bytes" =~ ^[0-9]+$ && "$max_bytes" -gt 0 && "$max_bytes" -le 1048576 ]] || fail "Docker publisher max snapshot bytes must be between 1 and 1048576"
  [[ "$require" == "true" ]] || fail "Docker publisher MOTO_DOCKER_REQUIRE_ISOLATION must be true in production"
  if path_has_symlink_component "$dir"; then
    fail "Docker publisher bridge path must not contain symlink components: $dir"
  fi
  if [[ "$check_files" -eq 1 ]]; then
    [[ -d "$dir" && ! -L "$dir" ]] || fail "Docker publisher bridge directory is missing: $dir"
    [[ "$(stat -c '%a' "$dir")" == "750" ]] || fail "Docker publisher bridge directory must have mode 0750: $dir"
    [[ "$(stat -c '%U' "$dir")" == "$DOCKER_PUBLISHER_USER" && "$(stat -c '%G' "$dir")" == "$DOCKER_BRIDGE_GROUP" ]] || fail "Docker publisher bridge directory ownership mismatch: $dir"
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
  [[ -f "$UNIT_DOCKER_PUBLISHER" && ! -L "$UNIT_DOCKER_PUBLISHER" ]] || fail "Docker publisher unit not installed or is symlink: $UNIT_DOCKER_PUBLISHER"
  [[ -f "$UNIT_AI_USAGE" && ! -L "$UNIT_AI_USAGE" ]] || fail "AI usage publisher unit not installed or is symlink: $UNIT_AI_USAGE"
  if [[ -z "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
    [[ "$(stat -c '%u:%g' "$UNIT_AI_USAGE")" == "0:0" ]] || fail "AI usage publisher unit must be root-owned"
    [[ "$(stat -c '%u:%g' "$UNIT_API")" == "0:0" ]] || fail "API unit must be root-owned"
    [[ "$(stat -c '%u:%g' "$UNIT_COLLECTOR")" == "0:0" ]] || fail "collector unit must be root-owned"
    [[ "$(stat -c '%u:%g' "$UNIT_PUBLISHER")" == "0:0" ]] || fail "publisher unit must be root-owned"
    [[ "$(stat -c '%u:%g' "$UNIT_DOCKER_PUBLISHER")" == "0:0" ]] || fail "Docker publisher unit must be root-owned"
  fi
  for directive in NoNewPrivileges=yes PrivateTmp=yes ProtectSystem=strict ProtectHome=; do
    grep -q "^${directive}" "$UNIT_API" || fail "API unit missing $directive"
    grep -q "^${directive}" "$UNIT_COLLECTOR" || fail "collector unit missing $directive"
    grep -q "^${directive}" "$UNIT_PUBLISHER" || fail "publisher unit missing $directive"
    grep -q "^${directive}" "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit missing $directive"
  done
  grep -q '^ProtectHome=yes' "$UNIT_API" || fail "API unit must use ProtectHome=yes"
  grep -q '^ProtectHome=yes' "$UNIT_COLLECTOR" || fail "collector base unit must use ProtectHome=yes"
  grep -q '^ProtectHome=read-only' "$UNIT_PUBLISHER" || fail "publisher unit must restrict home to read-only"
  grep -q '^ProtectHome=yes' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must hide home"
  grep -q '^PrivateNetwork=yes' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must disable network access"
  grep -q '^RestrictAddressFamilies=AF_UNIX' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must restrict address families"
  grep -q '^Environment=MOTO_DOCKER_REQUIRE_ISOLATION=1$' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must require startup isolation"
  grep -q '^RuntimeDirectory=moto-dev-center-docker' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit missing RuntimeDirectory"
  grep -q '^RuntimeDirectoryMode=0750' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit missing 0750 runtime mode"
  [[ "$(grep -c '^SupplementaryGroups=' "$UNIT_DOCKER_PUBLISHER")" -eq 1 ]] || fail "Docker publisher unit must have exactly one SupplementaryGroups line"
  grep -qx 'SupplementaryGroups=docker' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must be the only unit with Docker group access"
  bash "$SCRIPT_DIR/unit-grants-docker-group.sh" "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit missing exact docker supplementary group"
  grep -q '^InaccessiblePaths=.*-/run/moto-dev-center-workspace' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must deny workspace bridge access"
  grep -q '^InaccessiblePaths=.*-/run/moto-dev-center' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must deny collector runtime access"
  grep -q '^CapabilityBoundingSet=$' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must drop all capabilities"
  grep -q '^AmbientCapabilities=$' "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit must have no ambient capabilities"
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
  local collector_ai_content opencode_source
  collector_ai_content="$(cat "$AI_USAGE_ENV")"
  opencode_source="$(env_value "$collector_ai_content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE)"
  bash "$SCRIPT_DIR/verify-collector-isolation.sh" \
    --collector-unit "$UNIT_COLLECTOR" \
    --collector-env "$COLLECTOR_ENV" \
    --deploy-root "$DEPLOY_ROOT" \
    --workspace-group "$WORKSPACE_METADATA_GROUP" \
    --workspace-bridge-dir "/run/moto-dev-center-workspace" \
    --docker-group "$DOCKER_BRIDGE_GROUP" \
    --docker-bridge-dir "$DOCKER_BRIDGE_DIR" \
    --ai-usage-group "$AI_USAGE_GROUP" \
    --ai-bridge-dir "$AI_USAGE_METADATA_DIR" \
    --socket-group "$SOCKET_GROUP" \
    --collector-user "$COLLECTOR_USER" \
    --credential-group "$AI_USAGE_CREDENTIAL_GROUP" \
    --ai-local-group "$AI_USAGE_LOCAL_GROUP" \
    --agent-group "$AGENT_GROUP" \
    --credential-source "$opencode_source" \
    --ai-state-dir "$AI_USAGE_STATE_DIR" \
    --ai-local-dir "$AI_USAGE_LOCAL_DIR" \
    --collector-unit-name "moto-dev-center-collector.service" \
    --human-home "$(human_home)" || fail "collector bridge isolation verification failed"
  grep -q "^User=${PUBLISHER_USER}$" "$UNIT_PUBLISHER" || fail "publisher unit user mismatch"
  grep -q "^Group=${WORKSPACE_METADATA_GROUP}$" "$UNIT_PUBLISHER" || fail "publisher unit group mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-workspace-publisher$" "$UNIT_PUBLISHER" || fail "publisher unit ExecStart mismatch"
  grep -q "^User=${DOCKER_PUBLISHER_USER}$" "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit user mismatch"
  grep -q "^Group=${DOCKER_BRIDGE_GROUP}$" "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit group mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-docker-publisher$" "$UNIT_DOCKER_PUBLISHER" || fail "Docker publisher unit ExecStart mismatch"
  grep -q '^ProtectHome=yes' "$UNIT_AI_USAGE" || fail "AI usage publisher unit must hide home"
  grep -q '^ProtectSystem=strict' "$UNIT_AI_USAGE" || fail "AI usage publisher unit must protect system"
  grep -q '^NoNewPrivileges=yes' "$UNIT_AI_USAGE" || fail "AI usage publisher unit must set no-new-privileges"
  grep -q '^CapabilityBoundingSet=$' "$UNIT_AI_USAGE" || fail "AI usage publisher unit must drop capabilities"
  grep -q '^AmbientCapabilities=$' "$UNIT_AI_USAGE" || fail "AI usage publisher unit must have no ambient capabilities"
  grep -q '^StateDirectory=moto-dev-center-ai-usage$' "$UNIT_AI_USAGE" || fail "AI usage publisher unit missing StateDirectory"
  grep -q '^RuntimeDirectory=moto-dev-center-ai-usage$' "$UNIT_AI_USAGE" || fail "AI usage publisher unit missing RuntimeDirectory"
  grep -q '^RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX$' "$UNIT_AI_USAGE" || fail "AI usage publisher unit must restrict provider egress address families"
  grep -q "^User=${AI_USAGE_PUBLISHER_USER}$" "$UNIT_AI_USAGE" || fail "AI usage publisher unit user mismatch"
  grep -q "^Group=${AI_USAGE_GROUP}$" "$UNIT_AI_USAGE" || fail "AI usage publisher unit group mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-ai-usage-publisher$" "$UNIT_AI_USAGE" || fail "AI usage publisher unit ExecStart mismatch"
  if grep -Eq '^User=root|^Group=root' "$UNIT_AI_USAGE"; then fail "AI usage publisher unit must not run as root"; fi
  if grep -q 'docker.sock' "$UNIT_AI_USAGE"; then fail "AI usage publisher unit must not reference Docker socket"; fi
  if ai_usage_configured_for_collector; then
    grep -q "^SupplementaryGroups=.*${AI_USAGE_LOCAL_GROUP}" "$UNIT_AI_USAGE" || fail "AI usage publisher unit missing local Pi input group"
    grep -q "^SupplementaryGroups=.*${AI_USAGE_CREDENTIAL_GROUP}" "$UNIT_AI_USAGE" || fail "AI usage publisher unit missing credential group"
  fi
  if [[ "$(env_value "$collector_ai_content" MOTO_AI_USAGE_OPENCODE_ENABLED)" == "true" ]]; then
    [[ -n "$opencode_source" && "$opencode_source" == /* && "$opencode_source" != /home* && "$opencode_source" != /srv/pi* ]] || fail "AI usage publisher OpenCode credential source is invalid"
    [[ "$(grep -c '^LoadCredential=' "$UNIT_AI_USAGE")" -eq 1 ]] || fail "AI usage publisher unit must have exactly one LoadCredential line when OpenCode is enabled"
    grep -Fxq "LoadCredential=${AI_USAGE_OPENCODE_CREDENTIAL_ID}:${opencode_source}" "$UNIT_AI_USAGE" || fail "AI usage publisher unit LoadCredential mismatch"
    [[ "$(env_value "$collector_ai_content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE)" == "$AI_USAGE_OPENCODE_CREDENTIAL_ID" ]] || fail "AI usage publisher OpenCode credential ID mismatch"
  else
    if [[ "$(grep -c '^LoadCredential=' "$UNIT_AI_USAGE")" -ne 0 ]]; then
      fail "AI usage publisher unit must not define LoadCredential while OpenCode is disabled"
    fi
  fi
  local no_credential_unit
  for no_credential_unit in "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER" "$UNIT_DOCKER_PUBLISHER"; do
    if grep -q '^LoadCredential=' "$no_credential_unit"; then
      fail "only the AI usage publisher unit may define LoadCredential: $no_credential_unit"
    fi
    if [[ -n "$opencode_source" ]] && grep -Fq "$opencode_source" "$no_credential_unit"; then
      fail "non-AI usage unit references OpenCode credential source path: $no_credential_unit"
    fi
  done
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-dev-center-api$" "$UNIT_API" || fail "API unit ExecStart mismatch"
  grep -q "^ExecStart=${DEPLOY_ROOT}/current/bin/moto-collector$" "$UNIT_COLLECTOR" || fail "collector unit ExecStart mismatch"
  if grep -Eq '^User=root|^Group=root' "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER" "$UNIT_DOCKER_PUBLISHER"; then
    fail "production units must not run as root"
  fi
  if grep -q 'docker.sock' "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"; then
    fail "production units must not reference a Docker socket"
  fi
  local protected_unit
  for protected_unit in "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"; do
    if bash "$SCRIPT_DIR/unit-grants-docker-group.sh" "$protected_unit"; then
      fail "production units must not grant docker group membership"
    fi
  done
  if grep -q "$AGENT_GROUP" "$UNIT_COLLECTOR"; then
    fail "collector unit must not use raw agent bridge group in bridge mode"
  fi
  local api_env_content expected_state_dirs=0
  api_env_content="$(cat "$API_ENV")"
  if api_tasks_enabled_from_content "$api_env_content"; then expected_state_dirs=$((expected_state_dirs + 1)); fi
  if api_jobs_enabled_from_content "$api_env_content"; then expected_state_dirs=$((expected_state_dirs + 1)); fi
  [[ "$(grep -c '^StateDirectory=' "$UNIT_API" || true)" -eq "$expected_state_dirs" ]] || fail "API unit StateDirectory directives must match explicitly enabled task/job state"
  [[ "$(grep -c '^StateDirectoryMode=0700$' "$UNIT_API" || true)" -eq "$expected_state_dirs" ]] || fail "API unit StateDirectoryMode directives must match explicitly enabled task/job state"
  if api_tasks_enabled_from_content "$api_env_content"; then
    grep -qx 'StateDirectory=moto-dev-center-tasks' "$UNIT_API" || fail "enabled API unit missing dedicated task StateDirectory"
  else
    if grep -q '^StateDirectory=moto-dev-center-tasks$' "$UNIT_API"; then
      fail "disabled API unit must not declare a task state-directory write directive"
    fi
  fi
  if api_jobs_enabled_from_content "$api_env_content"; then
    grep -qx 'StateDirectory=moto-dev-center-jobs' "$UNIT_API" || fail "enabled API unit missing dedicated job StateDirectory"
  else
    if grep -q '^StateDirectory=moto-dev-center-jobs$' "$UNIT_API"; then
      fail "disabled API unit must not declare a job state-directory write directive"
    fi
  fi
  local task_isolation_unit task_isolation_env
  for task_isolation_unit in "$UNIT_COLLECTOR" "$UNIT_PUBLISHER" "$UNIT_DOCKER_PUBLISHER" "$UNIT_AI_USAGE"; do
    if grep -q '^StateDirectory=moto-dev-center-tasks$' "$task_isolation_unit" || grep -q '^StateDirectory=moto-dev-center-jobs$' "$task_isolation_unit"; then
      fail "non-API unit must not receive task or job state-directory access: $task_isolation_unit"
    fi
    if grep -Fq "$TASKS_STATE_DIR" "$task_isolation_unit" || grep -Fq "$JOBS_STATE_DIR" "$task_isolation_unit"; then
      fail "non-API unit must not reference task or job state directory: $task_isolation_unit"
    fi
  done
  for task_isolation_env in "$COLLECTOR_ENV" "$PUBLISHER_ENV" "$DOCKER_PUBLISHER_ENV" "$AI_USAGE_ENV"; do
    if [[ -f "$task_isolation_env" ]] && grep -Eq '^MOTO_(TASKS|JOBS)_' "$task_isolation_env"; then
      fail "non-API environment must not contain task or job management configuration: $task_isolation_env"
    fi
  done
}

validate_installed_env_files() {
  local path label label_path
  for label_path in "API_ENV:$API_ENV" "COLLECTOR_ENV:$COLLECTOR_ENV" "PUBLISHER_ENV:$PUBLISHER_ENV" "DOCKER_PUBLISHER_ENV:$DOCKER_PUBLISHER_ENV" "AI_USAGE_ENV:$AI_USAGE_ENV"; do
    label="${label_path%%:*}"
    path="${label_path#*:}"
    [[ -f "$path" && ! -L "$path" ]] || fail "$label missing or symlink: $path"
    if [[ -z "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
      [[ "$(stat -c '%u:%g' "$path")" == "0:0" ]] || fail "$label must be root-owned: $path"
    fi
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


env_content_has_docker_bridge() {
  local content="$1"
  [[ -n "$(env_value "$content" MOTO_DOCKER_METADATA_DIR)" ]]
}

docker_bridge_configured_for_collector() {
  [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] || return 1
  [[ -n "$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_DOCKER_METADATA_DIR)" ]]
}

collector_workspace_bridge_configured_for_collector() {
  if [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]]; then
    [[ -n "$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_WORKSPACE_METADATA_DIR)" ]]
  else
    # Fresh production installs default to the workspace metadata bridge.
    return 0
  fi
}

render_unit() {
  local template="$1" output="$2" current_path="${3:-$DEPLOY_ROOT/current}"
  local home value ai_usage_load_credential="" opencode_source=""
  local api_task_state_directive="" api_task_state_mode_directive=""
  local api_jobs_state_directive="" api_jobs_state_mode_directive=""
  local -a collector_groups=() collector_paths=("$DEPLOY_ROOT")
  home="$(human_home)"
  if tasks_render_enabled; then
    api_task_state_directive="StateDirectory=moto-dev-center-tasks"
    api_task_state_mode_directive="StateDirectoryMode=0700"
  fi
  if jobs_render_enabled; then
    api_jobs_state_directive="StateDirectory=moto-dev-center-jobs"
    api_jobs_state_mode_directive="StateDirectoryMode=0700"
  fi
  if collector_workspace_bridge_configured_for_collector; then
    collector_groups+=("$WORKSPACE_METADATA_GROUP")
    collector_paths+=("/run/moto-dev-center-workspace")
  fi
  if docker_bridge_configured_for_collector; then
    collector_groups+=("$DOCKER_BRIDGE_GROUP")
    collector_paths+=("$DOCKER_BRIDGE_DIR")
  fi
  if ai_usage_configured_for_collector; then
    collector_groups+=("$AI_USAGE_GROUP")
    collector_paths+=("$AI_USAGE_METADATA_DIR")
  fi
  local collector_supplementary_groups="${collector_groups[*]:-}"
  local collector_readonly_paths="${collector_paths[*]}"
  if ai_usage_opencode_enabled_for_publisher; then
    opencode_source="$(ai_usage_opencode_credential_source)"
    [[ -n "$opencode_source" && "$opencode_source" == /* && "$opencode_source" != /home* && "$opencode_source" != /srv/pi* ]] || fail "invalid OpenCode credential source for systemd LoadCredential: ${opencode_source:-unset}"
    if path_has_symlink_component "$opencode_source"; then fail "OpenCode credential source must not contain symlinks: $opencode_source"; fi
    ai_usage_load_credential="LoadCredential=${AI_USAGE_OPENCODE_CREDENTIAL_ID}:${opencode_source}"
  fi
  for value in "$DEPLOY_ROOT" "$ETC_DIR" "$RUNTIME_DIR" "$COLLECTOR_USER" "$API_USER" "$SOCKET_GROUP" "$AGENT_GROUP" "$WORKSPACE_METADATA_GROUP" "$DOCKER_BRIDGE_GROUP" "$DOCKER_BRIDGE_DIR" "$DOCKER_PUBLISHER_USER" "$PUBLISHER_USER" "$AI_USAGE_PUBLISHER_USER" "$AI_USAGE_GROUP" "$AI_USAGE_LOCAL_GROUP" "$AI_USAGE_CREDENTIAL_GROUP" "$AI_USAGE_STATE_DIR" "$AI_USAGE_METADATA_DIR" "$AI_USAGE_LOCAL_DIR" "$current_path" "${home:-/nonexistent}" "$collector_supplementary_groups" "$collector_readonly_paths" "$ai_usage_load_credential" "$opencode_source" "$api_task_state_directive" "$api_task_state_mode_directive" "$api_jobs_state_directive" "$api_jobs_state_mode_directive"; do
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
    -e "s|@DOCKER_BRIDGE_GROUP@|${DOCKER_BRIDGE_GROUP}|g" \
    -e "s|@DOCKER_BRIDGE_DIR@|${DOCKER_BRIDGE_DIR}|g" \
    -e "s|@DOCKER_PUBLISHER_USER@|${DOCKER_PUBLISHER_USER}|g" \
    -e "s|@COLLECTOR_SUPPLEMENTARY_GROUPS@|${collector_supplementary_groups}|g" \
    -e "s|@COLLECTOR_READONLY_PATHS@|${collector_readonly_paths}|g" \
    -e "s|@AI_USAGE_OPENCODE_LOAD_CREDENTIAL@|${ai_usage_load_credential}|g" \
    -e "s|@AI_USAGE_PUBLISHER_USER@|${AI_USAGE_PUBLISHER_USER}|g" \
    -e "s|@AI_USAGE_GROUP@|${AI_USAGE_GROUP}|g" \
    -e "s|@AI_USAGE_LOCAL_GROUP@|${AI_USAGE_LOCAL_GROUP}|g" \
    -e "s|@AI_USAGE_CREDENTIAL_GROUP@|${AI_USAGE_CREDENTIAL_GROUP}|g" \
    -e "s|@AI_USAGE_STATE_DIR@|${AI_USAGE_STATE_DIR}|g" \
    -e "s|@AI_USAGE_METADATA_DIR@|${AI_USAGE_METADATA_DIR}|g" \
    -e "s|@AI_USAGE_LOCAL_DIR@|${AI_USAGE_LOCAL_DIR}|g" \
    -e "s|@PUBLISHER_USER@|${PUBLISHER_USER}|g" \
    -e "s|@API_TASK_STATE_DIRECTIVE@|${api_task_state_directive}|g" \
    -e "s|@API_TASK_STATE_MODE_DIRECTIVE@|${api_task_state_mode_directive}|g" \
    -e "s|@API_JOBS_STATE_DIRECTIVE@|${api_jobs_state_directive}|g" \
    -e "s|@API_JOBS_STATE_MODE_DIRECTIVE@|${api_jobs_state_mode_directive}|g" \
    -e "s|@USER_HOME@|${home:-/nonexistent}|g" \
    "$template" > "$output"
}

validate_existing_unit_paths() {
  [[ ! -L "$UNIT_API" ]] || fail "existing API unit must not be a symlink: $UNIT_API"
  [[ ! -L "$UNIT_COLLECTOR" ]] || fail "existing collector unit must not be a symlink: $UNIT_COLLECTOR"
  [[ ! -L "$UNIT_PUBLISHER" ]] || fail "existing publisher unit must not be a symlink: $UNIT_PUBLISHER"
  [[ ! -L "$UNIT_DOCKER_PUBLISHER" ]] || fail "existing Docker publisher unit must not be a symlink: $UNIT_DOCKER_PUBLISHER"
  [[ ! -L "$UNIT_AI_USAGE" ]] || fail "existing AI usage publisher unit must not be a symlink: $UNIT_AI_USAGE"
}

validate_unit_templates() {
  local tmp_dir api_tmp collector_tmp publisher_tmp docker_tmp ai_usage_tmp
  tmp_dir="$(mktemp -d)"
  api_tmp="$tmp_dir/moto-dev-center-api.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  publisher_tmp="$tmp_dir/moto-dev-center-workspace-publisher.service"
  docker_tmp="$tmp_dir/moto-dev-center-docker-publisher.service"
  ai_usage_tmp="$tmp_dir/moto-dev-center-ai-usage-publisher.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-workspace-publisher.service" "$publisher_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-docker-publisher.service" "$docker_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-ai-usage-publisher.service" "$ai_usage_tmp"
  # Full systemd-analyze verification requires the activated ExecStart path and
  # runs transactionally after release activation (with rollback on failure).
  rm -rf -- "$tmp_dir"
}

validate_units_for_release() {
  local release_dir="$1" tmp_dir api_tmp collector_tmp publisher_tmp docker_tmp ai_usage_tmp
  command -v systemd-analyze >/dev/null 2>&1 || return 0
  tmp_dir="$(mktemp -d)"
  api_tmp="$tmp_dir/moto-dev-center-api.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  publisher_tmp="$tmp_dir/moto-dev-center-workspace-publisher.service"
  docker_tmp="$tmp_dir/moto-dev-center-docker-publisher.service"
  ai_usage_tmp="$tmp_dir/moto-dev-center-ai-usage-publisher.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_tmp" "$release_dir"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp" "$release_dir"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-workspace-publisher.service" "$publisher_tmp" "$release_dir"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-docker-publisher.service" "$docker_tmp" "$release_dir"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-ai-usage-publisher.service" "$ai_usage_tmp" "$release_dir"
  if ! systemd-analyze verify "$api_tmp" "$collector_tmp" "$publisher_tmp" "$docker_tmp" "$ai_usage_tmp"; then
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
  TX_RELEASE_ACTIVATED=1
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
  elif [[ "$path" == "$DOCKER_PUBLISHER_ENV" ]]; then TX_CREATED_ENV_DOCKER_PUBLISHER=1
  elif [[ "$path" == "$AI_USAGE_ENV" ]]; then TX_CREATED_ENV_AI_USAGE=1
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
    elif [[ "$path" == "$DOCKER_PUBLISHER_ENV" ]]; then TX_CREATED_ENV_DOCKER_PUBLISHER=1
    elif [[ "$path" == "$AI_USAGE_ENV" ]]; then TX_CREATED_ENV_AI_USAGE=1
    fi
  fi
  install -m 0644 -o 0 -g 0 "$tmp" "$path"
  rm -f -- "$tmp"
}

install_units() {
  local skip_verify="${1:-0}" tmp_dir api_tmp collector_tmp publisher_tmp docker_tmp ai_usage_tmp
  tmp_dir="$(mktemp -d)"
  api_tmp="$tmp_dir/moto-dev-center-api.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  publisher_tmp="$tmp_dir/moto-dev-center-workspace-publisher.service"
  docker_tmp="$tmp_dir/moto-dev-center-docker-publisher.service"
  ai_usage_tmp="$tmp_dir/moto-dev-center-ai-usage-publisher.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-workspace-publisher.service" "$publisher_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-docker-publisher.service" "$docker_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-ai-usage-publisher.service" "$ai_usage_tmp"
  if [[ "$skip_verify" -ne 1 ]] && command -v systemd-analyze >/dev/null 2>&1; then
    # Keep all diagnostics/warnings visible; never suppress verification output.
    if ! systemd-analyze verify "$api_tmp" "$collector_tmp" "$publisher_tmp" "$docker_tmp" "$ai_usage_tmp"; then
      rm -rf -- "$tmp_dir"
      fail "systemd unit verification failed"
    fi
  fi
  if [[ -L "$UNIT_API" || -L "$UNIT_COLLECTOR" || -L "$UNIT_PUBLISHER" || -L "$UNIT_DOCKER_PUBLISHER" || -L "$UNIT_AI_USAGE" ]]; then
    rm -rf -- "$tmp_dir"
    fail "existing unit paths must not be symlinks"
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] install $UNIT_API and $UNIT_COLLECTOR and $UNIT_PUBLISHER and $UNIT_DOCKER_PUBLISHER and $UNIT_AI_USAGE"
  else
    install -m 0644 -o 0 -g 0 "$api_tmp" "$UNIT_API"
    install -m 0644 -o 0 -g 0 "$collector_tmp" "$UNIT_COLLECTOR"
    install -m 0644 -o 0 -g 0 "$publisher_tmp" "$UNIT_PUBLISHER"
    install -m 0644 -o 0 -g 0 "$docker_tmp" "$UNIT_DOCKER_PUBLISHER"
    install -m 0644 -o 0 -g 0 "$ai_usage_tmp" "$UNIT_AI_USAGE"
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
    local status_api_content status_tasks_enabled status_tasks_origin status_jobs_enabled status_jobs_origin
    status_api_content="$(cat "$API_ENV")"
    status_tasks_enabled="$(env_value "$status_api_content" MOTO_TASKS_ENABLED)"
    [[ -z "$status_tasks_enabled" ]] && status_tasks_enabled="false"
    status_tasks_origin="$(env_value "$status_api_content" MOTO_TASKS_TRUSTED_ORIGIN)"
    status_jobs_enabled="$(env_value "$status_api_content" MOTO_JOBS_ENABLED)"
    [[ -z "$status_jobs_enabled" ]] && status_jobs_enabled="false"
    status_jobs_origin="$(env_value "$status_api_content" MOTO_JOBS_TRUSTED_ORIGIN)"
    echo "api_host=$(env_value "$status_api_content" MOTO_DEV_CENTER_HOST)"
    echo "api_port=$(env_value "$status_api_content" MOTO_DEV_CENTER_PORT)"
    echo "static_dir=$(env_value "$status_api_content" MOTO_DEV_CENTER_STATIC_DIR)"
    echo "tasks_enabled=$status_tasks_enabled"
    if [[ -n "$status_tasks_origin" ]]; then
      echo "tasks_trusted_origin_configured=true"
    else
      echo "tasks_trusted_origin_configured=false"
    fi
    echo "jobs_enabled=$status_jobs_enabled"
    if [[ -n "$status_jobs_origin" ]]; then
      echo "jobs_trusted_origin_configured=true"
    else
      echo "jobs_trusted_origin_configured=false"
    fi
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
    echo "docker_metadata_dir=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_DOCKER_METADATA_DIR)"
    echo "docker_metadata_group=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_DOCKER_METADATA_GROUP)"
    echo "docker_metadata_owner_uid=$(env_value "$(cat "$COLLECTOR_ENV")" MOTO_DOCKER_METADATA_OWNER_UID)"
  fi
  if [[ -f "$PUBLISHER_ENV" ]]; then
    echo "publisher_project_roots=$(env_value "$(cat "$PUBLISHER_ENV")" MOTO_PROJECT_ROOTS)"
    echo "publisher_metadata_dir=$(env_value "$(cat "$PUBLISHER_ENV")" MOTO_WORKSPACE_METADATA_DIR)"
    echo "publisher_agent_status_dir=$(env_value "$(cat "$PUBLISHER_ENV")" MOTO_AGENT_STATUS_DIR)"
  fi
  if [[ -f "$DOCKER_PUBLISHER_ENV" ]]; then
    echo "docker_publisher_metadata_dir=$(env_value "$(cat "$DOCKER_PUBLISHER_ENV")" MOTO_DOCKER_METADATA_DIR)"
    echo "docker_publisher_group=$(env_value "$(cat "$DOCKER_PUBLISHER_ENV")" MOTO_DOCKER_METADATA_GROUP)"
    echo "docker_publisher_interval=$(env_value "$(cat "$DOCKER_PUBLISHER_ENV")" MOTO_DOCKER_PUBLISH_INTERVAL_SECS)"
  fi
  if [[ -f "$AI_USAGE_ENV" ]]; then
    local ai_content
    ai_content="$(cat "$AI_USAGE_ENV")"
    echo "ai_usage_opencode_enabled=$(env_value "$ai_content" MOTO_AI_USAGE_OPENCODE_ENABLED)"
    echo "ai_usage_chatgpt_enabled=$(env_value "$ai_content" MOTO_AI_USAGE_CODEX_ENABLED)"
    echo "ai_usage_local_enabled=$(env_value "$ai_content" MOTO_AI_USAGE_LOCAL_ENABLED)"
    echo "ai_usage_metadata_dir=$(env_value "$ai_content" MOTO_AI_USAGE_METADATA_DIR)"
    echo "ai_usage_state_dir=$(env_value "$ai_content" MOTO_AI_USAGE_STATE_DIR)"
  fi
  if [[ -e "$DOCKER_BRIDGE_DIR" ]]; then
    echo "docker_bridge_dir_mode=$(stat -c '%a' "$DOCKER_BRIDGE_DIR") owner=$(stat -c '%U:%G' "$DOCKER_BRIDGE_DIR")"
  fi
  if [[ -e "$AI_USAGE_METADATA_DIR" ]]; then
    echo "ai_usage_metadata_dir_mode=$(stat -c '%a' "$AI_USAGE_METADATA_DIR") owner=$(stat -c '%U:%G' "$AI_USAGE_METADATA_DIR")"
  fi
  if [[ -e "$AI_USAGE_STATE_DIR" ]]; then
    echo "ai_usage_state_dir_mode=$(stat -c '%a' "$AI_USAGE_STATE_DIR") owner=$(stat -c '%U:%G' "$AI_USAGE_STATE_DIR")"
  fi
  if [[ -e "$TASKS_STATE_DIR" ]]; then
    echo "tasks_state_dir=$(printf '%s' "$TASKS_STATE_DIR" | sed 's/[^A-Za-z0-9._-]/_/g')"
    echo "tasks_state_dir_mode=$(stat -c '%a' "$TASKS_STATE_DIR") owner=$(stat -c '%U:%G' "$TASKS_STATE_DIR")"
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
  for unit in moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service moto-dev-center-ai-usage-publisher.service; do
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
  local release_dir api_content collector_content publisher_content docker_publisher_content ai_usage_content ai_usage_active=0 docker_active=0 failures=0
  release_dir="$(resolve_requested_release)"
  validate_deploy_paths || failures=$((failures + 1))
  validate_service_config || failures=$((failures + 1))
  validate_release_dir "$release_dir" || failures=$((failures + 1))
  validate_installed_env_files || failures=$((failures + 1))
  [[ -f "$API_ENV" ]] || fail "missing installed API env: $API_ENV"
  [[ -f "$COLLECTOR_ENV" ]] || fail "missing installed collector env: $COLLECTOR_ENV"
  [[ -f "$PUBLISHER_ENV" ]] || fail "missing installed publisher env: $PUBLISHER_ENV"
  [[ -f "$DOCKER_PUBLISHER_ENV" ]] || fail "missing installed Docker publisher env: $DOCKER_PUBLISHER_ENV"
  [[ -f "$AI_USAGE_ENV" ]] || fail "missing installed AI usage publisher env: $AI_USAGE_ENV"
  api_content="$(cat "$API_ENV")"
  collector_content="$(cat "$COLLECTOR_ENV")"
  publisher_content="$(cat "$PUBLISHER_ENV")"
  docker_publisher_content="$(cat "$DOCKER_PUBLISHER_ENV")"
  ai_usage_content="$(cat "$AI_USAGE_ENV")"
  if ai_usage_env_enabled "$ai_usage_content"; then ai_usage_active=1; fi
  if [[ -n "$(env_value "$collector_content" MOTO_DOCKER_METADATA_DIR)" ]]; then docker_active=1; fi
  validate_api_env_content "$api_content" 1 || failures=$((failures + 1))
  local tasks_enabled=0
  if api_tasks_enabled_from_content "$api_content"; then
    tasks_enabled=1
    if [[ -d "$TASKS_STATE_DIR" && ! -L "$TASKS_STATE_DIR" ]]; then
      [[ "$(stat -c '%a' "$TASKS_STATE_DIR")" == "700" ]] || { echo "task state directory must have owner-only mode 0700" >&2; failures=$((failures + 1)); }
      [[ "$(stat -c '%U' "$TASKS_STATE_DIR")" == "$API_USER" ]] || { echo "task state directory owner must be $API_USER" >&2; failures=$((failures + 1)); }
    else
      echo "enabled task state directory is missing or symlinked" >&2; failures=$((failures + 1))
    fi
  else
    if [[ -n "$(env_value "$api_content" MOTO_TASKS_STATE_DIR)" ]]; then
      echo "disabled task configuration must not carry a state directory" >&2; failures=$((failures + 1))
    fi
  fi
  if [[ -e "$JOBS_STATE_DIR" || -L "$JOBS_STATE_DIR" ]]; then
    [[ -d "$JOBS_STATE_DIR" && ! -L "$JOBS_STATE_DIR" && "$(stat -c '%a' "$JOBS_STATE_DIR")" == "700" && "$(stat -c '%U' "$JOBS_STATE_DIR")" == "$API_USER" ]] || { echo "job state directory must be owner-only 0700 owned by $API_USER" >&2; failures=$((failures + 1)); }
    local jobs_item
    for jobs_item in "$JOBS_STATE_DIR/jobs.sqlite3" "$JOBS_STATE_DIR/jobs.sqlite3-wal" "$JOBS_STATE_DIR/jobs.sqlite3-shm"; do
      if [[ -e "$jobs_item" || -L "$jobs_item" ]]; then
        [[ -f "$jobs_item" && ! -L "$jobs_item" && "$(stat -c '%a' "$jobs_item")" == "600" && "$(stat -c '%U' "$jobs_item")" == "$API_USER" ]] || { echo "job database file must be owner-only 0600 owned by $API_USER" >&2; failures=$((failures + 1)); }
      fi
    done
  fi
  validate_collector_env_content "$collector_content" 1 || failures=$((failures + 1))
  validate_publisher_env_content "$publisher_content" 1 || failures=$((failures + 1))
  validate_docker_publisher_env_content "$docker_publisher_content" "$docker_active"
  validate_ai_usage_env_content "$ai_usage_content" 1 || failures=$((failures + 1))
  validate_integration_dropin "$collector_content" || failures=$((failures + 1))
  validate_installed_units || failures=$((failures + 1))

  local api_bin collector_bin publisher_bin docker_publisher_bin ai_usage_publisher_bin port
  api_bin="$DEPLOY_ROOT/current/bin/moto-dev-center-api"
  collector_bin="$DEPLOY_ROOT/current/bin/moto-collector"
  publisher_bin="$DEPLOY_ROOT/current/bin/moto-workspace-publisher"
  docker_publisher_bin="$DEPLOY_ROOT/current/bin/moto-docker-publisher"
  ai_usage_publisher_bin="$DEPLOY_ROOT/current/bin/moto-ai-usage-publisher"
  [[ -x "$api_bin" && -x "$collector_bin" && -x "$publisher_bin" && -x "$docker_publisher_bin" && -x "$ai_usage_publisher_bin" ]] || { echo "current release binaries missing" >&2; failures=$((failures + 1)); }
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
  if ! id -u "$DOCKER_PUBLISHER_USER" >/dev/null 2>&1; then
    echo "missing Docker publisher user: $DOCKER_PUBLISHER_USER" >&2; failures=$((failures + 1))
  elif [[ "$(id -u "$DOCKER_PUBLISHER_USER")" -eq 0 ]]; then
    echo "Docker publisher must not be root: $DOCKER_PUBLISHER_USER" >&2; failures=$((failures + 1))
  fi
  if [[ "$DOCKER_PUBLISHER_USER" == "$API_USER" || "$DOCKER_PUBLISHER_USER" == "$COLLECTOR_USER" || "$DOCKER_PUBLISHER_USER" == "$PUBLISHER_USER" || "$DOCKER_PUBLISHER_USER" == "$HUMAN_USER" ]]; then
    echo "Docker publisher identity must be distinct from API, collector, workspace publisher, and human user" >&2; failures=$((failures + 1))
  fi
  if [[ "$PUBLISHER_USER" != "$HUMAN_USER" ]]; then
    if id -nG "$PUBLISHER_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq docker; then
      echo "workspace publisher has forbidden docker group membership: $PUBLISHER_USER" >&2; failures=$((failures + 1))
    fi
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

  local opencode_source credential_dir service_user
  opencode_source="$(env_value "$ai_usage_content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE)"
  credential_dir="$(dirname -- "$opencode_source")"
  for service_user in "$API_USER" "$COLLECTOR_USER" "$PUBLISHER_USER" "$DOCKER_PUBLISHER_USER"; do
    if id -u "$service_user" >/dev/null 2>&1; then
      if id -nG "$service_user" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AI_USAGE_CREDENTIAL_GROUP"; then
        echo "unauthorized service user has credential group $AI_USAGE_CREDENTIAL_GROUP: $service_user" >&2; failures=$((failures + 1))
      fi
      if id -nG "$service_user" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AI_USAGE_LOCAL_GROUP"; then
        echo "unauthorized service user has local Pi input group $AI_USAGE_LOCAL_GROUP: $service_user" >&2; failures=$((failures + 1))
      fi
    fi
  done
  if [[ "$(id -u)" -eq 0 ]] && command -v runuser >/dev/null 2>&1; then
    if [[ -n "$opencode_source" && ( -e "$opencode_source" || -e "$credential_dir" ) ]]; then
      for service_user in "$API_USER" "$COLLECTOR_USER" "$PUBLISHER_USER" "$DOCKER_PUBLISHER_USER"; do
        id -u "$service_user" >/dev/null 2>&1 || continue
        if runuser -u "$service_user" -- test -r "$opencode_source" 2>/dev/null || runuser -u "$service_user" -- test -x "$credential_dir" 2>/dev/null; then
          echo "unauthorized service user can access OpenCode credential source: $service_user" >&2; failures=$((failures + 1))
        fi
      done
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

  if [[ -n "$(env_value "$collector_content" MOTO_WORKSPACE_METADATA_DIR)" ]]; then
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
    # Collector runtime workspace bridge membership is verified from live procfs + namespace probes by verify-collector-isolation.sh.
  else
    if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$WORKSPACE_METADATA_GROUP"; then
      echo "collector must not retain workspace metadata bridge group when workspace metadata is disabled" >&2; failures=$((failures + 1))
    fi
  fi
  if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AGENT_GROUP"; then
    echo "collector must not retain raw agent bridge group $AGENT_GROUP in workspace bridge mode" >&2; failures=$((failures + 1))
  fi
  if [[ "$docker_active" -eq 1 ]]; then
    if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq docker; then
      echo "collector must never be in the docker group" >&2; failures=$((failures + 1))
    fi
    if [[ ! -d "$DOCKER_BRIDGE_DIR" ]]; then
      echo "Docker metadata bridge directory missing: $DOCKER_BRIDGE_DIR" >&2; failures=$((failures + 1))
    else
      [[ "$(stat -c '%a' "$DOCKER_BRIDGE_DIR")" == "750" ]] || { echo "Docker bridge directory must be 0750" >&2; failures=$((failures + 1)); }
      [[ "$(stat -c '%U' "$DOCKER_BRIDGE_DIR")" == "$DOCKER_PUBLISHER_USER" ]] || { echo "Docker bridge owner must be $DOCKER_PUBLISHER_USER" >&2; failures=$((failures + 1)); }
      [[ "$(stat -c '%G' "$DOCKER_BRIDGE_DIR")" == "$DOCKER_BRIDGE_GROUP" ]] || { echo "Docker bridge group must be $DOCKER_BRIDGE_GROUP" >&2; failures=$((failures + 1)); }
      if [[ -e "$DOCKER_BRIDGE_DIR/snapshot.json" || -L "$DOCKER_BRIDGE_DIR/snapshot.json" ]]; then
        [[ -f "$DOCKER_BRIDGE_DIR/snapshot.json" && ! -L "$DOCKER_BRIDGE_DIR/snapshot.json" ]] || { echo "Docker bridge snapshot must be regular non-symlink" >&2; failures=$((failures + 1)); }
        [[ "$(stat -c '%a' "$DOCKER_BRIDGE_DIR/snapshot.json")" == "640" ]] || { echo "Docker bridge snapshot must be 0640" >&2; failures=$((failures + 1)); }
      fi
    fi
    if id -nG "$API_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$DOCKER_BRIDGE_GROUP"; then
      echo "API user must not be in Docker bridge group" >&2; failures=$((failures + 1))
    fi
    bash "$SCRIPT_DIR/verify-docker-publisher-isolation.sh" \
      --publisher-user "$DOCKER_PUBLISHER_USER" \
      --bridge-group "$DOCKER_BRIDGE_GROUP" \
      --collector-user "$COLLECTOR_USER" \
      --api-user "$API_USER" \
      --workspace-publisher-user "$PUBLISHER_USER" \
      --human-home "$(human_home)" || failures=$((failures + 1))
  else
    if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$DOCKER_BRIDGE_GROUP"; then
      echo "collector must not be in Docker bridge group while Docker monitoring is disabled" >&2; failures=$((failures + 1))
    fi
  fi
  if command -v systemctl >/dev/null 2>&1; then
    for unit in moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service; do
      systemctl is-enabled --quiet "$unit" || { echo "unit is not enabled: $unit" >&2; failures=$((failures + 1)); }
      systemctl is-active --quiet "$unit" || { echo "unit is not active: $unit" >&2; failures=$((failures + 1)); }
    done
    if [[ "$ai_usage_active" -eq 1 ]]; then
      systemctl is-enabled --quiet moto-dev-center-ai-usage-publisher.service || { echo "AI usage publisher unit is not enabled" >&2; failures=$((failures + 1)); }
      systemctl is-active --quiet moto-dev-center-ai-usage-publisher.service || { echo "AI usage publisher unit is not active" >&2; failures=$((failures + 1)); }
    else
      if systemctl is-enabled --quiet moto-dev-center-ai-usage-publisher.service 2>/dev/null; then
        echo "AI usage publisher unit must not be enabled while providers/local are disabled" >&2; failures=$((failures + 1))
      fi
      if systemctl is-active --quiet moto-dev-center-ai-usage-publisher.service 2>/dev/null; then
        echo "AI usage publisher unit must not be active while providers/local are disabled" >&2; failures=$((failures + 1))
      fi
    fi
    if [[ "$docker_active" -eq 1 ]]; then
      systemctl is-enabled --quiet moto-dev-center-docker-publisher.service || { echo "Docker publisher unit is not enabled" >&2; failures=$((failures + 1)); }
      systemctl is-active --quiet moto-dev-center-docker-publisher.service || { echo "Docker publisher unit is not active" >&2; failures=$((failures + 1)); }
    else
      if systemctl is-enabled --quiet moto-dev-center-docker-publisher.service 2>/dev/null; then
        echo "Docker publisher unit must not be enabled while Docker monitoring is disabled" >&2; failures=$((failures + 1))
      fi
      if systemctl is-active --quiet moto-dev-center-docker-publisher.service 2>/dev/null; then
        echo "Docker publisher unit must not be active while Docker monitoring is disabled" >&2; failures=$((failures + 1))
      fi
    fi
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
    ai_usage_status="$(curl -fsS --max-time 3 "http://127.0.0.1:${port}/api/ai-usage" 2>/dev/null || true)"
    if [[ -z "$ai_usage_status" ]] || ! grep -q '"subscriptions"' <<<"$ai_usage_status" || ! grep -q '"project_usage"' <<<"$ai_usage_status" || ! grep -q '"integrations"' <<<"$ai_usage_status"; then
      echo "AI usage API did not return the expected four-section contract" >&2; failures=$((failures + 1))
    fi
    local tasks_probe_headers tasks_probe_code tasks_origin
    tasks_origin="$(env_value "$api_content" MOTO_TASKS_TRUSTED_ORIGIN)"
    tasks_probe_headers="$(mktemp)"
    if [[ "$tasks_enabled" -eq 1 ]]; then
      tasks_probe_code="$(curl -sS --max-time 3 -o /dev/null -D "$tasks_probe_headers" -w '%{http_code}' -X POST "http://127.0.0.1:${port}/api/tasks" -H 'Content-Type: application/json' --data '{}' 2>/dev/null || true)"
      if [[ "$tasks_probe_code" != "403" ]]; then
        echo "task API missing-Origin mutation probe did not return 403" >&2; failures=$((failures + 1))
      fi
      if grep -qi '^access-control-allow-origin:' "$tasks_probe_headers"; then
        echo "task API returned permissive CORS headers" >&2; failures=$((failures + 1))
      fi
      tasks_probe_code="$(curl -sS --max-time 3 -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:${port}/api/tasks" -H 'Origin: https://untrusted.example.invalid' -H 'Content-Type: application/json' --data '{}' 2>/dev/null || true)"
      if [[ "$tasks_probe_code" != "403" ]]; then
        echo "task API foreign-Origin mutation probe did not return 403" >&2; failures=$((failures + 1))
      fi
      tasks_probe_code="$(curl -sS --max-time 3 -o /dev/null -D "$tasks_probe_headers" -w '%{http_code}' -X POST "http://127.0.0.1:${port}/api/tasks" -H "Origin: ${tasks_origin}" -H 'Content-Type: text/plain' --data '{}' 2>/dev/null || true)"
      if [[ "$tasks_probe_code" != "415" ]]; then
        echo "task API non-JSON mutation probe did not return 415" >&2; failures=$((failures + 1))
      fi
      tasks_probe_code="$(curl -sS --max-time 3 -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:${port}/api/tasks" -H 'Host: tasks.invalid' -H 'X-Forwarded-Host: tasks.invalid' -H 'Content-Type: application/json' --data '{}' 2>/dev/null || true)"
      if [[ "$tasks_probe_code" != "403" ]]; then
        echo "task API spoofed host/forwarded-header probe did not return 403" >&2; failures=$((failures + 1))
      fi
      tasks_probe_code="$(curl -sS --max-time 3 -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:${port}/api/tasks" -H "Origin: ${tasks_origin}" -H 'Content-Type: application/json' --data '{}' 2>/dev/null || true)"
      if [[ "$tasks_probe_code" != "400" ]]; then
        echo "task API valid-origin validation probe did not return 400 without mutation" >&2; failures=$((failures + 1))
      fi
    else
      tasks_probe_code="$(curl -sS --max-time 3 -o /dev/null -w '%{http_code}' "http://127.0.0.1:${port}/api/tasks" 2>/dev/null || true)"
      if [[ "$tasks_probe_code" != "503" ]]; then
        echo "disabled task API probe did not return 503" >&2; failures=$((failures + 1))
      fi
    fi
    rm -f -- "$tasks_probe_headers" 2>/dev/null || true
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

do_stage() {
  [[ "$SOURCE_ROOT_SET" -eq 1 ]] || fail "stage requires --source-root DIR"
  [[ -n "$RELEASE_ARG" ]] || fail "stage requires --release NAME"
  [[ "$ARTIFACT_ONLY" -eq 0 ]] || fail "--artifact-only is only valid with validate"
  [[ "$NO_START" -eq 0 ]] || fail "--no-start is not supported by stage"
  require_root
  validate_deploy_paths
  validate_release_name "$RELEASE_ARG"
  local source_release source_name dest_dir
  source_release="$(resolve_source_release "$SOURCE_ROOT")"
  source_name="$(basename -- "$source_release")"
  [[ "$source_name" == "$RELEASE_ARG" ]] || fail "source release name $source_name does not match --release $RELEASE_ARG"
  [[ ! -L "$DEPLOY_ROOT" && ! -L "$DEPLOY_ROOT/releases" ]] || fail "deployment root and releases directory must not be symlinks"
  dest_dir="$DEPLOY_ROOT/releases/$source_name"
  [[ ! -e "$dest_dir" && ! -L "$dest_dir" ]] || fail "release already exists at $dest_dir; refusing to overwrite existing release"
  validate_release_tree_permissions "$source_release" "source release"
  validate_artifact_release "$source_release"
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] validate source release $source_name at $source_release (checksums, manifest, permissions, compatibility, required artifacts)"
    info "[dry-run] copy into a transaction-owned root-owned staging directory under $DEPLOY_ROOT/releases and validate the staged copy before publish"
    info "[dry-run] atomically publish inactive release at $dest_dir with no-overwrite protection; do not activate current release or modify services/accounts/configuration/credentials/databases"
    return 0
  fi
  STAGE_TX_ACTIVE=1
  if [[ ! -e "$DEPLOY_ROOT" && ! -L "$DEPLOY_ROOT" ]]; then
    STAGE_TX_CREATED_DEPLOY_ROOT=1
  fi
  if [[ ! -e "$DEPLOY_ROOT/releases" && ! -L "$DEPLOY_ROOT/releases" ]]; then
    STAGE_TX_CREATED_RELEASES_DIR=1
  fi
  install -d -m 0755 -o 0 -g 0 "$DEPLOY_ROOT/releases" || fail "failed to create deployment releases directory"
  [[ -d "$DEPLOY_ROOT/releases" && ! -L "$DEPLOY_ROOT/releases" ]] || fail "releases directory must be a real directory: $DEPLOY_ROOT/releases"
  stage_release_copy "$source_release" "$dest_dir"
  STAGE_TX_PUBLISHED_DIR="$dest_dir"
  validate_release_dir "$dest_dir"
  STAGE_TX_ACTIVE=0
  STAGE_TX_CREATED_DEPLOY_ROOT=0
  STAGE_TX_CREATED_RELEASES_DIR=0
  STAGE_TX_PUBLISHED_DIR=""
  STAGED_RELEASE_DIR=""
  info "inactive release staged: $(basename -- "$dest_dir") at $dest_dir; current release, services, accounts, configuration, credentials, and databases unchanged; not activated"
}

do_validate() {
  if [[ "$SOURCE_ROOT_SET" -eq 1 || "$ARTIFACT_ONLY" -eq 1 ]]; then
    [[ "$SOURCE_ROOT_SET" -eq 1 ]] || fail "--artifact-only requires --source-root"
    local source_release
    source_release="$(resolve_source_release "$SOURCE_ROOT")"
    validate_artifact_release "$source_release"
    return 0
  fi
  local release_dir api_content collector_content publisher_content docker_publisher_content ai_usage_content docker_active=0
  validate_deploy_paths
  validate_service_config
  release_dir="$(resolve_requested_release)"
  validate_env_path_existing "$API_ENV" "API environment file"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  validate_env_path_existing "$PUBLISHER_ENV" "publisher environment file"
  validate_env_path_existing "$DOCKER_PUBLISHER_ENV" "Docker publisher environment file"
  validate_env_path_existing "$AI_USAGE_ENV" "AI usage publisher environment file"
  if [[ -f "$API_ENV" ]]; then api_content="$(cat "$API_ENV")"; else api_content="$(api_env_content)"; fi
  if [[ -f "$COLLECTOR_ENV" ]]; then collector_content="$(cat "$COLLECTOR_ENV")"; else collector_content="$(collector_env_content)"; fi
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(migrate_publisher_env_content "$(cat "$PUBLISHER_ENV")")"; else publisher_content="$(publisher_env_content)"; fi
  if [[ -f "$DOCKER_PUBLISHER_ENV" ]]; then docker_publisher_content="$(migrate_docker_publisher_env_content "$(cat "$DOCKER_PUBLISHER_ENV")")"; else docker_publisher_content="$(docker_publisher_env_content)"; fi
  if [[ -f "$AI_USAGE_ENV" ]]; then ai_usage_content="$(migrate_ai_usage_publisher_env_content "$(cat "$AI_USAGE_ENV")")"; else ai_usage_content="$(ai_usage_publisher_env_content)"; fi
  if env_content_has_docker_bridge "$collector_content"; then docker_active=1; fi
  validate_release_dir "$release_dir"
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_content" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_docker_publisher_env_content "$docker_publisher_content" "$docker_active"
  validate_ai_usage_env_content "$ai_usage_content" 0
  validate_integration_dropin "$collector_content"
  local target_has_ai_usage_publisher=0
  [[ -x "$release_dir/bin/moto-ai-usage-publisher" ]] && target_has_ai_usage_publisher=1
  validate_release_schema_compatibility "$release_dir" "$target_has_ai_usage_publisher" 0
  info "configuration validation passed"
}
do_install() {
  [[ "$ARTIFACT_ONLY" -eq 0 ]] || fail "--artifact-only is only valid with validate"
  require_root
  validate_deploy_paths
  validate_service_config
  local release_dir api_content collector_content publisher_content docker_publisher_content ai_usage_content ai_usage_publisher_uid docker_active=0 source_release=""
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
  validate_env_path_existing "$DOCKER_PUBLISHER_ENV" "Docker publisher environment file"
  validate_env_path_existing "$AI_USAGE_ENV" "AI usage publisher environment file"
  if [[ -f "$API_ENV" ]]; then api_content="$(cat "$API_ENV")"; else api_content="$(api_env_content)"; fi
  if [[ -f "$COLLECTOR_ENV" ]]; then collector_content="$(cat "$COLLECTOR_ENV")"; else collector_content="$(collector_env_content)"; fi
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(migrate_publisher_env_content "$(cat "$PUBLISHER_ENV")")"; else publisher_content="$(publisher_env_content)"; fi
  if [[ -f "$DOCKER_PUBLISHER_ENV" ]]; then docker_publisher_content="$(migrate_docker_publisher_env_content "$(cat "$DOCKER_PUBLISHER_ENV")")"; else docker_publisher_content="$(docker_publisher_env_content)"; fi
  if [[ -f "$AI_USAGE_ENV" ]]; then ai_usage_content="$(migrate_ai_usage_publisher_env_content "$(cat "$AI_USAGE_ENV")")"; else ai_usage_content="$(ai_usage_publisher_env_content)"; fi
  if ai_usage_env_enabled "$ai_usage_content"; then
    ai_usage_publisher_uid="$(id -u "$AI_USAGE_PUBLISHER_USER" 2>/dev/null || id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
    collector_content="$(collector_env_with_ai_usage_bridge "$collector_content" "$ai_usage_publisher_uid")"
  else
    collector_content="$(collector_env_without_ai_usage_bridge "$collector_content")"
  fi
  if env_content_has_docker_bridge "$collector_content"; then docker_active=1; fi
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_content" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_docker_publisher_env_content "$docker_publisher_content" 0
  validate_ai_usage_env_content "$ai_usage_content" 0
  validate_integration_dropin "$collector_content"
  validate_existing_unit_paths
  validate_unit_templates
  local target_manifest_dir="${source_release:-$release_dir}"
  local target_has_ai_usage_publisher=0
  [[ -x "$target_manifest_dir/bin/moto-ai-usage-publisher" ]] && target_has_ai_usage_publisher=1
  validate_release_schema_compatibility "$target_manifest_dir" "$target_has_ai_usage_publisher"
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
      check_jobs_transition_schema
      validate_release_schema_compatibility "$release_dir" "$target_has_ai_usage_publisher"
    fi
    if [[ ! -e "$RUNTIME_DIR" ]]; then TX_CREATED_RUNTIME_DIR=1; fi
  fi
  ensure_group "$SOCKET_GROUP"
  ensure_group "$AGENT_GROUP"
  ensure_group "$WORKSPACE_METADATA_GROUP"
  ensure_group "$DOCKER_BRIDGE_GROUP"
  ensure_group "$AI_USAGE_GROUP"
  ensure_group "$AI_USAGE_LOCAL_GROUP"
  ensure_group "$AI_USAGE_CREDENTIAL_GROUP"
  ensure_group "$API_USER"
  ensure_user "$COLLECTOR_USER" "$SOCKET_GROUP"
  ensure_user "$API_USER" "$API_USER"
  ensure_user "$DOCKER_PUBLISHER_USER" "$DOCKER_BRIDGE_GROUP"
  ensure_user "$AI_USAGE_PUBLISHER_USER" "$AI_USAGE_GROUP"
  run_or_print usermod -g "$SOCKET_GROUP" "$COLLECTOR_USER"
  run_or_print usermod -aG "$SOCKET_GROUP" "$API_USER"
  run_or_print usermod -aG "$WORKSPACE_METADATA_GROUP" "$COLLECTOR_USER"
  run_or_print install -d -m 0750 -o "$COLLECTOR_USER" -g "$SOCKET_GROUP" "$RUNTIME_DIR"
  if [[ ! -e "$WORKSPACE_METADATA_DIR" && ! -L "$WORKSPACE_METADATA_DIR" ]]; then
    TX_CREATED_WORKSPACE_METADATA_DIR=1
  fi
  run_or_print install -d -m 0750 -o "$PUBLISHER_USER" -g "$WORKSPACE_METADATA_GROUP" "$WORKSPACE_METADATA_DIR"
  if [[ ! -e "$AI_USAGE_METADATA_DIR" && ! -L "$AI_USAGE_METADATA_DIR" ]]; then
    TX_CREATED_AI_USAGE_METADATA_DIR=1
    run_or_print install -d -m 0750 -o "$AI_USAGE_PUBLISHER_USER" -g "$AI_USAGE_GROUP" "$AI_USAGE_METADATA_DIR"
  fi
  if [[ ! -e "$AI_USAGE_CREDENTIAL_DIR" && ! -L "$AI_USAGE_CREDENTIAL_DIR" ]]; then
    TX_CREATED_AI_USAGE_CREDENTIAL_DIR=1
  fi
  run_or_print install -d -m 0700 -o 0 -g 0 "$AI_USAGE_CREDENTIAL_DIR"
  if [[ "$DRY_RUN" -ne 1 ]] && api_tasks_enabled_from_content "$api_content"; then
    if [[ ! -e "$TASKS_STATE_DIR" && ! -L "$TASKS_STATE_DIR" ]]; then
      TX_CREATED_TASKS_DIR=1
      install -d -m 0700 -o "$API_USER" -g "$API_USER" "$TASKS_STATE_DIR"
    else
      validate_task_state_directory_existing "$TASKS_STATE_DIR"
    fi
  fi
  install_env_file_if_missing "$API_ENV" "$api_content"
  install_env_file_if_missing "$COLLECTOR_ENV" "$collector_content"
  install_env_file_if_missing "$PUBLISHER_ENV" "$publisher_content"
  install_env_file_if_missing "$DOCKER_PUBLISHER_ENV" "$docker_publisher_content"
  install_env_file_if_missing "$AI_USAGE_ENV" "$ai_usage_content"
  activate_release "$release_dir"
  install_units
  if [[ "$NO_START" -ne 1 && "$DRY_RUN" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to enable services"
    capture_service_state_for_upgrade
    TX_SERVICE_STATE_MODIFIED=1
    systemctl daemon-reload
    mark_service_modified collector
    mark_service_modified api
    mark_service_modified publisher
    systemctl enable --now moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service
    if ai_usage_env_enabled "$ai_usage_content"; then
      mark_service_modified ai_usage
      systemctl enable --now moto-dev-center-ai-usage-publisher.service
    fi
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
    verify_jobs_transition_after_start "$api_content"
    mark_install_tx_success
    info "install complete for $(basename -- "$release_dir")"
  fi
}

do_upgrade() {
  [[ "$ARTIFACT_ONLY" -eq 0 ]] || fail "--artifact-only is only valid with validate"
  require_root
  validate_deploy_paths
  validate_service_config
  local release_dir source_release="" api_content collector_content publisher_content docker_publisher_content ai_usage_content ai_usage_publisher_uid docker_active=0
  [[ -f "$API_ENV" ]] || fail "not installed: missing $API_ENV"
  [[ -f "$COLLECTOR_ENV" ]] || fail "not installed: missing $COLLECTOR_ENV"
  validate_env_path_existing "$API_ENV" "API environment file"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  validate_env_path_existing "$PUBLISHER_ENV" "publisher environment file"
  validate_env_path_existing "$DOCKER_PUBLISHER_ENV" "Docker publisher environment file"
  validate_env_path_existing "$AI_USAGE_ENV" "AI usage publisher environment file"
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
  api_content="$(migrate_api_env_content "$(cat "$API_ENV")")"
  collector_content="$(migrate_collector_env_content "$(cat "$COLLECTOR_ENV")")"
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(migrate_publisher_env_content "$(cat "$PUBLISHER_ENV")")"; else publisher_content="$(publisher_env_content)"; fi
  if [[ -f "$DOCKER_PUBLISHER_ENV" ]]; then docker_publisher_content="$(migrate_docker_publisher_env_content "$(cat "$DOCKER_PUBLISHER_ENV")")"; else docker_publisher_content="$(docker_publisher_env_content)"; fi
  if [[ -f "$AI_USAGE_ENV" ]]; then ai_usage_content="$(migrate_ai_usage_publisher_env_content "$(cat "$AI_USAGE_ENV")")"; else ai_usage_content="$(ai_usage_publisher_env_content)"; fi
  if ai_usage_env_enabled "$ai_usage_content"; then
    ai_usage_publisher_uid="$(id -u "$AI_USAGE_PUBLISHER_USER" 2>/dev/null || id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
    collector_content="$(collector_env_with_ai_usage_bridge "$collector_content" "$ai_usage_publisher_uid")"
  else
    collector_content="$(collector_env_without_ai_usage_bridge "$collector_content")"
  fi
  if env_content_has_docker_bridge "$collector_content"; then docker_active=1; fi
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_content" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_docker_publisher_env_content "$docker_publisher_content" 0
  validate_ai_usage_env_content "$ai_usage_content" 0
  validate_integration_dropin "$collector_content"
  validate_existing_unit_paths
  validate_unit_templates
  local target_manifest_dir="${source_release:-$release_dir}"
  local target_has_ai_usage_publisher=0
  [[ -x "$target_manifest_dir/bin/moto-ai-usage-publisher" ]] && target_has_ai_usage_publisher=1
  validate_release_schema_compatibility "$target_manifest_dir" "$target_has_ai_usage_publisher"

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
    # Gate the protected copy, not only the preflight's source artifact.
    check_jobs_transition_schema
    validate_release_schema_compatibility "$release_dir" "$target_has_ai_usage_publisher"
  fi
  validate_release_dir "$release_dir"
  ensure_group "$WORKSPACE_METADATA_GROUP"
  ensure_group "$DOCKER_BRIDGE_GROUP"
  ensure_group "$AI_USAGE_GROUP"
  ensure_group "$AI_USAGE_LOCAL_GROUP"
  ensure_group "$AI_USAGE_CREDENTIAL_GROUP"
  ensure_user "$DOCKER_PUBLISHER_USER" "$DOCKER_BRIDGE_GROUP"
  ensure_user "$AI_USAGE_PUBLISHER_USER" "$AI_USAGE_GROUP"
  run_or_print usermod -aG "$WORKSPACE_METADATA_GROUP" "$COLLECTOR_USER"
  if id -nG "$COLLECTOR_USER" 2>/dev/null | tr ' ' '\n' | grep -Fxq "$AGENT_GROUP"; then
    run_or_print usermod -rG "$AGENT_GROUP" "$COLLECTOR_USER" || true
  fi
  if [[ ! -e "$WORKSPACE_METADATA_DIR" && ! -L "$WORKSPACE_METADATA_DIR" ]]; then
    TX_CREATED_WORKSPACE_METADATA_DIR=1
  fi
  install -d -m 0750 -o "$PUBLISHER_USER" -g "$WORKSPACE_METADATA_GROUP" "$WORKSPACE_METADATA_DIR"
  if [[ ! -e "$AI_USAGE_METADATA_DIR" && ! -L "$AI_USAGE_METADATA_DIR" ]]; then
    TX_CREATED_AI_USAGE_METADATA_DIR=1
    install -d -m 0750 -o "$AI_USAGE_PUBLISHER_USER" -g "$AI_USAGE_GROUP" "$AI_USAGE_METADATA_DIR"
  fi
  if [[ ! -e "$AI_USAGE_CREDENTIAL_DIR" && ! -L "$AI_USAGE_CREDENTIAL_DIR" ]]; then
    TX_CREATED_AI_USAGE_CREDENTIAL_DIR=1
  fi
  install -d -m 0700 -o 0 -g 0 "$AI_USAGE_CREDENTIAL_DIR"
  if api_tasks_enabled_from_content "$api_content"; then
    if [[ ! -e "$TASKS_STATE_DIR" && ! -L "$TASKS_STATE_DIR" ]]; then
      TX_CREATED_TASKS_DIR=1
      install -d -m 0700 -o "$API_USER" -g "$API_USER" "$TASKS_STATE_DIR"
    else
      validate_task_state_directory_existing "$TASKS_STATE_DIR"
    fi
  fi
  # Bridge/isolation keys are added additively while preserving existing operator keys.
  if [[ "$(cat "$API_ENV")" != "$api_content" ]]; then
    write_root_env_file "$API_ENV" "$api_content" "API environment file"
  fi
  write_root_env_file "$COLLECTOR_ENV" "$collector_content" "collector environment file"
  write_root_env_file "$PUBLISHER_ENV" "$publisher_content" "publisher environment file"
  write_root_env_file "$DOCKER_PUBLISHER_ENV" "$docker_publisher_content" "Docker publisher environment file"
  write_root_env_file "$AI_USAGE_ENV" "$ai_usage_content" "AI usage publisher environment file"
  # Validate all rendered units against the staged release before touching current.
  validate_units_for_release "$release_dir"
  activate_release "$release_dir"
  install_units 1
  if [[ "$NO_START" -ne 1 ]]; then
    capture_service_state_for_upgrade
    TX_SERVICE_STATE_MODIFIED=1
    systemctl daemon-reload
    if [[ "$TX_PREV_COLLECTOR_ENABLED" -eq 1 && "$TX_PREV_API_ENABLED" -eq 1 ]]; then
      mark_service_modified publisher
      systemctl enable moto-dev-center-workspace-publisher.service
    fi
    if [[ "$docker_active" -eq 1 ]]; then
      mark_service_modified docker_publisher
      systemctl enable moto-dev-center-docker-publisher.service
      systemctl restart moto-dev-center-docker-publisher.service
    fi
    if ai_usage_env_enabled "$ai_usage_content"; then
      mark_service_modified ai_usage
      systemctl enable moto-dev-center-ai-usage-publisher.service
      systemctl restart moto-dev-center-ai-usage-publisher.service
    fi
    mark_service_modified collector
    mark_service_modified api
    mark_service_modified publisher
    systemctl restart moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service
  fi
  verify_jobs_transition_after_start "$api_content"
  mark_install_tx_success
  info "upgrade complete to $(basename -- "$release_dir"); previous releases retained"
}
rollback_health_check_once() {
  local api_content="$1" target_has_publisher="$2" target_has_docker_publisher="$3" target_has_ai_usage_publisher="$4" current_docker_active="$5" ai_usage_content="$6"
  local host port url health
  ROLLBACK_HEALTH_LAST_REASON=""
  if ! command -v systemctl >/dev/null 2>&1; then
    ROLLBACK_HEALTH_LAST_REASON="systemctl unavailable for service health verification"
    return 1
  fi
  if ! service_is_active moto-dev-center-api.service; then
    ROLLBACK_HEALTH_LAST_REASON="API service is not active"
    return 1
  fi
  if ! service_is_active moto-dev-center-collector.service; then
    ROLLBACK_HEALTH_LAST_REASON="collector service is not active"
    return 1
  fi
  if [[ "$target_has_publisher" -eq 1 ]]; then
    if ! service_is_active moto-dev-center-workspace-publisher.service; then
      ROLLBACK_HEALTH_LAST_REASON="workspace publisher service is not active for rollback target"
      return 1
    fi
  elif service_is_active moto-dev-center-workspace-publisher.service; then
    ROLLBACK_HEALTH_LAST_REASON="legacy rollback left workspace publisher service active"
    return 1
  fi
  if [[ "$target_has_docker_publisher" -eq 1 && "$current_docker_active" -eq 1 ]]; then
    if ! service_is_active moto-dev-center-docker-publisher.service; then
      ROLLBACK_HEALTH_LAST_REASON="Docker publisher service is not active for configured Docker monitoring"
      return 1
    fi
  elif service_is_active moto-dev-center-docker-publisher.service && [[ "$target_has_docker_publisher" -eq 0 && "$current_docker_active" -eq 1 ]]; then
    ROLLBACK_HEALTH_LAST_REASON="legacy rollback left Docker publisher service active"
    return 1
  fi
  if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
    if service_is_active moto-dev-center-ai-usage-publisher.service; then
      ROLLBACK_HEALTH_LAST_REASON="legacy rollback left AI usage publisher service active"
      return 1
    fi
  elif ai_usage_env_enabled "$ai_usage_content"; then
    if ! service_is_active moto-dev-center-ai-usage-publisher.service; then
      ROLLBACK_HEALTH_LAST_REASON="AI usage publisher service is not active for configured AI usage"
      return 1
    fi
  fi
  if ! command -v curl >/dev/null 2>&1; then
    ROLLBACK_HEALTH_LAST_REASON="curl unavailable for loopback API health verification"
    return 1
  fi
  host="$(env_value "$api_content" MOTO_DEV_CENTER_HOST)"
  port="$(env_value "$api_content" MOTO_DEV_CENTER_PORT)"
  if [[ "$host" == "::1" ]]; then
    url="http://[::1]:${port}/api/health"
  else
    url="http://127.0.0.1:${port}/api/health"
  fi
  health="$(curl -fsS --max-time 3 "$url" 2>/dev/null || true)"
  if ! grep -q '"status":"ok"' <<<"$health"; then
    ROLLBACK_HEALTH_LAST_REASON="loopback API health check failed"
    return 1
  fi
  return 0
}

verify_rollback_health() {
  local api_content="$1" target_has_publisher="$2" target_has_docker_publisher="$3" target_has_ai_usage_publisher="$4" current_docker_active="$5" ai_usage_content="$6"
  local attempts interval timeout start_epoch now attempt
  attempts="${MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS:-15}"
  interval="${MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS:-1}"
  timeout="${MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS:-30}"
  if [[ ! "$attempts" =~ ^[0-9]+$ || "$attempts" -lt 1 || "$attempts" -gt 120 ]]; then
    fail "MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS must be between 1 and 120"
  fi
  if [[ ! "$interval" =~ ^[0-9]+$ || "$interval" -gt 10 ]]; then
    fail "MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS must be between 0 and 10"
  fi
  if [[ ! "$timeout" =~ ^[0-9]+$ || "$timeout" -lt 1 || "$timeout" -gt 300 ]]; then
    fail "MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS must be between 1 and 300"
  fi
  start_epoch="$(date +%s)"
  for ((attempt = 1; attempt <= attempts; attempt++)); do
    if rollback_health_check_once "$api_content" "$target_has_publisher" "$target_has_docker_publisher" "$target_has_ai_usage_publisher" "$current_docker_active" "$ai_usage_content"; then
      info "rollback post-activation health verification passed (attempt $attempt/$attempts)"
      return 0
    fi
    now="$(date +%s)"
    if (( now - start_epoch >= timeout )); then
      break
    fi
    if (( attempt < attempts && interval > 0 )); then
      sleep "$interval"
    fi
  done
  fail "rollback post-activation health verification failed: ${ROLLBACK_HEALTH_LAST_REASON:-health checks did not pass} (attempts=$attempts interval=${interval}s timeout=${timeout}s)"
}

tx_prev_service_enabled() {
  case "$1" in
    api) printf '%s' "$TX_PREV_API_ENABLED" ;;
    collector) printf '%s' "$TX_PREV_COLLECTOR_ENABLED" ;;
    publisher) printf '%s' "$TX_PREV_PUBLISHER_ENABLED" ;;
    docker_publisher) printf '%s' "$TX_PREV_DOCKER_PUBLISHER_ENABLED" ;;
    ai_usage) printf '%s' "$TX_PREV_AI_USAGE_ENABLED" ;;
    *) return 1 ;;
  esac
}

tx_prev_service_active() {
  case "$1" in
    api) printf '%s' "$TX_PREV_API_ACTIVE" ;;
    collector) printf '%s' "$TX_PREV_COLLECTOR_ACTIVE" ;;
    publisher) printf '%s' "$TX_PREV_PUBLISHER_ACTIVE" ;;
    docker_publisher) printf '%s' "$TX_PREV_DOCKER_PUBLISHER_ACTIVE" ;;
    ai_usage) printf '%s' "$TX_PREV_AI_USAGE_ACTIVE" ;;
    *) return 1 ;;
  esac
}

rollback_recovery_health_check_once() {
  local keys=(api collector publisher docker_publisher ai_usage)
  local units=(moto-dev-center-api.service moto-dev-center-collector.service moto-dev-center-workspace-publisher.service moto-dev-center-docker-publisher.service moto-dev-center-ai-usage-publisher.service)
  local idx key unit expected_enabled expected_active actual_active api_content host port url health
  ROLLBACK_HEALTH_LAST_REASON=""
  command -v systemctl >/dev/null 2>&1 || { ROLLBACK_HEALTH_LAST_REASON="systemctl unavailable for recovery health verification"; return 1; }
  for idx in "${!keys[@]}"; do
    key="${keys[$idx]}"
    unit="${units[$idx]}"
    expected_enabled="$(tx_prev_service_enabled "$key")"
    expected_active="$(tx_prev_service_active "$key")"
    if [[ "$expected_enabled" -eq 1 ]]; then
      if ! service_is_enabled "$unit"; then
        ROLLBACK_HEALTH_LAST_REASON="recovered service $unit is not enabled as before"
        return 1
      fi
    elif service_is_enabled "$unit"; then
      ROLLBACK_HEALTH_LAST_REASON="recovered service $unit is unexpectedly enabled"
      return 1
    fi
    actual_active=0
    if service_is_active "$unit"; then actual_active=1; fi
    if [[ "$actual_active" -ne "$expected_active" ]]; then
      if [[ "$expected_active" -eq 1 ]]; then
        ROLLBACK_HEALTH_LAST_REASON="recovered service $unit is not active as before"
      else
        ROLLBACK_HEALTH_LAST_REASON="recovered service $unit is unexpectedly active"
      fi
      return 1
    fi
  done
  if [[ "$TX_PREV_API_ACTIVE" -eq 1 ]]; then
    if [[ ! -f "$API_ENV" || -L "$API_ENV" ]]; then
      ROLLBACK_HEALTH_LAST_REASON="restored API environment file is missing or symlinked"
      return 1
    fi
    if ! command -v curl >/dev/null 2>&1; then
      ROLLBACK_HEALTH_LAST_REASON="curl unavailable for loopback API recovery health verification"
      return 1
    fi
    api_content="$(cat "$API_ENV")"
    host="$(env_value "$api_content" MOTO_DEV_CENTER_HOST)"
    port="$(env_value "$api_content" MOTO_DEV_CENTER_PORT)"
    if [[ "$host" == "::1" ]]; then
      url="http://[::1]:${port}/api/health"
    else
      url="http://127.0.0.1:${port}/api/health"
    fi
    health="$(curl -fsS --max-time 3 "$url" 2>/dev/null || true)"
    if ! grep -q '"status":"ok"' <<<"$health"; then
      ROLLBACK_HEALTH_LAST_REASON="loopback API health check failed after recovery"
      return 1
    fi
  fi
  return 0
}

verify_rollback_recovery_health() {
  local attempts interval timeout start_epoch now attempt
  attempts="${MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS:-15}"
  interval="${MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS:-1}"
  timeout="${MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS:-30}"
  if [[ ! "$attempts" =~ ^[0-9]+$ || "$attempts" -lt 1 || "$attempts" -gt 120 ]]; then
    record_rollback_failure "recovery health verification has invalid MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS"
    return 0
  fi
  if [[ ! "$interval" =~ ^[0-9]+$ || "$interval" -gt 10 ]]; then
    record_rollback_failure "recovery health verification has invalid MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS"
    return 0
  fi
  if [[ ! "$timeout" =~ ^[0-9]+$ || "$timeout" -lt 1 || "$timeout" -gt 300 ]]; then
    record_rollback_failure "recovery health verification has invalid MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS"
    return 0
  fi
  start_epoch="$(date +%s)"
  for ((attempt = 1; attempt <= attempts; attempt++)); do
    if rollback_recovery_health_check_once; then
      info "rollback recovery health verification passed (attempt $attempt/$attempts)"
      return 0
    fi
    now="$(date +%s)"
    if (( now - start_epoch >= timeout )); then
      break
    fi
    if (( attempt < attempts && interval > 0 )); then
      sleep "$interval"
    fi
  done
  record_rollback_failure "recovery health verification failed: ${ROLLBACK_HEALTH_LAST_REASON:-previous service state not confirmed} (attempts=$attempts interval=${interval}s timeout=${timeout}s)"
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
  local target_has_publisher=0 target_has_docker_publisher=0 target_has_ai_usage_publisher=0
  if [[ -x "$target/bin/moto-workspace-publisher" ]]; then target_has_publisher=1; fi
  if [[ -x "$target/bin/moto-docker-publisher" ]]; then target_has_docker_publisher=1; fi
  if [[ -x "$target/bin/moto-ai-usage-publisher" ]]; then target_has_ai_usage_publisher=1; fi
  if [[ "$target_has_publisher" -eq 1 && "$target_has_docker_publisher" -eq 1 && "$target_has_ai_usage_publisher" -eq 1 ]]; then
    validate_release_dir "$target"
  else
    validate_release_dir "$target" 1
  fi
  local api_content collector_content publisher_content docker_publisher_content ai_usage_content
  local collector_validation_content current_docker_active=0 collector_disable_content
  [[ -f "$API_ENV" ]] && api_content="$(cat "$API_ENV")" || api_content="$(api_env_content)"
  [[ -f "$COLLECTOR_ENV" ]] && collector_content="$(cat "$COLLECTOR_ENV")" || collector_content="$(collector_env_content)"
  if env_content_has_docker_bridge "$collector_content"; then current_docker_active=1; fi
  collector_validation_content="$collector_content"
  if [[ "$target_has_publisher" -eq 1 ]]; then
    collector_validation_content="$(migrate_collector_env_content "$collector_content")"
  elif [[ -z "$(env_value "$collector_content" MOTO_WORKSPACE_METADATA_DIR)" ]]; then
    collector_validation_content="$(migrate_collector_env_content "$collector_content")"
  fi
  collector_disable_content="$(collector_env_without_docker_bridge "$collector_validation_content")"
  if [[ "$target_has_docker_publisher" -eq 0 ]]; then
    collector_validation_content="$collector_disable_content"
  fi
  if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
    collector_validation_content="$(collector_env_without_ai_usage_bridge "$collector_validation_content")"
    collector_disable_content="$(collector_env_without_ai_usage_bridge "$collector_disable_content")"
  fi
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(cat "$PUBLISHER_ENV")"; else publisher_content="$(publisher_env_content)"; fi
  if [[ -f "$DOCKER_PUBLISHER_ENV" ]]; then docker_publisher_content="$(migrate_docker_publisher_env_content "$(cat "$DOCKER_PUBLISHER_ENV")")"; else docker_publisher_content="$(docker_publisher_env_content)"; fi
  if [[ -f "$AI_USAGE_ENV" ]]; then ai_usage_content="$(migrate_ai_usage_publisher_env_content "$(cat "$AI_USAGE_ENV")")"; else ai_usage_content="$(ai_usage_publisher_env_content)"; fi
  if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
    ai_usage_content="$(replace_env_key "$ai_usage_content" MOTO_AI_USAGE_OPENCODE_ENABLED false)"
    ai_usage_content="$(replace_env_key "$ai_usage_content" MOTO_AI_USAGE_CODEX_ENABLED false)"
    ai_usage_content="$(replace_env_key "$ai_usage_content" MOTO_AI_USAGE_LOCAL_ENABLED false)"
  fi
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_validation_content" 0
  if [[ "$target_has_publisher" -eq 1 ]]; then
    validate_publisher_env_content "$publisher_content" 0
  fi
  validate_ai_usage_env_content "$ai_usage_content" 0
  if [[ "$target_has_docker_publisher" -eq 1 && "$current_docker_active" -eq 1 ]]; then
    validate_docker_publisher_env_content "$docker_publisher_content" 0
  fi
  validate_release_schema_compatibility "$target" "$target_has_ai_usage_publisher" 1

  if [[ "$DRY_RUN" -eq 1 ]]; then
    [[ "$target_has_publisher" -eq 0 ]] && info "[dry-run] stop and disable moto-dev-center-workspace-publisher.service for legacy system-only release"
    [[ "$target_has_docker_publisher" -eq 0 && "$current_docker_active" -eq 1 ]] && info "[dry-run] stop and disable moto-dev-center-docker-publisher.service and remove collector Docker bridge additions for legacy Docker-disabled release"
    [[ "$target_has_ai_usage_publisher" -eq 0 ]] && info "[dry-run] stop and disable moto-dev-center-ai-usage-publisher.service for release without AI usage publisher; preserve state/credentials"
    info "[dry-run] atomically switch $DEPLOY_ROOT/current -> releases/$(basename -- "$target")"
    info "[dry-run] bounded post-activation health verification (skipped with --no-start)"
    if [[ "$NO_START" -eq 1 ]]; then
      info "no-start: skipping rollback service restart and post-activation health checks"
    else
      info "[dry-run] systemctl daemon-reload and restart applicable deployment services under rollback transaction"
    fi
    if [[ "$target_has_publisher" -eq 0 ]]; then
      info "rollback complete to $(basename -- "$target") (legacy system-only release; workspace publisher disabled, workspace metadata unavailable)"
    elif [[ "$target_has_docker_publisher" -eq 0 ]]; then
      info "rollback complete to $(basename -- "$target") (Docker publisher disabled; Docker monitoring disabled)"
    else
      info "rollback complete to $(basename -- "$target")"
    fi
    return 0
  fi

  begin_install_tx
  TX_ROLLBACK_SCOPE="rollback"
  ROLLBACK_FAILURE_PHASE="rollback activation"
  if [[ "$NO_START" -ne 1 ]]; then
    capture_service_state_for_upgrade
    TX_SERVICE_STATE_MODIFIED=1
    if [[ "$target_has_publisher" -eq 0 ]]; then
      mark_service_modified publisher
      if ! systemctl disable --now moto-dev-center-workspace-publisher.service 2>/dev/null; then
        fail "failed to stop/disable workspace publisher for legacy rollback"
      fi
    fi
    if [[ "$target_has_docker_publisher" -eq 0 && "$current_docker_active" -eq 1 ]]; then
      mark_service_modified docker_publisher
      if ! systemctl disable --now moto-dev-center-docker-publisher.service 2>/dev/null; then
        fail "failed to stop/disable Docker publisher for legacy rollback"
      fi
    fi
    if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
      mark_service_modified ai_usage
      if ! systemctl disable --now moto-dev-center-ai-usage-publisher.service 2>/dev/null; then
        fail "failed to stop/disable AI usage publisher for legacy rollback"
      fi
    fi
  fi
  activate_release "$target"
  if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
    TX_MODIFIED_ENV_AI_USAGE=1
    write_root_env_file "$AI_USAGE_ENV" "$ai_usage_content" "AI usage publisher environment file"
  fi
  if [[ ( "$target_has_docker_publisher" -eq 0 && "$current_docker_active" -eq 1 ) || "$target_has_ai_usage_publisher" -eq 0 ]]; then
    TX_MODIFIED_ENV_COLLECTOR=1
    write_root_env_file "$COLLECTOR_ENV" "$collector_disable_content" "collector environment file"
    if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
      TX_MODIFIED_UNIT_AI_USAGE=1
      TX_MODIFIED_UNIT_COLLECTOR=1
      reinstall_ai_usage_units
    else
      TX_MODIFIED_UNIT_COLLECTOR=1
      reinstall_collector_unit_only
    fi
  fi
  if [[ "$NO_START" -ne 1 ]]; then
    mark_service_modified api
    mark_service_modified collector
    if ! systemctl daemon-reload; then
      fail "systemctl daemon-reload failed during rollback activation"
    fi
    if ! systemctl restart moto-dev-center-collector.service moto-dev-center-api.service; then
      fail "failed to restart collector/API services during rollback activation"
    fi
    if [[ "$target_has_publisher" -eq 1 ]]; then
      mark_service_modified publisher
      if ! systemctl restart moto-dev-center-workspace-publisher.service; then
        fail "failed to restart workspace publisher during rollback activation"
      fi
    fi
    if [[ "$target_has_docker_publisher" -eq 1 && "$current_docker_active" -eq 1 ]]; then
      mark_service_modified docker_publisher
      if ! systemctl restart moto-dev-center-docker-publisher.service; then
        fail "failed to restart Docker publisher during rollback activation"
      fi
    fi
    if [[ "$target_has_ai_usage_publisher" -eq 1 ]] && ai_usage_env_enabled "$ai_usage_content"; then
      mark_service_modified ai_usage
      if ! systemctl restart moto-dev-center-ai-usage-publisher.service; then
        fail "failed to restart AI usage publisher during rollback activation"
      fi
    fi
    ROLLBACK_FAILURE_PHASE="rollback post-activation verification"
    verify_rollback_health "$api_content" "$target_has_publisher" "$target_has_docker_publisher" "$target_has_ai_usage_publisher" "$current_docker_active" "$ai_usage_content"
  fi
  check_jobs_transition_schema
  mark_install_tx_success
  if [[ "$target_has_ai_usage_publisher" -eq 0 ]]; then
    info "AI usage publisher disabled for rollback target; AI usage state/credentials preserved and unavailable/disabled"
  fi
  if api_tasks_enabled_from_content "$api_content"; then
    info "task configuration and task state directory preserved for rollback target; no task data was migrated or deleted"
  fi
  if [[ "$target_has_publisher" -eq 0 ]]; then
    info "rollback complete to $(basename -- "$target") (legacy system-only release; workspace publisher disabled, workspace metadata unavailable)"
  elif [[ "$target_has_docker_publisher" -eq 0 ]]; then
    info "rollback complete to $(basename -- "$target") (Docker publisher disabled; Docker monitoring disabled)"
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

reinstall_collector_unit_only() {
  local tmp_dir collector_tmp
  tmp_dir="$(mktemp -d)"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] re-render $UNIT_COLLECTOR"
  else
    install -m 0644 -o 0 -g 0 "$collector_tmp" "$UNIT_COLLECTOR"
  fi
  rm -rf -- "$tmp_dir"
}

collector_env_with_ai_usage_bridge() {
  local content="$1" publisher_uid="$2"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_DIR "$AI_USAGE_METADATA_DIR")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_GROUP "$AI_USAGE_GROUP")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_OWNER_UID "$publisher_uid")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS "30")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES "262144")"
  printf '%s\n' "$content"
}

collector_env_without_ai_usage_bridge() {
  local content="$1"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_DIR "")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_GROUP "")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_OWNER_UID "")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS "30")"
  content="$(replace_env_key "$content" MOTO_AI_USAGE_METADATA_MAX_FILE_BYTES "262144")"
  printf '%s\n' "$content"
}

collector_env_with_docker_bridge() {
  local content="$1" publisher_uid="$2"
  content="$(replace_env_key "$content" MOTO_DOCKER_ENABLED false)"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_DIR "$DOCKER_BRIDGE_DIR")"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_GROUP "$DOCKER_BRIDGE_GROUP")"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_OWNER_UID "$publisher_uid")"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_STALE_AFTER_SECS "30")"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_MAX_FILE_BYTES "262144")"
  printf '%s\n' "$content"
}

collector_env_without_docker_bridge() {
  local content="$1"
  content="$(replace_env_key "$content" MOTO_DOCKER_ENABLED false)"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_DIR "")"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_GROUP "")"
  content="$(replace_env_key "$content" MOTO_DOCKER_METADATA_OWNER_UID "")"
  printf '%s\n' "$content"
}

configure_docker_monitoring() {
  local release_dir api_content collector_content publisher_content docker_publisher_content ai_usage_content
  local publisher_uid collector_new
  release_dir="$(resolve_requested_release)"
  [[ -x "$release_dir/bin/moto-docker-publisher" ]] || fail "current release lacks moto-docker-publisher binary"
  [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] || fail "collector env is not installed: $COLLECTOR_ENV"
  [[ -f "$API_ENV" && ! -L "$API_ENV" ]] || fail "API env is not installed: $API_ENV"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  validate_env_path_existing "$DOCKER_PUBLISHER_ENV" "Docker publisher environment file"
  validate_env_path_existing "$AI_USAGE_ENV" "AI usage publisher environment file"
  api_content="$(cat "$API_ENV")"
  collector_content="$(cat "$COLLECTOR_ENV")"
  if [[ -f "$PUBLISHER_ENV" ]]; then publisher_content="$(cat "$PUBLISHER_ENV")"; else publisher_content="$(publisher_env_content)"; fi
  if [[ -f "$DOCKER_PUBLISHER_ENV" ]]; then docker_publisher_content="$(migrate_docker_publisher_env_content "$(cat "$DOCKER_PUBLISHER_ENV")")"; else docker_publisher_content="$(docker_publisher_env_content)"; fi
  if [[ -f "$AI_USAGE_ENV" ]]; then ai_usage_content="$(cat "$AI_USAGE_ENV")"; else ai_usage_content="$(ai_usage_publisher_env_content)"; fi
  publisher_uid="$(id -u "$DOCKER_PUBLISHER_USER" 2>/dev/null || true)"
  [[ "$publisher_uid" =~ ^[0-9]+$ && "$publisher_uid" != "0" ]] || publisher_uid="1000"
  collector_new="$(collector_env_with_docker_bridge "$collector_content" "$publisher_uid")"
  validate_api_env_content "$api_content" 0
  validate_collector_env_content "$collector_new" 0
  validate_publisher_env_content "$publisher_content" 0
  validate_docker_publisher_env_content "$docker_publisher_content" 0
  validate_ai_usage_env_content "$ai_usage_content" 0

  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] validate Docker publisher account $DOCKER_PUBLISHER_USER, bridge group $DOCKER_BRIDGE_GROUP, and bridge directory $DOCKER_BRIDGE_DIR (0750)"
    info "[dry-run] write root-owned $DOCKER_PUBLISHER_ENV (fixed socket /var/run/docker.sock, root-equivalent risk accepted)"
    info "[dry-run] update $COLLECTOR_ENV with read-only Docker bridge configuration (MOTO_DOCKER_ENABLED=false)"
    info "[dry-run] re-render collector unit with Docker bridge read-only group/path"
    info "[dry-run] systemctl daemon-reload; systemctl enable --now moto-dev-center-docker-publisher.service; systemctl restart moto-dev-center-collector.service"
    return 0
  fi

  ensure_group "$DOCKER_BRIDGE_GROUP"
  ensure_user "$DOCKER_PUBLISHER_USER" "$DOCKER_BRIDGE_GROUP"
  publisher_uid="$(id -u "$DOCKER_PUBLISHER_USER" 2>/dev/null || echo 1000)"
  [[ "$publisher_uid" =~ ^[0-9]+$ && "$publisher_uid" != "0" ]] || fail "failed to resolve non-root Docker publisher UID"
  collector_new="$(collector_env_with_docker_bridge "$collector_content" "$publisher_uid")"
  validate_collector_env_content "$collector_new" 0

  run_or_print usermod -aG "$DOCKER_BRIDGE_GROUP" "$COLLECTOR_USER"
  if [[ ! -e "$DOCKER_BRIDGE_DIR" && ! -L "$DOCKER_BRIDGE_DIR" ]]; then
    TX_CREATED_DOCKER_BRIDGE_DIR=1
  fi
  run_or_print install -d -m 0750 -o "$DOCKER_PUBLISHER_USER" -g "$DOCKER_BRIDGE_GROUP" "$DOCKER_BRIDGE_DIR"
  write_root_env_file "$DOCKER_PUBLISHER_ENV" "$docker_publisher_content" "Docker publisher environment file"
  write_root_env_file "$COLLECTOR_ENV" "$collector_new" "collector environment file"
  install_units 0
  if [[ "$NO_START" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to apply Docker monitoring activation"
    systemctl daemon-reload
    systemctl enable --now moto-dev-center-docker-publisher.service
    systemctl restart moto-dev-center-collector.service
  fi
  info "Docker monitoring activated: isolated publisher/bridge enabled (Docker socket access remains root-equivalent)"
}

disable_docker_monitoring() {
  local collector_content collector_new
  [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] || fail "collector env is not installed: $COLLECTOR_ENV"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  collector_content="$(cat "$COLLECTOR_ENV")"
  collector_new="$(collector_env_without_docker_bridge "$collector_content")"
  validate_collector_env_content "$collector_new" 0
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] stop and disable moto-dev-center-docker-publisher.service"
    info "[dry-run] update $COLLECTOR_ENV to remove read-only Docker bridge configuration (MOTO_DOCKER_ENABLED=false)"
    info "[dry-run] re-render collector unit without Docker bridge group/path and restart collector"
    return 0
  fi
  write_root_env_file "$COLLECTOR_ENV" "$collector_new" "collector environment file"
  run_or_print usermod -rG "$DOCKER_BRIDGE_GROUP" "$COLLECTOR_USER" || true
  reinstall_collector_unit_only
  if [[ "$NO_START" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to apply Docker monitoring disablement"
    systemctl disable --now moto-dev-center-docker-publisher.service 2>/dev/null || true
    systemctl daemon-reload
    systemctl restart moto-dev-center-collector.service
  fi
  info "Docker monitoring disabled; publisher stopped/disabled and collector bridge removed"
}

deploy_proc_root() {
  if [[ -n "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
    printf '%s/proc' "$MOTO_DEPLOY_TEST_NONROOT_ROOT"
  else
    printf '/proc'
  fi
}

decode_systemd_escape() {
  local value="$1" index="$2" next char hex decoded
  next=$((index + 1))
  if (( next >= ${#value} )); then
    DECODE_RESULT='\'
    DECODE_NEXT_INDEX=$next
    return 0
  fi
  char="${value:next:1}"
  case "$char" in
    n) DECODE_RESULT=$'\n'; DECODE_NEXT_INDEX=$((next + 1)) ;;
    r) DECODE_RESULT=$'\r'; DECODE_NEXT_INDEX=$((next + 1)) ;;
    t) DECODE_RESULT=$'\t'; DECODE_NEXT_INDEX=$((next + 1)) ;;
    s) DECODE_RESULT=' '; DECODE_NEXT_INDEX=$((next + 1)) ;;
    x)
      hex="${value:next+1:2}"
      if [[ "$hex" =~ ^[0-9A-Fa-f]{2}$ ]]; then
        printf -v decoded '%b' "\\x${hex}"
        DECODE_RESULT="$decoded"
        DECODE_NEXT_INDEX=$((next + 3))
      else
        DECODE_RESULT='x'
        DECODE_NEXT_INDEX=$((next + 1))
      fi
      ;;
    *) DECODE_RESULT="$char"; DECODE_NEXT_INDEX=$((next + 1)) ;;
  esac
}

parse_systemd_environment_content() {
  local content="$1" line logical="" raw
  local -a logical_lines=()
  declare -gA SYS_ENV=()
  while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line%$'\r'}"
    logical+="$line"
    local trailing_slashes=0 len i
    len=${#logical}
    i=$len
    while (( i > 0 )) && [[ "${logical:i-1:1}" == '\' ]]; do
      trailing_slashes=$((trailing_slashes + 1))
      i=$((i - 1))
    done
    if (( trailing_slashes % 2 == 1 )); then
      logical="${logical%\\}"
    else
      logical_lines+=("$logical")
      logical=""
    fi
  done <<<"$content"
  if [[ -n "$logical" ]]; then
    logical_lines+=("$logical")
  fi
  for raw in "${logical_lines[@]}"; do
    local trimmed="${raw#"${raw%%[![:space:]]*}"}"
    [[ -z "$trimmed" || "$trimmed" == \#* || "$trimmed" == \;* ]] && continue
    [[ "$trimmed" == *=* ]] || fail "saved AI usage environment file contains an invalid assignment line"
    local key="${trimmed%%=*}"
    key="${key%"${key##*[![:space:]]}"}"
    [[ "$key" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || fail "saved AI usage environment file contains an invalid variable name"
    local value="${trimmed#*=}"
    local out="" quote="" ch pending_space=0 j=0 vlen
    vlen=${#value}
    while (( j < vlen )) && [[ "${value:j:1}" == [[:space:]] ]]; do
      j=$((j + 1))
    done
    while (( j < vlen )); do
      ch="${value:j:1}"
      if [[ -z "$quote" ]]; then
        case "$ch" in
          ' '|$'\t')
            pending_space=1
            j=$((j + 1))
            ;;
          '"')
            if (( pending_space == 1 )); then out+=' '; pending_space=0; fi
            quote="double"
            j=$((j + 1))
            ;;
          "'")
            if (( pending_space == 1 )); then out+=' '; pending_space=0; fi
            quote="single"
            j=$((j + 1))
            ;;
          '\')
            if (( pending_space == 1 )); then out+=' '; pending_space=0; fi
            decode_systemd_escape "$value" "$j"
            out+="$DECODE_RESULT"
            j=$DECODE_NEXT_INDEX
            ;;
          *)
            if (( pending_space == 1 )); then out+=' '; pending_space=0; fi
            out+="$ch"
            j=$((j + 1))
            ;;
        esac
      elif [[ "$quote" == "single" ]]; then
        if [[ "$ch" == "'" ]]; then
          quote=""
        else
          out+="$ch"
        fi
        j=$((j + 1))
      else
        case "$ch" in
          '"')
            quote=""
            j=$((j + 1))
            ;;
          '\')
            decode_systemd_escape "$value" "$j"
            out+="$DECODE_RESULT"
            j=$DECODE_NEXT_INDEX
            ;;
          *)
            out+="$ch"
            j=$((j + 1))
            ;;
        esac
      fi
    done
    [[ -z "$quote" ]] || fail "saved AI usage environment file contains an unterminated quote"
    SYS_ENV["$key"]="$out"
  done
}

resolve_service_main_pid() {
  local unit="$1" pid
  pid="$(systemctl show -p MainPID --value "$unit" 2>/dev/null || true)"
  pid="$(tr -d '[:space:]' <<<"$pid")"
  [[ "$pid" =~ ^[0-9]+$ && "$pid" -ne 0 ]] || return 1
  printf '%s' "$pid"
}

pid_matches_service() {
  local unit="$1" pid="$2" proc_root="$3" current
  current="$(resolve_service_main_pid "$unit" || true)"
  [[ "$current" == "$pid" ]] || return 1
  systemctl is-active --quiet "$unit" 2>/dev/null || return 1
  local cgroup_path="$proc_root/$pid/cgroup"
  if [[ -f "$cgroup_path" && ! -L "$cgroup_path" ]]; then
    grep -Fq "$unit" "$cgroup_path" 2>/dev/null || return 1
  elif [[ "$proc_root" == "/proc" ]]; then
    return 1
  fi
  return 0
}

read_process_environment() {
  local proc_root="$1" pid="$2" environ_path="$proc_root/$pid/environ" entry key value total=0
  declare -gA ACTUAL_ENV=()
  READ_ENV_STATUS=""
  READ_ENV_ENTRIES=0
  if [[ ! -f "$environ_path" || -L "$environ_path" ]]; then
    READ_ENV_STATUS="unreadable"
    return 0
  fi
  if ! { exec 9<"$environ_path"; } 2>/dev/null; then
    READ_ENV_STATUS="unreadable"
    return 0
  fi
  while IFS= read -r -d '' entry <&9 || [[ -n "$entry" ]]; do
    total=$((total + 1))
    if [[ "$entry" == *=* ]]; then
      key="${entry%%=*}"
      value="${entry#*=}"
      ACTUAL_ENV["$key"]="$value"
    fi
    entry=""
  done <&9
  exec 9<&-
  READ_ENV_ENTRIES=$total
  if (( total == 0 )); then
    READ_ENV_STATUS="empty"
  else
    READ_ENV_STATUS="ok"
  fi
}

verify_ai_usage_effective_config() {
  local active="$1" content="$2"
  local unit="moto-dev-center-ai-usage-publisher.service"
  local proc_root attempts interval attempt pid last_kind="" last_pid="" key
  local -a bad=()
  if [[ "$active" -eq 0 ]]; then
    if systemctl is-enabled --quiet "$unit" 2>/dev/null; then
      fail "AI usage publisher unit is still enabled after disabling all integrations"
    fi
    if systemctl is-active --quiet "$unit" 2>/dev/null; then
      fail "AI usage publisher unit is still active after disabling all integrations"
    fi
    return 0
  fi
  parse_systemd_environment_content "$content"
  declare -A expected_ai=()
  for key in "${!SYS_ENV[@]}"; do
    if [[ "$key" == MOTO_AI_USAGE_* ]]; then
      expected_ai["$key"]="${SYS_ENV[$key]}"
    fi
  done
  attempts="${MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS:-25}"
  interval="${MOTO_DEPLOY_RUNTIME_VERIFY_INTERVAL_SECS:-0.2}"
  if [[ ! "$attempts" =~ ^[0-9]+$ || "$attempts" -lt 1 || "$attempts" -gt 100 ]]; then attempts=25; fi
  if [[ ! "$interval" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then interval="0.2"; fi
  proc_root="$(deploy_proc_root)"
  for ((attempt = 1; attempt <= attempts; attempt++)); do
    bad=()
    pid=""
    if ! systemctl is-active --quiet "$unit" 2>/dev/null; then
      last_kind="inactive"
      last_pid=""
    elif ! pid="$(resolve_service_main_pid "$unit")"; then
      last_kind="unavailable"
      last_pid=""
    elif ! pid_matches_service "$unit" "$pid" "$proc_root"; then
      last_kind="association"
      last_pid="$pid"
    else
      read_process_environment "$proc_root" "$pid"
      if [[ "$READ_ENV_STATUS" == "unreadable" ]]; then
        last_kind="unreadable"
        last_pid="$pid"
      elif [[ "$READ_ENV_STATUS" == "empty" ]]; then
        last_kind="empty"
        last_pid="$pid"
      elif ! pid_matches_service "$unit" "$pid" "$proc_root"; then
        last_kind="association"
        last_pid="$pid"
      else
        declare -A compare_keys=()
        for key in "${!expected_ai[@]}"; do compare_keys["$key"]=1; done
        local actual_ai_count=0
        for key in "${!ACTUAL_ENV[@]}"; do
          if [[ "$key" == MOTO_AI_USAGE_* ]]; then
            compare_keys["$key"]=1
            actual_ai_count=$((actual_ai_count + 1))
          fi
        done
        for key in "${!compare_keys[@]}"; do
          if [[ ! -v "expected_ai[$key]" || ! -v "ACTUAL_ENV[$key]" ]]; then
            bad+=("$key")
          elif [[ "${expected_ai[$key]}" != "${ACTUAL_ENV[$key]}" ]]; then
            bad+=("$key")
          fi
        done
        if (( ${#bad[@]} == 0 )); then
          return 0
        fi
        mapfile -t bad < <(printf '%s\n' "${bad[@]}" | LC_ALL=C sort -u)
        last_kind="mismatch"
        last_pid="$pid"
        if (( actual_ai_count > 0 )); then
          break
        fi
      fi
    fi
    if (( attempt < attempts )); then
      sleep "$interval" 2>/dev/null || true
    fi
  done
  case "$last_kind" in
    unreadable)
      fail "AI usage publisher runtime environment is unreadable after activation (MainPID ${last_pid:-unknown})"
      ;;
    empty)
      fail "AI usage publisher runtime environment is empty after activation (MainPID ${last_pid:-unknown})"
      ;;
    inactive)
      fail "AI usage publisher unit is not active after configuration"
      ;;
    unavailable)
      fail "AI usage publisher MainPID is unavailable after configuration"
      ;;
    association)
      fail "AI usage publisher MainPID could not be confirmed as the active service process after configuration (MainPID ${last_pid:-unknown})"
      ;;
    mismatch)
      fail "saved and effective runtime AI usage configuration disagree for key(s): ${bad[*]-unknown}"
      ;;
    *)
      fail "AI usage publisher runtime configuration could not be confirmed after activation"
      ;;
  esac
}

configure_ai_usage() {
  if [[ "$ENABLE_DOCKER_MONITORING" -eq 1 || "$DISABLE_DOCKER_MONITORING" -eq 1 || "$ENABLE_DOCKER" -eq 1 ]] || [[ "$CONFIG_PROJECT_ROOTS_SET" -eq 1 || "$CONFIG_AGENT_SET" -eq 1 || "$CLEAR_PROJECTS" -eq 1 || "$CLEAR_AGENT" -eq 1 ]]; then
    fail "cannot combine AI usage configuration with Docker/project/agent bridge options"
  fi
  local enabled=0 disabled=0
  for value in "$ENABLE_AI_USAGE_OPENCODE" "$ENABLE_AI_USAGE_CHATGPT" "$ENABLE_AI_USAGE_LOCAL" "$DISABLE_AI_USAGE_OPENCODE" "$DISABLE_AI_USAGE_CHATGPT" "$DISABLE_AI_USAGE_LOCAL"; do
    [[ "$value" -eq 1 ]] && enabled=1
  done
  [[ "$ENABLE_AI_USAGE_OPENCODE" -eq 1 && "$DISABLE_AI_USAGE_OPENCODE" -eq 1 ]] && fail "cannot combine enable/disable for OpenCode AI usage"
  [[ "$ENABLE_AI_USAGE_CHATGPT" -eq 1 && "$DISABLE_AI_USAGE_CHATGPT" -eq 1 ]] && fail "cannot combine enable/disable for ChatGPT AI usage"
  [[ "$ENABLE_AI_USAGE_LOCAL" -eq 1 && "$DISABLE_AI_USAGE_LOCAL" -eq 1 ]] && fail "cannot combine enable/disable for local Pi usage"
  require_root
  validate_deploy_paths
  validate_service_config
  [[ -f "$AI_USAGE_ENV" && ! -L "$AI_USAGE_ENV" ]] || fail "AI usage publisher env is not installed: $AI_USAGE_ENV"
  [[ -f "$UNIT_AI_USAGE" && ! -L "$UNIT_AI_USAGE" ]] || fail "AI usage publisher unit is not installed: $UNIT_AI_USAGE"
  [[ -f "$COLLECTOR_ENV" && ! -L "$COLLECTOR_ENV" ]] || fail "collector env is not installed: $COLLECTOR_ENV"
  [[ -f "$UNIT_COLLECTOR" && ! -L "$UNIT_COLLECTOR" ]] || fail "collector unit is not installed: $UNIT_COLLECTOR"
  validate_env_path_existing "$AI_USAGE_ENV" "AI usage publisher environment file"
  validate_env_path_existing "$COLLECTOR_ENV" "collector environment file"
  local old_ai_content old_collector_content old_ai_unit old_collector_unit content
  old_ai_content="$(cat "$AI_USAGE_ENV")"
  old_collector_content="$(cat "$COLLECTOR_ENV")"
  old_ai_unit="$(cat "$UNIT_AI_USAGE")"
  old_collector_unit="$(cat "$UNIT_COLLECTOR")"
  content="$(migrate_ai_usage_publisher_env_content "$old_ai_content")"
  if [[ "$ENABLE_AI_USAGE_OPENCODE" -eq 1 ]]; then
    local cred
    if [[ -n "$CONFIG_AI_USAGE_CREDENTIAL" ]]; then
      cred="$CONFIG_AI_USAGE_CREDENTIAL"
    elif [[ -n "${MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE:-}" ]]; then
      cred="$MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE"
    else
      cred="$(env_value "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE)"
    fi
    [[ -n "$cred" ]] || cred="$AI_USAGE_OPENCODE_CREDENTIAL"
    [[ "$cred" == /* && "$cred" != /home* && "$cred" != /srv/pi* ]] || fail "OpenCode credential file must be absolute outside home and /srv/pi"
    if path_has_symlink_component "$cred"; then fail "OpenCode credential path must not contain symlinks: $cred"; fi
    [[ -f "$cred" && ! -L "$cred" ]] || fail "OpenCode credential file is missing or a symlink: $cred"
    local cred_mode cred_owner cred_group_name cred_source_dir
    cred_source_dir="$(dirname -- "$cred")"
    [[ -d "$cred_source_dir" && ! -L "$cred_source_dir" ]] || fail "OpenCode credential source directory is missing or a symlink: $cred_source_dir"
    [[ "$(stat -c '%a' "$cred_source_dir")" == "700" ]] || fail "OpenCode credential source directory must have mode 0700: $cred_source_dir"
    if [[ -z "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
      [[ "$(stat -c '%U:%G' "$cred_source_dir")" == "root:root" ]] || fail "OpenCode credential source directory must be owned root:root: $cred_source_dir"
    else
      [[ "$(stat -c '%U' "$cred_source_dir")" == "root" || "$(stat -c '%U' "$cred_source_dir")" == "$HUMAN_USER" ]] || fail "OpenCode credential source directory owner must be root or $HUMAN_USER: $cred_source_dir"
    fi
    cred_mode="$(stat -c '%a' "$cred")"
    cred_owner="$(stat -c '%U' "$cred")"
    [[ "$cred_mode" == "640" || "$cred_mode" == "400" ]] || fail "OpenCode credential file must have restricted mode 0640 or 0400: $cred"
    if [[ -z "${MOTO_DEPLOY_TEST_NONROOT_ROOT:-}" ]]; then
      [[ "$cred_owner" == "root" ]] || fail "OpenCode credential source file owner must be root: $cred"
    else
      [[ "$cred_owner" == "root" || "$cred_owner" == "$HUMAN_USER" ]] || fail "OpenCode credential file owner must be root or $HUMAN_USER: $cred"
    fi
    if [[ "$cred_mode" == "640" ]]; then
      cred_group_name="$(stat -c '%G' "$cred")"
      [[ "$cred_group_name" == "$AI_USAGE_CREDENTIAL_GROUP" ]] || fail "OpenCode credential file group must be $AI_USAGE_CREDENTIAL_GROUP: $cred"
    fi
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE "$AI_USAGE_OPENCODE_CREDENTIAL_ID")"
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE "$cred")"
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_ENABLED true)"
  elif [[ "$DISABLE_AI_USAGE_OPENCODE" -eq 1 ]]; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_OPENCODE_ENABLED false)"
  fi
  if [[ "$ENABLE_AI_USAGE_CHATGPT" -eq 1 ]]; then
    local codex_bin
    codex_bin="$(env_value "$content" MOTO_AI_USAGE_CODEX_BIN)"
    [[ "$codex_bin" == "$AI_USAGE_CODEX_BIN" ]] || fail "Codex binary path mismatch: $codex_bin"
    [[ "$codex_bin" == /* && "$codex_bin" != /srv/pi* ]] || fail "Codex binary path must be absolute outside /srv/pi"
    if path_has_symlink_component "$codex_bin"; then fail "Codex binary path must not contain symlinks: $codex_bin"; fi
    [[ -x "$codex_bin" && ! -L "$codex_bin" ]] || fail "Codex binary is missing or not executable: $codex_bin (manual prerequisite)"
    content="$(replace_env_key "$content" MOTO_AI_USAGE_CODEX_ENABLED true)"
  elif [[ "$DISABLE_AI_USAGE_CHATGPT" -eq 1 ]]; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_CODEX_ENABLED false)"
  fi
  if [[ "$ENABLE_AI_USAGE_LOCAL" -eq 1 ]]; then
    local local_dir local_group
    local_dir="$(env_value "$content" MOTO_AI_USAGE_LOCAL_DIR)"
    local_group="$(env_value "$content" MOTO_AI_USAGE_LOCAL_GROUP)"
    [[ "$local_dir" == "$AI_USAGE_LOCAL_DIR" ]] || fail "Local Pi input dir must be $AI_USAGE_LOCAL_DIR"
    validate_local_input_parent_traversal "$local_dir"
    if path_has_symlink_component "$local_dir"; then fail "Local Pi input dir must not contain symlinks: $local_dir"; fi
    [[ -d "$local_dir" && ! -L "$local_dir" ]] || fail "Local Pi input directory must be manually provisioned before enabling: $local_dir"
    [[ "$(stat -c '%a' "$local_dir")" == "750" ]] || fail "Local Pi input directory must have mode 0750: $local_dir"
    [[ "$(stat -c '%U' "$local_dir")" == "$HUMAN_USER" ]] || fail "Local Pi input directory must be owned by $HUMAN_USER: $local_dir"
    [[ "$(stat -c '%G' "$local_dir")" == "$local_group" ]] || fail "Local Pi input directory must belong to group $local_group: $local_dir"
    content="$(replace_env_key "$content" MOTO_AI_USAGE_LOCAL_ENABLED true)"
  elif [[ "$DISABLE_AI_USAGE_LOCAL" -eq 1 ]]; then
    content="$(replace_env_key "$content" MOTO_AI_USAGE_LOCAL_ENABLED false)"
  fi
  local active=0
  if ai_usage_env_enabled "$content"; then active=1; fi
  validate_ai_usage_env_content "$content" "$active"
  local ai_publisher_uid collector_content
  ai_publisher_uid="$(id -u "$AI_USAGE_PUBLISHER_USER" 2>/dev/null || id -u "$HUMAN_USER" 2>/dev/null || echo 1000)"
  collector_content="$(migrate_collector_env_content "$old_collector_content")"
  if [[ "$active" -eq 1 ]]; then
    collector_content="$(collector_env_with_ai_usage_bridge "$collector_content" "$ai_publisher_uid")"
  else
    collector_content="$(collector_env_without_ai_usage_bridge "$collector_content")"
  fi
  validate_collector_env_content "$collector_content" 0
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] update $AI_USAGE_ENV (AI usage provider/local opt-in; active=$active)"
    info "[dry-run] update $COLLECTOR_ENV (AI usage bridge read-only access active=$active)"
    info "[dry-run] re-render AI usage publisher and collector units; apply effective runtime config"
    return 0
  fi

  local ai_env_changed=0 collector_env_changed=0
  [[ "$old_ai_content" != "$content" ]] && ai_env_changed=1
  [[ "$old_collector_content" != "$collector_content" ]] && collector_env_changed=1
  local metadata_dir_missing=0
  [[ "$active" -eq 1 && ! -d "$AI_USAGE_METADATA_DIR" ]] && metadata_dir_missing=1
  local tmp_dir ai_tmp collector_tmp
  tmp_dir="$(mktemp -d)"
  ai_tmp="$tmp_dir/moto-dev-center-ai-usage-publisher.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  local ai_unit_changed=0 collector_unit_changed=0
  if [[ "$ai_env_changed" -eq 0 && "$collector_env_changed" -eq 0 ]]; then
    render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-ai-usage-publisher.service" "$ai_tmp"
    render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
    cmp -s "$ai_tmp" "$UNIT_AI_USAGE" || ai_unit_changed=1
    cmp -s "$collector_tmp" "$UNIT_COLLECTOR" || collector_unit_changed=1
  else
    # Environment changes require effective runtime update; unit diffs are recomputed after writes.
    ai_unit_changed=1
    if [[ "$collector_env_changed" -eq 1 ]]; then collector_unit_changed=1; fi
  fi

  local publisher_state_change=0
  if [[ "$NO_START" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to apply AI usage configuration"
    if [[ "$active" -eq 1 ]]; then
      if ! systemctl is-enabled --quiet moto-dev-center-ai-usage-publisher.service || ! systemctl is-active --quiet moto-dev-center-ai-usage-publisher.service; then
        publisher_state_change=1
      fi
    else
      if systemctl is-enabled --quiet moto-dev-center-ai-usage-publisher.service 2>/dev/null || systemctl is-active --quiet moto-dev-center-ai-usage-publisher.service 2>/dev/null; then
        publisher_state_change=1
      fi
    fi
  fi

  if [[ "$ai_env_changed" -eq 0 && "$collector_env_changed" -eq 0 && "$ai_unit_changed" -eq 0 && "$collector_unit_changed" -eq 0 && "$metadata_dir_missing" -eq 0 && "$publisher_state_change" -eq 0 ]]; then
    rm -rf -- "$tmp_dir"
    info "AI usage configuration unchanged; active=$active; no service restart required"
    return 0
  fi

  begin_install_tx
  TX_ROLLBACK_SCOPE="ai_configure"
  if [[ "$NO_START" -ne 1 ]]; then
    capture_service_state_for_upgrade
    TX_SERVICE_STATE_MODIFIED=1
  fi
  if [[ "$metadata_dir_missing" -eq 1 ]]; then
    TX_CREATED_AI_USAGE_METADATA_DIR=1
    install -d -m 0750 -o "$AI_USAGE_PUBLISHER_USER" -g "$AI_USAGE_GROUP" "$AI_USAGE_METADATA_DIR"
  fi
  if [[ "$ai_env_changed" -eq 1 ]]; then
    TX_MODIFIED_ENV_AI_USAGE=1
    write_root_env_file "$AI_USAGE_ENV" "$content" "AI usage publisher environment file"
  fi
  if [[ "$collector_env_changed" -eq 1 ]]; then
    TX_MODIFIED_ENV_COLLECTOR=1
    write_root_env_file "$COLLECTOR_ENV" "$collector_content" "collector environment file"
  fi
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-ai-usage-publisher.service" "$ai_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  ai_unit_changed=0
  collector_unit_changed=0
  cmp -s "$ai_tmp" "$UNIT_AI_USAGE" || ai_unit_changed=1
  cmp -s "$collector_tmp" "$UNIT_COLLECTOR" || collector_unit_changed=1
  if [[ "$ai_unit_changed" -eq 1 ]]; then
    TX_MODIFIED_UNIT_AI_USAGE=1
    install -m 0644 -o 0 -g 0 "$ai_tmp" "$UNIT_AI_USAGE"
  fi
  if [[ "$collector_unit_changed" -eq 1 ]]; then
    TX_MODIFIED_UNIT_COLLECTOR=1
    install -m 0644 -o 0 -g 0 "$collector_tmp" "$UNIT_COLLECTOR"
  fi

  if [[ "$NO_START" -ne 1 ]]; then
    systemctl daemon-reload
    if [[ "$active" -eq 1 ]]; then
      if ! systemctl is-enabled --quiet moto-dev-center-ai-usage-publisher.service; then
        mark_service_modified ai_usage
        systemctl enable moto-dev-center-ai-usage-publisher.service
      fi
      if [[ "$ai_env_changed" -eq 1 || "$ai_unit_changed" -eq 1 ]]; then
        mark_service_modified ai_usage
        systemctl restart moto-dev-center-ai-usage-publisher.service
      elif ! systemctl is-active --quiet moto-dev-center-ai-usage-publisher.service; then
        mark_service_modified ai_usage
        systemctl start moto-dev-center-ai-usage-publisher.service
      fi
    else
      if systemctl is-enabled --quiet moto-dev-center-ai-usage-publisher.service 2>/dev/null || systemctl is-active --quiet moto-dev-center-ai-usage-publisher.service 2>/dev/null; then
        mark_service_modified ai_usage
        systemctl disable --now moto-dev-center-ai-usage-publisher.service
      fi
    fi
    if [[ "$collector_env_changed" -eq 1 || "$collector_unit_changed" -eq 1 ]]; then
      mark_service_modified collector
      systemctl restart moto-dev-center-collector.service
    fi
    verify_ai_usage_effective_config "$active" "$content"
  fi
  mark_install_tx_success
  rm -rf -- "$tmp_dir"
  info "AI usage configuration updated: active=$active (opencode=$(env_value "$content" MOTO_AI_USAGE_OPENCODE_ENABLED), chatgpt=$(env_value "$content" MOTO_AI_USAGE_CODEX_ENABLED), local=$(env_value "$content" MOTO_AI_USAGE_LOCAL_ENABLED)); effective runtime verified; state/credentials preserved"
}

reinstall_ai_usage_units() {
  local tmp_dir ai_tmp collector_tmp
  tmp_dir="$(mktemp -d)"
  ai_tmp="$tmp_dir/moto-dev-center-ai-usage-publisher.service"
  collector_tmp="$tmp_dir/moto-dev-center-collector.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-ai-usage-publisher.service" "$ai_tmp"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-collector.service" "$collector_tmp"
  if [[ "$DRY_RUN" -eq 1 ]]; then
    info "[dry-run] re-render $UNIT_AI_USAGE and $UNIT_COLLECTOR"
  else
    install -m 0644 -o 0 -g 0 "$ai_tmp" "$UNIT_AI_USAGE"
    install -m 0644 -o 0 -g 0 "$collector_tmp" "$UNIT_COLLECTOR"
  fi
  rm -rf -- "$tmp_dir"
}

begin_tasks_configure_tx() {
  TASKS_CONFIGURE_TX_ACTIVE=1
  TASKS_CONFIGURE_TX_CREATED_DIR=0
  TASKS_TX_ENV_MODIFIED=0
  TASKS_TX_UNIT_MODIFIED=0
  TASKS_TX_SERVICE_MODIFIED=0
  TASKS_CONFIGURE_TX_PREV_API_ENABLED=0
  TASKS_CONFIGURE_TX_PREV_API_ACTIVE=0
  if service_is_enabled moto-dev-center-api.service; then TASKS_CONFIGURE_TX_PREV_API_ENABLED=1; fi
  if service_is_active moto-dev-center-api.service; then TASKS_CONFIGURE_TX_PREV_API_ACTIVE=1; fi
  TASKS_CONFIGURE_TX_BACKUP_DIR="$(mktemp -d)"
  if [[ -f "$API_ENV" && ! -L "$API_ENV" ]]; then
    cp -a "$API_ENV" "$TASKS_CONFIGURE_TX_BACKUP_DIR/api.env"
  fi
  if [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]]; then
    cp -a "$UNIT_API" "$TASKS_CONFIGURE_TX_BACKUP_DIR/moto-dev-center-api.service"
  fi
}

mark_tasks_configure_tx_success() {
  TASKS_CONFIGURE_TX_ACTIVE=0
  TASKS_CONFIGURE_TX_CREATED_DIR=0
  TASKS_TX_ENV_MODIFIED=0
  TASKS_TX_UNIT_MODIFIED=0
  TASKS_TX_SERVICE_MODIFIED=0
  if [[ -n "${TASKS_CONFIGURE_TX_BACKUP_DIR:-}" && -d "$TASKS_CONFIGURE_TX_BACKUP_DIR" ]]; then
    rm -rf -- "$TASKS_CONFIGURE_TX_BACKUP_DIR"
  fi
  TASKS_CONFIGURE_TX_BACKUP_DIR=""
}

rollback_tasks_configure() {
  if [[ "${TASKS_CONFIGURE_TX_ACTIVE:-0}" -ne 1 ]]; then
    return 0
  fi
  if [[ "$TASKS_TX_ENV_MODIFIED" -eq 1 && -f "$TASKS_CONFIGURE_TX_BACKUP_DIR/api.env" ]]; then
    install -m 0644 -o 0 -g 0 "$TASKS_CONFIGURE_TX_BACKUP_DIR/api.env" "$API_ENV" >/dev/null 2>&1 || true
  fi
  if [[ "$TASKS_TX_UNIT_MODIFIED" -eq 1 && -f "$TASKS_CONFIGURE_TX_BACKUP_DIR/moto-dev-center-api.service" ]]; then
    install -m 0644 -o 0 -g 0 "$TASKS_CONFIGURE_TX_BACKUP_DIR/moto-dev-center-api.service" "$UNIT_API" >/dev/null 2>&1 || true
  fi
  if [[ "${TASKS_CONFIGURE_TX_CREATED_DIR:-0}" -eq 1 ]]; then
    rmdir "$TASKS_STATE_DIR" >/dev/null 2>&1 || true
  fi
  if [[ "$TASKS_TX_SERVICE_MODIFIED" -eq 1 ]] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload >/dev/null 2>&1 || true
    if [[ "$TASKS_CONFIGURE_TX_PREV_API_ENABLED" -eq 0 ]]; then
      systemctl disable moto-dev-center-api.service >/dev/null 2>&1 || true
    fi
    if [[ "$TASKS_CONFIGURE_TX_PREV_API_ACTIVE" -eq 1 ]]; then
      systemctl restart moto-dev-center-api.service >/dev/null 2>&1 || true
    else
      systemctl stop moto-dev-center-api.service >/dev/null 2>&1 || true
    fi
  fi
  TASKS_CONFIGURE_TX_ACTIVE=0
  if [[ -n "${TASKS_CONFIGURE_TX_BACKUP_DIR:-}" && -d "$TASKS_CONFIGURE_TX_BACKUP_DIR" ]]; then
    rm -rf -- "$TASKS_CONFIGURE_TX_BACKUP_DIR"
  fi
  TASKS_CONFIGURE_TX_BACKUP_DIR=""
  echo "ERROR: task configuration failed; rolled back API environment/unit/service changes and preserved task data" >&2
}

configure_tasks() {
  if [[ "$ENABLE_TASKS" -eq 1 && "$DISABLE_TASKS" -eq 1 ]]; then
    fail "cannot combine --enable-tasks and --disable-tasks"
  fi
  if [[ "$ENABLE_TASKS" -eq 0 && "$DISABLE_TASKS" -eq 0 ]]; then
    fail "task configuration requires --enable-tasks or --disable-tasks"
  fi
  if [[ "$ENABLE_TASKS" -eq 0 && ( "$CONFIG_TASKS_TRUSTED_ORIGIN_SET" -eq 1 || "$ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST" -eq 1 ) ]]; then
    fail "task trusted origin/trust acceptance options require --enable-tasks"
  fi
  if [[ "$ENABLE_TASKS" -eq 1 ]]; then
    [[ "$CONFIG_TASKS_TRUSTED_ORIGIN_SET" -eq 1 && -n "$CONFIG_TASKS_TRUSTED_ORIGIN" ]] || fail "--enable-tasks requires --tasks-trusted-origin https://<canonical-host>"
    [[ "$ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST" -eq 1 ]] || fail "--enable-tasks requires explicit --accept-single-operator-tailnet-trust confirmation of a restrictive Tailnet policy and localized single-operator trust assumptions"
    validate_production_task_origin "$CONFIG_TASKS_TRUSTED_ORIGIN" || fail "task trusted origin must be one canonical HTTPS origin without path, query, fragment, userinfo, wildcard, or list values"
  fi
  require_root
  validate_deploy_paths
  validate_service_config
  [[ -f "$API_ENV" && ! -L "$API_ENV" ]] || fail "API env is not installed: $API_ENV"
  [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]] || fail "API unit is not installed: $UNIT_API"
  validate_env_path_existing "$API_ENV" "API environment file"
  local old_api_content new_api_content target_enabled=false
  old_api_content="$(cat "$API_ENV")"
  if [[ "$ENABLE_TASKS" -eq 1 ]]; then
    target_enabled=true
    new_api_content="$(replace_env_key "$old_api_content" MOTO_TASKS_ENABLED true)"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_TASKS_STATE_DIR "$TASKS_STATE_DIR")"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_TASKS_TRUSTED_ORIGIN "$CONFIG_TASKS_TRUSTED_ORIGIN")"
    if [[ -e "$TASKS_STATE_DIR" || -L "$TASKS_STATE_DIR" ]]; then
      validate_task_state_directory_existing "$TASKS_STATE_DIR"
    fi
  else
    new_api_content="$(replace_env_key "$old_api_content" MOTO_TASKS_ENABLED false)"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_TASKS_STATE_DIR "")"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_TASKS_TRUSTED_ORIGIN "")"
  fi
  validate_api_env_content "$new_api_content" 0

  local tmp_dir api_preview
  tmp_dir="$(mktemp -d)"
  api_preview="$tmp_dir/moto-dev-center-api.service"
  API_TASKS_ENABLED_RENDER_OVERRIDE="$target_enabled" render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_preview"
  API_TASKS_ENABLED_RENDER_OVERRIDE=""
  if [[ "$target_enabled" == "true" ]]; then
    grep -qx 'StateDirectory=moto-dev-center-tasks' "$api_preview" || { rm -rf -- "$tmp_dir"; fail "rendered enabled API unit missing task StateDirectory"; }
    grep -qx 'StateDirectoryMode=0700' "$api_preview" || { rm -rf -- "$tmp_dir"; fail "rendered enabled API unit missing task StateDirectoryMode"; }
  else
    if grep -q '^StateDirectory=' "$api_preview" || grep -q '^StateDirectoryMode=' "$api_preview"; then
      rm -rf -- "$tmp_dir"
      fail "rendered disabled API unit must not contain task state-directory directives"
    fi
  fi
  if command -v systemd-analyze >/dev/null 2>&1; then
    if ! systemd-analyze verify "$api_preview"; then
      rm -rf -- "$tmp_dir"
      fail "rendered API unit verification failed before task configuration changes"
    fi
  fi
  rm -rf -- "$tmp_dir"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    if [[ "$ENABLE_TASKS" -eq 1 ]]; then
      info "[dry-run] provision/validate API-owned 0700 task state directory $TASKS_STATE_DIR"
      info "[dry-run] write only managed API task keys (enabled=true, canonical HTTPS origin configured) to $API_ENV"
      info "[dry-run] render API state-directory directive and restart only moto-dev-center-api.service when changed"
      info "[dry-run] activation requires confirmed restrictive Tailnet policy and localized single-operator trust; CSRF protection is not authentication"
    else
      info "[dry-run] clear task enablement/origin/state path in $API_ENV, remove API task state-directory directive, restart only moto-dev-center-api.service when changed, preserve task data"
    fi
    return 0
  fi

  begin_tasks_configure_tx
  if [[ "$ENABLE_TASKS" -eq 1 && ! -e "$TASKS_STATE_DIR" && ! -L "$TASKS_STATE_DIR" ]]; then
    TASKS_CONFIGURE_TX_CREATED_DIR=1
    install -d -m 0700 -o "$API_USER" -g "$API_USER" "$TASKS_STATE_DIR"
  fi
  if [[ "$old_api_content" != "$new_api_content" ]]; then
    write_root_env_file "$API_ENV" "$new_api_content" "API environment file"
    TASKS_TX_ENV_MODIFIED=1
  fi
  tmp_dir="$(mktemp -d)"
  api_preview="$tmp_dir/moto-dev-center-api.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_preview"
  if ! cmp -s "$api_preview" "$UNIT_API"; then
    install -m 0644 -o 0 -g 0 "$api_preview" "$UNIT_API"
    TASKS_TX_UNIT_MODIFIED=1
  fi
  rm -rf -- "$tmp_dir"
  if [[ "$NO_START" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to apply task configuration"
    TASKS_TX_SERVICE_MODIFIED=1
    systemctl daemon-reload
    systemctl restart moto-dev-center-api.service
  fi
  mark_tasks_configure_tx_success
  if [[ "$ENABLE_TASKS" -eq 1 ]]; then
    info "Task management enabled for explicit single-operator deployment: canonical origin configured, API state directory isolated at owner-only 0700, CSRF protection is not authentication, and tailnet/single-operator trust assumptions must be confirmed"
  else
    info "Task management disabled: API task configuration/write access removed, task data and state directory preserved"
  fi
}

begin_jobs_configure_tx() {
  JOBS_CONFIGURE_TX_ACTIVE=1
  JOBS_CONFIGURE_TX_CREATED_DIR=0
  JOBS_TX_ENV_MODIFIED=0
  JOBS_TX_UNIT_MODIFIED=0
  JOBS_TX_SERVICE_MODIFIED=0
  JOBS_CONFIGURE_TX_PREV_API_ENABLED=0
  JOBS_CONFIGURE_TX_PREV_API_ACTIVE=0
  if service_is_enabled moto-dev-center-api.service; then JOBS_CONFIGURE_TX_PREV_API_ENABLED=1; fi
  if service_is_active moto-dev-center-api.service; then JOBS_CONFIGURE_TX_PREV_API_ACTIVE=1; fi
  JOBS_CONFIGURE_TX_BACKUP_DIR="$(mktemp -d)"
  if [[ -f "$API_ENV" && ! -L "$API_ENV" ]]; then
    cp -a "$API_ENV" "$JOBS_CONFIGURE_TX_BACKUP_DIR/api.env"
  fi
  if [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]]; then
    cp -a "$UNIT_API" "$JOBS_CONFIGURE_TX_BACKUP_DIR/moto-dev-center-api.service"
  fi
}

mark_jobs_configure_tx_success() {
  JOBS_CONFIGURE_TX_ACTIVE=0
  JOBS_CONFIGURE_TX_CREATED_DIR=0
  JOBS_TX_ENV_MODIFIED=0
  JOBS_TX_UNIT_MODIFIED=0
  JOBS_TX_SERVICE_MODIFIED=0
  if [[ -n "${JOBS_CONFIGURE_TX_BACKUP_DIR:-}" && -d "$JOBS_CONFIGURE_TX_BACKUP_DIR" ]]; then
    rm -rf -- "$JOBS_CONFIGURE_TX_BACKUP_DIR"
  fi
  JOBS_CONFIGURE_TX_BACKUP_DIR=""
}

rollback_jobs_configure() {
  if [[ "${JOBS_CONFIGURE_TX_ACTIVE:-0}" -ne 1 ]]; then
    return 0
  fi
  if [[ "$JOBS_TX_ENV_MODIFIED" -eq 1 && -f "$JOBS_CONFIGURE_TX_BACKUP_DIR/api.env" ]]; then
    install -m 0644 -o 0 -g 0 "$JOBS_CONFIGURE_TX_BACKUP_DIR/api.env" "$API_ENV" >/dev/null 2>&1 || true
  fi
  if [[ "$JOBS_TX_UNIT_MODIFIED" -eq 1 && -f "$JOBS_CONFIGURE_TX_BACKUP_DIR/moto-dev-center-api.service" ]]; then
    install -m 0644 -o 0 -g 0 "$JOBS_CONFIGURE_TX_BACKUP_DIR/moto-dev-center-api.service" "$UNIT_API" >/dev/null 2>&1 || true
  fi
  if [[ "${JOBS_CONFIGURE_TX_CREATED_DIR:-0}" -eq 1 ]]; then
    rmdir "$JOBS_STATE_DIR" >/dev/null 2>&1 || true
  fi
  if [[ "$JOBS_TX_SERVICE_MODIFIED" -eq 1 ]] && command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload >/dev/null 2>&1 || true
    if [[ "$JOBS_CONFIGURE_TX_PREV_API_ENABLED" -eq 0 ]]; then
      systemctl disable moto-dev-center-api.service >/dev/null 2>&1 || true
    fi
    if [[ "$JOBS_CONFIGURE_TX_PREV_API_ACTIVE" -eq 1 ]]; then
      systemctl restart moto-dev-center-api.service >/dev/null 2>&1 || true
    else
      systemctl stop moto-dev-center-api.service >/dev/null 2>&1 || true
    fi
  fi
  JOBS_CONFIGURE_TX_ACTIVE=0
  if [[ -n "${JOBS_CONFIGURE_TX_BACKUP_DIR:-}" && -d "$JOBS_CONFIGURE_TX_BACKUP_DIR" ]]; then
    rm -rf -- "$JOBS_CONFIGURE_TX_BACKUP_DIR"
  fi
  JOBS_CONFIGURE_TX_BACKUP_DIR=""
  echo "ERROR: job configuration failed; rolled back API environment/unit/service changes and preserved job data" >&2
}

verify_jobs_activation_health() {
  local api_content="$1" enabled="$2"
  local attempts interval timeout start_epoch now host port url health session status
  attempts="${MOTO_DEPLOY_JOBS_HEALTH_ATTEMPTS:-5}"
  interval="${MOTO_DEPLOY_JOBS_HEALTH_INTERVAL_SECS:-1}"
  timeout="${MOTO_DEPLOY_JOBS_HEALTH_TIMEOUT_SECS:-15}"
  [[ "$attempts" =~ ^[0-9]+$ && "$attempts" -ge 1 && "$attempts" -le 60 ]] || fail "MOTO_DEPLOY_JOBS_HEALTH_ATTEMPTS must be between 1 and 60"
  [[ "$interval" =~ ^[0-9]+$ && "$interval" -le 10 ]] || fail "MOTO_DEPLOY_JOBS_HEALTH_INTERVAL_SECS must be between 0 and 10"
  [[ "$timeout" =~ ^[0-9]+$ && "$timeout" -ge 1 && "$timeout" -le 120 ]] || fail "MOTO_DEPLOY_JOBS_HEALTH_TIMEOUT_SECS must be between 1 and 120"
  command -v systemctl >/dev/null 2>&1 || fail "systemctl is required for job activation verification"
  command -v curl >/dev/null 2>&1 || fail "curl is required for job activation verification"
  host="$(env_value "$api_content" MOTO_DEV_CENTER_HOST)"
  port="$(env_value "$api_content" MOTO_DEV_CENTER_PORT)"
  if [[ "$host" == "::1" ]]; then url="http://[::1]:${port}"; else url="http://127.0.0.1:${port}"; fi
  start_epoch="$(date +%s)"
  for (( attempt=1; attempt<=attempts; attempt++ )); do
    now="$(date +%s)"
    (( now - start_epoch <= timeout )) || break
    if service_is_active moto-dev-center-api.service; then
      health="$(curl -fsS --max-time 3 "${url}/api/health" 2>/dev/null || true)"
      if grep -q '"status":"ok"' <<<"$health"; then
        status="$(curl -sS -o /dev/null -w '%{http_code}' --max-time 3 "${url}/api/jobs" 2>/dev/null || true)"
        if [[ "$enabled" == "true" ]]; then
          session="$(curl -fsS --max-time 3 "${url}/api/auth/session" 2>/dev/null || true)"
          if [[ "$status" == "401" ]] && grep -q '"authenticated":false' <<<"$session"; then
            return 0
          fi
        elif [[ "$status" == "503" ]]; then
          return 0
        fi
      fi
    fi
    (( attempt < attempts )) && sleep "$interval"
  done
  return 1
}

configure_jobs() {
  local jobs_action=""
  if [[ "$ENABLE_JOBS" -eq 1 ]]; then jobs_action="enable"; fi
  if [[ "$DISABLE_JOBS" -eq 1 ]]; then
    [[ -z "$jobs_action" ]] || fail "cannot combine --enable-jobs and --disable-jobs"
    jobs_action="disable"
  fi
  if [[ "$ROTATE_JOBS_CREDENTIAL" -eq 1 ]]; then
    [[ -z "$jobs_action" ]] || fail "cannot combine --rotate-jobs-credential with --enable-jobs or --disable-jobs"
    jobs_action="rotate"
  fi
  [[ -n "$jobs_action" ]] || fail "job configuration requires --enable-jobs, --disable-jobs, or --rotate-jobs-credential"
  if [[ "$ENABLE_TASKS" -eq 1 || "$DISABLE_TASKS" -eq 1 || "$CONFIG_TASKS_TRUSTED_ORIGIN_SET" -eq 1 || "$ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST" -eq 1 && "$ENABLE_JOBS" -eq 0 ]] || \
     [[ "$ENABLE_AI_USAGE_OPENCODE" -eq 1 || "$DISABLE_AI_USAGE_OPENCODE" -eq 1 || "$ENABLE_AI_USAGE_CHATGPT" -eq 1 || "$DISABLE_AI_USAGE_CHATGPT" -eq 1 || "$ENABLE_AI_USAGE_LOCAL" -eq 1 || "$DISABLE_AI_USAGE_LOCAL" -eq 1 || -n "$CONFIG_AI_USAGE_CREDENTIAL" || "$ENABLE_DOCKER_MONITORING" -eq 1 || "$DISABLE_DOCKER_MONITORING" -eq 1 || "$CONFIG_PROJECT_ROOTS_SET" -eq 1 || "$CONFIG_AGENT_SET" -eq 1 || "$CLEAR_PROJECTS" -eq 1 || "$CLEAR_AGENT" -eq 1 ]]; then
    fail "cannot combine job configuration with task, AI usage, Docker, project, or agent bridge options"
  fi
  if [[ "$jobs_action" == "enable" ]]; then
    [[ "$CONFIG_JOBS_TRUSTED_ORIGIN_SET" -eq 1 && -n "$CONFIG_JOBS_TRUSTED_ORIGIN" ]] || fail "--enable-jobs requires --jobs-trusted-origin https://<canonical-host>"
    [[ "$CONFIG_JOBS_WORKTREE_ROOT_SET" -eq 1 && -n "$CONFIG_JOBS_WORKTREE_ROOT" ]] || fail "--enable-jobs requires --jobs-worktree-root <canonical-dir>"
    [[ "$CONFIG_JOBS_CREDENTIAL_FILE_SET" -eq 1 && -n "$CONFIG_JOBS_CREDENTIAL_FILE" ]] || fail "--enable-jobs requires --jobs-credential-file <root-owned 0600 PHC file>"
    [[ "$ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST" -eq 1 ]] || fail "--enable-jobs requires explicit --accept-single-operator-tailnet-trust confirmation of a restrictive Tailnet policy and localized single-operator trust assumptions"
    validate_production_task_origin "$CONFIG_JOBS_TRUSTED_ORIGIN" || fail "job trusted origin must be one canonical HTTPS origin without path, query, fragment, userinfo, wildcard, or list values"
    validate_jobs_worktree_root "$CONFIG_JOBS_WORKTREE_ROOT" || fail "job worktree root must be a canonical absolute directory without symlinks"
    validate_jobs_credential_file "$CONFIG_JOBS_CREDENTIAL_FILE"
  elif [[ "$jobs_action" == "rotate" ]]; then
    [[ "$CONFIG_JOBS_CREDENTIAL_FILE_SET" -eq 1 && -n "$CONFIG_JOBS_CREDENTIAL_FILE" ]] || fail "--rotate-jobs-credential requires --jobs-credential-file"
    [[ "$CONFIG_JOBS_TRUSTED_ORIGIN_SET" -eq 0 && "$CONFIG_JOBS_WORKTREE_ROOT_SET" -eq 0 ]] || fail "job credential rotation rejects activation options"
    validate_jobs_credential_file "$CONFIG_JOBS_CREDENTIAL_FILE"
  else
    [[ "$CONFIG_JOBS_TRUSTED_ORIGIN_SET" -eq 0 && "$CONFIG_JOBS_WORKTREE_ROOT_SET" -eq 0 && "$CONFIG_JOBS_CREDENTIAL_FILE_SET" -eq 0 ]] || fail "job disablement rejects activation options"
  fi
  require_root
  validate_deploy_paths
  validate_service_config
  [[ -f "$API_ENV" && ! -L "$API_ENV" ]] || fail "API env is not installed: $API_ENV"
  [[ -f "$UNIT_API" && ! -L "$UNIT_API" ]] || fail "API unit is not installed: $UNIT_API"
  validate_env_path_existing "$API_ENV" "API environment file"
  local old_api_content new_api_content target_enabled=false
  old_api_content="$(cat "$API_ENV")"
  if [[ "$jobs_action" == "enable" ]]; then
    target_enabled=true
    new_api_content="$(replace_env_key "$old_api_content" MOTO_JOBS_ENABLED true)"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_JOBS_STATE_DIR "$JOBS_STATE_DIR")"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_JOBS_TRUSTED_ORIGIN "$CONFIG_JOBS_TRUSTED_ORIGIN")"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_JOBS_WORKTREE_ROOT "$CONFIG_JOBS_WORKTREE_ROOT")"
    local managed_key managed_value
    for managed_pair in "MOTO_JOBS_IDLE_TTL_SECS:900" "MOTO_JOBS_ABS_TTL_SECS:28800" "MOTO_JOBS_APPROVAL_TTL_SECS:600" "MOTO_JOBS_INTAKE_TTL_SECS:1800" "MOTO_JOBS_MAX_FAILED_LOGINS:5" "MOTO_JOBS_LOCKOUT_SECS:300" "MOTO_JOBS_ARGON2_MAX_CONCURRENCY:2" "MOTO_JOBS_ARGON2_MAX_MEMORY_KIB:65536" "MOTO_JOBS_ARGON2_TIMEOUT_MS:2000"; do
      managed_key="${managed_pair%%:*}"; managed_value="${managed_pair##*:}"
      if ! grep -q "^${managed_key}=" <<<"$new_api_content"; then
        new_api_content="$(replace_env_key "$new_api_content" "$managed_key" "$managed_value")"
      fi
    done
    new_api_content="$(replace_jobs_credential_key "$new_api_content" "$CONFIG_JOBS_CREDENTIAL_FILE")"
  elif [[ "$jobs_action" == "rotate" ]]; then
    api_jobs_enabled_from_content "$old_api_content" || fail "job credential rotation requires explicitly enabled job management"
    new_api_content="$(replace_jobs_credential_key "$old_api_content" "$CONFIG_JOBS_CREDENTIAL_FILE")"
    target_enabled=true
  else
    new_api_content="$(awk '!/^MOTO_JOBS_/ { print }' <<<"$old_api_content")"
    new_api_content="$(replace_env_key "$new_api_content" MOTO_JOBS_ENABLED false)"
  fi
  validate_jobs_api_env_content "$new_api_content" 0
  validate_api_env_content "$new_api_content" 0
  local current_release_dir=""
  if [[ -L "$DEPLOY_ROOT/current" ]]; then
    current_release_dir="$(readlink -- "$DEPLOY_ROOT/current")"
    [[ "$current_release_dir" == releases/* && "$current_release_dir" != *..* ]] || fail "current release symlink must point inside releases/"
    current_release_dir="$DEPLOY_ROOT/$current_release_dir"
    local current_has_ai=0
    [[ -x "$current_release_dir/bin/moto-ai-usage-publisher" ]] && current_has_ai=1
    validate_release_schema_compatibility "$current_release_dir" "$current_has_ai"
  fi
  local tmp_dir api_preview
  tmp_dir="$(mktemp -d)"
  api_preview="$tmp_dir/moto-dev-center-api.service"
  API_JOBS_ENABLED_RENDER_OVERRIDE="$target_enabled" render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_preview"
  API_JOBS_ENABLED_RENDER_OVERRIDE=""
  if [[ "$target_enabled" == "true" ]]; then
    grep -qx 'StateDirectory=moto-dev-center-jobs' "$api_preview" || { rm -rf -- "$tmp_dir"; fail "rendered enabled API unit missing job StateDirectory"; }
    grep -qx 'StateDirectoryMode=0700' "$api_preview" || { rm -rf -- "$tmp_dir"; fail "rendered enabled API unit missing job StateDirectoryMode"; }
    if [[ "$jobs_action" == "enable" && ! -e "$JOBS_STATE_DIR" && ! -L "$JOBS_STATE_DIR" ]]; then
      :
    else
      validate_jobs_state_directory_existing "$JOBS_STATE_DIR"
    fi
  else
    if grep -q '^StateDirectory=moto-dev-center-jobs$' "$api_preview" || grep -q '^StateDirectoryMode=0700$' "$api_preview"; then
      rm -rf -- "$tmp_dir"
      fail "rendered disabled API unit must not contain job state-directory directives"
    fi
  fi
  if command -v systemd-analyze >/dev/null 2>&1; then
    if ! systemd-analyze verify "$api_preview"; then
      rm -rf -- "$tmp_dir"
      fail "rendered API unit verification failed before job configuration changes"
    fi
  fi
  rm -rf -- "$tmp_dir"
  if [[ "$DRY_RUN" -eq 1 ]]; then
    case "$jobs_action" in
      enable) info "[dry-run] provision/validate API-owned 0700 job state directory $JOBS_STATE_DIR, write only managed MOTO_JOBS_* keys from a root-owned 0600 credential file, render the conditional API StateDirectory directive, restart only moto-dev-center-api.service, and run bounded loopback verification" ;;
      rotate) info "[dry-run] replace only the managed PHC key from a root-owned 0600 file and restart only moto-dev-center-api.service to revoke prior sessions" ;;
      disable) info "[dry-run] clear managed MOTO_JOBS_* keys, remove the job state-directory directive, restart only moto-dev-center-api.service when needed, and preserve job data" ;;
    esac
    return 0
  fi
  begin_jobs_configure_tx
  if [[ "$jobs_action" == "enable" && ! -e "$JOBS_STATE_DIR" && ! -L "$JOBS_STATE_DIR" ]]; then
    JOBS_CONFIGURE_TX_CREATED_DIR=1
    install -d -m 0700 -o "$API_USER" -g "$API_USER" "$JOBS_STATE_DIR"
  fi
  if [[ "$old_api_content" != "$new_api_content" ]]; then
    write_root_env_file "$API_ENV" "$new_api_content" "API environment file"
    JOBS_TX_ENV_MODIFIED=1
  fi
  tmp_dir="$(mktemp -d)"
  api_preview="$tmp_dir/moto-dev-center-api.service"
  render_unit "$SCRIPT_DIR/../systemd/moto-dev-center-api.service" "$api_preview"
  if ! cmp -s "$api_preview" "$UNIT_API"; then
    install -m 0644 -o 0 -g 0 "$api_preview" "$UNIT_API"
    JOBS_TX_UNIT_MODIFIED=1
  fi
  rm -rf -- "$tmp_dir"
  if [[ "$NO_START" -ne 1 ]]; then
    command -v systemctl >/dev/null 2>&1 || { rollback_jobs_configure; fail "systemctl is required to apply job configuration"; }
    JOBS_TX_SERVICE_MODIFIED=1
    systemctl daemon-reload
    if ! systemctl restart moto-dev-center-api.service; then
      rollback_jobs_configure
      fail "job configuration failed during API restart; rolled back API changes"
    fi
    if ! verify_jobs_activation_health "$new_api_content" "$target_enabled"; then
      rollback_jobs_configure
      fail "job activation verification failed; rolled back API changes and preserved job data"
    fi
  fi
  mark_jobs_configure_tx_success
  case "$jobs_action" in
    enable) info "Job management enabled for explicit single-operator deployment: canonical origin configured, API state directory isolated at owner-only 0700, and Tailnet/single-operator trust assumptions must be confirmed" ;;
    rotate) info "Job credential rotated: managed PHC replaced without exposing credential material; only API restarted to revoke prior sessions" ;;
    disable) info "Job management disabled: managed job configuration and API state-directory write access removed, job data and state directory preserved" ;;
  esac
}

do_configure() {
  [[ "$SOURCE_ROOT_SET" -eq 0 ]] || fail "--source-root is only supported by install"
  [[ "$ENABLE_DOCKER" -eq 0 ]] || fail "Docker opt-in is not supported via --enable-docker; use --enable-docker-monitoring --accept-docker-socket-risk"
  if [[ "$ENABLE_JOBS" -eq 1 || "$DISABLE_JOBS" -eq 1 || "$ROTATE_JOBS_CREDENTIAL" -eq 1 || "$CONFIG_JOBS_TRUSTED_ORIGIN_SET" -eq 1 || "$CONFIG_JOBS_WORKTREE_ROOT_SET" -eq 1 || "$CONFIG_JOBS_CREDENTIAL_FILE_SET" -eq 1 ]]; then
    configure_jobs
    return 0
  fi
  if [[ "$ENABLE_TASKS" -eq 1 || "$DISABLE_TASKS" -eq 1 || "$CONFIG_TASKS_TRUSTED_ORIGIN_SET" -eq 1 || "$ACCEPT_TASKS_SINGLE_OPERATOR_TAILNET_TRUST" -eq 1 ]]; then
    if [[ "$ENABLE_AI_USAGE_OPENCODE" -eq 1 || "$DISABLE_AI_USAGE_OPENCODE" -eq 1 || "$ENABLE_AI_USAGE_CHATGPT" -eq 1 || "$DISABLE_AI_USAGE_CHATGPT" -eq 1 || "$ENABLE_AI_USAGE_LOCAL" -eq 1 || "$DISABLE_AI_USAGE_LOCAL" -eq 1 || -n "$CONFIG_AI_USAGE_CREDENTIAL" || "$ENABLE_DOCKER_MONITORING" -eq 1 || "$DISABLE_DOCKER_MONITORING" -eq 1 || "$CONFIG_PROJECT_ROOTS_SET" -eq 1 || "$CONFIG_AGENT_SET" -eq 1 || "$CLEAR_PROJECTS" -eq 1 || "$CLEAR_AGENT" -eq 1 ]]; then
      fail "cannot combine task configuration with AI usage, Docker, project, or agent bridge options"
    fi
    configure_tasks
    return 0
  fi
  if [[ "$ENABLE_AI_USAGE_OPENCODE" -eq 1 || "$DISABLE_AI_USAGE_OPENCODE" -eq 1 || "$ENABLE_AI_USAGE_CHATGPT" -eq 1 || "$DISABLE_AI_USAGE_CHATGPT" -eq 1 || "$ENABLE_AI_USAGE_LOCAL" -eq 1 || "$DISABLE_AI_USAGE_LOCAL" -eq 1 || -n "$CONFIG_AI_USAGE_CREDENTIAL" ]]; then
    configure_ai_usage
    return 0
  fi
  if [[ "$ENABLE_DOCKER_MONITORING" -eq 1 && "$DISABLE_DOCKER_MONITORING" -eq 1 ]]; then
    fail "cannot combine --enable-docker-monitoring and --disable-docker-monitoring"
  fi
  if [[ "$DISABLE_DOCKER_MONITORING" -eq 1 ]]; then
    [[ "$CONFIG_PROJECT_ROOTS_SET" -eq 0 && "$CONFIG_AGENT_SET" -eq 0 && "$CLEAR_PROJECTS" -eq 0 && "$CLEAR_AGENT" -eq 0 ]] || fail "cannot combine Docker disablement with project/agent bridge options"
    require_root
    validate_deploy_paths
    validate_service_config
    disable_docker_monitoring
    return 0
  fi
  if [[ "$ENABLE_DOCKER_MONITORING" -eq 1 || "$ACCEPT_DOCKER_SOCKET_RISK" -eq 1 ]]; then
    [[ "$ENABLE_DOCKER_MONITORING" -eq 1 ]] || fail "--accept-docker-socket-risk requires --enable-docker-monitoring"
    [[ "$ACCEPT_DOCKER_SOCKET_RISK" -eq 1 ]] || fail "--enable-docker-monitoring requires explicit --accept-docker-socket-risk"
    [[ "$CONFIG_PROJECT_ROOTS_SET" -eq 0 && "$CONFIG_AGENT_SET" -eq 0 && "$CLEAR_PROJECTS" -eq 0 && "$CLEAR_AGENT" -eq 0 ]] || fail "cannot combine Docker activation with project/agent bridge options"
    require_root
    validate_deploy_paths
    validate_service_config
    configure_docker_monitoring
    return 0
  fi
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
      systemctl disable --now moto-dev-center-ai-usage-publisher.service moto-dev-center-docker-publisher.service moto-dev-center-workspace-publisher.service moto-dev-center-api.service moto-dev-center-collector.service 2>/dev/null || true
    fi
    rm -f -- "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER" "$UNIT_DOCKER_PUBLISHER" "$UNIT_AI_USAGE"
    rmdir "$WORKSPACE_METADATA_DIR" >/dev/null 2>&1 || true
    rmdir "$DOCKER_BRIDGE_DIR" >/dev/null 2>&1 || true
    rmdir "$AI_USAGE_METADATA_DIR" >/dev/null 2>&1 || true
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
    run_or_print userdel "$DOCKER_PUBLISHER_USER"
    run_or_print userdel "$AI_USAGE_PUBLISHER_USER"
    run_or_print groupdel "$AI_USAGE_LOCAL_GROUP"
    run_or_print groupdel "$AI_USAGE_CREDENTIAL_GROUP"
    run_or_print groupdel "$AI_USAGE_GROUP"
    run_or_print groupdel "$API_USER"
    run_or_print groupdel "$SOCKET_GROUP"
    run_or_print groupdel "$AGENT_GROUP"
    run_or_print groupdel "$WORKSPACE_METADATA_GROUP"
    run_or_print groupdel "$DOCKER_BRIDGE_GROUP"
  fi
  info "uninstall complete; task state directory and database preserved, and repositories, DevContainers, /srv/pi, ACLs, and Tailscale config were not modified"
}

case "$ACTION" in
  validate) do_validate ;;
  stage) do_stage ;;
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
