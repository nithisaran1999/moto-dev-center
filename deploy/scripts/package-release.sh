#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd -P)"

DEPLOY_ROOT="${MOTO_DEPLOY_ROOT:-/opt/moto-dev-center}"
SOURCE_REPO="${MOTO_SOURCE_REPO:-$REPO_ROOT}"
API_BIN="${MOTO_API_BIN:-}"
COLLECTOR_BIN="${MOTO_COLLECTOR_BIN:-}"
PUBLISHER_BIN="${MOTO_PUBLISHER_BIN:-}"
DOCKER_PUBLISHER_BIN="${MOTO_DOCKER_PUBLISHER_BIN:-}"
AI_USAGE_PUBLISHER_BIN="${MOTO_AI_USAGE_PUBLISHER_BIN:-}"
WORKSPACE_OPERATOR_BIN="${MOTO_WORKSPACE_OPERATOR_BIN:-}"
STATIC_DIR="${MOTO_STATIC_DIR:-}"
VERSION=""
GIT_COMMIT=""
RELEASE_NAME_OVERRIDE=""
ACTIVATE=0
FORCE=0

usage() {
  cat <<'USAGE'
usage: package-release.sh [options]
  --output-root DIR     deployment root (default /opt/moto-dev-center)
  --source-repo DIR     source checkout for version/commit/schema metadata (default current repo)
  --api-bin FILE        moto-dev-center-api binary (default <source-repo>/target/release/...)
  --collector-bin FILE  moto-collector binary
  --publisher-bin FILE  moto-workspace-publisher binary
  --docker-publisher-bin FILE  moto-docker-publisher binary
  --ai-usage-publisher-bin FILE  moto-ai-usage-publisher binary
  --workspace-operator-bin FILE  moto-workspace-operator manual CLI binary
  --static-dir DIR      built SPA directory (contains index.html)
  --version VERSION     release version (default source repo workspace Cargo.toml version)
  --git-commit COMMIT   git commit metadata (default source repo short SHA or nogit)
  --release-name NAME   explicit release directory name (avoids replacing retained releases)
  --activate            atomically point current at the packaged release
  --force               replace an existing same-named release directory
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --output-root) DEPLOY_ROOT="$2"; shift 2 ;;
    --source-repo) SOURCE_REPO="$2"; shift 2 ;;
    --api-bin) API_BIN="$2"; shift 2 ;;
    --collector-bin) COLLECTOR_BIN="$2"; shift 2 ;;
    --publisher-bin) PUBLISHER_BIN="$2"; shift 2 ;;
    --docker-publisher-bin) DOCKER_PUBLISHER_BIN="$2"; shift 2 ;;
    --ai-usage-publisher-bin) AI_USAGE_PUBLISHER_BIN="$2"; shift 2 ;;
    --workspace-operator-bin) WORKSPACE_OPERATOR_BIN="$2"; shift 2 ;;
    --static-dir) STATIC_DIR="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --git-commit) GIT_COMMIT="$2"; shift 2 ;;
    --release-name) RELEASE_NAME_OVERRIDE="$2"; shift 2 ;;
    --activate) ACTIVATE=1; shift ;;
    --force) FORCE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

fail() { echo "ERROR: $*" >&2; exit 1; }

path_has_symlink_component() {
  local path="$1" current="" part
  local parts=()
  local IFS='/'
  read -r -a parts <<<"${path#/}"
  for part in "${parts[@]}"; do
    [[ -z "$part" ]] && continue
    current="${current}/${part}"
    [[ -L "$current" ]] && return 0
  done
  return 1
}

[[ -d "$SOURCE_REPO" ]] || fail "source repo directory missing: $SOURCE_REPO"
SOURCE_REPO="$(cd -- "$SOURCE_REPO" && pwd -P)"
[[ -n "$API_BIN" ]] || API_BIN="$SOURCE_REPO/target/release/moto-dev-center-api"
[[ -n "$COLLECTOR_BIN" ]] || COLLECTOR_BIN="$SOURCE_REPO/target/release/moto-collector"
[[ -n "$PUBLISHER_BIN" ]] || PUBLISHER_BIN="$SOURCE_REPO/target/release/moto-workspace-publisher"
[[ -n "$DOCKER_PUBLISHER_BIN" ]] || DOCKER_PUBLISHER_BIN="$SOURCE_REPO/target/release/moto-docker-publisher"
[[ -n "$AI_USAGE_PUBLISHER_BIN" ]] || AI_USAGE_PUBLISHER_BIN="$SOURCE_REPO/target/release/moto-ai-usage-publisher"
[[ -n "$WORKSPACE_OPERATOR_BIN" ]] || WORKSPACE_OPERATOR_BIN="$SOURCE_REPO/target/release/moto-workspace-operator"
[[ -n "$STATIC_DIR" ]] || STATIC_DIR="$SOURCE_REPO/web/build"

extract_schema_version() {
  local source_file="$1" label="$2" constant="${3:-SCHEMA_VERSION}" value
  [[ -f "$source_file" && ! -L "$source_file" ]] || fail "missing $label schema source file: $source_file"
  if ! value="$(awk -v name="$constant" '
    $0 ~ ("^[[:space:]]*(pub[[:space:]]+)?const[[:space:]]+" name "[[:space:]]*:[[:space:]]*i64[[:space:]]*=") {
      line=$0
      sub(/^[^=]*=[[:space:]]*/, "", line)
      sub(/[[:space:]]*;.*$/, "", line)
      print line
      found++
    }
    END { if (found != 1) exit 1 }
  ' "$source_file")"; then
    fail "could not determine $label schema version from $source_file"
  fi
  [[ "$value" =~ ^[1-9][0-9]{0,6}$ ]] && (( value <= 1000000 )) || fail "invalid $label schema version constant in $source_file: ${value:-empty}"
  printf '%s' "$value"
}

TASK_SCHEMA_VERSION="$(extract_schema_version "$SOURCE_REPO/crates/api/src/tasks/store.rs" "task")"
AI_USAGE_SCHEMA_VERSION="$(extract_schema_version "$SOURCE_REPO/crates/ai-usage-publisher/src/store.rs" "AI usage")"
JOBS_SCHEMA_SOURCE="$SOURCE_REPO/crates/api/src/jobs/store.rs"
JOBS_SCHEMA_VERSION="$(extract_schema_version "$JOBS_SCHEMA_SOURCE" "job")"
JOBS_SCHEMA_POLICY=""
if grep -q 'const[[:space:]]\+INITIAL_SCHEMA_VERSION\b' "$JOBS_SCHEMA_SOURCE"; then
  JOBS_INITIAL_SCHEMA="$(extract_schema_version "$JOBS_SCHEMA_SOURCE" "job initial" INITIAL_SCHEMA_VERSION)"
  (( JOBS_INITIAL_SCHEMA <= JOBS_SCHEMA_VERSION )) || fail "invalid job existing schema range"
  JOBS_SCHEMA_POLICY="$(printf '  "job_schema_existing_min_version": %s,\n  "job_schema_startup_migration_target": null,\n' "$JOBS_INITIAL_SCHEMA")"$'\n'
fi

[[ "$DEPLOY_ROOT" == /* ]] || fail "output root must be absolute: $DEPLOY_ROOT"
case "$DEPLOY_ROOT" in
  "/"|"/home"|"/root"|"/usr"|"/etc"|"/var"|"/opt") fail "refusing unsafe output root: $DEPLOY_ROOT" ;;
esac
[[ "$DEPLOY_ROOT" != */../* && "$DEPLOY_ROOT" != */.. ]] || fail "output root must not contain .."
if path_has_symlink_component "$DEPLOY_ROOT"; then
  fail "output root must not contain symlink components: $DEPLOY_ROOT"
fi
[[ -f "$API_BIN" ]] || fail "missing API binary: $API_BIN"
[[ -L "$API_BIN" ]] && fail "API binary must not be a symlink: $API_BIN"
[[ -f "$COLLECTOR_BIN" ]] || fail "missing collector binary: $COLLECTOR_BIN"
[[ -L "$COLLECTOR_BIN" ]] && fail "collector binary must not be a symlink: $COLLECTOR_BIN"
[[ -f "$PUBLISHER_BIN" ]] || fail "missing publisher binary: $PUBLISHER_BIN"
[[ -L "$PUBLISHER_BIN" ]] && fail "publisher binary must not be a symlink: $PUBLISHER_BIN"
[[ -f "$DOCKER_PUBLISHER_BIN" ]] || fail "missing Docker publisher binary: $DOCKER_PUBLISHER_BIN"
[[ -L "$DOCKER_PUBLISHER_BIN" ]] && fail "Docker publisher binary must not be a symlink: $DOCKER_PUBLISHER_BIN"
[[ -f "$AI_USAGE_PUBLISHER_BIN" ]] || fail "missing AI usage publisher binary: $AI_USAGE_PUBLISHER_BIN"
[[ -L "$AI_USAGE_PUBLISHER_BIN" ]] && fail "AI usage publisher binary must not be a symlink: $AI_USAGE_PUBLISHER_BIN"
[[ -f "$WORKSPACE_OPERATOR_BIN" ]] || fail "missing workspace operator binary: $WORKSPACE_OPERATOR_BIN"
[[ -L "$WORKSPACE_OPERATOR_BIN" ]] && fail "workspace operator binary must not be a symlink: $WORKSPACE_OPERATOR_BIN"
[[ -d "$STATIC_DIR" && -f "$STATIC_DIR/index.html" ]] || fail "static directory must contain index.html: $STATIC_DIR"
if [[ -n "$(find "$STATIC_DIR" -type l -print -quit)" ]]; then
  fail "static directory must not contain symlinks: $STATIC_DIR"
fi
if [[ -e "$DEPLOY_ROOT/current" && ! -L "$DEPLOY_ROOT/current" ]]; then
  fail "current release path exists but is not a symlink: $DEPLOY_ROOT/current"
fi
if [[ -L "$DEPLOY_ROOT/current" ]]; then
  current_target="$(readlink -- "$DEPLOY_ROOT/current")"
  if [[ "$current_target" != releases/* || "$current_target" == *..* ]]; then
    fail "current release symlink points outside releases/: $DEPLOY_ROOT/current"
  fi
fi

if [[ -z "$VERSION" ]]; then
  VERSION="$(awk -F'"' '/^version[[:space:]]*=/ {print $2; exit}' "$SOURCE_REPO/Cargo.toml")"
  VERSION="${VERSION:-0.1.0}"
fi
if [[ -z "$GIT_COMMIT" ]]; then
  if GIT_COMMIT="$(git -C "$SOURCE_REPO" rev-parse --short HEAD 2>/dev/null)"; then
    :
  else
    GIT_COMMIT="nogit"
  fi
fi
SAFE_VERSION="$(printf '%s' "$VERSION" | tr -cs 'A-Za-z0-9._-' '-')"
SAFE_COMMIT="$(printf '%s' "$GIT_COMMIT" | tr -cs 'A-Za-z0-9._-' '-')"
if [[ -n "$RELEASE_NAME_OVERRIDE" ]]; then
  [[ "$RELEASE_NAME_OVERRIDE" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || fail "--release-name must be a simple release name: $RELEASE_NAME_OVERRIDE"
  [[ "$RELEASE_NAME_OVERRIDE" != "." && "$RELEASE_NAME_OVERRIDE" != ".." && "$RELEASE_NAME_OVERRIDE" != *".."* ]] || fail "--release-name must not contain traversal: $RELEASE_NAME_OVERRIDE"
  RELEASE_NAME="$RELEASE_NAME_OVERRIDE"
else
  RELEASE_NAME="${SAFE_VERSION}-${SAFE_COMMIT}"
fi
RELEASES_DIR="$DEPLOY_ROOT/releases"
RELEASE_DIR="$RELEASES_DIR/$RELEASE_NAME"

# Verify compatibility before staging/activating.
"$SCRIPT_DIR/check-binary-compat.sh" "$API_BIN"
"$SCRIPT_DIR/check-binary-compat.sh" "$COLLECTOR_BIN"
"$SCRIPT_DIR/check-binary-compat.sh" "$PUBLISHER_BIN"
"$SCRIPT_DIR/check-binary-compat.sh" "$DOCKER_PUBLISHER_BIN"
"$SCRIPT_DIR/check-binary-compat.sh" "$AI_USAGE_PUBLISHER_BIN"
"$SCRIPT_DIR/check-binary-compat.sh" "$WORKSPACE_OPERATOR_BIN"

if [[ -e "$RELEASE_DIR" ]]; then
  if [[ "$FORCE" -ne 1 ]]; then
    echo "release already exists (retained for rollback): $RELEASE_DIR" >&2
    exit 1
  fi
fi

if [[ -L "$RELEASES_DIR" ]]; then
  fail "releases directory must not be a symlink: $RELEASES_DIR"
fi
mkdir -p "$RELEASES_DIR"
STAGING="$(mktemp -d "$RELEASES_DIR/.staging.XXXXXX")"
chmod 0755 "$STAGING"
cleanup() {
  if [[ -n "${STAGING:-}" && -d "$STAGING" && "$STAGING" == "$RELEASES_DIR/.staging."* ]]; then
    rm -rf -- "$STAGING"
  fi
}
trap cleanup EXIT

install -d -m 0755 "$STAGING/bin" "$STAGING/share/web"
install -m 0755 "$API_BIN" "$STAGING/bin/moto-dev-center-api"
install -m 0755 "$COLLECTOR_BIN" "$STAGING/bin/moto-collector"
install -m 0755 "$PUBLISHER_BIN" "$STAGING/bin/moto-workspace-publisher"
install -m 0755 "$DOCKER_PUBLISHER_BIN" "$STAGING/bin/moto-docker-publisher"
install -m 0755 "$AI_USAGE_PUBLISHER_BIN" "$STAGING/bin/moto-ai-usage-publisher"
install -m 0755 "$WORKSPACE_OPERATOR_BIN" "$STAGING/bin/moto-workspace-operator"
"$SCRIPT_DIR/check-binary-compat.sh" "$STAGING/bin/moto-dev-center-api"
"$SCRIPT_DIR/check-binary-compat.sh" "$STAGING/bin/moto-collector"
"$SCRIPT_DIR/check-binary-compat.sh" "$STAGING/bin/moto-workspace-publisher"
"$SCRIPT_DIR/check-binary-compat.sh" "$STAGING/bin/moto-docker-publisher"
"$SCRIPT_DIR/check-binary-compat.sh" "$STAGING/bin/moto-ai-usage-publisher"
"$SCRIPT_DIR/check-binary-compat.sh" "$STAGING/bin/moto-workspace-operator"
cp -a "$STATIC_DIR/." "$STAGING/share/web/"
find "$STAGING/share/web" -type d -exec chmod 0755 {} +
find "$STAGING/share/web" -type f -exec chmod 0644 {} +

# Capture license/readme metadata if available, without copying secrets.
if [[ -f "$SOURCE_REPO/README.md" && ! -L "$SOURCE_REPO/README.md" ]]; then
  install -m 0644 "$SOURCE_REPO/README.md" "$STAGING/README.md"
fi

json_escape() {
  printf '%s' "$1" | tr '\n' ' ' | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'
}
TARGET="$(json_escape "$(uname -m)")"
RUSTC_VERSION="$(rustc --version 2>/dev/null | sed -n '1p' || true)"
RUSTC_VERSION="$(json_escape "${RUSTC_VERSION:-unavailable}")"
GLIBC_VERSION="$(ldd --version 2>/dev/null | sed -n '1p' || true)"
GLIBC_VERSION="$(json_escape "${GLIBC_VERSION:-unavailable}")"
CREATED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
cat > "$STAGING/release.json" <<JSON
{
  "name": "moto-dev-center",
  "version": "${SAFE_VERSION}",
  "git_commit": "${SAFE_COMMIT}",
  "release": "${RELEASE_NAME}",
  "target": "${TARGET}",
  "rustc": "${RUSTC_VERSION}",
  "glibc": "${GLIBC_VERSION}",
  "created_at": "${CREATED_AT}",
  "compatibility_verified": true,
  "components": ["api", "collector", "workspace_publisher", "docker_publisher", "ai_usage_publisher", "workspace_operator"],
  "has_workspace_publisher": true,
  "has_docker_publisher": true,
  "has_ai_usage_publisher": true,
  "has_workspace_operator": true,
  "task_schema_version": ${TASK_SCHEMA_VERSION},
  "ai_usage_schema_version": ${AI_USAGE_SCHEMA_VERSION},
  "job_schema_version": ${JOBS_SCHEMA_VERSION},
${JOBS_SCHEMA_POLICY}  "root_owned": $([[ "$(id -u)" -eq 0 ]] && echo true || echo false)
}
JSON
chmod 0644 "$STAGING/release.json" "$STAGING/README.md" 2>/dev/null || true

(
  cd "$STAGING"
  {
    find bin share -type f -print0
    printf 'release.json\0'
    if [[ -f README.md ]]; then printf 'README.md\0'; fi
  } | sort -z | xargs -0 sha256sum > SHA256SUMS
)
chmod 0644 "$STAGING/SHA256SUMS"
if [[ -n "$(find "$STAGING" -type l -print -quit)" ]]; then
  fail "staged release must not contain symlinks"
fi

chmod 0755 "$STAGING"
if [[ "$(id -u)" -eq 0 ]]; then
  chown -R 0:0 "$STAGING"
  chown 0:0 "$DEPLOY_ROOT" "$RELEASES_DIR"
fi

if [[ -e "$RELEASE_DIR" ]]; then
  OLD_DIR="${RELEASE_DIR}.replaced.$$"
  mv "$RELEASE_DIR" "$OLD_DIR"
  mv "$STAGING" "$RELEASE_DIR"
  rm -rf -- "$OLD_DIR"
else
  mv "$STAGING" "$RELEASE_DIR"
fi
STAGING=""

if [[ "$ACTIVATE" -eq 1 ]]; then
  tmp_link="$DEPLOY_ROOT/.current.tmp.$$"
  ln -s "releases/$RELEASE_NAME" "$tmp_link"
  if [[ "$(id -u)" -eq 0 ]]; then
    chown -h 0:0 "$tmp_link"
  fi
  mv -Tf "$tmp_link" "$DEPLOY_ROOT/current"
fi

printf 'packaged release %s at %s\n' "$RELEASE_NAME" "$RELEASE_DIR"
