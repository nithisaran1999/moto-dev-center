#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
PROBE_SCRIPT="$SCRIPT_DIR/access-probe.sh"
UNIT="moto-dev-center-workspace-publisher.service"
PID=""
PROC_ROOT="/proc"
PUBLISHER_USER=""
BRIDGE_GROUP=""

usage() {
  cat <<'USAGE'
usage: verify-publisher-isolation.sh --publisher-user USER --bridge-group GROUP [options]
  --pid PID            process id to inspect (default: systemd MainPID of publisher unit)
  --proc-root DIR      proc filesystem root (default /proc)
  --publisher-user U   expected non-root workspace publisher user
  --bridge-group G     expected primary bridge communication group
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --pid) PID="$2"; shift 2 ;;
    --proc-root) PROC_ROOT="$2"; shift 2 ;;
    --publisher-user) PUBLISHER_USER="$2"; shift 2 ;;
    --bridge-group) BRIDGE_GROUP="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

fail() { echo "ERROR: publisher isolation verification failed: $*" >&2; exit 1; }

[[ -n "$PUBLISHER_USER" ]] || fail "--publisher-user is required"
[[ -n "$BRIDGE_GROUP" ]] || fail "--bridge-group is required"
[[ "$PROC_ROOT" == /* ]] || fail "invalid proc root: $PROC_ROOT"

expected_uid="$(id -u "$PUBLISHER_USER" 2>/dev/null || true)"
[[ "$expected_uid" =~ ^[0-9]+$ ]] || fail "publisher user does not exist: $PUBLISHER_USER"
[[ "$expected_uid" -ne 0 ]] || fail "publisher user must not be root: $PUBLISHER_USER"
expected_gid="$(getent group "$BRIDGE_GROUP" 2>/dev/null | cut -d: -f3 || true)"
[[ "$expected_gid" =~ ^[0-9]+$ ]] || fail "bridge group does not exist: $BRIDGE_GROUP"
[[ "$expected_gid" -ne 0 ]] || fail "bridge group must not be root group"

if [[ -z "$PID" ]]; then
  command -v systemctl >/dev/null 2>&1 || fail "systemctl is required to resolve publisher MainPID"
  PID="$(systemctl show -p MainPID --value "$UNIT" 2>/dev/null || true)"
fi
[[ "$PID" =~ ^[0-9]+$ && "$PID" -ne 0 ]] || fail "publisher MainPID is unavailable or zero"
status_file="$PROC_ROOT/$PID/status"
[[ -f "$status_file" && ! -L "$status_file" ]] || fail "publisher process status is unavailable: $status_file"

field_value() {
  local key="$1" value
  value="$(awk -F: -v key="$key" 'index($0, key ":") == 1 { sub(/^[ \t]+/, "", $2); print $2; exit }' "$status_file")"
  printf '%s' "$value"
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

groups_value="$(field_value "Groups" | tr -d '[:space:]')"
if ! grep -q '^Groups:' "$status_file"; then
  fail "missing Groups line in $status_file"
fi
[[ -z "$groups_value" ]] || fail "publisher retains supplementary groups: $groups_value"

for cap_key in CapInh CapPrm CapEff CapBnd CapAmb; do
  cap_value="$(field_value "$cap_key" | tr '[:upper:]' '[:lower:]' | tr -d '[:space:]')"
  [[ "$cap_value" =~ ^0+$ ]] || fail "$cap_key is not zero for publisher: ${cap_value:-missing}"
done

no_new_privs="$(field_value "NoNewPrivs" | tr -d '[:space:]')"
[[ "$no_new_privs" == "1" ]] || fail "NoNewPrivs must be 1 for publisher, got: ${no_new_privs:-missing}"

for tool in nsenter setpriv bash true; do
  command -v "$tool" >/dev/null 2>&1 || fail "cannot verify Docker socket isolation: required command missing: $tool"
done
[[ -f "$PROBE_SCRIPT" && ! -L "$PROBE_SCRIPT" ]] || fail "missing access probe script: $PROBE_SCRIPT"

# Fail closed if the publisher mount namespace cannot be entered for inspection.
if ! nsenter --target "$PID" --mount -- true >/dev/null 2>&1; then
  fail "cannot enter publisher mount namespace to verify Docker socket access"
fi

# The workspace publisher has verified empty supplementary groups, so clearing
# groups matches its actual runtime credential set.
set +e
probe_output="$(nsenter --target "$PID" --mount -- \
  setpriv --reuid "$expected_uid" --regid "$expected_gid" --clear-groups \
    --inh-caps=-all --ambient-caps=-all --bounding-set=-all --no-new-privs -- \
  bash -s -- socket-denied "$expected_uid" "$expected_gid" "" /var/run/docker.sock /run/docker.sock \
  < "$PROBE_SCRIPT" 2>&1)"
probe_status=$?
set -e
if [[ "$probe_status" -ne 0 ]]; then
  fail "inconclusive publisher Docker socket probe execution failure (exit=$probe_status)"
fi
case "$probe_output" in
  PROBE_CONFIRMED_DENIED)
    ;;
  "PROBE_ACCESSIBLE "*)
    fail "publisher can access Docker socket under effective credentials/mount namespace: ${probe_output#PROBE_ACCESSIBLE }"
    ;;
  "PROBE_INCONCLUSIVE "*)
    fail "inconclusive publisher Docker socket probe result: ${probe_output#PROBE_INCONCLUSIVE }"
    ;;
  *)
    fail "inconclusive publisher Docker socket probe result (unrecognized output)"
    ;;
esac

echo "publisher isolation verification passed: uid=$expected_uid gid=$expected_gid groups=empty caps=zero no_new_privs=1 docker_socket=denied"
