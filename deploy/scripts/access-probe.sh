#!/usr/bin/env bash
# Shared runtime access probe, run inside a target service mount namespace
# after switching to the verified effective UID/GID/groups.

set -u

fail_probe() {
  printf 'PROBE_INCONCLUSIVE %s\n' "$1"
  exit 0
}

if [[ $# -lt 4 ]]; then
  fail_probe bad_arguments
fi

mode="$1"
expected_uid="$2"
expected_gid="$3"
expected_groups_csv="$4"
shift 4

[[ "$expected_uid" =~ ^[0-9]+$ && "$expected_uid" -ne 0 ]] || fail_probe invalid_expected_uid
[[ "$expected_gid" =~ ^[0-9]+$ && "$expected_gid" -ne 0 ]] || fail_probe invalid_expected_gid
case "$mode" in
  denied-path|socket-denied|readable-path) ;;
  *) fail_probe unknown_mode ;;
esac

status_file="/proc/self/status"
[[ -r "$status_file" ]] || fail_probe status_unavailable

uid_raw=""
gid_raw=""
groups_raw=""
while IFS= read -r line; do
  case "$line" in
    Uid:*) uid_raw="${line#Uid:}" ;;
    Gid:*) gid_raw="${line#Gid:}" ;;
    Groups:*) groups_raw="${line#Groups:}" ;;
  esac
done < "$status_file"

read -r -a uid_fields <<<"$uid_raw"
read -r -a gid_fields <<<"$gid_raw"
[[ ${#uid_fields[@]} -eq 4 ]] || fail_probe uid_parse_failure
[[ ${#gid_fields[@]} -eq 4 ]] || fail_probe gid_parse_failure

observed_uid="${uid_fields[1]}"
observed_gid="${gid_fields[1]}"
[[ "$observed_uid" == "$expected_uid" ]] || fail_probe "credential_uid_mismatch expected=$expected_uid observed=$observed_uid"
[[ "$observed_gid" == "$expected_gid" ]] || fail_probe "credential_gid_mismatch expected=$expected_gid observed=$observed_gid"

actual_groups=()
if [[ -n "${groups_raw//[[:space:]]/}" ]]; then
  read -r -a actual_groups <<<"$groups_raw"
fi
expected_groups=()
if [[ -n "${expected_groups_csv//[[:space:]]/}" ]]; then
  IFS=',' read -r -a expected_groups <<<"$expected_groups_csv"
fi

if [[ ${#actual_groups[@]} -ne ${#expected_groups[@]} ]]; then
  fail_probe "credential_groups_mismatch expected_count=${#expected_groups[@]} observed_count=${#actual_groups[@]}"
fi
for gid in "${actual_groups[@]}"; do
  [[ "$gid" =~ ^[0-9]+$ ]] || fail_probe non_numeric_observed_gid
  found=0
  for expected in "${expected_groups[@]}"; do
    [[ "$gid" == "$expected" ]] && found=1
  done
  [[ "$found" -eq 1 ]] || fail_probe credential_groups_mismatch
done
for expected in "${expected_groups[@]}"; do
  [[ "$expected" =~ ^[0-9]+$ ]] || fail_probe non_numeric_expected_gid
  found=0
  for gid in "${actual_groups[@]}"; do
    [[ "$gid" == "$expected" ]] && found=1
  done
  [[ "$found" -eq 1 ]] || fail_probe credential_groups_mismatch
done

if [[ "$mode" == "denied-path" ]]; then
  [[ $# -gt 0 ]] || fail_probe no_paths
  for path in "$@"; do
    # Check actual read, write, and traverse/search permission, not existence.
    if [[ -r "$path" || -w "$path" || -x "$path" ]]; then
      printf 'PROBE_ACCESSIBLE %s\n' "$path"
      exit 0
    fi
  done
  printf 'PROBE_CONFIRMED_DENIED\n'
  exit 0
fi

if [[ "$mode" == "readable-path" ]]; then
  [[ $# -gt 0 ]] || fail_probe no_paths
  for path in "$@"; do
    if [[ -r "$path" ]]; then
      printf 'PROBE_CONFIRMED_READABLE\n'
      exit 0
    fi
  done
  printf 'PROBE_INACCESSIBLE\n'
  exit 0
fi

# Socket access requires write permission on the socket (and traverse on its
# parent path); any readable/writable/executable socket path is treated as access.
for path in "$@"; do
  if [[ -S "$path" ]]; then
    if [[ -r "$path" || -w "$path" || -x "$path" ]]; then
      printf 'PROBE_ACCESSIBLE %s\n' "$path"
      exit 0
    fi
  elif [[ -e "$path" || -L "$path" ]]; then
    printf 'PROBE_INCONCLUSIVE unexpected_non_socket %s\n' "$path"
    exit 0
  fi
done
printf 'PROBE_CONFIRMED_DENIED\n'
