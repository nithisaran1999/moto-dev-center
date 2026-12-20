#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
ACCESS_PROBE_SCRIPT="$SCRIPT_DIR/access-probe.sh"

usage() {
  cat <<'USAGE'
usage: verify-collector-isolation.sh --collector-unit FILE --collector-env FILE --deploy-root DIR \
  --workspace-group GROUP --workspace-bridge-dir DIR \
  --docker-group GROUP --docker-bridge-dir DIR \
  --ai-usage-group GROUP --ai-bridge-dir DIR \
  [--collector-pid PID | --collector-unit-name UNIT] [--proc-root DIR] \
  [--socket-group GROUP --collector-user USER] \
  [--credential-group GROUP --ai-local-group GROUP --agent-group GROUP] \
  [--credential-source FILE --ai-state-dir DIR --ai-local-dir DIR --human-home DIR]
USAGE
}

UNIT=""
ENV_FILE=""
DEPLOY_ROOT=""
WORKSPACE_GROUP=""
WORKSPACE_BRIDGE_DIR=""
DOCKER_GROUP=""
DOCKER_BRIDGE_DIR=""
AI_USAGE_GROUP=""
AI_BRIDGE_DIR=""
SOCKET_GROUP=""
COLLECTOR_USER=""
COLLECTOR_PID=""
COLLECTOR_UNIT_NAME=""
PROC_ROOT="/proc"
CREDENTIAL_GROUP=""
AI_LOCAL_GROUP=""
AGENT_GROUP=""
CREDENTIAL_SOURCE=""
AI_STATE_DIR=""
AI_LOCAL_DIR=""
HUMAN_HOME=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --collector-unit) UNIT="$2"; shift 2 ;;
    --collector-env) ENV_FILE="$2"; shift 2 ;;
    --deploy-root) DEPLOY_ROOT="$2"; shift 2 ;;
    --workspace-group) WORKSPACE_GROUP="$2"; shift 2 ;;
    --workspace-bridge-dir) WORKSPACE_BRIDGE_DIR="$2"; shift 2 ;;
    --docker-group) DOCKER_GROUP="$2"; shift 2 ;;
    --docker-bridge-dir) DOCKER_BRIDGE_DIR="$2"; shift 2 ;;
    --ai-usage-group) AI_USAGE_GROUP="$2"; shift 2 ;;
    --ai-bridge-dir) AI_BRIDGE_DIR="$2"; shift 2 ;;
    --socket-group) SOCKET_GROUP="$2"; shift 2 ;;
    --collector-user) COLLECTOR_USER="$2"; shift 2 ;;
    --collector-pid) COLLECTOR_PID="$2"; shift 2 ;;
    --collector-unit-name) COLLECTOR_UNIT_NAME="$2"; shift 2 ;;
    --proc-root) PROC_ROOT="$2"; shift 2 ;;
    --credential-group) CREDENTIAL_GROUP="$2"; shift 2 ;;
    --ai-local-group) AI_LOCAL_GROUP="$2"; shift 2 ;;
    --agent-group) AGENT_GROUP="$2"; shift 2 ;;
    --credential-source) CREDENTIAL_SOURCE="$2"; shift 2 ;;
    --ai-state-dir) AI_STATE_DIR="$2"; shift 2 ;;
    --ai-local-dir) AI_LOCAL_DIR="$2"; shift 2 ;;
    --human-home) HUMAN_HOME="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

fail() { echo "ERROR: collector AI usage isolation verification failed: $*" >&2; exit 1; }

for required_name in UNIT ENV_FILE DEPLOY_ROOT WORKSPACE_GROUP WORKSPACE_BRIDGE_DIR DOCKER_GROUP DOCKER_BRIDGE_DIR AI_USAGE_GROUP AI_BRIDGE_DIR COLLECTOR_USER SOCKET_GROUP; do
  [[ -n "${!required_name}" ]] || fail "--${required_name,,} is required"
done
[[ -f "$UNIT" && ! -L "$UNIT" ]] || fail "collector unit missing or symlink: $UNIT"
[[ -f "$ENV_FILE" && ! -L "$ENV_FILE" ]] || fail "collector env missing or symlink: $ENV_FILE"
[[ "$PROC_ROOT" == /* ]] || fail "invalid proc root: $PROC_ROOT"
[[ -f "$ACCESS_PROBE_SCRIPT" && ! -L "$ACCESS_PROBE_SCRIPT" ]] || fail "missing access probe script: $ACCESS_PROBE_SCRIPT"

env_value() {
  local content="$1" key="$2"
  grep -E "^${key}=" <<<"$content" | tail -n1 | cut -d= -f2- || true
}

resolve_gid() {
  local spec="$1" label="$2" gid
  if [[ "$spec" =~ ^[0-9]+$ ]]; then
    gid="$spec"
  else
    gid="$(getent group "$spec" 2>/dev/null | cut -d: -f3 || true)"
  fi
  [[ "$gid" =~ ^[0-9]+$ && "$gid" -ne 0 ]] || fail "unable to resolve non-root $label GID: $spec"
  printf '%s' "$gid"
}

resolve_optional_gid() {
  local spec="$1" gid
  [[ -n "$spec" ]] || return 0
  if [[ "$spec" =~ ^[0-9]+$ ]]; then
    gid="$spec"
  else
    gid="$(getent group "$spec" 2>/dev/null | cut -d: -f3 || true)"
    [[ -n "$gid" ]] || return 0
  fi
  [[ "$gid" =~ ^[0-9]+$ && "$gid" -ne 0 ]] || return 0
  printf '%s' "$gid"
}

content="$(cat "$ENV_FILE")"
expected_groups=()
expected_paths=("$DEPLOY_ROOT")
workspace_enabled=0
docker_enabled=0
ai_enabled=0
if [[ -n "$(env_value "$content" MOTO_WORKSPACE_METADATA_DIR)" ]]; then
  workspace_enabled=1
  expected_groups+=("$WORKSPACE_GROUP")
  expected_paths+=("$WORKSPACE_BRIDGE_DIR")
fi
if [[ -n "$(env_value "$content" MOTO_DOCKER_METADATA_DIR)" ]]; then
  docker_enabled=1
  expected_groups+=("$DOCKER_GROUP")
  expected_paths+=("$DOCKER_BRIDGE_DIR")
fi
if [[ -n "$(env_value "$content" MOTO_AI_USAGE_METADATA_DIR)" ]]; then
  ai_enabled=1
  expected_groups+=("$AI_USAGE_GROUP")
  expected_paths+=("$AI_BRIDGE_DIR")
fi

# Reject credential/private configuration keys/paths in the collector environment.
if grep -Eq '^MOTO_AI_USAGE_(OPENCODE_CREDENTIAL_FILE|OPENCODE_CREDENTIAL_SOURCE|CODEX_HOME|STATE_DIR|LOCAL_DIR)=' <<<"$content"; then
  fail "collector environment must not expose AI credential/private state configuration"
fi
if [[ -n "$CREDENTIAL_SOURCE" ]] && grep -Fq "$CREDENTIAL_SOURCE" <<<"$content"; then
  fail "collector environment must not contain the credential source path"
fi
if [[ -n "$AI_STATE_DIR" ]] && grep -Fq "$AI_STATE_DIR" <<<"$content"; then
  fail "collector environment must not contain the AI usage state directory"
fi
if [[ -n "$AI_LOCAL_DIR" ]] && grep -Fq "$AI_LOCAL_DIR" <<<"$content"; then
  fail "collector environment must not contain the local Pi input directory"
fi
if grep -q '^LoadCredential=' <<<"$content"; then
  fail "collector environment must not define LoadCredential"
fi

# Exact configured unit bridge group/path lines.
[[ "$(grep -c '^SupplementaryGroups=' "$UNIT")" -eq 1 ]] || fail "collector unit must have exactly one SupplementaryGroups line"
expected_supplementary_groups="${expected_groups[*]-}"
expected_supplementary_line="SupplementaryGroups=${expected_supplementary_groups}"
if ! grep -Fxq "$expected_supplementary_line" "$UNIT"; then
  actual="$(grep -E '^SupplementaryGroups=' "$UNIT" || true)"
  fail "collector unit bridge group mismatch: expected '$expected_supplementary_line', got '${actual:-missing}'"
fi
[[ "$(grep -c '^ReadOnlyPaths=' "$UNIT")" -eq 1 ]] || fail "collector unit must have exactly one ReadOnlyPaths line"
expected_readonly_paths="${expected_paths[*]}"
expected_readonly_line="ReadOnlyPaths=${expected_readonly_paths}"
if ! grep -Fxq "$expected_readonly_line" "$UNIT"; then
  actual="$(grep -E '^ReadOnlyPaths=' "$UNIT" || true)"
  fail "collector unit bridge read-only path mismatch: expected '$expected_readonly_line', got '${actual:-missing}'"
fi

# Collector unit must not reference forbidden credential/private groups or paths.
for forbidden_group in "$CREDENTIAL_GROUP" "$AI_LOCAL_GROUP" "$AGENT_GROUP"; do
  [[ -n "$forbidden_group" ]] || continue
  if grep -Fq "$forbidden_group" <<<"$expected_supplementary_groups"; then
    fail "forbidden group appeared in expected collector bridge groups: $forbidden_group"
  fi
  if grep -Fq "$forbidden_group" "$UNIT"; then
    fail "collector unit references forbidden credential/private group: $forbidden_group"
  fi
done
for forbidden_path in "$CREDENTIAL_SOURCE" "$AI_STATE_DIR" "$AI_LOCAL_DIR"; do
  [[ -n "$forbidden_path" ]] || continue
  if grep -Fq "$forbidden_path" "$UNIT"; then
    fail "collector unit references forbidden credential/private path: $forbidden_path"
  fi
done
if grep -q '^LoadCredential=' "$UNIT"; then
  fail "collector unit must not define LoadCredential"
fi

# Resolve account identity and reject permanently assigned forbidden account groups.
expected_uid="$(id -u "$COLLECTOR_USER" 2>/dev/null || true)"
[[ "$expected_uid" =~ ^[0-9]+$ && "$expected_uid" -ne 0 ]] || fail "collector user is missing or root: $COLLECTOR_USER"
primary_gid="$(resolve_gid "$SOCKET_GROUP" "collector primary socket group")"
account_groups_raw="$(id -G "$COLLECTOR_USER" 2>/dev/null || true)"
[[ -n "$account_groups_raw" ]] || fail "unable to read account-level groups for collector user: $COLLECTOR_USER"

declare -a forbidden_pairs=()
[[ -n "$CREDENTIAL_GROUP" ]] && forbidden_pairs+=("credential-group:$(resolve_gid "$CREDENTIAL_GROUP" "credential group")")
[[ -n "$AI_LOCAL_GROUP" ]] && forbidden_pairs+=("local-input-group:$(resolve_gid "$AI_LOCAL_GROUP" "local input group")")
[[ -n "$AGENT_GROUP" ]] && forbidden_pairs+=("agent-group:$(resolve_gid "$AGENT_GROUP" "agent bridge group")")
docker_system_gid="$(resolve_optional_gid "docker")"
[[ -n "$docker_system_gid" ]] && forbidden_pairs+=("docker-group:$docker_system_gid")

read -r -a account_group_ids <<<"$account_groups_raw"
for gid in "${account_group_ids[@]}"; do
  [[ "$gid" =~ ^[0-9]+$ && "$gid" -ne 0 ]] || fail "invalid account-level GID for collector user: ${gid:-empty}"
  for pair in "${forbidden_pairs[@]}"; do
    label="${pair%%:*}"
    forbidden_gid="${pair#*:}"
    if [[ "$gid" == "$forbidden_gid" ]]; then
      fail "collector account retains forbidden $label GID $gid"
    fi
  done
done

# Resolve live collector process from systemd or an explicit PID.
if [[ -z "$COLLECTOR_PID" ]]; then
  unit_name="${COLLECTOR_UNIT_NAME:-moto-dev-center-collector.service}"
  command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to resolve collector MainPID"
  COLLECTOR_PID="$(systemctl show -p MainPID --value "$unit_name" 2>/dev/null || true)"
fi
[[ "$COLLECTOR_PID" =~ ^[0-9]+$ && "$COLLECTOR_PID" -ne 0 ]] || fail "collector MainPID is unavailable or zero"
status_file="$PROC_ROOT/$COLLECTOR_PID/status"
[[ -f "$status_file" && ! -L "$status_file" ]] || fail "collector process status is unavailable or unsafe: $status_file"

field_line() {
  local key="$1" file="$2" line count
  count="$(awk -F: -v key="$key" 'index($0, key ":") == 1 {n++} END {print n+0}' "$file")"
  [[ "$count" -eq 1 ]] || fail "invalid procfs status: expected exactly one $key line"
  line="$(awk -F: -v key="$key" 'index($0, key ":") == 1 {sub(/^[ \t]+/, "", $2); print $2; exit}' "$file")"
  printf '%s' "$line"
}

uid_fields_raw="$(field_line "Uid" "$status_file")"
gid_fields_raw="$(field_line "Gid" "$status_file")"
groups_raw="$(field_line "Groups" "$status_file")"
read -r -a uid_fields <<<"$uid_fields_raw"
read -r -a gid_fields <<<"$gid_fields_raw"
[[ ${#uid_fields[@]} -eq 4 ]] || fail "invalid procfs Uid fields for collector"
[[ ${#gid_fields[@]} -eq 4 ]] || fail "invalid procfs Gid fields for collector"
for value in "${uid_fields[@]}"; do
  [[ "$value" =~ ^[0-9]+$ ]] || fail "non-numeric procfs Uid field"
  [[ "$value" == "$expected_uid" ]] || fail "collector runtime UID mismatch: expected $expected_uid, got $value"
done
for value in "${gid_fields[@]}"; do
  [[ "$value" =~ ^[0-9]+$ ]] || fail "non-numeric procfs Gid field"
  [[ "$value" == "$primary_gid" ]] || fail "collector runtime GID mismatch: expected $primary_gid, got $value"
done

declare -a runtime_groups=()
if [[ -n "${groups_raw//[[:space:]]/}" ]]; then
  read -r -a runtime_groups <<<"$groups_raw"
fi
declare -a runtime_gids=()
for gid in "${runtime_groups[@]}"; do
  [[ "$gid" =~ ^[0-9]+$ && "$gid" -ne 0 ]] || fail "invalid procfs Groups token for collector: $gid"
  runtime_gids+=("$gid")
done
# Reject duplicate group tokens in /proc status as malformed procfs data.
if [[ ${#runtime_gids[@]} -gt 0 ]]; then
  unique_count="$(printf '%s\n' "${runtime_gids[@]}" | sort -u | wc -l)"
  [[ "$unique_count" -eq ${#runtime_gids[@]} ]] || fail "duplicate group GID in collector procfs status"
fi

expected_bridge_gids=()
[[ "$workspace_enabled" -eq 1 ]] && expected_bridge_gids+=("$(resolve_gid "$WORKSPACE_GROUP" "workspace bridge group")")
[[ "$docker_enabled" -eq 1 ]] && expected_bridge_gids+=("$(resolve_gid "$DOCKER_GROUP" "Docker bridge group")")
[[ "$ai_enabled" -eq 1 ]] && expected_bridge_gids+=("$(resolve_gid "$AI_USAGE_GROUP" "AI usage bridge group")")

# Runtime groups must be exactly the enabled bridge GIDs, optionally plus the legitimate primary GID.
declare -a actual_sorted=()
if [[ ${#runtime_gids[@]} -gt 0 ]]; then
  mapfile -t actual_sorted < <(printf '%s\n' "${runtime_gids[@]}" | sort -un)
fi
declare -a expected_base_sorted=()
if [[ ${#expected_bridge_gids[@]} -gt 0 ]]; then
  mapfile -t expected_base_sorted < <(printf '%s\n' "${expected_bridge_gids[@]}" | sort -un)
fi
declare -a expected_with_primary_sorted=()
mapfile -t expected_with_primary_sorted < <(
  {
    if [[ ${#expected_bridge_gids[@]} -gt 0 ]]; then
      printf '%s\n' "${expected_bridge_gids[@]}"
    fi
    printf '%s\n' "$primary_gid"
  } | sort -un
)

actual_csv="$(IFS=,; printf '%s' "${actual_sorted[*]-}")"
base_csv="$(IFS=,; printf '%s' "${expected_base_sorted[*]-}")"
with_primary_csv="$(IFS=,; printf '%s' "${expected_with_primary_sorted[*]-}")"
if [[ "$actual_csv" != "$base_csv" && "$actual_csv" != "$with_primary_csv" ]]; then
  for gid in "${actual_sorted[@]}"; do
    for pair in "${forbidden_pairs[@]}"; do
      label="${pair%%:*}"
      forbidden_gid="${pair#*:}"
      [[ "$gid" == "$forbidden_gid" ]] && fail "collector runtime retains forbidden $label GID $gid"
    done
  done
  for gid in "${expected_base_sorted[@]}"; do
    found=0
    for actual in "${actual_sorted[@]}"; do [[ "$actual" == "$gid" ]] && found=1; done
    [[ "$found" -eq 1 ]] || fail "collector runtime missing expected bridge group GID $gid"
  done
  for gid in "${actual_sorted[@]}"; do
    allowed=0
    for expected in "${expected_with_primary_sorted[@]}"; do [[ "$gid" == "$expected" ]] && allowed=1; done
    [[ "$allowed" -eq 1 ]] || fail "collector runtime has unexpected supplementary group GID $gid"
  done
  fail "collector runtime group set mismatch: expected [$with_primary_csv] or [$base_csv], got [$actual_csv]"
fi

# Structured access probes inside the collector mount namespace using actual runtime credentials.
for tool in nsenter setpriv bash true; do
  command -v "$tool" >/dev/null 2>&1 || fail "cannot verify collector access namespace: required tool missing: $tool"
done
if ! nsenter --target "$COLLECTOR_PID" --mount -- true >/dev/null 2>&1; then
  fail "cannot enter collector mount namespace"
fi

probe_groups_csv="$actual_csv"
run_collector_probe() {
  local mode="$1" label="$2" expected_output="$3"
  shift 3
  local -a probe_cmd=(nsenter --target "$COLLECTOR_PID" --mount -- setpriv --reuid "$expected_uid" --regid "$primary_gid")
  if [[ -n "$probe_groups_csv" ]]; then
    probe_cmd+=(--groups "$probe_groups_csv")
  else
    probe_cmd+=(--clear-groups)
  fi
  probe_cmd+=(--inh-caps=-all --ambient-caps=-all --bounding-set=-all --no-new-privs -- \
    bash -s -- "$mode" "$expected_uid" "$primary_gid" "$probe_groups_csv" "$@")
  local output status
  set +e
  output="$("${probe_cmd[@]}" < "$ACCESS_PROBE_SCRIPT" 2>&1)"
  status=$?
  set -e
  if [[ "$status" -ne 0 ]]; then
    fail "inconclusive collector $label probe execution failure (exit=$status)"
  fi
  case "$output" in
    "$expected_output")
      return 0
      ;;
    PROBE_ACCESSIBLE\ *)
      fail "collector can access forbidden credential/private path in mount namespace: ${output#PROBE_ACCESSIBLE }"
      ;;
    PROBE_INACCESSIBLE)
      fail "collector cannot read required bridge path in mount namespace"
      ;;
    PROBE_INCONCLUSIVE\ *)
      fail "inconclusive collector $label probe result: ${output#PROBE_INCONCLUSIVE }"
      ;;
    *)
      fail "inconclusive collector $label probe result (unrecognized output)"
      ;;
  esac
}

probe_enabled_bridge() {
  local label="$1" dir="$2"
  run_collector_probe "readable-path" "$label" "PROBE_CONFIRMED_READABLE" "$dir"
  if [[ -f "$dir/snapshot.json" && ! -L "$dir/snapshot.json" ]]; then
    run_collector_probe "readable-path" "$label snapshot" "PROBE_CONFIRMED_READABLE" "$dir/snapshot.json"
  fi
}
if [[ "$workspace_enabled" -eq 1 ]]; then
  probe_enabled_bridge "workspace bridge" "$WORKSPACE_BRIDGE_DIR"
fi
if [[ "$docker_enabled" -eq 1 ]]; then
  probe_enabled_bridge "Docker bridge" "$DOCKER_BRIDGE_DIR"
fi
if [[ "$ai_enabled" -eq 1 ]]; then
  probe_enabled_bridge "AI usage bridge" "$AI_BRIDGE_DIR"
fi

declare -a denied_paths=()
[[ -n "$CREDENTIAL_SOURCE" ]] && denied_paths+=("$CREDENTIAL_SOURCE" "$(dirname -- "$CREDENTIAL_SOURCE")")
[[ -n "$AI_STATE_DIR" ]] && denied_paths+=("$AI_STATE_DIR")
[[ -n "$AI_LOCAL_DIR" ]] && denied_paths+=("$AI_LOCAL_DIR")
if [[ -n "$HUMAN_HOME" ]]; then
  denied_paths+=("$HUMAN_HOME/.ssh" "$HUMAN_HOME/.pi" "$HUMAN_HOME/.gnupg")
fi
denied_paths+=("/srv/pi")
run_collector_probe "denied-path" "credential/private state" "PROBE_CONFIRMED_DENIED" "${denied_paths[@]}"

echo "collector bridge isolation verified: groups=[${expected_supplementary_groups}] paths=[${expected_readonly_paths}] runtime_gids=[${actual_csv}] uid=${expected_uid} gid=${primary_gid} probes=confirmed"
