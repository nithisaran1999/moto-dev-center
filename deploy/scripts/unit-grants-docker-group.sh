#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: unit-grants-docker-group.sh <unit-file>" >&2
  exit 2
fi
unit="$1"
[[ -f "$unit" && ! -L "$unit" ]] || exit 2

# Detect strictly the exact systemd group name "docker" in Group= or any
# SupplementaryGroups= list; group names such as moto-dev-center-docker are
# different groups and must not be treated as Docker daemon group access.
if grep -Eq '^Group=docker[[:space:]]*$' "$unit"; then
  exit 0
fi
while IFS= read -r line; do
  line="${line//,/ }"
  for token in $line; do
    if [[ "$token" == "docker" ]]; then
      exit 0
    fi
  done
done < <(sed -n 's/^SupplementaryGroups=//p' "$unit")
exit 1
