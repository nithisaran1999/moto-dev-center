#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
PROBE_SCRIPT="$SCRIPT_DIR/access-probe.sh"
UNIT="moto-dev-center-docker-publisher.service"
API_UNIT="moto-dev-center-api.service"
COLLECTOR_UNIT="moto-dev-center-collector.service"
WORKSPACE_PUBLISHER_UNIT="moto-dev-center-workspace-publisher.service"
PID=""
API_PID=""
COLLECTOR_PID=""
WORKSPACE_PUBLISHER_PID=""
PROC_ROOT="/proc"
PUBLISHER_USER=""
BRIDGE_GROUP=""
COLLECTOR_USER=""
API_USER=""
WORKSPACE_PUBLISHER_USER=""
HUMAN_HOME=""

usage() {
  cat <<'USAGE'
usage: verify-docker-publisher-isolation.sh --publisher-user USER --bridge-group GROUP \
  --collector-user USER --api-user USER --workspace-publisher-user USER --human-home DIR [options]
  --pid PID                   Docker publisher process id (default: systemd MainPID)
  --api-pid PID               API process id (default: systemd MainPID)
  --collector-pid PID         collector process id (default: systemd MainPID)
  --workspace-publisher-pid PID workspace publisher process id (default: systemd MainPID)
  --proc-root DIR             proc filesystem root (default /proc)
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --pid) PID="$2"; shift 2 ;;
    --api-pid) API_PID="$2"; shift 2 ;;
    --collector-pid) COLLECTOR_PID="$2"; shift 2 ;;
    --workspace-publisher-pid) WORKSPACE_PUBLISHER_PID="$2"; shift 2 ;;
    --proc-root) PROC_ROOT="$2"; shift 2 ;;
    --publisher-user) PUBLISHER_USER="$2"; shift 2 ;;
    --bridge-group) BRIDGE_GROUP="$2"; shift 2 ;;
    --collector-user) COLLECTOR_USER="$2"; shift 2 ;;
    --api-user) API_USER="$2"; shift 2 ;;
    --workspace-publisher-user) WORKSPACE_PUBLISHER_USER="$2"; shift 2 ;;
    --human-home) HUMAN_HOME="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

fail() { echo "ERROR: Docker publisher isolation verification failed: $*" >&2; exit 1; }

for required in PUBLISHER_USER BRIDGE_GROUP COLLECTOR_USER API_USER WORKSPACE_PUBLISHER_USER HUMAN_HOME; do
  [[ -n "${!required}" ]] || fail "--${required,,} is required"
done
[[ "$PROC_ROOT" == /* ]] || fail "invalid proc root: $PROC_ROOT"
[[ -f "$PROBE_SCRIPT" && ! -L "$PROBE_SCRIPT" ]] || fail "missing access probe script: $PROBE_SCRIPT"

expected_uid="$(id -u "$PUBLISHER_USER" 2>/dev/null || true)"
[[ "$expected_uid" =~ ^[0-9]+$ ]] || fail "publisher user does not exist: $PUBLISHER_USER"
[[ "$expected_uid" -ne 0 ]] || fail "publisher user must not be root: $PUBLISHER_USER"
expected_gid="$(getent group "$BRIDGE_GROUP" 2>/dev/null | cut -d: -f3 || true)"
[[ "$expected_gid" =~ ^[0-9]+$ ]] || fail "bridge group does not exist: $BRIDGE_GROUP"
[[ "$expected_gid" -ne 0 ]] || fail "bridge group must not be root group"
docker_gid="$(getent group docker 2>/dev/null | cut -d: -f3 || true)"
[[ "$docker_gid" =~ ^[0-9]+$ ]] || fail "docker group does not exist"
[[ "$docker_gid" -ne 0 ]] || fail "docker group must not be root group"

resolve_unit_pid() {
  local label="$1" explicit="$2" unit="$3"
  if [[ -n "$explicit" ]]; then
    printf '%s' "$explicit"
    return 0
  fi
  command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to resolve $label MainPID"
  systemctl show -p MainPID --value "$unit" 2>/dev/null || true
}

if [[ -z "$PID" ]]; then
  PID="$(resolve_unit_pid "Docker publisher" "" "$UNIT")"
fi
[[ "$PID" =~ ^[0-9]+$ && "$PID" -ne 0 ]] || fail "Docker publisher MainPID is unavailable or zero"
status_file="$PROC_ROOT/$PID/status"
[[ -f "$status_file" && ! -L "$status_file" ]] || fail "Docker publisher process status is unavailable: $status_file"

field_value_from() {
  local path="$1" key="$2" value
  value="$(awk -F: -v key="$key" 'index($0, key ":") == 1 { sub(/^[ \t]+/, "", $2); print $2; exit }' "$path")"
  printf '%s' "$value"
}

field_value() {
  field_value_from "$status_file" "$1"
}

check_id_line() {
  local key="$1" expected="$2" value
  value="$(field_value "$key")"
  [[ -n "$value" ]] || fail "missing $key in $status_file"
  local fields=()
  read -r -a fields <<<"$value"
  [[ ${#fields[@]} -eq 4 ]] || fail "malformed $key line in $status_file"
  local value_item
  for value_item in "${fields[@]}"; do
    [[ "$value_item" =~ ^[0-9]+$ ]] || fail "non-numeric $key in $status_file"
    [[ "$value_item" -ne 0 ]] || fail "$key contains root id 0 in $status_file"
    [[ "$value_item" -eq "$expected" ]] || fail "$key $value_item does not match expected $expected"
  done
}

check_id_line "Uid" "$expected_uid"
check_id_line "Gid" "$expected_gid"

if ! grep -q '^Groups:' "$status_file"; then
  fail "missing Groups line in $status_file"
fi
groups_value="$(field_value "Groups")"
group_array=()
if [[ -n "${groups_value//[[:space:]]/}" ]]; then
  read -r -a group_array <<<"$groups_value"
fi
[[ ${#group_array[@]} -gt 0 ]] || fail "Docker publisher has no supplementary GIDs in $status_file"
publisher_groups_csv=""
has_docker_group=0
for gid in "${group_array[@]}"; do
  [[ "$gid" =~ ^[0-9]+$ ]] || fail "non-numeric supplementary GID token in $status_file"
  if [[ "$gid" == "$docker_gid" ]]; then
    has_docker_group=1
  elif [[ "$gid" != "$expected_gid" ]]; then
    fail "Docker publisher retains unexpected supplementary GID $gid"
  fi
  if [[ -n "$publisher_groups_csv" ]]; then publisher_groups_csv+=","; fi
  publisher_groups_csv+="$gid"
done
[[ "$has_docker_group" -eq 1 ]] || fail "Docker publisher process does not have expected Docker GID $docker_gid"

for cap_key in CapInh CapPrm CapEff CapBnd CapAmb; do
  cap_value="$(field_value "$cap_key" | tr '[:upper:]' '[:lower:]' | tr -d '[:space:]')"
  [[ "$cap_value" =~ ^0+$ ]] || fail "$cap_key is not zero for Docker publisher: ${cap_value:-missing}"
done
no_new_privs="$(field_value "NoNewPrivs" | tr -d '[:space:]')"
[[ "$no_new_privs" == "1" ]] || fail "NoNewPrivs must be 1 for Docker publisher, got: ${no_new_privs:-missing}"

for tool in nsenter setpriv bash true; do
  command -v "$tool" >/dev/null 2>&1 || fail "cannot verify isolation: required command missing: $tool"
done

run_probe() {
  local label="$1" access_message="$2" pid="$3" uid="$4" gid="$5" groups_csv="$6" mode="$7"
  shift 7
  local -a probe_cmd=(nsenter --target "$pid" --mount -- setpriv --reuid "$uid" --regid "$gid")
  if [[ -n "$groups_csv" ]]; then
    probe_cmd+=(--groups "$groups_csv")
  else
    # Only when the verified runtime credential set has no supplementary groups.
    probe_cmd+=(--clear-groups)
  fi
  probe_cmd+=(--inh-caps=-all --ambient-caps=-all --bounding-set=-all --no-new-privs -- \
    bash -s -- "$mode" "$uid" "$gid" "$groups_csv" "$@")
  local output status
  set +e
  output="$("${probe_cmd[@]}" < "$PROBE_SCRIPT" 2>&1)"
  status=$?
  set -e
  if [[ "$status" -ne 0 ]]; then
    fail "inconclusive $label probe execution failure (exit=$status)"
  fi
  case "$output" in
    PROBE_CONFIRMED_DENIED)
      return 0
      ;;
    "PROBE_ACCESSIBLE "*)
      fail "$access_message ${output#PROBE_ACCESSIBLE }"
      ;;
    "PROBE_INCONCLUSIVE "*)
      fail "inconclusive $label probe result: ${output#PROBE_INCONCLUSIVE }"
      ;;
    *)
      fail "inconclusive $label probe result (unrecognized output)"
      ;;
  esac
}

# Fail closed if the Docker publisher mount namespace cannot be entered for inspection.
if ! nsenter --target "$PID" --mount -- true >/dev/null 2>&1; then
  fail "cannot enter Docker publisher mount namespace to verify denied paths"
fi

# The publisher must not reach home/repository, Pi, workspace bridge, or collector runtime paths.
run_probe "Docker publisher denied path" \
  "Docker publisher can access denied path in its mount namespace:" \
  "$PID" "$expected_uid" "$expected_gid" "$publisher_groups_csv" denied-path \
  "$HUMAN_HOME/.ssh" "$HUMAN_HOME/projects" "/srv/pi" \
  "/run/moto-dev-center-workspace/snapshot.json" "/run/moto-dev-center/collector.sock"

read_service_identity() {
  local label="$1" pid="$2" user="$3"
  local path="$PROC_ROOT/$pid/status"
  [[ "$pid" =~ ^[0-9]+$ && "$pid" -ne 0 ]] || fail "$label MainPID is unavailable or zero"
  [[ -f "$path" && ! -L "$path" ]] || fail "$label process status is unavailable: $path"

  local user_uid
  user_uid="$(id -u "$user" 2>/dev/null || true)"
  [[ "$user_uid" =~ ^[0-9]+$ && "$user_uid" -ne 0 ]] || fail "$label user is missing or root: $user"

  local uid_line gid_line groups_line fields value_item
  uid_line="$(field_value_from "$path" Uid)"
  [[ -n "$uid_line" ]] || fail "$label missing Uid line in $path"
  read -r -a fields <<<"$uid_line"
  [[ ${#fields[@]} -eq 4 ]] || fail "$label malformed Uid line in $path"
  for value_item in "${fields[@]}"; do
    [[ "$value_item" =~ ^[0-9]+$ ]] || fail "$label non-numeric Uid in $path"
    [[ "$value_item" -ne 0 ]] || fail "$label Uid contains root id 0 in $path"
    [[ "$value_item" -eq "$user_uid" ]] || fail "$label Uid $value_item does not match expected $user_uid"
  done
  SERVICE_UID="${fields[1]}"

  gid_line="$(field_value_from "$path" Gid)"
  [[ -n "$gid_line" ]] || fail "$label missing Gid line in $path"
  read -r -a fields <<<"$gid_line"
  [[ ${#fields[@]} -eq 4 ]] || fail "$label malformed Gid line in $path"
  local first_gid="${fields[0]}"
  for value_item in "${fields[@]}"; do
    [[ "$value_item" =~ ^[0-9]+$ ]] || fail "$label non-numeric Gid in $path"
    [[ "$value_item" -ne 0 ]] || fail "$label Gid contains root id 0 in $path"
    [[ "$value_item" -eq "$first_gid" ]] || fail "$label Gid fields are inconsistent in $path"
  done
  SERVICE_GID="$first_gid"

  if ! grep -q '^Groups:' "$path"; then
    fail "$label missing Groups line in $path"
  fi
  groups_line="$(field_value_from "$path" Groups)"
  SERVICE_GROUPS=()
  if [[ -n "${groups_line//[[:space:]]/}" ]]; then
    read -r -a SERVICE_GROUPS <<<"$groups_line"
  fi
  SERVICE_GROUPS_CSV=""
  for value_item in "${SERVICE_GROUPS[@]}"; do
    [[ "$value_item" =~ ^[0-9]+$ ]] || fail "$label non-numeric supplementary GID token in $path"
    if [[ -n "$SERVICE_GROUPS_CSV" ]]; then SERVICE_GROUPS_CSV+=","; fi
    SERVICE_GROUPS_CSV+="$value_item"
  done
}

verify_service_socket_denial() {
  local role="$1" user="$2" explicit_pid="$3" unit="$4"
  local pid
  pid="$(resolve_unit_pid "$role" "$explicit_pid" "$unit")"
  read_service_identity "$role" "$pid" "$user"

  local gid
  for gid in "${SERVICE_GROUPS[@]}"; do
    [[ "$gid" == "$docker_gid" ]] && fail "$role runtime process has forbidden Docker GID $docker_gid"
  done

  # Preserve strict account rejection for API/collector. The workspace owner
  # may be configured in the Docker group; verify its actual runtime process.
  if [[ "$role" != "workspace_publisher" ]]; then
    if id -nG "$user" 2>/dev/null | tr ' ' '\n' | grep -Fxq docker; then
      fail "$role user has forbidden docker group membership: $user"
    fi
  fi

  if ! nsenter --target "$pid" --mount -- true >/dev/null 2>&1; then
    fail "cannot enter $role mount namespace to verify Docker socket access"
  fi
  run_probe "$role Docker socket" "$role user can access Docker socket" \
    "$pid" "$SERVICE_UID" "$SERVICE_GID" "$SERVICE_GROUPS_CSV" socket-denied \
    /var/run/docker.sock /run/docker.sock
}

verify_service_socket_denial "api" "$API_USER" "$API_PID" "$API_UNIT"
verify_service_socket_denial "collector" "$COLLECTOR_USER" "$COLLECTOR_PID" "$COLLECTOR_UNIT"
verify_service_socket_denial "workspace_publisher" "$WORKSPACE_PUBLISHER_USER" "$WORKSPACE_PUBLISHER_PID" "$WORKSPACE_PUBLISHER_UNIT"

echo "Docker publisher isolation verification passed: uid=$expected_uid gid=$expected_gid docker_group_only=yes caps=zero no_new_privs=1 denied_paths=yes unauthorized_socket_access=denied"
