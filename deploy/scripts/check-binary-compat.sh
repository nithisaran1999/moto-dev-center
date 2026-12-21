#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 <binary>" >&2
  exit 2
fi

binary="$1"

fail() {
  echo "compatibility failure: $*" >&2
  exit 1
}

[[ -f "$binary" ]] || fail "missing binary: $binary"
[[ -L "$binary" ]] && fail "binary must not be a symlink: $binary"
[[ -x "$binary" ]] || fail "binary is not executable: $binary"

host_arch="$(uname -m)"
case "$host_arch" in
  x86_64) expected_machine="X86-64" ;;
  aarch64|arm64) expected_machine="AArch64" ;;
  *) expected_machine="" ;;
esac

if command -v file >/dev/null 2>&1; then
  file_output="$(file -b "$binary")"
  [[ "$file_output" == *ELF* ]] || fail "binary is not an ELF executable: $binary ($file_output)"
fi

if command -v readelf >/dev/null 2>&1; then
  if ! readelf -h "$binary" >/dev/null 2>&1; then
    fail "readelf cannot parse ELF header for $binary"
  fi
  machine="$(readelf -h "$binary" | awk -F: '/Machine:/ {gsub(/^[ \t]+/, "", $2); print $2}')"
  if [[ -n "$expected_machine" && "$machine" != *"$expected_machine"* ]]; then
    fail "architecture mismatch for $binary: host=$host_arch binary=$machine"
  fi
  elf_class="$(readelf -h "$binary" | awk -F: '/Class:/ {gsub(/^[ \t]+/, "", $2); print $2}')"
  host_bits="$(getconf LONG_BIT 2>/dev/null || echo 64)"
  if [[ "$host_bits" == "64" && "$elf_class" != ELF64* ]]; then
    fail "ELF class mismatch for $binary: host=${host_bits}-bit binary=$elf_class"
  fi
fi

if command -v ldd >/dev/null 2>&1; then
  ldd_output="$(ldd "$binary" 2>&1 || true)"
  if grep -q "not found" <<<"$ldd_output"; then
    fail "missing shared library for $binary: $(grep 'not found' <<<"$ldd_output" | head -n1)"
  fi
fi

# Never execute a release binary as root. Privileged validation/installation
# drops to an appropriate unprivileged account before running the non-mutating
# --version fast path. Prefer the invoking sudo user or the artifact owner so
# unprivileged artifacts in private paths remain executable without weakening
# home permissions or running as root.
run_as_unprivileged_identity() {
  local user="$1" uid gid
  shift
  uid="$(id -u "$user" 2>/dev/null || true)"
  [[ "$uid" =~ ^[0-9]+$ && "$uid" -ne 0 ]] || fail "refusing to execute release binary as root; invalid unprivileged user: $user"
  if command -v runuser >/dev/null 2>&1; then
    runuser -u "$user" -- "$@"
  elif command -v setpriv >/dev/null 2>&1; then
    gid="$(id -g "$user" 2>/dev/null || true)"
    [[ "$gid" =~ ^[0-9]+$ ]] || gid="$uid"
    setpriv --reuid="$uid" --regid="$gid" --clear-groups -- "$@"
  else
    fail "refusing to execute release binary as root; install runuser or setpriv"
  fi
}

passwd_name_for_uid() {
  local uid="$1" name
  command -v getent >/dev/null 2>&1 || return 1
  name="$(getent passwd "$uid" 2>/dev/null | awk -F: 'NR == 1 { print $1 }' || true)"
  [[ -n "$name" ]] || return 1
  printf '%s' "$name"
}

resolve_unprivileged_user() {
  local path="$1" candidate uid owner name parent current
  if [[ -n "${SUDO_USER:-}" && "$SUDO_USER" != "root" ]]; then
    uid="$(id -u "$SUDO_USER" 2>/dev/null || true)"
    if [[ "$uid" =~ ^[0-9]+$ && "$uid" -ne 0 ]]; then
      printf '%s' "$SUDO_USER"
      return 0
    fi
  fi
  if [[ -n "${SUDO_UID:-}" && "$SUDO_UID" =~ ^[0-9]+$ && "$SUDO_UID" -ne 0 ]]; then
    name="$(passwd_name_for_uid "$SUDO_UID" || true)"
    if [[ -n "$name" ]]; then
      uid="$(id -u "$name" 2>/dev/null || true)"
      if [[ "$uid" == "$SUDO_UID" && "$uid" -ne 0 ]]; then
        printf '%s' "$name"
        return 0
      fi
    fi
  fi
  current="$path"
  while [[ -n "$current" ]]; do
    owner="$(stat -c '%u' -- "$current" 2>/dev/null || true)"
    if [[ "$owner" =~ ^[0-9]+$ && "$owner" -ne 0 ]]; then
      name="$(passwd_name_for_uid "$owner" || true)"
      if [[ -n "$name" ]]; then
        uid="$(id -u "$name" 2>/dev/null || true)"
        if [[ "$uid" == "$owner" && "$uid" -ne 0 ]]; then
          printf '%s' "$name"
          return 0
        fi
      fi
    fi
    [[ "$current" == "/" ]] && break
    parent="$(dirname -- "$current")"
    [[ "$parent" == "$current" || -z "$parent" ]] && break
    current="$parent"
  done
  candidate="nobody"
  uid="$(id -u "$candidate" 2>/dev/null || true)"
  if [[ "$uid" =~ ^[0-9]+$ && "$uid" -ne 0 ]]; then
    printf '%s' "$candidate"
    return 0
  fi
  return 1
}

is_host_root() {
  local uid outer
  uid="$(id -u)"
  [[ "$uid" == "0" ]] || return 1
  # uid 0 inside an unprivileged user namespace maps to a non-root host UID;
  # executing inside that namespace still runs under the unprivileged host user.
  if [[ -r /proc/self/uid_map ]]; then
    outer="$(awk 'NR == 1 { print $2 }' /proc/self/uid_map 2>/dev/null || true)"
    if [[ "$outer" =~ ^[0-9]+$ && "$outer" -ne 0 ]]; then
      return 1
    fi
  fi
  return 0
}

run_unprivileged() {
  if is_host_root; then
    local user
    user="$(resolve_unprivileged_user "$exec_binary" || true)"
    [[ -n "$user" ]] || fail "refusing to execute release binary as root; no unprivileged account available"
    run_as_unprivileged_identity "$user" "$@"
  else
    "$@"
  fi
}

if [[ "$binary" == /* ]]; then
  exec_binary="$binary"
else
  exec_binary="$PWD/$binary"
fi
if command -v readlink >/dev/null 2>&1; then
  exec_binary="$(readlink -f -- "$exec_binary" 2>/dev/null || printf '%s' "$exec_binary")"
fi

if command -v timeout >/dev/null 2>&1; then
  if ! version_output="$(run_unprivileged timeout 10 "$exec_binary" --version 2>&1)"; then
    [[ -z "$version_output" ]] || printf '%s\n' "$version_output" >&2
    fail "binary --version self-check failed for $binary"
  fi
else
  if ! version_output="$(run_unprivileged "$exec_binary" --version 2>&1)"; then
    [[ -z "$version_output" ]] || printf '%s\n' "$version_output" >&2
    fail "binary --version self-check failed for $binary"
  fi
fi
[[ "$version_output" == *moto-dev-center* ]] || fail "binary --version did not report moto-dev-center metadata: $binary"
host_glibc="$(ldd --version 2>/dev/null | sed -n '1p' || true)"
printf 'compatible: %s (%s; %s; %s)\n' "$binary" "$host_arch" "$elf_class" "$host_glibc"
