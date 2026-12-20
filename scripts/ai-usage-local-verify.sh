#!/usr/bin/env bash
set -euo pipefail

CANONICAL_INPUT_DIR="/var/lib/moto-dev-center-ai-usage-local"
INPUT_DIR=""
GROUP_RAW=""
EXPECTED_UID=""
MOUNTINFO_PATH="${MOTO_AI_USAGE_MOUNTINFO:-/proc/self/mountinfo}"
REQUIRE_MOUNT=0

usage() {
  cat <<'USAGE'
usage: ai-usage-local-verify.sh [--input-dir DIR] [--group GID] [--expected-uid UID]
                                [--mountinfo FILE] [--require-mount]
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --input-dir) INPUT_DIR="$2"; shift 2 ;;
    --group) GROUP_RAW="$2"; shift 2 ;;
    --expected-uid) EXPECTED_UID="$2"; shift 2 ;;
    --mountinfo) MOUNTINFO_PATH="$2"; shift 2 ;;
    --require-mount) REQUIRE_MOUNT=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ -z "$INPUT_DIR" ]]; then
  INPUT_DIR="${MOTO_AI_USAGE_DIR:-}"
fi
if [[ -z "$GROUP_RAW" ]]; then
  GROUP_RAW="${MOTO_AI_USAGE_GROUP:-}"
fi
if [[ -z "$EXPECTED_UID" ]]; then
  EXPECTED_UID="$(id -u)"
fi

fail() {
  echo "ERROR: local AI usage container verification failed: $*" >&2
  exit 1
}

[[ -n "$INPUT_DIR" && "$INPUT_DIR" == /* ]] || fail "MOTO_AI_USAGE_DIR/--input-dir must be an absolute path"
[[ "$INPUT_DIR" != *$'\n'* && "$INPUT_DIR" != *$'\r'* ]] || fail "local AI usage input path contains control characters"
[[ -n "$GROUP_RAW" ]] || fail "MOTO_AI_USAGE_GROUP/--group is required"
[[ "$GROUP_RAW" =~ ^[1-9][0-9]{0,9}$ ]] || fail "MOTO_AI_USAGE_GROUP/--group must be a positive numeric GID"
(( GROUP_RAW <= 2147483647 )) || fail "MOTO_AI_USAGE_GROUP/--group is out of range"
[[ "$EXPECTED_UID" =~ ^[1-9][0-9]{0,9}$ ]] || fail "--expected-uid must be a positive non-root numeric UID"
(( EXPECTED_UID <= 2147483647 )) || fail "--expected-uid is out of range"

actual_uid="$(id -u)"
actual_primary_gid="$(id -g)"
[[ "$actual_uid" != "0" ]] || fail "container Pi process must not run as root"
[[ "$actual_uid" == "$EXPECTED_UID" ]] || fail "effective process UID $actual_uid does not match expected workspace UID $EXPECTED_UID"

group_found=0
for effective_gid in $(id -G); do
  if [[ "$effective_gid" == "$GROUP_RAW" ]]; then
    group_found=1
    break
  fi
done
[[ "$group_found" -eq 1 ]] || fail "effective process supplementary groups ($(id -G)) do not include configured local-input GID $GROUP_RAW"

# Reject symlinks in the input path and require the canonical path to resolve exactly.
current=""
IFS='/' read -r -a parts <<<"${INPUT_DIR#/}"
for part in "${parts[@]}"; do
  [[ -z "$part" ]] && continue
  current="${current}/${part}"
  [[ ! -L "$current" ]] || fail "local AI usage input path contains a symlink component: $current"
done
[[ -d "$INPUT_DIR" ]] || fail "local AI usage input directory is missing: $INPUT_DIR"
resolved_input="$(realpath -e -- "$INPUT_DIR")"
normalized_input="${INPUT_DIR%/}"
[[ -n "$normalized_input" ]] || normalized_input="/"
[[ "$resolved_input" == "$normalized_input" ]] || fail "local AI usage input path does not resolve identically: $INPUT_DIR -> $resolved_input"
[[ -r "$INPUT_DIR" && -w "$INPUT_DIR" && -x "$INPUT_DIR" ]] || fail "local AI usage input directory is not readable/writable/searchable by the effective Pi user: $INPUT_DIR"

read -r dir_uid dir_gid dir_mode <<<"$(stat -c '%u %g %a' "$INPUT_DIR")"
[[ "$dir_uid" == "$EXPECTED_UID" ]] || fail "local AI usage input directory owner UID $dir_uid does not match effective workspace UID $EXPECTED_UID"
[[ "$dir_gid" == "$GROUP_RAW" ]] || fail "local AI usage input directory GID $dir_gid does not match configured GID $GROUP_RAW"
[[ "$dir_mode" == "750" ]] || fail "local AI usage input directory must have mode 0750 (found 0$dir_mode)"

# Verify mount isolation and bind-mount properties from mountinfo when available.
if [[ "$REQUIRE_MOUNT" -eq 0 && "$normalized_input" == "$CANONICAL_INPUT_DIR" ]]; then
  REQUIRE_MOUNT=1
fi
if [[ -r "$MOUNTINFO_PATH" ]]; then
  input_mount_options=""
  while IFS= read -r mount_line; do
    [[ -n "$mount_line" ]] || continue
    mount_point="$(awk '{print $5}' <<<"$mount_line")"
    mount_point="${mount_point//\\040/ }"
    for forbidden in \
      "/etc/moto-dev-center" \
      "/run/moto-dev-center-ai-usage" \
      "/var/lib/moto-dev-center-ai-usage" \
      "/home/moto/.codex" \
      "/home/moto/.pi"; do
      if [[ "$mount_point" == "$forbidden" || "$mount_point" == "$forbidden"/* ]]; then
        fail "forbidden production credential/state/auth path is mounted in the container: $mount_point"
      fi
    done
    if [[ "$mount_point" == "$normalized_input" ]]; then
      input_mount_options="$(awk '{print $6}' <<<"$mount_line")"
    fi
  done < "$MOUNTINFO_PATH"
  if [[ "$REQUIRE_MOUNT" -eq 1 ]]; then
    [[ -n "$input_mount_options" ]] || fail "local AI usage input directory is not bind-mounted at $normalized_input"
    [[ ",${input_mount_options}," == *,rw,* ]] || fail "local AI usage input bind mount must be read-write at $normalized_input"
  fi
elif [[ "$REQUIRE_MOUNT" -eq 1 ]]; then
  fail "mountinfo is unavailable to verify the local AI usage bind mount: $MOUNTINFO_PATH"
fi

# Verify sanitized event files already present in the spool (never read their contents).
event_count=0
while IFS= read -r -d '' entry; do
  name="${entry##*/}"
  [[ "$name" == usage-*.json ]] || continue
  event_count=$((event_count + 1))
  [[ -f "$entry" && ! -L "$entry" ]] || fail "usage event is not a regular non-symlink file: $entry"
  read -r file_uid file_gid file_mode file_size <<<"$(stat -c '%u %g %a %s' "$entry")"
  [[ "$file_uid" == "$EXPECTED_UID" ]] || fail "usage event owner UID mismatch for $name (expected $EXPECTED_UID, found $file_uid)"
  [[ "$file_gid" == "$GROUP_RAW" ]] || fail "usage event GID mismatch for $name (expected $GROUP_RAW, found $file_gid)"
  [[ "$file_mode" == "640" ]] || fail "usage event $name must have mode 0640 (found 0$file_mode)"
  [[ "$file_size" -gt 0 && "$file_size" -le 4096 ]] || fail "usage event $name size is outside 1..4096 bytes"
done < <(find "$INPUT_DIR" -mindepth 1 -maxdepth 1 -print0 2>/dev/null || true)

printf 'OK: local AI usage container input verified (uid=%s primary_gid=%s effective_groups=%s input=%s gid=%s mode=0750 events=%s)\n' \
  "$actual_uid" "$actual_primary_gid" "$(id -G)" "$INPUT_DIR" "$GROUP_RAW" "$event_count"
