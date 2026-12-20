#!/usr/bin/env bash
set -euo pipefail

INPUT_DIR="${MOTO_AI_USAGE_LOCAL_DIR:-/var/lib/moto-dev-center-ai-usage-local}"
GID_RAW="${MOTO_AI_USAGE_LOCAL_GROUP_GID:-}"

fail() {
  echo "ERROR: local AI usage host check failed: $*" >&2
  exit 1
}

[[ -n "$GID_RAW" ]] || fail "MOTO_AI_USAGE_LOCAL_GROUP_GID is required for the opt-in DevContainer configuration"
[[ "$GID_RAW" =~ ^[1-9][0-9]{0,9}$ ]] || fail "MOTO_AI_USAGE_LOCAL_GROUP_GID must be a positive numeric GID (got '$GID_RAW')"
(( GID_RAW <= 2147483647 )) || fail "MOTO_AI_USAGE_LOCAL_GROUP_GID is out of range: $GID_RAW"
[[ "$INPUT_DIR" == /* ]] || fail "local AI usage input directory must be an absolute path: $INPUT_DIR"
if command -v getent >/dev/null 2>&1; then
  getent group "$GID_RAW" >/dev/null 2>&1 || fail "MOTO_AI_USAGE_LOCAL_GROUP_GID=$GID_RAW does not resolve to a host group"
fi

# Reject symlinks anywhere in the configured path before stating it.
current=""
IFS='/' read -r -a parts <<<"${INPUT_DIR#/}"
for part in "${parts[@]}"; do
  [[ -z "$part" ]] && continue
  current="${current}/${part}"
  [[ ! -L "$current" ]] || fail "local AI usage input path must not contain symlink components: $current"
done

[[ -d "$INPUT_DIR" ]] || fail "host local AI usage input directory is missing: $INPUT_DIR"
[[ -r "$INPUT_DIR" && -w "$INPUT_DIR" && -x "$INPUT_DIR" ]] || fail "host local AI usage input directory is not owner readable/writable/searchable: $INPUT_DIR"

host_uid="$(id -u)"
[[ "$host_uid" -ne 0 ]] || fail "host launcher must run as the non-root workspace user, not root"

read -r owner_uid owner_gid mode <<<"$(stat -c '%u %g %a' "$INPUT_DIR")"
[[ "$owner_uid" == "$host_uid" ]] || fail "host local AI usage input directory owner UID $owner_uid does not match workspace user UID $host_uid"
[[ "$owner_gid" == "$GID_RAW" ]] || fail "host local AI usage input directory GID $owner_gid does not match MOTO_AI_USAGE_LOCAL_GROUP_GID=$GID_RAW"
[[ "$mode" == "750" ]] || fail "host local AI usage input directory must have mode 0750 (found 0$mode)"

printf 'OK: host local AI usage input %s is owned by UID %s with group GID %s and mode 0750\n' "$INPUT_DIR" "$host_uid" "$GID_RAW"
