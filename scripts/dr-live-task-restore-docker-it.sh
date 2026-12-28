#!/usr/bin/env bash
# Disposable Docker integration-test runner for the v7 live-task-restore helper.
# Operator-owned on moto-server; no host sudo, no production bind mounts,
# no Docker socket, no privileged mode, no host namespaces, no network,
# no credentials. Root exists ONLY inside the disposable container.
set -euo pipefail

REPO="${REPO:-/path/to/reviewed/checkout}"
IMAGE="${IMAGE:-}"            # required existing local image with /usr/bin/python3 and nobody
PY=/usr/bin/python3
VERIFIER_NAME=dr-backup-verify.py
HELPER_NAME=dr-live-task-restore.py
ACCEPTANCE_NAME=dr-live-task-restore-acceptance.py
VERIFIER_PIN="2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045"
HELPER_PIN="e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9"
ACCEPTANCE_PIN="206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab"
C="moto-dr-live-restore-it-$$"
REVIEW_DIR=/usr/local/lib/moto-dev-center/dr-review-v7
VERIFIER_DIR=/usr/local/lib/moto-dev-center/dr-review-jobs-v1
OUTPUT_FILE="$(mktemp /tmp/moto-dr-docker-it.XXXXXX)"

fail() { printf 'DOCKER_IT_FAILED: %s\n' "$*" >&2; exit 2; }
cleanup() {
  rm -f "$OUTPUT_FILE"
  docker rm -f "$C" >/dev/null 2>&1 || true
}
trap cleanup EXIT

[[ -n "$IMAGE" ]] || fail "IMAGE must name an existing local image (no pull)"
[[ -d "$REPO/scripts" ]] || fail "REPO/scripts missing: $REPO"
command -v docker >/dev/null 2>&1 || fail "docker CLI not available to operator"
docker image inspect "$IMAGE" >/dev/null 2>&1 || fail "local image not found (no pull): $IMAGE"

# Verify all three SHA-256 pins on the reviewed host checkout before copying anything.
for spec in "$VERIFIER_NAME:$VERIFIER_PIN" "$HELPER_NAME:$HELPER_PIN" "$ACCEPTANCE_NAME:$ACCEPTANCE_PIN"; do
  name="${spec%%:*}"; pin="${spec#*:}"
  printf '%s  %s\n' "$pin" "$REPO/scripts/$name" | sha256sum -c - || fail "source pin mismatch: $name"
done

# Disposable container: root ONLY inside container, network none, no mounts, no privileges.
docker run -d --name "$C" --rm --network none --user 0:0 "$IMAGE" sleep 600 >/dev/null
docker exec "$C" sh -c '
  set -eu
  install -d -m 0700 -o root -g root "$1" "$2" /reviewed
  getent passwd nobody >/dev/null
  test -x "$3"
  "$3" --version
' _ "$REVIEW_DIR" "$VERIFIER_DIR" "$PY"

# Copy ONLY the three reviewed scripts (no production dirs, credentials, or sockets).
docker cp "$REPO/scripts/$VERIFIER_NAME" "$C:/reviewed/$VERIFIER_NAME"
docker cp "$REPO/scripts/$HELPER_NAME" "$C:/reviewed/$HELPER_NAME"
docker cp "$REPO/scripts/$ACCEPTANCE_NAME" "$C:/reviewed/$ACCEPTANCE_NAME"
docker exec "$C" sh -c '
  set -eu
  install -m 0500 -o root -g root "/reviewed/$1" "$2/$1"
  install -m 0500 -o root -g root "/reviewed/$3" "$4/$3"
  install -m 0500 -o root -g root "/reviewed/$5" "$4/$5"
  rm -rf /reviewed
' _ "$VERIFIER_NAME" "$VERIFIER_DIR" "$HELPER_NAME" "$REVIEW_DIR" "$ACCEPTANCE_NAME"

# Verify all three SHA-256 pins inside the container before executing.
for spec in "$VERIFIER_NAME:$VERIFIER_PIN:$VERIFIER_DIR" \
            "$HELPER_NAME:$HELPER_PIN:$REVIEW_DIR" \
            "$ACCEPTANCE_NAME:$ACCEPTANCE_PIN:$REVIEW_DIR"; do
  name="${spec%%:*}"; rest="${spec#*:}"; pin="${rest%%:*}"; dir="${rest#*:}"
  printf '%s  %s/%s\n' "$pin" "$dir" "$name" | docker exec -i "$C" sh -c 'cat > /tmp/pin.check'
  docker exec "$C" sh -c 'sha256sum -c /tmp/pin.check && rm -f /tmp/pin.check' || fail "container pin mismatch: $name"
done

set +e
docker exec "$C" env -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/root LANG=C \
  "$PY" -I "$REVIEW_DIR/$ACCEPTANCE_NAME" \
  --helper "$REVIEW_DIR/$HELPER_NAME" \
  --pin "$HELPER_PIN" \
  --python-bin "$PY" \
  --owner-user nobody \
  --tmp-root /tmp \
  --timeout-secs 60 >"$OUTPUT_FILE" 2>&1
rc=$?
set -e
cat "$OUTPUT_FILE"
if [ "$rc" -ne 0 ]; then
  grep -E '^(UNEXPECTED_DIAGNOSTIC:|OWNER_DIAGNOSTIC:|WORKER_DIAGNOSTIC:|RESTORE_ERROR:|NATIVE_LIVE_RESTORE_ACCEPTANCE_FAILED:)' "$OUTPUT_FILE" \
    | tail -n 5 | sed 's/^/DOCKER_IT_DIAGNOSTIC: /' >&2 || true
fi
printf 'DOCKER_IT_EXIT_CODE=%s\n' "$rc"
exit "$rc"
