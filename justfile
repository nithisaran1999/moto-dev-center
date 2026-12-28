set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# Verify development environment
doctor:
    @echo "=== Moto Dev Center ==="
    @echo "Workspace: $(pwd)"
    @echo "User: $(whoami)"
    @branch=$(git branch --show-current 2>/dev/null || true); echo "Branch: ${branch:-unknown}"
    @echo ""
    @set -uo pipefail; \
    missing=0; \
    check_tool() { \
        local label="$1"; shift; \
        if ! command -v "$1" >/dev/null 2>&1; then \
            echo "MISSING: $label" >&2; \
            missing=1; \
            return 0; \
        fi; \
        local version; \
        version="$("$@" 2>&1 | head -n 1)" || version="version check failed"; \
        printf "%-14s %s\n" "$label" "$version"; \
    }; \
    check_tool "rustc" rustc --version; \
    check_tool "cargo" cargo --version; \
    check_tool "cargo fmt" cargo fmt --version; \
    check_tool "cargo clippy" cargo clippy --version; \
    check_tool "node" node --version; \
    check_tool "npm" npm --version; \
    check_tool "bun" bun --version; \
    check_tool "just" just --version; \
    check_tool "git" git --version; \
    check_tool "pi" pi --version; \
    check_tool "openspec" openspec --version; \
    check_tool "sqlite3" sqlite3 --version; \
    echo ""; \
    if [ "$missing" -ne 0 ]; then \
        echo "Development environment incomplete: install the missing tools above." >&2; \
        exit 1; \
    fi; \
    echo "Development environment OK"

# Prepare local workspace dependencies
setup:
    cargo fetch
    cd web && bun install

# Run API and web development servers together (tasks explicitly opted in with a local temp state dir)
dev:
    @echo "Starting Moto Dev Center API and web on Ctrl-C to stop both..."
    @task_state_dir="${MOTO_TASKS_STATE_DIR:-/tmp/moto-dev-center-tasks-$(id -u)}"; \
    install -d -m 0700 "$task_state_dir"; \
    MOTO_TASKS_ENABLED="${MOTO_TASKS_ENABLED:-true}" \
    MOTO_TASKS_STATE_DIR="$task_state_dir" \
    MOTO_TASKS_TRUSTED_ORIGIN="${MOTO_TASKS_TRUSTED_ORIGIN:-http://localhost:5173}" \
    cargo run -p moto-dev-center-api & api_pid=$!; \
    (cd web && exec bun run dev -- --host 0.0.0.0 --port "${MOTO_DEV_CENTER_WEB_PORT:-5173}") & web_pid=$!; \
    cleanup() { \
        trap - INT TERM EXIT; \
        echo ""; \
        echo "Stopping development servers..."; \
        kill -TERM "$api_pid" "$web_pid" 2>/dev/null || true; \
        wait "$api_pid" "$web_pid" 2>/dev/null || true; \
    }; \
    trap cleanup INT TERM EXIT; \
    wait -n "$api_pid" "$web_pid"

# Run the Rust API development server (tasks explicitly opted in with a local temp state dir)
dev-api:
    @task_state_dir="${MOTO_TASKS_STATE_DIR:-/tmp/moto-dev-center-tasks-$(id -u)}"; \
    install -d -m 0700 "$task_state_dir"; \
    MOTO_TASKS_ENABLED="${MOTO_TASKS_ENABLED:-true}" \
    MOTO_TASKS_STATE_DIR="$task_state_dir" \
    MOTO_TASKS_TRUSTED_ORIGIN="${MOTO_TASKS_TRUSTED_ORIGIN:-http://localhost:5173}" \
    cargo run -p moto-dev-center-api

# Run the read-only host collector (inside the container this reports container test data)
collector:
    cargo run -p moto-dev-center-collector --bin moto-collector

# Run the unprivileged workspace metadata publisher (configure roots/bridge env first)
publisher:
    cargo run -p moto-dev-center-publisher --bin moto-workspace-publisher

# Run shared workspace, publisher, and collector bridge tests
test-workspace:
    cargo test -p moto-dev-center-workspace -p moto-dev-center-publisher -p moto-dev-center-collector

# Run collector, system, mock-Docker, API, and frontend integration tests
test-collector:
    cargo test -p moto-dev-center-collector
    cargo test -p moto-dev-center-api
    bun test tests/infrastructure.test.ts tests/containers.test.ts tests/container-page.test.ts

# Run project-scoped Pi agent status bridge tests
test-bridge:
    bun test tests/agent-status-extension.test.ts

# Run the SvelteKit web development server
dev-web:
    cd web && bun run dev -- --host 0.0.0.0 --port "${MOTO_DEV_CENTER_WEB_PORT:-5173}"

# Format Rust and frontend code
fmt:
    cargo fmt --all
    cd web && bun run format

# Run non-mutating lint and static checks
lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cd web && bun run lint
    cd web && bun run check

# Run backend tests, bridge tests, and frontend checks
test:
    cargo test --workspace
    bun test tests
    cd web && bun run check

# Run the full non-mutating quality gate
check:
    cargo fmt --all -- --check
    cd web && bun run format:check
    just lint
    just test

# Build the release backend and static frontend
build:
    cargo build --workspace --release
    cd web && bun run build

# Remove generated build artifacts
clean:
    cargo clean
    rm -rf web/build web/.svelte-kit

# Validate deployment scripts and fixtures without modifying host state
deploy-check:
    bash -n deploy/scripts/check-binary-compat.sh deploy/scripts/package-release.sh deploy/scripts/access-manage.sh deploy/scripts/deploy-production.sh deploy/scripts/verify-publisher-isolation.sh deploy/scripts/verify-collector-isolation.sh deploy/scripts/verify-docker-publisher-isolation.sh deploy/scripts/unit-grants-docker-group.sh deploy/scripts/access-probe.sh scripts/ai-usage-local-host-check.sh scripts/ai-usage-local-verify.sh scripts/container-pi scripts/pi-workspace.sh scripts/workspace-verify.sh scripts/workspace-preview.sh scripts/dr-live-task-restore-docker-test.sh scripts/dr-live-task-restore-docker-it.sh
    python3 -c 'import ast, pathlib; ast.parse(pathlib.Path("scripts/workspace-operator-native-acceptance.py").read_text())'
    python3 -c 'import ast, pathlib; [ast.parse(pathlib.Path(p).read_text()) for p in ("deploy/scripts/read-jobs-schema-version.py", "scripts/dr-backup-verify.py", "scripts/dr-backup-native-acceptance.py", "scripts/dr-live-task-restore.py", "scripts/dr-live-task-restore-acceptance.py", "scripts/dr-live-task-restore-fixtures.py")]'
    python3 -m unittest discover -s tests -p 'read_jobs_schema_version_fixture.py' -v
    python3 -m unittest discover -s tests -p 'jobs_schema_owner_uid_fixture.py' -v
    python3 -m unittest discover -s tests -p 'dr_backup_verify_fixtures.py' -v
    python3 -m unittest discover -s tests -p 'dr_live_task_restore_fixtures.py' -v
    python3 -m unittest discover -s tests -p 'dr_live_task_restore_helper_test.py' -v
    python3 -m unittest discover -s tests -p 'dr_live_task_restore_acceptance_test.py' -v
    python3 -m unittest discover -s tests -p 'dr_uninstall_runbook_test.py' -v
    bun test tests/deployment.test.ts

# Verify workspace paths, mounts, permissions, Git metadata, and SSH forwarding
workspace-verify:
    @./scripts/workspace-verify.sh

# Validate Git repository or linked-worktree metadata without changing refs
worktree-check:
    @./scripts/worktree-check.sh

# List active OpenSpec changes and available specs
openspec-list:
    @openspec list
    @echo ""
    @echo "=== Specs ==="
    @openspec list --specs

# Strictly validate a named OpenSpec change, or all active changes when omitted
openspec-validate change="":
    @if [ -n "{{change}}" ]; then \
        openspec validate "{{change}}" --strict; \
    else \
        openspec validate --changes --strict; \
    fi

# Install dependencies from lockfiles for the current worktree without rewriting them
setup-frozen:
    cargo fetch --locked
    cd web && bun install --frozen-lockfile

# Start the development stack, verify API health and frontend reachability, then stop it
smoke-dev:
    @./scripts/smoke-dev.sh

# Isolated temporary fixture preview of manual operator CLI + read-only UI
workspace-preview:
    @./scripts/workspace-preview.sh

# Verify the isolated preview end to end (starts and stops only fixture services)
workspace-preview-verify:
    @./scripts/workspace-preview.sh --verify-startup
