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
# drops to an unprivileged account before running the non-mutating --version fast path.
run_unprivileged() {
  if [[ "$(id -u)" -eq 0 ]]; then
    if command -v runuser >/dev/null 2>&1 && id -u nobody >/dev/null 2>&1; then
      runuser -u nobody -- "$@"
    elif command -v setpriv >/dev/null 2>&1; then
      setpriv --reuid=65534 --regid=65534 --clear-groups -- "$@"
    else
      fail "refusing to execute release binary as root; install runuser or setpriv"
    fi
  else
    "$@"
  fi
}

if command -v timeout >/dev/null 2>&1; then
  version_output="$(run_unprivileged timeout 10 "$binary" --version 2>&1)" || fail "binary --version self-check failed for $binary"
else
  version_output="$(run_unprivileged "$binary" --version 2>&1)" || fail "binary --version self-check failed for $binary"
fi
[[ "$version_output" == *moto-dev-center* ]] || fail "binary --version did not report moto-dev-center metadata: $binary"
host_glibc="$(ldd --version 2>/dev/null | sed -n '1p' || true)"
printf 'compatible: %s (%s; %s; %s)\n' "$binary" "$host_arch" "$elf_class" "$host_glibc"
